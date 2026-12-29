use crate::command::{
    CompletionState, command_completions, history_next, history_previous, next_completion_index,
    previous_completion_index, replace_completion,
};
use crate::presentation::submit_command;
use crate::soft_keyboard::{keyboard_inset, keyboard_padding, request_soft_keyboard};
use crate::state::{GuiState, MESSAGE_BAR_VERTICAL_PADDING, MessageType, TOUCH_TARGET, UiPlatform};
use bevy_egui::egui;

use super::glass::GlassSurface;
use super::touch;

/// Height reserved under the input for signature help.
const SIGNATURE_ROW_HEIGHT: f32 = 20.0;
/// Height of the touch command-mode controls.
const TOUCH_CONTROL_HEIGHT: f32 = TOUCH_TARGET;
/// Gap between the input area and the touch controls.
const TOUCH_CONTROL_GAP: f32 = 6.0;
/// Height of the tappable strip which opens the command bar on touch screens.
const TOUCH_LAUNCHER_HEIGHT: f32 = TOUCH_TARGET;
/// Launcher panel height: the button plus the panel frame margin.
const TOUCH_LAUNCHER_PANEL_HEIGHT: f32 = TOUCH_LAUNCHER_HEIGHT + 8.0;

pub(super) fn handle_command_bar_shortcuts(context: &egui::Context, state: &mut GuiState) -> bool {
    // A visible but unfocused bar (after clicking the canvas) re-enters on `:`.
    if !context.egui_wants_keyboard_input()
        && context.input(|input| input.key_pressed(egui::Key::Colon))
    {
        state.command_bar_visible = true;
        state.command_bar_focus_requested = true;
    }
    // Consume Tab before any toolbar widgets are laid out. Consuming it in the
    // command-bar panel is too late: the toolbar's focusable buttons are
    // created first and can receive focus during egui's traversal.
    let command_bar_tab_pressed = state.command_bar_visible
        && context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
    if command_bar_tab_pressed {
        state.command_bar_focus_requested = true;
    }
    command_bar_tab_pressed
}

pub(super) fn show_command_bar(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    command_bar_tab_pressed: bool,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    let inset = keyboard_inset();
    if !state.command_bar_visible {
        show_command_launcher(ui, state, platform, inset);
        return;
    }
    let completions = command_completions(&state.project, &state.command);
    sync_completion(state, &completions);
    let signature = signature_text(&completions);
    let command_height = command_panel_height(platform, inset);
    let panel_height = bar_panel_height(command_height);
    if (state.bottom_ui_height - panel_height).abs() > f32::EPSILON {
        state.bottom_ui_height = panel_height;
    }
    super::glass_panel(
        ui,
        GlassSurface::Bar,
        bar_frame(ui),
        egui::Panel::bottom("command_bar")
            .show_separator_line(false)
            .exact_size(panel_height),
        |ui| {
            ui.horizontal(|ui| {
                ui.label(":");
                show_command_input(
                    ui,
                    state,
                    &completions,
                    command_bar_tab_pressed,
                    math,
                    platform,
                );
            });
            if let Some(signature) = signature {
                ui.small(signature);
            }
            if platform.shows_command_touch_ui() {
                show_touch_command_controls(ui, state, &completions);
            }
            if inset > f32::EPSILON {
                ui.add_space(inset);
            }
        },
    );
    if platform.shows_command_touch_ui() && !state.command_bar_visible {
        request_soft_keyboard(false);
    }
}

/// Starts the per-frame accounting for bottom-docked chrome.
///
/// The command bar and message bar each contribute their own current-frame
/// height after this reset. Keeping the baseline here prevents a message from
/// being added to the previous frame's total.
pub(super) fn reset_bottom_ui_height(state: &mut GuiState) {
    state.bottom_ui_height = 0.0;
}

/// Outer inset of a docked bar card from the window edge.
fn bar_margin() -> egui::Margin {
    egui::Margin::same(super::card_margin().left)
}

