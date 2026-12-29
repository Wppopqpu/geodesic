//! Camera requests and keyboard shortcuts for the active canvas pane.

use bevy::prelude::*;
use bevy_egui::EguiContexts;

use crate::state::{ActiveTool, GuiState, PaneView, ViewRequest};

use super::view::next_zoom_scale;

/// Scale factor of one zoom-in step; its reciprocal zooms out.
const ZOOM_IN_FACTOR: f32 = 0.8;

/// Keyboard pan speed in logical pixels per second.
const PAN_PIXELS_PER_SECOND: f32 = 480.0;

/// Default camera scale shared with the SVG exporter.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The camera projection stores the shared view constant as f32."
)]
const NORMAL_SCALE: f32 = crate::geodesic_presentation::NORMAL_WORLD_PER_PIXEL as f32;

/// A one-shot keyboard action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    Reset,
}

/// Resolves a just-pressed key into a shortcut.
///
/// Bare keys are only recognized without a command modifier so they never
/// shadow text editing or platform shortcuts.
pub(crate) fn shortcut_for(key: KeyCode, control: bool, alt: bool, meta: bool) -> Option<Shortcut> {
    let plain = !control && !alt && !meta;
    match key {
        KeyCode::KeyU if plain => Some(Shortcut::Undo),
        KeyCode::KeyR if control && !alt && !meta => Some(Shortcut::Redo),
        KeyCode::Equal | KeyCode::NumpadAdd if plain => Some(Shortcut::ZoomIn),
        KeyCode::Minus | KeyCode::NumpadSubtract if plain => Some(Shortcut::ZoomOut),
        KeyCode::Digit0 | KeyCode::Numpad0 if plain => Some(Shortcut::Reset),
        _ => None,
    }
}

/// Unit camera direction for held h/j/k/l keys.
///
/// The direction is the movement of the viewport, so `h` reveals more of the
/// left side and `j` more of the bottom.
pub(crate) fn pan_direction(keyboard: &ButtonInput<KeyCode>) -> Vec2 {
    let mut direction = Vec2::ZERO;
    if keyboard.pressed(KeyCode::KeyH) {
        direction.x -= 1.0;
    }
    if keyboard.pressed(KeyCode::KeyL) {
        direction.x += 1.0;
    }
    if keyboard.pressed(KeyCode::KeyK) {
        direction.y += 1.0;
    }
    if keyboard.pressed(KeyCode::KeyJ) {
        direction.y -= 1.0;
    }
    direction.normalize_or_zero()
}

/// Applies a deferred toolbar request to the active pane.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system resources are passed through ECS wrappers."
)]
pub(crate) fn apply_view_requests(mut state: ResMut<GuiState>) {
    let Some(request) = state.view_request.take() else {
        return;
    };
    let mut view = state.view();
    apply_view_request(request, &mut view);
    state.set_view(view);
}

/// Applies one request, clamping zoom to finite positive scales.
pub(crate) fn apply_view_request(request: ViewRequest, view: &mut PaneView) {
    match request {
        ViewRequest::ZoomIn => {
            if let Some(scale) = next_zoom_scale(view.scale, ZOOM_IN_FACTOR) {
                view.scale = scale;
            }
        }
        ViewRequest::ZoomOut => {
            if let Some(scale) = next_zoom_scale(view.scale, ZOOM_IN_FACTOR.recip()) {
                view.scale = scale;
            }
        }
        ViewRequest::Reset => {
            view.scale = NORMAL_SCALE;
            view.translation = Vec2::ZERO;
        }
    }
}

/// Applies Vim-style view and history keys while no text input has focus.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are owned wrappers."
)]
pub(crate) fn view_shortcuts(
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut egui_contexts: EguiContexts,
    mut state: ResMut<GuiState>,
) {
    if egui_contexts
        .ctx_mut()
        .is_ok_and(|context| context.egui_wants_keyboard_input())
    {
        return;
    }
    let control = held(&keyboard, [KeyCode::ControlLeft, KeyCode::ControlRight]);
    let alt = held(&keyboard, [KeyCode::AltLeft, KeyCode::AltRight]);
    let meta = held(&keyboard, [KeyCode::SuperLeft, KeyCode::SuperRight]);
    let mut view = state.view();
    apply_shortcuts(
        &keyboard,
        Modifiers { control, alt, meta },
        &mut state,
        &mut view,
    );
    if !control && !alt && !meta {
        // Escape falls back to the move tool when no text input owns the
        // keyboard; the guard above already skips focused text boxes.
        if keyboard.just_pressed(KeyCode::Escape) {
            state.select_tool(ActiveTool::Move);
        }
        pan_by_held_keys(&keyboard, time.delta_secs(), &mut view);
    }
    state.set_view(view);
}

/// Modifier keys held during one frame.
#[derive(Clone, Copy)]
struct Modifiers {
    control: bool,
    alt: bool,
    meta: bool,
}

/// Whether either key of a modifier pair is held.
fn held(keyboard: &ButtonInput<KeyCode>, keys: [KeyCode; 2]) -> bool {
    keys.into_iter().any(|key| keyboard.pressed(key))
}

