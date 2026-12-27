//! Host lifecycle and back-key requests from the platform adapter.
//!
//! The Android activity forwards back presses and pause/stop events through
//! `geodesic_android`, which records them as atomics here. The Bevy update
//! loop consumes them: a back press closes the innermost open surface or
//! protects the document and asks the platform to leave, and a pause or stop
//! protects the document. Nothing in this module depends on Android.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use bevy::prelude::{Res, ResMut};

use crate::autosave::{AutosaveState, RecoveryPrompt};
use crate::soft_keyboard::request_soft_keyboard;
use crate::state::{GuiState, UiPlatform};

/// Platform handler which sends the activity to the background.
static LEAVE_HANDLER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Pending back-key presses, coalesced by a counter.
static BACK_REQUESTS: AtomicU32 = AtomicU32::new(0);

/// Pending pause or stop events, coalesced by a counter.
static AUTOSAVE_REQUESTS: AtomicU32 = AtomicU32::new(0);
static AUTOSAVE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static AUTOSAVE_COMPLETED: Mutex<u64> = Mutex::new(0);
static AUTOSAVE_WAKE: Condvar = Condvar::new();

/// Records one back-key press from the host activity.
///
/// `MainActivity` calls this through the `geodesic_android` JNI bridge.
pub fn request_back() {
    BACK_REQUESTS.fetch_add(1, Ordering::Release);
}

/// Records one pause or stop event from the host activity.
///
/// `MainActivity` calls this through the `geodesic_android` JNI bridge before
/// the event loop suspends, so the final update can protect the document.
pub fn request_autosave() {
    AUTOSAVE_SEQUENCE.fetch_add(1, Ordering::AcqRel);
    AUTOSAVE_REQUESTS.fetch_add(1, Ordering::Release);
}

/// Requests a final snapshot and waits at most `timeout` for the GUI to attempt it.
///
/// A timeout or a failed write does not imply the latest edits were saved.
pub fn request_autosave_and_wait(timeout: Duration) {
    let sequence = AUTOSAVE_SEQUENCE.fetch_add(1, Ordering::AcqRel) + 1;
    AUTOSAVE_REQUESTS.fetch_add(1, Ordering::Release);
    let completed = AUTOSAVE_COMPLETED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = AUTOSAVE_WAKE.wait_timeout_while(completed, timeout, |completed| *completed < sequence);
}

pub(crate) fn complete_autosave(sequence: u64) {
    let mut completed = AUTOSAVE_COMPLETED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *completed = (*completed).max(sequence);
    AUTOSAVE_WAKE.notify_all();
}

/// Registers how the adapter leaves the activity, for example by moving the
/// task to the background.
///
/// Desktop builds never register one, so a leave request is a no-op there.
pub fn set_back_leave_handler(handler: impl Fn() + Send + Sync + 'static) {
    let _ = LEAVE_HANDLER.set(Box::new(handler));
}

/// Consumes one pending back press.
pub(crate) fn take_back_request() -> bool {
    take_request(&BACK_REQUESTS)
}

/// Consumes one pending pause or stop event.
pub(crate) fn take_autosave_request() -> bool {
    take_request(&AUTOSAVE_REQUESTS)
}

/// Consumes one request without losing the others.
fn take_request(counter: &AtomicU32) -> bool {
    counter
        .try_update(Ordering::AcqRel, Ordering::Acquire, |value| {
            value.checked_sub(1)
        })
        .is_ok()
}

/// Asks the platform to move the activity to the background.
pub(crate) fn request_leave() {
    if let Some(handler) = LEAVE_HANDLER.get() {
        handler();
    }
}

/// What one back press should close or do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackAction {
    /// Dismiss the command-bar completion popup.
    DismissCompletion,
    /// Leave command mode.
    CloseCommandBar,
    /// Close the canvas context menu.
    CloseContextMenu,
    /// Close the open application dialog.
    CloseDialog,
    /// Protect the document and leave the activity.
    SaveAndLeave,
}