/// Height of one bar panel: its contents plus the card margins around them.
fn bar_panel_height(content: f32) -> f32 {
    content + 2.0 * f32::from(bar_margin().top)
}

/// Rounded card frame of a docked bar, matching the toolbar and side panels.
fn bar_frame(ui: &egui::Ui) -> egui::Frame {
    super::glass_card_frame(ui)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .outer_margin(bar_margin())
}

/// Keeps the completion highlight in step with the command text.
fn sync_completion(state: &mut GuiState, completions: &CompletionState) {
    if state.completion.query != state.command {
        state.completion.query.clone_from(&state.command);
        state.completion.index = 0;
        state.completion.dismissed = false;
    }
    if !completions.items.is_empty() {
        state.completion.index %= completions.items.len();
    }
}

/// Height of the command panel for the current platform and keyboard inset.
fn command_panel_height(platform: UiPlatform, inset: f32) -> f32 {
    let touch_controls = if platform.shows_command_touch_ui() {
        TOUCH_CONTROL_GAP + TOUCH_CONTROL_HEIGHT
    } else {
        0.0
    };
    platform.command_bar_height() + SIGNATURE_ROW_HEIGHT + touch_controls + keyboard_padding(inset)
}

/// Height of the launcher strip shown while the command bar is closed.
fn launcher_panel_height(platform: UiPlatform, inset: f32) -> f32 {
    if platform.shows_command_touch_ui() {
        TOUCH_LAUNCHER_PANEL_HEIGHT + keyboard_padding(inset)
    } else {
        0.0
    }
}

/// Enters command mode from a tap on the launcher.
fn open_command_bar(state: &mut GuiState) {
    state.command_bar_visible = true;
    state.command_bar_focus_requested = true;
}

/// Draws the always-present bottom strip which opens command mode on touch.
fn show_command_launcher(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    platform: UiPlatform,
    inset: f32,
) {
    let height = launcher_panel_height(platform, inset);
    let panel_height = bar_panel_height(height);
    if (state.bottom_ui_height - panel_height).abs() > f32::EPSILON {
        state.bottom_ui_height = panel_height;
    }
    if !platform.shows_command_touch_ui() {
        return;
    }
    super::glass_panel(
        ui,
        GlassSurface::Bar,
        bar_frame(ui),
        egui::Panel::bottom("command_launcher")
            .show_separator_line(false)
            .exact_size(panel_height),
        |ui| {
            let response = ui.add_sized(
                [ui.available_width(), TOUCH_LAUNCHER_HEIGHT],
                egui::Button::new(state.text("command")),
            );
            if response.clicked() {
                // The keyboard follows the text input's focus.
                open_command_bar(state);
            }
            if inset > f32::EPSILON {
                ui.add_space(inset);
            }
        },
    );
}

/// One-line signature help for the command under the caret.
fn signature_text(completions: &CompletionState) -> Option<String> {
    completions.signature.as_ref().map(|signature| {
        signature.argument.map_or_else(
            || signature.usage.to_owned(),
            |index| {
                format!(
                    "{}  ·  argument {index}: {}",
                    signature.usage, signature.argument_hint,
                )
            },
        )
    })
}

/// Keys consumed before the text edit runs.
#[derive(Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "A transient snapshot of independently consumed keys."
)]
struct CommandKeys {
    next: bool,
    previous: bool,
    accept: bool,
    enter: bool,
    escape: bool,
    arrow_down: bool,
    arrow_up: bool,
}

