use bevy_egui::egui;

use crate::{
    command::{
        command_completions, command_hint, history_next, history_previous, replace_completion,
    },
    presentation::{submit_command, wrapped_text_height},
    state::{COMMAND_BAR_HEIGHT, COMPLETION_ROW_HEIGHT, GuiState, MESSAGE_BAR_VERTICAL_PADDING},
};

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

#[allow(
    clippy::cast_precision_loss,
    reason = "A completion count is far below f32's exact integer range."
)]
pub(super) fn show_command_bar(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    command_bar_tab_pressed: bool,
) {
    let context = ui.ctx().clone();
    if !state.command_bar_visible {
        if state.bottom_ui_height.abs() > f32::EPSILON {
            state.bottom_ui_height = 0.0;
        }
        return;
    }
    let candidates = command_completions(&state.project.construction, &state.command);
    if state.completion_query != state.command {
        let command = state.command.clone();
        state.completion_query.clone_from(&command);
        state.completion_index = 0;
    }
    if !candidates.is_empty() {
        state.completion_index %= candidates.len();
    }
    let hint = command_hint(&state.command);
    let hint_height = wrapped_text_height(
        &context,
        hint,
        context.viewport_rect().width(),
        &egui::TextStyle::Small,
    );
    let command_height =
        COMMAND_BAR_HEIGHT + COMPLETION_ROW_HEIGHT * candidates.len() as f32 + hint_height;
    if (state.bottom_ui_height - command_height).abs() > f32::EPSILON {
        state.bottom_ui_height = command_height;
    }
    egui::Panel::bottom("command_bar")
        .exact_size(command_height)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(":");
                ui.vertical(|ui| {
                    show_command_input(ui, state, &candidates, command_bar_tab_pressed);
                });
            });
            ui.small(hint);
        });
}

fn show_command_input(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    candidates: &[String],
    command_bar_tab_pressed: bool,
) {
    let mut text_edit = egui::TextEdit::singleline(&mut state.command)
        .font(egui::TextStyle::Monospace)
        .lock_focus(true)
        .show(ui);
    let response = &text_edit.response;
    let mut completion_cursor = None;
    let input = ui.input(|input| {
        (
            input.key_pressed(egui::Key::ArrowDown),
            input.key_pressed(egui::Key::ArrowUp),
            input.key_pressed(egui::Key::Enter),
            input.key_pressed(egui::Key::Escape),
        )
    });
    if state.command_bar_focus_requested {
        response.request_focus();
        state.command_bar_focus_requested = false;
    }
    let focused = response.has_focus();
    let mut accept_completion = false;
    if focused && !candidates.is_empty() {
        if input.0 {
            state.completion_index = (state.completion_index + 1) % candidates.len();
        } else if input.1 {
            state.completion_index = state
                .completion_index
                .checked_sub(1)
                .unwrap_or(candidates.len() - 1);
        }
        accept_completion = command_bar_tab_pressed;
    } else if focused && input.0 {
        let history = state.command_history.clone();
        let mut command = state.command.clone();
        let mut cursor = state.history_cursor;
        history_next(&mut command, &mut cursor, &history);
        state.command = command;
        state.history_cursor = cursor;
    } else if focused && input.1 {
        let history = state.command_history.clone();
        let mut command = state.command.clone();
        let mut cursor = state.history_cursor;
        history_previous(&mut command, &mut cursor, &history);
        state.command = command;
        state.history_cursor = cursor;
    }
    if accept_completion {
        state.command = replace_completion(&state.command, &candidates[state.completion_index]);
        completion_cursor = Some(state.command.chars().count());
    } else if input.2 {
        submit_command(state);
    } else if input.3 {
        state.command_bar_visible = false;
    }
    show_completions(
        ui,
        state,
        candidates,
        response.rect.width(),
        &mut completion_cursor,
    );
    if command_bar_tab_pressed {
        response.request_focus();
    }
    if let Some(cursor) = completion_cursor {
        text_edit
            .state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(cursor),
            )));
        text_edit.state.store(ui.ctx(), response.id);
    }
}

fn show_completions(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    candidates: &[String],
    width: f32,
    completion_cursor: &mut Option<usize>,
) {
    if candidates.is_empty() {
        return;
    }
    egui::Frame::popup(ui.style()).show(ui, |ui| {
        ui.set_min_width(width);
        for (index, candidate) in candidates.iter().enumerate() {
            let button = egui::Button::new(candidate)
                .selected(index == state.completion_index)
                .sense(egui::Sense::CLICK);
            if ui.add(button).clicked() {
                state.command = replace_completion(&state.command, candidate);
                *completion_cursor = Some(state.command.chars().count());
            }
        }
    });
}

pub(super) fn show_message_bar(ui: &mut egui::Ui, state: &mut GuiState) {
    let context = ui.ctx();
    if state.message.is_empty() {
        return;
    }
    let message_height = wrapped_text_height(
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