/// Open surfaces a back press can close.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Each field is an independently open surface, not a combined state flag."
)]
pub(crate) struct BackSurfaces {
    /// The completion popup is showing over the command bar.
    pub(crate) completion_open: bool,
    /// Command mode is active.
    pub(crate) command_bar_visible: bool,
    /// The canvas context menu is showing.
    pub(crate) context_menu_open: bool,
    /// An application dialog or the recovery prompt is showing.
    pub(crate) dialog_open: bool,
}

/// Decides the innermost surface closed by one back press.
///
/// The order mirrors Escape in the command bar: completion first, then the
/// command bar itself, then canvas overlays, and finally leaving.
pub(crate) const fn decide_back(surfaces: BackSurfaces) -> BackAction {
    if surfaces.completion_open {
        BackAction::DismissCompletion
    } else if surfaces.command_bar_visible {
        BackAction::CloseCommandBar
    } else if surfaces.context_menu_open {
        BackAction::CloseContextMenu
    } else if surfaces.dialog_open {
        BackAction::CloseDialog
    } else {
        BackAction::SaveAndLeave
    }
}

/// Collects the surfaces currently open in the GUI.
pub(crate) fn back_surfaces(state: &GuiState, recovery_open: bool) -> BackSurfaces {
    let completion_open = state.command_bar_visible
        && !state.completion.dismissed
        && !crate::command::command_completions(&state.project, &state.command)
            .items
            .is_empty();
    BackSurfaces {
        completion_open,
        command_bar_visible: state.command_bar_visible,
        context_menu_open: state.pointer().context_menu.is_some(),
        dialog_open: state.has_open_dialog() || state.etc_browser.open || recovery_open,
    }
}

/// Applies one back action to the GUI.
fn apply_back_action(
    action: BackAction,
    state: &mut GuiState,
    recovery: &mut RecoveryPrompt,
    autosave: &mut AutosaveState,
) {
    match action {
        BackAction::DismissCompletion => state.completion.dismissed = true,
        BackAction::CloseCommandBar => {
            state.command_bar_visible = false;
            request_soft_keyboard(false);
        }
        BackAction::CloseContextMenu => {
            let pointer = state.pointer_mut();
            pointer.context_menu = None;
            pointer.context_click_origin = None;
        }
        BackAction::CloseDialog => close_open_dialog(state, recovery),
        BackAction::SaveAndLeave => {
            // A valid debounced Lisp draft is flushed before it is saved.
            state.reconcile_lisp_draft(f64::INFINITY);
            autosave.trigger();
            request_leave();
        }
    }
}

/// Closes the topmost application dialog, if any.
fn close_open_dialog(state: &mut GuiState, recovery: &mut RecoveryPrompt) {
    if state.about_dialog.take().is_some() {
        return;
    }
    if state.close_prompt.take().is_some() {
        return;
    }
    if state.active_tool == crate::state::ActiveTool::RegularPolygon && state.tool_inputs.len() >= 2
    {
        state.tool_inputs.clear();
        return;
    }
    if state.active_tool == crate::state::ActiveTool::Polar && state.polar_conic_pending.is_some() {
        state.polar_conic_pending = None;
        state.select_tool(crate::state::ActiveTool::Move);
        return;
    }
    if state.etc_browser.open {
        state.etc_browser.open = false;
        state.tool_inputs.clear();
        request_soft_keyboard(false);
        return;
    }
    // Dismissing the prompt keeps the recovery copy for the next start.
    recovery.dismiss();
}

/// Consumes platform requests and folds them into the GUI state.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource wrappers by value."
)]
pub(crate) fn handle_platform_requests(
    mut state: ResMut<GuiState>,
    mut autosave: ResMut<AutosaveState>,
    mut recovery: ResMut<RecoveryPrompt>,
    platform: Res<UiPlatform>,
) {
    if !platform.touch {
        return;
    }
    if take_autosave_request() {
        let sequence = AUTOSAVE_SEQUENCE.load(Ordering::Acquire);
        state.reconcile_lisp_draft(f64::INFINITY);
        autosave.trigger_lifecycle(sequence);
    }
    if take_back_request() {
        let action = decide_back(back_surfaces(&state, recovery.is_open()));
        apply_back_action(action, &mut state, &mut recovery, &mut autosave);
    }
}