fn show_command_input(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    command_bar_tab_pressed: bool,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    let input_id = ui.make_persistent_id("command_input");
    let had_focus = ui.memory(|memory| memory.has_focus(input_id));
    let popup_expected = had_focus && !state.completion.dismissed && !completions.items.is_empty();
    let keys = consume_command_keys(ui, had_focus, popup_expected);
    let text_edit = egui::TextEdit::singleline(&mut state.command)
        .id(input_id)
        .font(egui::TextStyle::Monospace)
        .min_size(touch::text_edit_min_size(platform))
        .lock_focus(true)
        .show(ui);
    if state.command_bar_focus_requested {
        text_edit.response.request_focus();
        state.command_bar_focus_requested = false;
    }
    // The generic bridge shows the IME on focus, mirrors the text once per
    // change, and reopens it when the input is tapped after a dismissal.
    crate::soft_keyboard::focused_text_input(platform, &text_edit.response, &state.command);
    let popup_open = (text_edit.response.has_focus() || platform.shows_command_touch_ui())
        && !state.completion.dismissed
        && !completions.items.is_empty();
    navigate_command_history(state, completions, popup_open, &keys);
    let accepted = resolve_command_action(state, completions, popup_open, &keys).or_else(|| {
        popup_open
            .then(|| {
                super::command_completion::show_completion_popup(
                    ui,
                    state,
                    completions,
                    text_edit.response.rect,
                    math,
                    platform,
                )
            })
            .flatten()
    });
    if command_bar_tab_pressed {
        text_edit.response.request_focus();
    }
    finish_command_input(ui.ctx(), state, platform, &keys, text_edit, accepted);
}

/// Applies an accepted completion and keeps the input focused on touch.
fn finish_command_input(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
    keys: &CommandKeys,
    mut text_edit: egui::text_edit::TextEditOutput,
    accepted: Option<String>,
) {
    let accepted_from_popup = accepted.is_some();
    let cursor = accept_completion(state, accepted).or_else(|| state.command_cursor_request.take());
    if accepted_from_popup && platform.shows_command_touch_ui() {
        state.completion.dismissed = false;
    }
    if let Some(cursor) = cursor {
        text_edit
            .state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(cursor),
            )));
        text_edit.state.store(context, text_edit.response.id);
    }
    if accepted_from_popup && platform.shows_command_touch_ui() {
        keep_command_mode_focused(context, state);
    }
    if keys.escape && !state.command_bar_visible {
        text_edit.response.surrender_focus();
    }
}

/// Consumes the keys the command bar owns before the text edit sees them.
///
/// Enter surrenders its focus, Ctrl+Y is also egui's redo shortcut, and
/// Ctrl+J/K must never edit the command text.
fn consume_command_keys(ui: &egui::Ui, had_focus: bool, popup_expected: bool) -> CommandKeys {
    ui.input_mut(|input| {
        let mut keys = CommandKeys {
            // Escape closes the bar even when its text edit has lost focus.
            escape: input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            ..CommandKeys::default()
        };
        if !had_focus {
            return keys;
        }
        keys.arrow_down = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
        keys.arrow_up = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
        keys.enter = input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
        if popup_expected {
            keys.next = input.consume_key(egui::Modifiers::CTRL, egui::Key::J);
            keys.previous = input.consume_key(egui::Modifiers::CTRL, egui::Key::K);
            keys.accept = input.consume_key(egui::Modifiers::CTRL, egui::Key::Y);
        }
        keys
    })
}

/// Moves the completion highlight, or walks the history when the popup is shut.
fn navigate_command_history(
    state: &mut GuiState,
    completions: &CompletionState,
    popup_open: bool,
    keys: &CommandKeys,
) {
    if popup_open {
        if keys.next {
            state.completion.index =
                next_completion_index(state.completion.index, completions.items.len());
        } else if keys.previous {
            state.completion.index =
                previous_completion_index(state.completion.index, completions.items.len());
        }
        return;
    }
    // Disjoint field borrows avoid cloning the history every frame.
    if keys.arrow_down {
        history_next(
            &mut state.command,
            &mut state.history_cursor,
            &state.command_history,
        );
    } else if keys.arrow_up {
        history_previous(
            &mut state.command,
            &mut state.history_cursor,
            &state.command_history,
        );
    }
}

