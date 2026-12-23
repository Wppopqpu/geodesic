use crate::command::{
    CompletionItem, CompletionKind, CompletionState, command_completions, history_next,
    history_previous, next_completion_index, previous_completion_index, replace_completion,
};
use crate::presentation::submit_command;
use crate::soft_keyboard::{keyboard_inset, keyboard_padding, request_soft_keyboard};
use crate::state::{COMMAND_BAR_HEIGHT, GuiState, MESSAGE_BAR_VERTICAL_PADDING, UiPlatform};
use bevy_egui::egui;
use std::fmt::Write as _;

/// Height reserved under the input for signature help.
const SIGNATURE_ROW_HEIGHT: f32 = 20.0;
/// Height of one completion row in the popup.
const COMPLETION_ROW_HEIGHT: f32 = 20.0;
/// Height of one completion row on touch screens, where rows are tap targets.
const TOUCH_COMPLETION_ROW_HEIGHT: f32 = 44.0;
/// Maximum rows shown before the completion list scrolls.
const MAX_COMPLETION_ROWS: usize = 8;
/// Maximum rows on touch screens, where each row is much taller.
const TOUCH_MAX_COMPLETION_ROWS: usize = 5;
/// Height of the touch command-mode controls.
const TOUCH_CONTROL_HEIGHT: f32 = 44.0;
/// Gap between the input area and the touch controls.
const TOUCH_CONTROL_GAP: f32 = 6.0;
/// Height of the tappable strip which opens the command bar on touch screens.
const TOUCH_LAUNCHER_HEIGHT: f32 = 44.0;
/// Width of the candidate list.
const LIST_WIDTH: f32 = 340.0;
/// Width reserved for the documentation pane beside the list.
const DOCUMENTATION_WIDTH: f32 = 280.0;
/// Minimum popup height so the documentation pane is not clipped.
const DOCUMENTATION_MIN_HEIGHT: f32 = 160.0;
/// Height of the keyboard-shortcut footer inside the popup.
const SHORTCUT_HINT_HEIGHT: f32 = 18.0;
/// Completion keyboard shortcuts, repeated in the popup footer.
const COMPLETION_SHORTCUTS: &str = "Ctrl+J/K: navigate · Ctrl+Y: accept · Esc: dismiss";
/// Touch replacement for the keyboard shortcuts in the popup footer.
const TOUCH_COMPLETION_SHORTCUTS: &str =
    "Tap a row to insert · Prev/Next move · Accept inserts · Close dismisses";

pub(super) fn handle_command_bar_shortcuts(context: &egui::Context, state: &mut GuiState) -> bool {
    if !state.command_bar_visible
        && !context.egui_wants_keyboard_input()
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
    if state.completion.query != state.command {
        state.completion.query.clone_from(&state.command);
        state.completion.index = 0;
        state.completion.dismissed = false;
    }
    if !completions.items.is_empty() {
        state.completion.index %= completions.items.len();
    }
    let signature = signature_text(&completions);
    let command_height = command_panel_height(platform, inset);
    if (state.bottom_ui_height - command_height).abs() > f32::EPSILON {
        state.bottom_ui_height = command_height;
    }
    egui::Panel::bottom("command_bar")
        .exact_size(command_height)
        .show(ui, |ui| {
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
            if shows_touch_controls(platform) {
                show_touch_command_controls(ui, state, &completions);
            }
            if inset > f32::EPSILON {
                ui.add_space(inset);
            }
        });
    if shows_touch_controls(platform) && !state.command_bar_visible {
        request_soft_keyboard(false);
    }
}

/// Whether the platform gets the touch launcher and command controls.
fn shows_touch_controls(platform: UiPlatform) -> bool {
    platform.touch
}

/// Height of the command panel for the current platform and keyboard inset.
fn command_panel_height(platform: UiPlatform, inset: f32) -> f32 {
    let touch_controls = if shows_touch_controls(platform) {
        TOUCH_CONTROL_GAP + TOUCH_CONTROL_HEIGHT
    } else {
        0.0
    };
    COMMAND_BAR_HEIGHT + SIGNATURE_ROW_HEIGHT + touch_controls + keyboard_padding(inset)
}

