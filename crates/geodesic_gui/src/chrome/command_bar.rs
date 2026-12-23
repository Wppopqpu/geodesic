use crate::command::{
    CompletionItem, CompletionKind, CompletionState, command_completions, history_next,
    history_previous, replace_completion,
};
use crate::presentation::submit_command;
use crate::state::{COMMAND_BAR_HEIGHT, GuiState, MESSAGE_BAR_VERTICAL_PADDING};
use bevy_egui::egui;
use std::fmt::Write as _;

/// Height reserved under the input for signature help.
const SIGNATURE_ROW_HEIGHT: f32 = 20.0;
/// Height of one completion row in the popup.
const COMPLETION_ROW_HEIGHT: f32 = 20.0;
/// Maximum rows shown before the completion list scrolls.
const MAX_COMPLETION_ROWS: usize = 8;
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
) {
    if !state.command_bar_visible {
        if state.bottom_ui_height.abs() > f32::EPSILON {
            state.bottom_ui_height = 0.0;
        }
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
    let command_height = COMMAND_BAR_HEIGHT + SIGNATURE_ROW_HEIGHT;
    if (state.bottom_ui_height - command_height).abs() > f32::EPSILON {
        state.bottom_ui_height = command_height;
    }
    egui::Panel::bottom("command_bar")
        .exact_size(command_height)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(":");
                show_command_input(ui, state, &completions, command_bar_tab_pressed, math);
            });
            if let Some(signature) = signature {
                ui.small(signature);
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
                    show_completion_popup(ui, state, completions, text_edit.response.rect, math)
                })
                .flatten()
        });
    if command_bar_tab_pressed {
        text_edit.response.request_focus();
    }
    if let Some(cursor) = accept_completion(state, accepted) {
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
            state.completion.index = (state.completion.index + 1) % completions.items.len();
        } else if keys.previous {
            state.completion.index = state
                .completion
                .index
                .checked_sub(1)
                .unwrap_or(completions.items.len() - 1);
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
) -> Option<(egui::Pos2, egui::Vec2)> {
    const GAP: f32 = 6.0;
    let space_above = (input_rect.top() - viewport.top() - GAP).max(0.0);
    if space_above < COMPLETION_ROW_HEIGHT {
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
) -> Option<String> {
    let desired = popup_desired_size(completions);
    let (position, available) = popup_placement(input_rect, desired, ui.ctx().viewport_rect())?;
    let mut accepted = None;
    egui::Area::new("command_completions".into())
        .order(egui::Order::Foreground)
        // Anchor the bottom edge: content taller than expected grows upward
        // instead of over the input.
        .pivot(egui::Align2::LEFT_BOTTOM)
        .fixed_pos(position)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                accepted = completion_popup_content(ui, state, completions, available, math);
            });
        });
    accepted
}

/// Size the popup asks for before the viewport clamps it.
#[allow(
    clippy::cast_precision_loss,
    reason = "Row counts are tiny compared with f32's exact integer range."
)]
fn popup_desired_size(completions: &CompletionState) -> egui::Vec2 {
    let rows = completions.items.len().min(MAX_COMPLETION_ROWS);
    let list_height = rows as f32 * COMPLETION_ROW_HEIGHT + 8.0;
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
) -> Option<String> {
    ui.vertical(|ui| {
        let content_height = (available.y - SHORTCUT_HINT_HEIGHT).max(COMPLETION_ROW_HEIGHT);
        let accepted = ui
            .horizontal_top(|ui| {
                ui.set_min_height(content_height);
                completion_columns(ui, state, completions, content_height, math)
            })
            .inner;
        ui.add_space(4.0);
        ui.small(COMPLETION_SHORTCUTS);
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
) -> Option<String> {
    let accepted = completion_candidate_list(ui, state, completions, height);
    column_divider(ui, height);
    completion_documentation(ui, state, completions, height, math);
    accepted
}

/// One monospace row per candidate, stacked top-down.
fn completion_candidate_list(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    height: f32,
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
                    accepted =
                        completion_row_interaction(ui, state, item, index).or(accepted.take());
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
) -> Option<String> {
    let selected = index == state.completion.index;
    let response = completion_row(ui, item, selected);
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

fn completion_row(ui: &mut egui::Ui, item: &CompletionItem, selected: bool) -> egui::Response {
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
            .min_size(egui::vec2(ui.available_width(), 20.0)),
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
    use super::{popup_placement, show_command_bar};
    use crate::state::GuiState;
    use bevy_egui::egui;

    fn input() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(40.0, 600.0), egui::pos2(500.0, 620.0))
    }

    fn viewport() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1200.0, 720.0))
    }

    #[test]
    fn popup_opens_above_the_input() {
        let (position, size) =
            popup_placement(input(), egui::vec2(700.0, 200.0), viewport()).expect("room above");
        // The position is the popup's bottom-left corner.
        assert_eq!(position, egui::pos2(40.0, 594.0));
        assert_eq!(size.y, 200.0);
        assert!(position.y <= input().top());
    }

    #[test]
    fn popup_shrinks_but_never_opens_below_the_input() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 40.0), egui::pos2(500.0, 60.0));
        let (position, size) =
            popup_placement(input, egui::vec2(700.0, 200.0), viewport()).expect("shrunk popup");
        assert!((size.y - 34.0).abs() < f32::EPSILON);
        assert!(position.y <= input.top());
    }

    #[test]
    fn popup_is_skipped_without_room_for_one_row() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 0.0), egui::pos2(500.0, 20.0));
        assert!(popup_placement(input, egui::vec2(700.0, 200.0), viewport()).is_none());
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 10.0), egui::pos2(500.0, 30.0));
        assert!(popup_placement(input, egui::vec2(700.0, 200.0), viewport()).is_none());
    }

    #[test]
    fn popup_stays_inside_the_viewport_horizontally() {
        let input = egui::Rect::from_min_max(egui::pos2(600.0, 600.0), egui::pos2(900.0, 620.0));
        let (position, _) =
            popup_placement(input, egui::vec2(700.0, 100.0), viewport()).expect("room above");
        assert_eq!(position.x, 500.0);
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
                show_command_bar(ui, state, false, &math);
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
                show_command_bar(ui, &mut state, false, &math);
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
