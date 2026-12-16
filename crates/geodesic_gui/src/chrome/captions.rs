use bevy::prelude::{Camera2d, Projection, Query, Transform, Window, With};
use bevy::window::PrimaryWindow;
use bevy_egui::egui;

use crate::state::GuiState;

pub(super) fn draw_captions(
    ui: &egui::Ui,
    state: &GuiState,
    typesetting: &crate::math::MathTypesetting,
    windows: &Query<&Window, With<PrimaryWindow>>,
    camera: &Query<(&Transform, &Projection), With<Camera2d>>,
    color: egui::Color32,
) {
    let (Ok(window), Ok((transform, Projection::Orthographic(projection)))) =
        (windows.single(), camera.single())
    else {
        return;
    };
    let Some(font) = typesetting.font.as_ref() else {
        return;
    };
    // Follow the shared drag preview, so a caption moves with its object.
    let Some(snapshot) = state.preview_snapshot.as_ref() else {
        return;
    };
    let origin = transform.translation.truncate();
    let half = window.size() / 2.0;
    let painter = ui.painter();
    for (label, object) in snapshot.iter() {
        if !state.project.is_visible(label) {
            continue;
        }
        let Some(caption) = state.project.captions.get(label) else {
            continue;
        };
        let Some(anchor) = crate::canvas::caption_anchor(
            &state.project,
            snapshot,
            label,
            object,
            origin,
            projection.scale,
            half,
        ) else {
            continue;
        };
        let position = egui::pos2(anchor.x + half.x, half.y - anchor.y - 12.0);
        if !crate::math::paint_latex_at(painter, font, caption, 13, color, position) {
            painter.text(
                position,
                egui::Align2::LEFT_BOTTOM,
                caption,
                egui::FontId::proportional(13.0),
                color,
            );
        }
    }
}