/// Height of the launcher strip shown while the command bar is closed.
fn launcher_panel_height(platform: UiPlatform, inset: f32) -> f32 {
    if shows_touch_controls(platform) {
        TOUCH_LAUNCHER_HEIGHT + keyboard_padding(inset)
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
    if (state.bottom_ui_height - height).abs() > f32::EPSILON {
        state.bottom_ui_height = height;
    }
    if !shows_touch_controls(platform) {
        return;
    }
    egui::Panel::bottom("command_launcher")
        .exact_size(height)
        .show(ui, |ui| {
            let response = ui.add_sized(
                [ui.available_width(), TOUCH_LAUNCHER_HEIGHT],
                egui::Button::new(":  Command"),
            );
            if response.clicked() {
                open_command_bar(state);
                request_soft_keyboard(true);
            }
            if inset > f32::EPSILON {
                ui.add_space(inset);
            }
        });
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
    let mut text_edit = egui::TextEdit::singleline(&mut state.command)
        .id(input_id)
        .font(egui::TextStyle::Monospace)
        .lock_focus(true)
        .show(ui);
    if state.command_bar_focus_requested {
        text_edit.response.request_focus();
        state.command_bar_focus_requested = false;
    }
    let popup_open = text_edit.response.has_focus()
        && !state.completion.dismissed
        && !completions.items.is_empty();
    navigate_command_history(state, completions, popup_open, &keys);
    let accepted = resolve_command_action(state, completions, popup_open, popup_expected, &keys)
        .or_else(|| {
            popup_open
                .then(|| {
                    show_completion_popup(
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
    let cursor = accept_completion(state, accepted).or_else(|| state.command_cursor_request.take());
    if let Some(cursor) = cursor {
        text_edit
            .state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(cursor),
            )));
        text_edit.state.store(ui.ctx(), text_edit.response.id);
    }
}

/// Consumes the keys the command bar owns before the text edit sees them.
///
/// Enter surrenders its focus, Ctrl+Y is also egui's redo shortcut, and
/// Ctrl+J/K must never edit the command text.
fn consume_command_keys(ui: &egui::Ui, had_focus: bool, popup_expected: bool) -> CommandKeys {
    ui.input_mut(|input| {
        let mut keys = CommandKeys::default();
        if !had_focus {
            return keys;
        }
        keys.arrow_down = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
        keys.arrow_up = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
        keys.enter = input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
        keys.escape = input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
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
    popup_expected: bool,
    keys: &CommandKeys,
) -> Option<String> {
    if popup_open && keys.accept {
        return Some(completions.items[state.completion.index].insert.clone());
    }
    if keys.enter {
        submit_command(state);
    } else if keys.escape {
        if popup_open || popup_expected {
            state.completion.dismissed = true;
        } else {
            state.command_bar_visible = false;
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
    /// Every control in display order, with its button label.
    const ALL: [(&'static str, Self); 4] = [
        ("Prev", Self::Previous),
        ("Next", Self::Next),
        ("Accept", Self::Accept),
        ("Close", Self::Close),
    ];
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
            for (label, action) in TouchCommandAction::ALL {
                if ui
                    .add_sized([width, TOUCH_CONTROL_HEIGHT], egui::Button::new(label))
                    .clicked()
                {
                    clicked = Some(action);
                }
            }
            clicked
        })
        .inner;
    if let Some(action) = action {
        apply_touch_command_action(state, completions, action);
    }
}

/// Applies one touch control, mirroring the keyboard shortcuts.
fn apply_touch_command_action(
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
            state.command_bar_focus_requested = true;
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
}

/// Bottom-left anchor and usable size of the completion popup.
///
/// The command bar sits at the bottom of the window, so the popup always opens
/// above the input. The anchor is the popup's bottom-left corner: the actual
/// content can grow taller than the requested size without ever covering the
/// input. The popup is skipped when there is no room for even one row.
fn popup_placement(
    input_rect: egui::Rect,
    popup_size: egui::Vec2,
    viewport: egui::Rect,
    minimum_height: f32,
) -> Option<(egui::Pos2, egui::Vec2)> {
    const GAP: f32 = 6.0;
    let space_above = (input_rect.top() - viewport.top() - GAP).max(0.0);
    if space_above < minimum_height {
        return None;
    }
    let height = popup_size.y.min(space_above);
    let left = input_rect.left().clamp(
        viewport.left(),
        (viewport.right() - popup_size.x).max(viewport.left()),
    );
    Some((
        egui::pos2(left, input_rect.top() - GAP),
        egui::vec2(popup_size.x, height),
    ))
}

/// Draws the `IntelliSense` popup next to the input.
///
/// Returns the completion accepted by a click.
fn show_completion_popup(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    input_rect: egui::Rect,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) -> Option<String> {
    let row_height = completion_row_height(platform);
    let desired = popup_desired_size(completions, platform);
    let (position, available) =
        popup_placement(input_rect, desired, ui.ctx().viewport_rect(), row_height)?;
    let mut accepted = None;
    egui::Area::new("command_completions".into())
        .order(egui::Order::Foreground)
        // Anchor the bottom edge: content taller than expected grows upward
        // instead of over the input.
        .pivot(egui::Align2::LEFT_BOTTOM)
        .fixed_pos(position)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                accepted =
                    completion_popup_content(ui, state, completions, available, math, platform);
            });
        });
    accepted
}

/// Height of one completion row on the current platform.
fn completion_row_height(platform: UiPlatform) -> f32 {
    if shows_touch_controls(platform) {
        TOUCH_COMPLETION_ROW_HEIGHT
    } else {
        COMPLETION_ROW_HEIGHT
    }
}

/// Rows the popup shows before scrolling on the current platform.
fn max_completion_rows(platform: UiPlatform) -> usize {
    if shows_touch_controls(platform) {
        TOUCH_MAX_COMPLETION_ROWS
    } else {
        MAX_COMPLETION_ROWS
    }
}

/// Size the popup asks for before the viewport clamps it.
#[allow(
    clippy::cast_precision_loss,
    reason = "Row counts are tiny compared with f32's exact integer range."
)]
fn popup_desired_size(completions: &CompletionState, platform: UiPlatform) -> egui::Vec2 {
    let rows = completions.items.len().min(max_completion_rows(platform));
    let list_height = rows as f32 * completion_row_height(platform) + 8.0;
    egui::vec2(
        LIST_WIDTH + DOCUMENTATION_WIDTH + 24.0,
        list_height.max(DOCUMENTATION_MIN_HEIGHT),
    )
}