/// Applies the keys that act on the whole command bar.
///
/// Returns the completion accepted with Ctrl+Y, if any.
fn resolve_command_action(
    state: &mut GuiState,
    completions: &CompletionState,
    popup_open: bool,
    keys: &CommandKeys,
) -> Option<String> {
    if popup_open && keys.accept {
        return Some(completions.items[state.completion.index].insert.clone());
    }
    if keys.enter {
        submit_command(state);
    } else if keys.escape {
        // egui drops keyboard focus on Escape before the UI runs, so the
        // popup's presence comes from the completion state, not `popup_open`.
        // An empty command line has nothing to dismiss: Escape leaves the bar.
        let has_candidates = !state.command.trim().is_empty()
            && !state.completion.dismissed
            && !completions.items.is_empty();
        if has_candidates {
            state.completion.dismissed = true;
            state.command_bar_focus_requested = true;
        } else {
            state.command_bar_visible = false;
            state.command_bar_focus_requested = false;
        }
    }
    None
}

/// Inserts an accepted completion and returns the caret position to restore.
fn accept_completion(state: &mut GuiState, accepted: Option<String>) -> Option<usize> {
    let insert = accepted?;
    state.command = replace_completion(&state.command, &insert);
    state.completion.index = 0;
    // Stay closed after accepting; typing the next character reopens it.
    state.completion.query.clone_from(&state.command);
    state.completion.dismissed = true;
    Some(state.command.chars().count())
}

/// One action of the touch command controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TouchCommandAction {
    Previous,
    Next,
    Accept,
    Close,
}

impl TouchCommandAction {
    /// Every control in display order.
    const ALL: [Self; 4] = [Self::Previous, Self::Next, Self::Accept, Self::Close];

    fn label(self, state: &GuiState) -> String {
        match self {
            Self::Previous => state.text("previous"),
            Self::Next => state.text("next"),
            Self::Accept => state.text("accept"),
            Self::Close => state.text("close"),
        }
    }
}

/// Large tap targets for the completion and command actions on touch screens.
fn show_touch_command_controls(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
) {
    ui.add_space(TOUCH_CONTROL_GAP);
    let action = ui
        .horizontal(|ui| {
            let spacing = ui.spacing().item_spacing.x;
            #[allow(
                clippy::cast_precision_loss,
                reason = "Four controls is far below f32's exact integer range."
            )]
            let count = TouchCommandAction::ALL.len() as f32;
            let width = ((ui.available_width() - spacing * (count - 1.0)) / count).max(0.0);
            let mut clicked = None;
            let mut pressed = false;
            for action in TouchCommandAction::ALL {
                let label = action.label(state);
                let response =
                    ui.add_sized([width, TOUCH_CONTROL_HEIGHT], egui::Button::new(label));
                pressed |= response.is_pointer_button_down_on();
                if response.clicked() {
                    clicked = Some(action);
                }
            }
            (clicked, pressed)
        })
        .inner;
    if action.1 {
        keep_command_mode_focused(ui.ctx(), state);
    }
    if let Some(action) = action.0 {
        apply_touch_command_action(ui.ctx(), state, completions, action);
    }
}

/// Applies one touch control, mirroring the keyboard shortcuts.
fn apply_touch_command_action(
    context: &egui::Context,
    state: &mut GuiState,
    completions: &CompletionState,
    action: TouchCommandAction,
) {
    let popup_open = !state.completion.dismissed && !completions.items.is_empty();
    match action {
        TouchCommandAction::Previous if popup_open => {
            state.completion.index =
                previous_completion_index(state.completion.index, completions.items.len());
        }
        TouchCommandAction::Previous => history_previous(
            &mut state.command,
            &mut state.history_cursor,
            &state.command_history,
        ),
        TouchCommandAction::Next if popup_open => {
            state.completion.index =
                next_completion_index(state.completion.index, completions.items.len());
        }
        TouchCommandAction::Next => history_next(
            &mut state.command,
            &mut state.history_cursor,
            &state.command_history,
        ),
        TouchCommandAction::Accept if popup_open => {
            let accepted = completions.items[state.completion.index].insert.clone();
            state.command_cursor_request = accept_completion(state, Some(accepted));
        }
        TouchCommandAction::Accept => {
            submit_command(state);
            request_soft_keyboard(false);
        }
        TouchCommandAction::Close if popup_open => state.completion.dismissed = true,
        TouchCommandAction::Close => {
            state.command_bar_visible = false;
            request_soft_keyboard(false);
        }
    }
    keep_command_mode_focused(context, state);
}

