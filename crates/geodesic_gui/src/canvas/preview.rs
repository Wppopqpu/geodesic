//! Thumbnail preview of the SVG viewport.
//!
//! The scene is painted at the normal 1x scale over the same export viewport
//! the SVG writer uses, then the whole mesh is scaled into the thumbnail so
//! proportions stay identical at any canvas zoom.

use bevy::prelude::*;
use bevy_egui::egui;
use geodesic_presentation::ViewSpec;

use crate::path_renderer::PathPainter;
use crate::presentation::{CanvasPalette, bevy_color, egui_color};
use crate::state::GuiState;

/// Upper bound for the resolution the preview is tessellated at.
///
/// Larger normal-scale canvases are painted at this cap and then scaled, so
/// extreme zoom cannot explode tessellation work while the thumbnail is small.
const MAX_PREVIEW_CANVAS: f32 = 4096.0;

/// Aspect-preserving thumbnail size.
pub(crate) fn preview_size(aspect: f32, maximum: egui::Vec2) -> egui::Vec2 {
    if !(aspect > 0.0 && aspect.is_finite()) {
        return egui::Vec2::ZERO;
    }
    let mut size = egui::vec2(maximum.x, maximum.x / aspect);
    if size.y > maximum.y {
        size = egui::vec2(maximum.y * aspect, maximum.y);
    }
    size
}

/// Full normal-scale canvas in logical points for the shared export viewport.
///
/// The size is intentionally uncapped: the aspect and the final thumbnail
/// factor are derived from the complete viewport, and oversized content is
/// downsampled while painting instead of being cropped here.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The thumbnail is laid out in egui's f32 points."
)]
pub(crate) fn preview_canvas(view: &ViewSpec) -> egui::Vec2 {
    egui::vec2(
        (view.half_width * 2.0 / view.world_per_pixel) as f32,
        (view.half_height * 2.0 / view.world_per_pixel) as f32,
    )
}

/// Uniform factor that maps the intermediate canvas into the thumbnail.
pub(crate) fn preview_factor(canvas: egui::Vec2, thumbnail: egui::Vec2) -> f32 {
    f32::min(thumbnail.x / canvas.x, thumbnail.y / canvas.y)
}

/// Resolution factor for painting an oversized canvas within the cap.
///
/// One means the canvas is painted at full normal scale.
pub(crate) fn preview_render_scale(canvas: egui::Vec2) -> f32 {
    (MAX_PREVIEW_CANVAS / canvas.x.max(canvas.y)).min(1.0)
}

/// Caption font size in points for a thumbnail factor.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Caption sizing rounds a bounded point size into an integer."
)]
pub(crate) fn caption_font_size(factor: f32) -> i64 {
    ((geodesic_presentation::CAPTION_FONT_SIZE_PT as f32 * factor).round() as i64).max(1)
}