/// Lays out the popup body and returns the completion accepted by a click.
fn completion_popup_content(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    available: egui::Vec2,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) -> Option<String> {
    ui.vertical(|ui| {
        let content_height =
            (available.y - SHORTCUT_HINT_HEIGHT).max(completion_row_height(platform));
        let accepted = ui
            .horizontal_top(|ui| {
                ui.set_min_height(content_height);
                completion_columns(ui, state, completions, content_height, math, platform)
            })
            .inner;
        ui.add_space(4.0);
        ui.small(if shows_touch_controls(platform) {
            TOUCH_COMPLETION_SHORTCUTS
        } else {
            COMPLETION_SHORTCUTS
        });
        accepted
    })
    .inner
}

/// Candidate list, divider, and documentation pane side by side.
fn completion_columns(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    height: f32,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) -> Option<String> {
    let accepted = completion_candidate_list(ui, state, completions, height, platform);
    column_divider(ui, height);
    completion_documentation(ui, state, completions, height, math);
    accepted
}

/// One monospace row per candidate, stacked top-down.
///
/// The scroll area keeps egui's default touch drag scrolling, so the list
/// swipes on the tablet without extra gesture handling.
fn completion_candidate_list(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    height: f32,
    platform: UiPlatform,
) -> Option<String> {
    let mut accepted = None;
    egui::ScrollArea::vertical()
        .id_salt("command_completions_scroll")
        .max_height(height)
        .max_width(LIST_WIDTH)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(LIST_WIDTH);
                ui.set_max_width(LIST_WIDTH);
                for (index, item) in completions.items.iter().enumerate() {
                    accepted = completion_row_interaction(ui, state, item, index, platform)
                        .or(accepted.take());
                }
            });
        });
    accepted
}

/// Handles hover and click on one candidate row, returning a clicked insert.
fn completion_row_interaction(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    item: &CompletionItem,
    index: usize,
    platform: UiPlatform,
) -> Option<String> {
    let selected = index == state.completion.index;
    let response = completion_row(ui, item, selected, completion_row_height(platform));
    if response.hovered() {
        state.completion.index = index;
    }
    response.clicked().then(|| item.insert.clone())
}