/// Keeps command mode focused after a touch interaction with its chrome.
///
/// egui surrenders the text edit's focus when another widget is clicked.
/// Restoring it in the same pass keeps the IME attached, so tapping a
/// completion row or a control does not dismiss the keyboard.
fn keep_command_mode_focused(context: &egui::Context, state: &mut GuiState) {
    if state.command_bar_visible {
        state.command_bar_focus_requested = true;
        crate::soft_keyboard::refocus_last_text_input(context);
    }
}

pub(super) fn show_message_bar(ui: &mut egui::Ui, state: &mut GuiState) {
    let context = ui.ctx();
    if state.message.is_empty() {
        return;
    }
    let message_height = crate::presentation::wrapped_text_height(
        context,
        &state.message,
        context.viewport_rect().width(),
        &egui::TextStyle::Body,
    ) + MESSAGE_BAR_VERTICAL_PADDING;
    let panel_height = bar_panel_height(message_height);
    state.bottom_ui_height += panel_height;
    super::glass_panel(
        ui,
        GlassSurface::Bar,
        bar_frame(ui),
        egui::Panel::bottom("message_bar")
            .show_separator_line(false)
            .exact_size(panel_height),
        |ui| {
            let text = egui::RichText::new(&state.message);
            let text = if state.message_type == MessageType::Error {
                text.color(egui::Color32::from_rgb(190, 55, 55))
            } else {
                text
            };
            ui.label(text);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::{
        SIGNATURE_ROW_HEIGHT, TOUCH_CONTROL_GAP, TOUCH_CONTROL_HEIGHT, TOUCH_LAUNCHER_HEIGHT,
        TOUCH_LAUNCHER_PANEL_HEIGHT, TouchCommandAction, accept_completion,
        apply_touch_command_action, command_panel_height, handle_command_bar_shortcuts,
        launcher_panel_height, open_command_bar, reset_bottom_ui_height, show_command_bar,
        show_message_bar,
    };
    use crate::command::{CompletionItem, CompletionKind, CompletionState};
    use crate::state::{COMMAND_BAR_HEIGHT, GuiState, UiPlatform};
    use bevy_egui::egui;

    const DESKTOP: UiPlatform = UiPlatform { touch: false };
    const TOUCH: UiPlatform = UiPlatform { touch: true };

    fn completion(insert: &str) -> CompletionItem {
        CompletionItem {
            insert: insert.to_owned(),
            label: insert.to_owned(),
            caption: None,
            summary: String::new(),
            definition: String::new(),
            documentation: String::new(),
            kind: CompletionKind::Command,
        }
    }

    fn completions() -> CompletionState {
        CompletionState {
            items: vec![completion("point_a"), completion("point_b")],
            signature: None,
        }
    }

    fn command_state() -> GuiState {
        GuiState {
            command_bar_visible: true,
            ..GuiState::default()
        }
    }

    fn key_event(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Runs one full bottom-chrome pass: reset, command bar, then message bar.
    fn run_command_frame(
        context: &egui::Context,
        state: &mut GuiState,
        math: &crate::math::MathTypesetting,
        events: Vec<egui::Event>,
    ) {
        reset_bottom_ui_height(state);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            let tab = handle_command_bar_shortcuts(ui.ctx(), state);
            show_command_bar(ui, state, tab, math, DESKTOP);
            show_message_bar(ui, state);
        });
        output.textures_delta.clear();
    }

    fn run_touch_frame(
        context: &egui::Context,
        state: &mut GuiState,
        math: &crate::math::MathTypesetting,
    ) {
        reset_bottom_ui_height(state);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            show_command_bar(ui, state, false, math, TOUCH);
            show_message_bar(ui, state);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn colon_opens_refocuses_and_escape_closes() {
        let context = egui::Context::default();
        let math = crate::math::MathTypesetting::load();
        let mut state = GuiState::default();

        run_command_frame(
            &context,
            &mut state,
            &math,
            vec![key_event(egui::Key::Colon)],
        );
        assert!(state.command_bar_visible, "colon opens the bar");
        run_command_frame(&context, &mut state, &math, Vec::new());
        assert!(
            context.memory(egui::Memory::focused).is_some(),
            "the input takes focus",
        );

        run_command_frame(
            &context,
            &mut state,
            &math,
            vec![key_event(egui::Key::Escape)],
        );
        assert!(!state.command_bar_visible, "escape closes the bar");
        assert!(
            context.memory(egui::Memory::focused).is_none(),
            "the input surrenders focus",
        );

        run_command_frame(
            &context,
            &mut state,
            &math,
            vec![key_event(egui::Key::Colon)],
        );
        assert!(state.command_bar_visible, "colon re-enters");
        run_command_frame(&context, &mut state, &math, Vec::new());
        assert!(context.memory(egui::Memory::focused).is_some());
    }

    #[test]
    fn escape_with_the_completion_popup_only_dismisses_it() {
        let context = egui::Context::default();
        let math = crate::math::MathTypesetting::load();
        let mut state = GuiState {
            command_bar_visible: true,
            command_bar_focus_requested: true,
            command: ":p".to_owned(),
            ..GuiState::default()
        };
        run_command_frame(&context, &mut state, &math, Vec::new());
        assert!(
            !crate::command_completions(&state.project, &state.command)
                .items
                .is_empty(),
            "the test command has completions",
        );

        run_command_frame(
            &context,
            &mut state,
            &math,
            vec![key_event(egui::Key::Escape)],
        );
        assert!(
            state.completion.dismissed,
            "first escape dismisses the list",
        );
        assert!(state.command_bar_visible);

        run_command_frame(
            &context,
            &mut state,
            &math,
            vec![key_event(egui::Key::Escape)],
        );
        assert!(!state.command_bar_visible, "second escape closes the bar");
    }

    #[test]
    fn touch_affordances_are_gated_by_the_platform() {
        assert!(!DESKTOP.shows_command_touch_ui());
        assert!(TOUCH.shows_command_touch_ui());
        assert!(launcher_panel_height(DESKTOP, 0.0).abs() < f32::EPSILON);
        assert!(
            (launcher_panel_height(TOUCH, 0.0) - TOUCH_LAUNCHER_PANEL_HEIGHT).abs() < f32::EPSILON,
        );
        assert!(launcher_panel_height(TOUCH, 0.0) >= TOUCH_LAUNCHER_HEIGHT);
    }

    #[test]
    fn the_keyboard_inset_pads_the_command_panel() {
        let desktop = command_panel_height(DESKTOP, 0.0);
        assert!(
            (desktop - (COMMAND_BAR_HEIGHT + SIGNATURE_ROW_HEIGHT)).abs() < f32::EPSILON,
            "desktop height is unchanged: {desktop}",
        );
        let touch = command_panel_height(TOUCH, 0.0);
        let expected_touch = TOUCH.command_bar_height()
            + SIGNATURE_ROW_HEIGHT
            + TOUCH_CONTROL_GAP
            + TOUCH_CONTROL_HEIGHT;
        assert!(
            (touch - expected_touch).abs() < f32::EPSILON,
            "touch height is {touch}",
        );
        assert!((command_panel_height(TOUCH, 300.0) - (touch + 300.0)).abs() < f32::EPSILON);
        assert!((command_panel_height(TOUCH, -5.0) - touch).abs() < f32::EPSILON);
    }

    #[test]
    fn bottom_chrome_height_is_recomputed_instead_of_accumulated() {
        let context = egui::Context::default();
        let math = crate::math::MathTypesetting::load();
        let mut state = GuiState::default();

        run_command_frame(&context, &mut state, &math, Vec::new());
        let no_message = state.bottom_ui_height;

        state.message = "created regular polygon polygon_1 with 4 vertex points".to_owned();
        run_command_frame(&context, &mut state, &math, Vec::new());
        let message = state.bottom_ui_height;
        let window = bevy::window::Window::default();
        let message_pane = crate::canvas::pane_rects(&window, &state, DESKTOP)[0];
        run_command_frame(&context, &mut state, &math, Vec::new());
        assert_eq!(state.bottom_ui_height, message, "message height is stable");
        assert_eq!(
            crate::canvas::pane_rects(&window, &state, DESKTOP)[0],
            message_pane,
            "message pane rect is stable",
        );
        assert!(message > no_message);

        state.command_bar_visible = true;
        run_command_frame(&context, &mut state, &math, Vec::new());
        let command_and_message = state.bottom_ui_height;
        let command_and_message_pane = crate::canvas::pane_rects(&window, &state, DESKTOP)[0];
        run_command_frame(&context, &mut state, &math, Vec::new());
        assert_eq!(
            state.bottom_ui_height, command_and_message,
            "command plus message height is stable",
        );
        assert_eq!(
            crate::canvas::pane_rects(&window, &state, DESKTOP)[0],
            command_and_message_pane,
            "command plus message pane rect is stable",
        );
        assert!(command_and_message > message);
    }

    #[test]
    fn keyboard_inset_does_not_accumulate_across_touch_frames() {
        crate::set_keyboard_inset(240.0);
        let context = egui::Context::default();
        let math = crate::math::MathTypesetting::load();
        let mut state = GuiState {
            command_bar_visible: true,
            message: "keyboard inset".to_owned(),
            ..GuiState::default()
        };

        run_touch_frame(&context, &mut state, &math);
        let height = state.bottom_ui_height;
        run_touch_frame(&context, &mut state, &math);

        assert_eq!(state.bottom_ui_height, height);
        crate::set_keyboard_inset(0.0);
    }

    #[test]
    fn tapping_the_launcher_enters_command_mode() {
        let mut state = GuiState::default();
        open_command_bar(&mut state);
        assert!(state.command_bar_visible);
        assert!(state.command_bar_focus_requested);
    }

    #[test]
    fn touch_controls_navigate_and_dismiss_the_completion_list() {
        let completions = completions();
        let mut state = command_state();
        run_touch_action(&mut state, &completions, TouchCommandAction::Next);
        assert_eq!(state.completion.index, 1);
        run_touch_action(&mut state, &completions, TouchCommandAction::Next);
        assert_eq!(state.completion.index, 0);
        run_touch_action(&mut state, &completions, TouchCommandAction::Previous);
        assert_eq!(state.completion.index, 1);
        run_touch_action(&mut state, &completions, TouchCommandAction::Close);
        assert!(state.completion.dismissed);
        assert!(
            state.command_bar_visible,
            "first close only dismisses the list",
        );
        run_touch_action(&mut state, &completions, TouchCommandAction::Close);
        assert!(
            !state.command_bar_visible,
            "second close leaves command mode",
        );
    }

    #[test]
    fn touch_accept_inserts_the_highlighted_completion() {
        let completions = completions();
        let mut state = command_state();
        state.command = ":po".to_owned();
        state.completion.index = 1;
        run_touch_action(&mut state, &completions, TouchCommandAction::Accept);
        assert_eq!(state.command, ":point_b");
        assert!(state.completion.dismissed);
        assert_eq!(
            state.command_cursor_request,
            Some(state.command.chars().count()),
        );
        assert!(state.command_bar_focus_requested);
        assert!(state.command_bar_visible);
    }

    fn run_touch_action(
        state: &mut GuiState,
        completions: &CompletionState,
        action: TouchCommandAction,
    ) {
        apply_touch_command_action(&egui::Context::default(), state, completions, action);
    }

    #[test]
    fn touch_controls_keep_command_mode_focused_until_it_closes() {
        let completions = completions();
        let mut state = command_state();
        run_touch_action(&mut state, &completions, TouchCommandAction::Next);
        assert!(state.command_bar_focus_requested);
        assert!(state.command_bar_visible);

        state.command_bar_focus_requested = false;
        run_touch_action(&mut state, &completions, TouchCommandAction::Close);
        assert!(
            state.command_bar_focus_requested,
            "dismissing the list keeps editing",
        );
        assert!(state.command_bar_visible);

        state.command_bar_focus_requested = false;
        run_touch_action(&mut state, &completions, TouchCommandAction::Close);
        assert!(
            !state.command_bar_focus_requested,
            "leaving command mode stops re-focusing",
        );
        assert!(!state.command_bar_visible);
    }

    #[test]
    fn accepting_a_completion_reports_the_caret_at_the_end() {
        let mut state = command_state();
        state.command = ":po".to_owned();
        let cursor = accept_completion(&mut state, Some("point".to_owned()));
        assert_eq!(state.command, ":point");
        assert_eq!(cursor, Some(6));
        assert!(state.completion.dismissed);
    }

    #[test]
    fn enter_submits_the_command() {
        let context = egui::Context::default();
        let math = crate::math::MathTypesetting::load();
        let mut state = GuiState {
            command_bar_visible: true,
            command_bar_focus_requested: true,
            command: ":point A 0 0".to_owned(),
            ..GuiState::default()
        };
        let run = |context: &egui::Context, state: &mut GuiState, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                show_command_bar(ui, state, false, &math, DESKTOP);
            });
            output.textures_delta.clear();
        };
        run(&context, &mut state, Vec::new());
        run(
            &context,
            &mut state,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(
            !state.command_bar_visible,
            "Enter submits and closes the bar",
        );
        assert!(
            state
                .project
                .construction
                .contains_label(&crate::geodesic_core::Label::parse("A").expect("label")),
        );
    }

    #[test]
    fn completion_popup_height_is_stable_across_frames() {
        let context = egui::Context::default();
        let math = crate::math::MathTypesetting::load();
        let mut state = GuiState {
            command_bar_visible: true,
            command_bar_focus_requested: true,
            command: ":p".to_owned(),
            ..GuiState::default()
        };
        let mut heights = Vec::new();
        for _ in 0..8 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                show_command_bar(ui, &mut state, false, &math, DESKTOP);
            });
            // The test has no renderer to upload font textures to.
            output.textures_delta.clear();
            if let Some(rect) =
                context.memory(|memory| memory.area_rect(egui::Id::new("command_completions")))
            {
                heights.push(rect.height());
            }
        }
        assert!(heights.len() >= 2, "popup must be visible: {heights:?}");
        let first = heights[0];
        for height in &heights {
            assert!(
                (height - first).abs() < 0.5,
                "popup height grows: {heights:?}",
            );
        }
    }

    #[test]
    fn touch_completion_accepts_a_row_across_press_and_release() {
        let context = egui::Context::default();
        let math = crate::math::MathTypesetting::load();
        let mut state = GuiState {
            command_bar_visible: true,
            command_bar_focus_requested: true,
            command: ":p".to_owned(),
            ..GuiState::default()
        };
        let run = |state: &mut GuiState, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                show_command_bar(ui, state, false, &math, TOUCH);
            });
            output.textures_delta.clear();
        };
        run(&mut state, Vec::new());
        run(&mut state, Vec::new());
        let rect = context
            .memory(|memory| memory.area_rect(egui::Id::new("command_completions")))
            .expect("completion popup");
        let pos = rect.left_top() + egui::vec2(20.0, 20.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(
            &mut state,
            vec![egui::Event::PointerMoved(pos), button(true)],
        );
        run(&mut state, vec![button(false)]);
        assert_ne!(state.command, ":p", "the tapped candidate was inserted");
        assert!(!state.completion.dismissed, "touch completion remains open");
    }
}
