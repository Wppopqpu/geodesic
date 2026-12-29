//! Touch-friendly offer to restore an interrupted session's recovery copy.

use bevy_egui::egui;

use super::{glass, touch};
use crate::autosave::{RecoveryChoice, RecoveryPrompt, apply_recovery_choice};
use crate::file_service::FileService;
use crate::state::{GuiState, TOUCH_TARGET, UiPlatform};

/// Height of a touch control in logical points.
const TOUCH_CONTROL_HEIGHT: f32 = TOUCH_TARGET;
/// Width of one recovery choice button.
const CHOICE_WIDTH: f32 = 160.0;

/// Shows the recovery prompt while a copy is offered.
pub(super) fn show_recovery_prompt(
    context: &egui::Context,
    state: &mut GuiState,
    prompt: &mut RecoveryPrompt,
    files: &mut FileService,
    platform: UiPlatform,
) {
    // The recovery prompt is a touch affordance; desktop entry points keep
    // their existing chrome.
    if !platform.touch || !prompt.is_open() {
        return;
    }
    let Some(project) = prompt.project() else {
        return;
    };
    let object_count = project.construction.definitions().count();
    let Some(choice) = show_recovery_modal(
        context,
        state,
        prompt.document_count(),
        object_count,
        platform,
    ) else {
        return;
    };
    apply_recovery_choice(choice, prompt, state, files);
}

fn show_recovery_modal(
    context: &egui::Context,
    state: &GuiState,
    document_count: usize,
    object_count: usize,
    platform: UiPlatform,
) -> Option<RecoveryChoice> {
    let mut choice = None;
    let id = egui::Id::new("recovery_prompt");
    // Keep the prompt above the soft keyboard so both choices stay reachable.
    let area = egui::Modal::default_area(id).constrain_to(touch::available_rect(context, platform));
    glass::modal_backdrop(context, id);
    egui::Modal::new(id)
        .area(area)
        .backdrop_color(egui::Color32::TRANSPARENT)
        .show(context, |ui| {
            ui.set_max_width(420.0);
            ui.heading(state.text("recover-unsaved-work"));
            ui.label(state.text("recovery-found"));
            ui.weak(state.text_args(
                "recovery-documents",
                &[
                    ("documents", document_count.to_string()),
                    ("objects", object_count.to_string()),
                ],
            ));
            ui.weak(state.text("recovery-history-not-restored"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [CHOICE_WIDTH, TOUCH_CONTROL_HEIGHT],
                        egui::Button::new(state.text("restore")),
                    )
                    .clicked()
                {
                    choice = Some(RecoveryChoice::Restore);
                }
                if ui
                    .add_sized(
                        [CHOICE_WIDTH, TOUCH_CONTROL_HEIGHT],
                        egui::Button::new(state.text("discard")),
                    )
                    .clicked()
                {
                    choice = Some(RecoveryChoice::Discard);
                }
            });
        });
    choice
}