/// Paints the SVG viewport into a small egui area.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The preview is painted in egui's f32 points."
)]
pub(crate) fn paint_svg_preview(
    ui: &mut egui::Ui,
    state: &GuiState,
    view: &ViewSpec,
    maximum: egui::Vec2,
    math: &crate::math::MathTypesetting,
) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return;
    };
    let export = geodesic_svg::export_view(&state.project, &snapshot, view);
    let canvas = preview_canvas(&export);
    if canvas.x <= 0.0 || canvas.y <= 0.0 {
        return;
    }
    let thumbnail = preview_size(canvas.x / canvas.y, maximum);
    if thumbnail.x <= 0.0 || thumbnail.y <= 0.0 {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(thumbnail, egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    let palette = preview_palette(&export, ui.visuals().dark_mode);
    let background =
        crate::path_renderer::egui_color(palette.background.to_linear().to_f32_array());
    painter.rect_filled(rect, 2.0, background);
    // A clean state keeps selection and hover highlights out of the preview.
    let mut clean = GuiState {
        project: state.project.clone(),
        ..GuiState::default()
    };
    clean.preview_snapshot = Some(snapshot.clone());
    let origin = Vec2::new(export.center_x as f32, export.center_y as f32);
    // Paint the full scene at the normal scale. Past the tessellation cap the
    // scene is painted at reduced resolution with proportionally scaled
    // strokes and markers, then the mesh is scaled as if it had been painted
    // at full size, so the thumbnail is never cropped.
    let factor = preview_factor(canvas, thumbnail);
    let render_scale = preview_render_scale(canvas);
    let mut paths = PathPainter::default();
    paths.set_pixel_scale(1.0);
    paths.set_draw_scale(render_scale);
    super::paint::paint_scene(
        &mut paths,
        &clean,
        Vec2::new(canvas.x, canvas.y) * render_scale,
        origin,
        export.world_per_pixel as f32 / render_scale,
        palette,
        0.0,
    );
    let mut mesh = paths.egui_mesh();
    place_for_egui(&mut mesh, factor / render_scale, rect.center().to_vec2());
    painter.add(egui::Shape::mesh(mesh));
    paint_captions(&painter, state, &snapshot, &export, factor, rect, math);
}

/// Converts canvas coordinates (y up) to egui coordinates (y down), scaling
/// the whole mesh and reversing triangle winding.
pub(super) fn place_for_egui(mesh: &mut egui::Mesh, factor: f32, offset: egui::Vec2) {
    for vertex in &mut mesh.vertices {
        vertex.pos = egui::pos2(
            vertex.pos.x * factor + offset.x,
            -vertex.pos.y * factor + offset.y,
        );
    }
    for triangle in mesh.indices.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
}

/// Draws captions with the SVG writer's shared layout and color rules.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "The preview is painted in egui's f32 points."
)]
fn paint_captions(
    painter: &egui::Painter,
    state: &GuiState,
    snapshot: &geodesic_core::GeometrySnapshot,
    view: &ViewSpec,
    factor: f32,
    rect: egui::Rect,
    math: &crate::math::MathTypesetting,
) {
    let Some(font) = math.font.as_ref() else {
        return;
    };
    let font_size = caption_font_size(factor);
    for placed in geodesic_svg::caption_placements(&state.project, snapshot, view) {
        let position = caption_position(placed.origin, view, factor, rect);
        let color = view.chrome.as_ref().map_or_else(
            || {
                crate::presentation::egui_color(
                    &geodesic_document::effective_style(&state.project, &placed.label).color,
                )
            },
            |chrome| crate::presentation::egui_color(&chrome.text_color),
        );
        if !crate::math::paint_latex_at(painter, font, &placed.caption, font_size, color, position)
        {
            painter.text(
                position,
                egui::Align2::LEFT_TOP,
                &placed.caption,
                egui::FontId::proportional(font_size as f32),
                color,
            );
        }
    }
}

/// Maps an SVG-space caption origin (world units, y down) into the thumbnail.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The thumbnail is laid out in egui's f32 points."
)]
pub(crate) fn caption_position(
    origin: (f64, f64),
    view: &ViewSpec,
    factor: f32,
    rect: egui::Rect,
) -> egui::Pos2 {
    let offset = egui::vec2(
        ((origin.0 - view.center_x) / view.world_per_pixel) as f32,
        ((origin.1 + view.center_y) / view.world_per_pixel) as f32,
    );
    rect.center() + offset * factor
}

/// Palette for the thumbnail, preferring the chrome mirrored by the export.
fn preview_palette(view: &ViewSpec, dark_mode: bool) -> CanvasPalette {
    view.chrome.as_ref().map_or_else(
        || {
            crate::presentation::canvas_palette(
                dark_mode
                    .then_some(bevy::window::WindowTheme::Dark)
                    .or(Some(bevy::window::WindowTheme::Light)),
            )
        },
        |chrome| CanvasPalette {
            background: bevy_color(&chrome.background),
            grid: bevy_color(&chrome.grid),
            axes: bevy_color(&chrome.axes),
            axis_text: egui_color(&chrome.text_color),
        },
    )
}