#[cfg(test)]
mod tests {
    use super::{BackAction, BackSurfaces, apply_back_action, back_surfaces, decide_back};
    use crate::autosave::{AutosaveState, RecoveryPrompt};
    use crate::state::GuiState;

    /// All sixteen combinations of the four surfaces, with the expected action.
    fn expectations() -> [(bool, bool, bool, bool, BackAction); 16] {
        use BackAction::{
            CloseCommandBar, CloseContextMenu, CloseDialog, DismissCompletion, SaveAndLeave,
        };
        [
            (false, false, false, false, SaveAndLeave),
            (false, false, false, true, CloseDialog),
            (false, false, true, false, CloseContextMenu),
            (false, false, true, true, CloseContextMenu),
            (false, true, false, false, CloseCommandBar),
            (false, true, false, true, CloseCommandBar),
            (false, true, true, false, CloseCommandBar),
            (false, true, true, true, CloseCommandBar),
            (true, false, false, false, DismissCompletion),
            (true, false, false, true, DismissCompletion),
            (true, false, true, false, DismissCompletion),
            (true, false, true, true, DismissCompletion),
            (true, true, false, false, DismissCompletion),
            (true, true, false, true, DismissCompletion),
            (true, true, true, false, DismissCompletion),
            (true, true, true, true, DismissCompletion),
        ]
    }

    #[test]
    fn back_closes_the_innermost_surface_first() {
        for (completion_open, command_bar_visible, context_menu_open, dialog_open, expected) in
            expectations()
        {
            let surfaces = BackSurfaces {
                completion_open,
                command_bar_visible,
                context_menu_open,
                dialog_open,
            };
            assert_eq!(decide_back(surfaces), expected, "surfaces: {surfaces:?}");
        }
    }

    #[test]
    fn back_surfaces_read_the_command_bar_and_dialogs() {
        let mut state = GuiState {
            command_bar_visible: true,
            command: ":p".to_owned(),
            ..GuiState::default()
        };
        let surfaces = back_surfaces(&state, false);
        assert!(surfaces.completion_open);
        assert!(surfaces.command_bar_visible);
        assert!(!surfaces.context_menu_open);
        assert!(!surfaces.dialog_open);

        state.completion.dismissed = true;
        let surfaces = back_surfaces(&state, true);
        assert!(!surfaces.completion_open);
        assert!(
            surfaces.dialog_open,
            "the recovery prompt counts as a dialog",
        );
    }

    #[test]
    fn back_actions_update_only_the_matching_surface() {
        let mut state = GuiState {
            command_bar_visible: true,
            ..GuiState::default()
        };
        let mut recovery = RecoveryPrompt::default();
        let mut autosave = AutosaveState::default();

        apply_back_action(
            BackAction::DismissCompletion,
            &mut state,
            &mut recovery,
            &mut autosave,
        );
        assert!(state.completion.dismissed);
        assert!(state.command_bar_visible);

        apply_back_action(
            BackAction::CloseCommandBar,
            &mut state,
            &mut recovery,
            &mut autosave,
        );
        assert!(!state.command_bar_visible);
    }

    #[test]
    fn back_closes_etc_browser_and_clears_pending_vertices() {
        let mut state = GuiState::default();
        state.etc_browser.open_for(state.workspace.active_id());
        state
            .tool_inputs
            .push(crate::geodesic_core::Label::parse("A").expect("label"));
        let mut recovery = RecoveryPrompt::default();
        let mut autosave = AutosaveState::default();
        assert_eq!(
            decide_back(back_surfaces(&state, false)),
            BackAction::CloseDialog,
        );
        apply_back_action(
            BackAction::CloseDialog,
            &mut state,
            &mut recovery,
            &mut autosave,
        );
        assert!(!state.etc_browser.open);
        assert_eq!(state.tool_inputs, []);
    }
}
