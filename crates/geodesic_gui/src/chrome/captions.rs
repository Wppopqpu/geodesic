use bevy::prelude::{Camera2d, Projection, Query, Transform, Vec2, Window, With};
use bevy::window::PrimaryWindow;
use bevy_egui::egui;
use geodesic_core::{GeometricObject, GeometrySnapshot, Label, Renderability};
use geodesic_presentation::{LabelCandidate, LabelDirection, place_labels};

use crate::state::GuiState;

/// A caption entry awaiting placement.
struct Entry<'a> {
    caption: &'a str,
    anchor: egui::Pos2,
    ink: egui::Rect,
    typeset: bool,
}

/// Camera transform and viewport of one caption pass.
#[derive(Clone, Copy)]
struct CaptionView {
    origin: Vec2,
    scale: f32,
    half: Vec2,
}

impl CaptionView {
    fn new(window: &Window, transform: &Transform, scale: f32) -> Self {
        Self {
            origin: transform.translation.truncate(),
            scale,
            half: window.size() / 2.0,
        }
    }

    /// World position in viewport-local pixels, y down.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "Caption layout uses egui's f32 points."
    )]
    fn to_screen(self, x: f64, y: f64) -> egui::Pos2 {
        egui::pos2(
            ((x - f64::from(self.origin.x)) / f64::from(self.scale) + f64::from(self.half.x))
                as f32,
            (f64::from(self.half.y) - (y - f64::from(self.origin.y)) / f64::from(self.scale))
                as f32,
        )
    }
}

/// Draws captions with flandre's automatic direction placement.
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
    let view = CaptionView::new(window, transform, projection.scale);
    let obstacles = caption_obstacles(state, snapshot, view);
    let entries = caption_entries(state, snapshot, font, color, view);
    paint_captions(ui.painter(), font, &entries, &obstacles, color);
}

/// Screen positions of visible points, which captions try to avoid.
fn caption_obstacles(
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    view: CaptionView,
) -> Vec<(f64, f64)> {
    snapshot
        .iter()
        .filter(|(label, _)| state.project.is_visible(label))
        .filter_map(|(_, object)| {
            let GeometricObject::Point(point) = object else {
                return None;
            };
            let Renderability::Renderable(point) = point.renderability() else {
                return None;
            };
            let position = view.to_screen(point.x, point.y);
            Some((f64::from(position.x), f64::from(position.y)))
        })
        .collect()
}

/// Lays out every visible caption of the project.
fn caption_entries<'a>(
    state: &'a GuiState,
    snapshot: &GeometrySnapshot,
    font: &latex_rust::MathFont,
    color: egui::Color32,
    view: CaptionView,
) -> Vec<Entry<'a>> {
    let mut entries = Vec::new();
    for (label, caption) in &state.project.captions {
        if let Some(entry) = caption_entry(state, snapshot, font, color, view, label, caption) {
            entries.push(entry);
        }
    }
    entries
}

/// Lays out one caption, or drops it when its object has no anchor.
fn caption_entry<'a>(
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    font: &latex_rust::MathFont,
    color: egui::Color32,
    view: CaptionView,
    label: &Label,
    caption: &'a str,
) -> Option<Entry<'a>> {
    if !state.project.is_visible(label) {
        return None;
    }
    let object = snapshot.object(label)?;
    let anchor = crate::canvas::caption_anchor(
        &state.project,
        snapshot,
        label,
        &object,
        view.origin,
        view.scale,
        view.half,
    )?;
    let anchor = egui::pos2(anchor.x + view.half.x, view.half.y - anchor.y);
    let size = geodesic_presentation::CAPTION_FONT_SIZE_PT;
    let (ink, typeset) = crate::math::latex_rect(font, caption, size, color).map_or_else(
        || (plain_text_ink(caption, size), false),
        |rect| (rect, true),
    );
    Some(Entry {
        caption,
        anchor,
        ink,
        typeset,
    })
}

/// Approximate ink bounds of a caption that cannot be typeset.
#[allow(
    clippy::cast_precision_loss,
    reason = "The shared integer point size and short captions fit f32 exactly enough."
)]
fn plain_text_ink(caption: &str, size: i64) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(6.0 * caption.len() as f32, size as f32),
    )
}

/// Places every entry around its anchor and paints it.
fn paint_captions(
    painter: &egui::Painter,
    font: &latex_rust::MathFont,
    entries: &[Entry],
    obstacles: &[(f64, f64)],
    color: egui::Color32,
) {
    let candidates: Vec<LabelCandidate> = entries.iter().map(entry_candidate).collect();
    let directions = place_labels(&candidates, obstacles, 4.0);
    for (entry, direction) in entries.iter().zip(directions) {
        paint_caption(painter, font, entry, direction, color);
    }
}

fn entry_candidate(entry: &Entry) -> LabelCandidate {
    LabelCandidate {
        anchor: (f64::from(entry.anchor.x), f64::from(entry.anchor.y)),
        size: (f64::from(entry.ink.width()), f64::from(entry.ink.height())),
    }
}

/// Paints one caption at its placed corner, falling back to plain text.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "Placed corners are screen-space f64 offsets from an f32 anchor, and the caption font size is a small integer."
)]
fn paint_caption(
    painter: &egui::Painter,
    font: &latex_rust::MathFont,
    entry: &Entry,
    direction: LabelDirection,
    color: egui::Color32,
) {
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
        return;
    }
    painter.text(
        position,
        egui::Align2::LEFT_TOP,
        entry.caption,
        egui::FontId::proportional(geodesic_presentation::CAPTION_FONT_SIZE_PT as f32),
        color,
    );
}
