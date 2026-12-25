use bevy_egui::egui;

use crate::state::{Document, PaneView};

/// Draws one pane's captions using the same placement as SVG and PNG preview.
pub(super) fn draw_captions(
    ui: &egui::Ui,
    document: &Document,
    pane_view: PaneView,
    rect: egui::Rect,
    typesetting: &crate::math::MathTypesetting,
    color: egui::Color32,
) {
    let Some(font) = typesetting.font.as_ref() else {
        return;
    };
    let Some(snapshot) = document.preview_snapshot.as_ref() else {
        return;
    };
    let view = view_spec(rect, pane_view);
    let painter = pane_painter(ui, rect);
    for placement in crate::geodesic_svg::caption_placements(&document.project, snapshot, &view) {
        let position = caption_position(placement.origin, &view, rect);
        if !crate::math::paint_latex_at(
            &painter,
            font,
            &placement.caption,
            crate::geodesic_presentation::CAPTION_FONT_SIZE_PT,
            color,
            position,
        ) {
            painter.text(
                position,
                egui::Align2::LEFT_TOP,
                &placement.caption,
                egui::FontId::proportional(crate::geodesic_presentation::CAPTION_FONT_SIZE_PT_F32),
                color,
            );
        }
    }
}

/// Converts one pane's camera state to the shared SVG view specification.
fn view_spec(rect: egui::Rect, pane_view: PaneView) -> crate::geodesic_presentation::ViewSpec {
    crate::geodesic_presentation::ViewSpec {
        center_x: f64::from(pane_view.translation.x),
        center_y: f64::from(pane_view.translation.y),
        half_width: f64::from(rect.width() * pane_view.scale / 2.0),
        half_height: f64::from(rect.height() * pane_view.scale / 2.0),
        world_per_pixel: f64::from(pane_view.scale),
        chrome: None,
    }
}

/// Maps the shared SVG-space caption origin to one pane's egui coordinates.
fn caption_position(
    origin: (f64, f64),
    view: &crate::geodesic_presentation::ViewSpec,
    rect: egui::Rect,
) -> egui::Pos2 {
    egui::pos2(
        f64_to_f32(f64::from(rect.center().x) + (origin.0 - view.center_x) / view.world_per_pixel),
        f64_to_f32(f64::from(rect.center().y) + (origin.1 + view.center_y) / view.world_per_pixel),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "The value is clamped to the representable f32 range before conversion."
)]
fn f64_to_f32(value: f64) -> f32 {
    value.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32
}

/// Painter restricted to one pane's rectangle.
fn pane_painter(ui: &egui::Ui, rect: egui::Rect) -> egui::Painter {
    ui.painter().with_clip_rect(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_caption_origin_maps_to_the_nonzero_pane() {
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 40.0), egui::vec2(300.0, 200.0));
        let view = crate::geodesic_presentation::ViewSpec {
            center_x: 2.0,
            center_y: -3.0,
            world_per_pixel: 0.5,
            ..Default::default()
        };
        assert_eq!(
            caption_position((3.0, -2.0), &view, rect),
            egui::pos2(252.0, 130.0),
        );
    }

    #[test]
    fn caption_painter_is_clipped_to_the_pane() {
        let context = egui::Context::default();
        let pane = egui::Rect::from_min_size(egui::pos2(12.0, 34.0), egui::vec2(320.0, 180.0));
        let mut clipped = None;
        let mut output = context.run_ui(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| {
                clipped = Some(pane_painter(ui, pane).clip_rect());
            });
        });
        output.textures_delta.clear();
        assert_eq!(clipped, Some(pane));
    }
}
