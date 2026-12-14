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
    // Follow the drag preview, so a caption moves with its object.
    let Some(snapshot) = crate::canvas::preview_snapshot(state) else {
        return;
    };
    let origin = transform.translation.truncate();
    let half = window.size() / 2.0;
    let painter = ui.painter();
    for (label, object) in snapshot.iter() {
        let Some(caption) = state.project.captions.get(label) else {
            continue;
        };
        let Some(anchor) = crate::canvas::caption_anchor(object, origin, projection.scale, half)
        else {
            continue;
        };
        let position = egui::pos2(anchor.x + half.x, half.y - anchor.y - 12.0);
        let options = latex_rust::EguiOptions {
            font_size_pt: latex_rust::Dim::from_i64(13),
            color: latex_rust::Color::rgb(color.r(), color.g(), color.b()),
            display: false,
        };
        match latex_rust::latex_to_shapes(
            caption,
            font,
            &options,
            position,
            ui.ctx().pixels_per_point(),
        ) {
            Ok((shapes, _)) => painter.extend(shapes),
            Err(_) => {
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
}
