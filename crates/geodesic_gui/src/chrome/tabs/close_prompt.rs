use bevy_egui::egui;

use crate::chrome::{glass, touch};
use crate::file_service::{CloseChoice, FileService, apply_close_choice};
use crate::state::{GuiState, TOUCH_TARGET, UiPlatform};

/// Offers Save, Discard or Cancel for a dirty tab that is being closed.
pub(crate) fn show_close_prompt(
    context: &egui::Context,
    state: &mut GuiState,
    files: &mut FileService,
    platform: UiPlatform,
) {
    let Some(document) = state.close_prompt else {
        return;
    };
    let Some(open) = state.workspace.document(document) else {
        state.close_prompt = None;
        return;
    };
    let title = open.title().to_owned();
    let mut choice = None;
    let id = egui::Id::new("close_document_prompt");
    let area = egui::Modal::default_area(id).constrain_to(touch::available_rect(context, platform));
    glass::modal_backdrop(context, id);
    egui::Modal::new(id)
        .area(area)
        .backdrop_color(egui::Color32::TRANSPARENT)
        .show(context, |ui| {
            ui.set_max_width(420.0);
            ui.heading(state.text("close-document"));
            ui.label(state.text_args("save-changes-before-closing", &[("title", title.clone())]));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if close_button(ui, &state.text("save"), platform).clicked() {
                    choice = Some(CloseChoice::Save);
                }
                if close_button(ui, &state.text("discard"), platform).clicked() {
                    choice = Some(CloseChoice::Discard);
                }
                if close_button(ui, &state.text("cancel"), platform).clicked() {
                    choice = Some(CloseChoice::Cancel);
                }
            });
        });
    if let Some(choice) = choice {
        apply_close_choice(state, files, document, choice);
    }
}

fn close_button(ui: &mut egui::Ui, label: &str, platform: UiPlatform) -> egui::Response {
    let mut button = egui::Button::new(label);
    if platform.touch {
        button = button.min_size(egui::vec2(120.0, TOUCH_TARGET));
    }
    ui.add(button)
}
