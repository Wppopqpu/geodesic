use bevy::prelude::{Camera2d, Projection, Query, Transform, Window, With};
use bevy::window::PrimaryWindow;
use bevy_egui::egui;
use geodesic_core::{GeometricObject, Renderability};
use geodesic_presentation::{LabelCandidate, place_labels};

use crate::state::GuiState;

/// A caption entry awaiting placement.
struct Entry<'a> {
    caption: &'a str,
    anchor: egui::Pos2,
    ink: egui::Rect,
    typeset: bool,
}

/// Draws captions with flandre's automatic direction placement.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::too_many_lines,
    reason = "Caption layout uses egui's f32 points, the shared integer point size, and one collected pass over the document."
)]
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
    let scale = projection.scale;
    let half = window.size() / 2.0;
    let to_screen = |x: f64, y: f64| {
        egui::pos2(
            ((x - f64::from(origin.x)) / f64::from(scale) + f64::from(half.x)) as f32,
            (f64::from(half.y) - (y - f64::from(origin.y)) / f64::from(scale)) as f32,
        )
    };
    let obstacles: Vec<(f64, f64)> = snapshot
        .iter()
        .filter_map(|(label, object)| {
            if !state.project.is_visible(label) {
                return None;
            }
            let GeometricObject::Point(point) = object else {
                return None;
            };
            let Renderability::Renderable(point) = point.renderability() else {
                return None;
            };
            let position = to_screen(point.x, point.y);
            Some((f64::from(position.x), f64::from(position.y)))
        })
        .collect();
    let size = geodesic_presentation::CAPTION_FONT_SIZE_PT;
    let mut entries = Vec::new();
    for (label, caption) in &state.project.captions {
        if !state.project.is_visible(label) {
            continue;
        }
        let Some(object) = snapshot.object(label) else {
            continue;
        };
        let Some(anchor) = crate::canvas::caption_anchor(
            &state.project,
            snapshot,
            label,
            &object,
            origin,
            scale,
            half,
        ) else {
            continue;
        };
        let anchor = egui::pos2(anchor.x + half.x, half.y - anchor.y);
        let (ink, typeset) = crate::math::latex_rect(font, caption, size, color).map_or_else(
            || {
                (
                    egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(6.0 * caption.len() as f32, size as f32),
                    ),
                    false,
                )
            },
            |rect| (rect, true),
        );
        entries.push(Entry {
            caption,
            anchor,
            ink,
            typeset,
        });
    }
    let candidates: Vec<LabelCandidate> = entries
        .iter()
        .map(|entry| LabelCandidate {
            anchor: (f64::from(entry.anchor.x), f64::from(entry.anchor.y)),
            size: (f64::from(entry.ink.width()), f64::from(entry.ink.height())),
        })
        .collect();
    let directions = place_labels(&candidates, &obstacles, 4.0);
    let painter = ui.painter();
    for (entry, direction) in entries.iter().zip(directions) {
        let ink_size = (f64::from(entry.ink.width()), f64::from(entry.ink.height()));
        let (x, y) = direction.corner(ink_size, 4.0);
        let corner = egui::pos2(entry.anchor.x + x as f32, entry.anchor.y + y as f32);
        let position = corner - entry.ink.min.to_vec2();
        if entry.typeset
            && crate::math::paint_latex_at(
                painter,
                font,
                entry.caption,
                geodesic_presentation::CAPTION_FONT_SIZE_PT,
                color,
                position,
            )
        {
            continue;
        }
        painter.text(
            position,
            egui::Align2::LEFT_TOP,
            entry.caption,
            egui::FontId::proportional(geodesic_presentation::CAPTION_FONT_SIZE_PT as f32),
            color,
        );
    }
}