/// Vertical rule between the candidate list and the documentation pane.
///
/// `ui.separator()` fills the available height in a horizontal layout, which
/// feeds the Area's remembered size and makes the popup grow every frame. A
/// fixed divider breaks that loop.
fn column_divider(ui: &mut egui::Ui, height: f32) {
    let (divider, _) = ui.allocate_exact_size(egui::vec2(1.0, height), egui::Sense::hover());
    ui.painter().vline(
        divider.center().x,
        divider.y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

/// Scrollable help for the highlighted candidate.
fn completion_documentation(
    ui: &mut egui::Ui,
    state: &GuiState,
    completions: &CompletionState,
    height: f32,
    math: &crate::math::MathTypesetting,
) {
    egui::ScrollArea::vertical()
        .id_salt("command_docs_scroll")
        .max_height(height)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(DOCUMENTATION_WIDTH);
                ui.set_max_width(DOCUMENTATION_WIDTH);
                if let Some(item) = completions.items.get(state.completion.index) {
                    show_completion_docs(ui, item, math);
                }
            });
        });
}

fn completion_row(
    ui: &mut egui::Ui,
    item: &CompletionItem,
    selected: bool,
    row_height: f32,
) -> egui::Response {
    let text = match item.kind {
        // Commands show only their name; the usage belongs to signature help.
        CompletionKind::Command => item.label.clone(),
        CompletionKind::Object => {
            let mut text = item.label.clone();
            if let Some(caption) = &item.caption {
                let _ = write!(text, r#"  "{caption}""#);
            }
            if !item.summary.is_empty() {
                let _ = write!(text, "  {}", item.summary);
            }
            text
        }
    };
    ui.add(
        egui::Button::new(egui::RichText::new(text).monospace().size(13.0))
            .selected(selected)
            .wrap_mode(egui::TextWrapMode::Truncate)
            .min_size(egui::vec2(ui.available_width(), row_height)),
    )
}

fn show_completion_docs(
    ui: &mut egui::Ui,
    item: &CompletionItem,
    math: &crate::math::MathTypesetting,
) {
    ui.strong(&item.label);
    match item.kind {
        CompletionKind::Command => {
            ui.label(&item.documentation);
        }
        CompletionKind::Object => {
            if let Some(caption) = &item.caption {
                ui.label(format!(r#"caption: "{caption}""#));
            }
            let color = ui.visuals().text_color();
            crate::math::paint_latex(
                ui,
                math,
                &item.definition,
                color,
                13,
                egui::Sense::hover(),
                false,
            );
            ui.separator();
            ui.label(&item.documentation);
        }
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
    let next_height = state.bottom_ui_height + message_height;
    if (state.bottom_ui_height - next_height).abs() > f32::EPSILON {
        state.bottom_ui_height = next_height;
    }
    egui::Panel::bottom("message_bar")
        .exact_size(message_height)
        .show(ui, |ui| {
            let text = if state.message.starts_with("error:") {
                egui::RichText::new(&state.message).color(egui::Color32::from_rgb(190, 55, 55))
            } else {
                egui::RichText::new(&state.message)
            };
            ui.label(text);
        });
}

#[cfg(test)]
mod tests {
    use super::{
        COMPLETION_ROW_HEIGHT, SIGNATURE_ROW_HEIGHT, TOUCH_CONTROL_GAP, TOUCH_CONTROL_HEIGHT,
        TOUCH_LAUNCHER_HEIGHT, TouchCommandAction, accept_completion, apply_touch_command_action,
        command_panel_height, completion_row_height, launcher_panel_height, open_command_bar,
        popup_placement, show_command_bar, shows_touch_controls,
    };
    use crate::command::{CompletionItem, CompletionKind, CompletionState};
    use crate::state::{COMMAND_BAR_HEIGHT, GuiState, UiPlatform};
    use bevy_egui::egui;

    const DESKTOP: UiPlatform = UiPlatform { touch: false };
    const TOUCH: UiPlatform = UiPlatform { touch: true };

    fn input() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(40.0, 600.0), egui::pos2(500.0, 620.0))
    }

    fn viewport() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1200.0, 720.0))
    }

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

    #[test]
    fn popup_opens_above_the_input() {
        let (position, size) = popup_placement(
            input(),
            egui::vec2(700.0, 200.0),
            viewport(),
            COMPLETION_ROW_HEIGHT,
        )
        .expect("room above");
        // The position is the popup's bottom-left corner.
        assert_eq!(position, egui::pos2(40.0, 594.0));
        assert_eq!(size.y, 200.0);
        assert!(position.y <= input().top());
    }

    #[test]
    fn popup_shrinks_but_never_opens_below_the_input() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 40.0), egui::pos2(500.0, 60.0));
        let (position, size) = popup_placement(
            input,
            egui::vec2(700.0, 200.0),
            viewport(),
            COMPLETION_ROW_HEIGHT,
        )
        .expect("shrunk popup");
        assert!((size.y - 34.0).abs() < f32::EPSILON);
        assert!(position.y <= input.top());
    }

    #[test]
    fn popup_is_skipped_without_room_for_one_row() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 0.0), egui::pos2(500.0, 20.0));
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                COMPLETION_ROW_HEIGHT
            )
            .is_none(),
        );
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 10.0), egui::pos2(500.0, 30.0));
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                COMPLETION_ROW_HEIGHT
            )
            .is_none(),
        );
    }

    #[test]
    fn popup_stays_inside_the_viewport_horizontally() {
        let input = egui::Rect::from_min_max(egui::pos2(600.0, 600.0), egui::pos2(900.0, 620.0));
        let (position, _) = popup_placement(
            input,
            egui::vec2(700.0, 100.0),
            viewport(),
            COMPLETION_ROW_HEIGHT,
        )
        .expect("room above");
        assert_eq!(position.x, 500.0);
    }

    #[test]
    fn touch_rows_need_a_full_tap_target_of_room() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 30.0), egui::pos2(500.0, 50.0));
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                COMPLETION_ROW_HEIGHT
            )
            .is_some(),
        );
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                completion_row_height(TOUCH)
            )
            .is_none(),
        );
    }

    #[test]
    fn touch_affordances_are_gated_by_the_platform() {
        assert!(!shows_touch_controls(DESKTOP));
        assert!(shows_touch_controls(TOUCH));
        assert_eq!(completion_row_height(DESKTOP), COMPLETION_ROW_HEIGHT);
        assert!(completion_row_height(TOUCH) > COMPLETION_ROW_HEIGHT);
        assert!(launcher_panel_height(DESKTOP, 0.0).abs() < f32::EPSILON);
        assert!((launcher_panel_height(TOUCH, 0.0) - TOUCH_LAUNCHER_HEIGHT).abs() < f32::EPSILON);
    }

    #[test]
    fn the_keyboard_inset_pads_the_command_panel() {
        let desktop = command_panel_height(DESKTOP, 0.0);
        assert!(
            (desktop - (COMMAND_BAR_HEIGHT + SIGNATURE_ROW_HEIGHT)).abs() < f32::EPSILON,
            "desktop height is unchanged: {desktop}",
        );
        let touch = command_panel_height(TOUCH, 0.0);
        assert!(
            (touch - (desktop + TOUCH_CONTROL_GAP + TOUCH_CONTROL_HEIGHT)).abs() < f32::EPSILON,
        );
        assert!((command_panel_height(TOUCH, 300.0) - (touch + 300.0)).abs() < f32::EPSILON);
        assert!((command_panel_height(TOUCH, -5.0) - touch).abs() < f32::EPSILON);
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
        apply_touch_command_action(&mut state, &completions, TouchCommandAction::Next);
        assert_eq!(state.completion.index, 1);
        apply_touch_command_action(&mut state, &completions, TouchCommandAction::Next);
        assert_eq!(state.completion.index, 0);
        apply_touch_command_action(&mut state, &completions, TouchCommandAction::Previous);
        assert_eq!(state.completion.index, 1);
        apply_touch_command_action(&mut state, &completions, TouchCommandAction::Close);
        assert!(state.completion.dismissed);
        assert!(
            state.command_bar_visible,
            "first close only dismisses the list",
        );
        apply_touch_command_action(&mut state, &completions, TouchCommandAction::Close);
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
        apply_touch_command_action(&mut state, &completions, TouchCommandAction::Accept);
        assert_eq!(state.command, ":point_b");
        assert!(state.completion.dismissed);
        assert_eq!(
            state.command_cursor_request,
            Some(state.command.chars().count()),
        );
        assert!(state.command_bar_focus_requested);
        assert!(state.command_bar_visible);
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
                .contains_label(&geodesic_core::Label::parse("A").expect("label")),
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
}