/// Applies every just-pressed key that maps to a one-shot shortcut.
fn apply_shortcuts(
    keyboard: &ButtonInput<KeyCode>,
    modifiers: Modifiers,
    state: &mut GuiState,
    view: &mut PaneView,
) {
    for key in keyboard.get_just_pressed() {
        let Some(shortcut) = shortcut_for(*key, modifiers.control, modifiers.alt, modifiers.meta)
        else {
            continue;
        };
        match shortcut {
            Shortcut::Undo => apply_history_shortcut(state, false),
            Shortcut::Redo => apply_history_shortcut(state, true),
            Shortcut::ZoomIn => apply_view_request(ViewRequest::ZoomIn, view),
            Shortcut::ZoomOut => apply_view_request(ViewRequest::ZoomOut, view),
            Shortcut::Reset => apply_view_request(ViewRequest::Reset, view),
        }
    }
}

/// Pans the active pane from the held h/j/k/l keys.
fn pan_by_held_keys(keyboard: &ButtonInput<KeyCode>, delta_seconds: f32, view: &mut PaneView) {
    let direction = pan_direction(keyboard);
    if direction != Vec2::ZERO {
        let delta = direction * PAN_PIXELS_PER_SECOND * delta_seconds * view.scale;
        view.translation.x += delta.x;
        view.translation.y += delta.y;
    }
}

/// Applies undo or redo with the same messages as the command bar.
fn apply_history_shortcut(state: &mut GuiState, redo: bool) {
    if !state.project_is_editable() {
        state.set_error(state.text("invalid-lisp-draft"));
        return;
    }
    let changed = if redo {
        state.redo_last()
    } else {
        state.undo_last()
    };
    match (changed, redo) {
        (true, false) => state.set_info(state.text("undone")),
        (true, true) => state.set_info(state.text("redone")),
        (false, false) => state.set_error(state.text("nothing-to-undo")),
        (false, true) => state.set_error(state.text("nothing-to-redo")),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        NORMAL_SCALE, Shortcut, ZOOM_IN_FACTOR, apply_view_request, pan_direction, shortcut_for,
    };
    use crate::state::{PaneView, ViewRequest};
    use bevy::prelude::{ButtonInput, KeyCode, Vec2};

    #[test]
    fn zoom_in_shrinks_and_zoom_out_grows_the_world_span() {
        let mut view = PaneView::default();
        let initial = view.scale;
        apply_view_request(ViewRequest::ZoomIn, &mut view);
        assert!((view.scale - initial * ZOOM_IN_FACTOR).abs() < f32::EPSILON);
        apply_view_request(ViewRequest::ZoomOut, &mut view);
        assert!((view.scale - initial).abs() < 1e-6);
    }

    #[test]
    fn reset_restores_the_default_scale_and_center() {
        let mut view = PaneView {
            translation: Vec2::new(3.0, -4.0),
            scale: 0.5,
        };
        apply_view_request(ViewRequest::Reset, &mut view);
        assert!((view.scale - NORMAL_SCALE).abs() < 1e-9);
        assert_eq!(view.translation, Vec2::ZERO);
    }

    #[test]
    fn shortcuts_require_their_modifiers() {
        assert_eq!(
            shortcut_for(KeyCode::KeyU, false, false, false),
            Some(Shortcut::Undo),
        );
        assert_eq!(shortcut_for(KeyCode::KeyU, true, false, false), None);
        assert_eq!(
            shortcut_for(KeyCode::KeyR, true, false, false),
            Some(Shortcut::Redo),
        );
        assert_eq!(shortcut_for(KeyCode::KeyR, false, false, false), None);
        assert_eq!(
            shortcut_for(KeyCode::Equal, false, false, false),
            Some(Shortcut::ZoomIn),
        );
        assert_eq!(
            shortcut_for(KeyCode::Minus, false, false, false),
            Some(Shortcut::ZoomOut),
        );
        assert_eq!(
            shortcut_for(KeyCode::Digit0, false, false, false),
            Some(Shortcut::Reset),
        );
        assert_eq!(shortcut_for(KeyCode::Digit0, true, false, false), None);
    }

    #[test]
    fn hjkl_pans_in_unit_directions() {
        let press = |keys: &[KeyCode]| {
            let mut keyboard = ButtonInput::<KeyCode>::default();
            for key in keys {
                keyboard.press(*key);
            }
            pan_direction(&keyboard)
        };
        assert_eq!(press(&[KeyCode::KeyH]), Vec2::new(-1.0, 0.0));
        assert_eq!(press(&[KeyCode::KeyL]), Vec2::new(1.0, 0.0));
        assert_eq!(press(&[KeyCode::KeyK]), Vec2::new(0.0, 1.0));
        assert_eq!(press(&[KeyCode::KeyJ]), Vec2::new(0.0, -1.0));
        assert_eq!(press(&[KeyCode::KeyH, KeyCode::KeyL]), Vec2::ZERO);
        let diagonal = press(&[KeyCode::KeyH, KeyCode::KeyJ]);
        let expected = Vec2::new(-1.0, -1.0).normalize();
        assert!((diagonal - expected).length() < 1e-6);
    }
}
