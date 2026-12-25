use crate::geodesic_core::{GeometricObject, GeometrySnapshot, Label, Renderability};
use crate::geodesic_presentation::{LabelCandidate, LabelDirection, place_labels};
use bevy_egui::egui;

use crate::state::{Document, PaneView};

/// A caption entry awaiting placement.
struct Entry<'a> {
    caption: &'a str,
    anchor: egui::Pos2,
    ink: egui::Rect,
    ink_top: f32,
    typeset: bool,
}

/// Camera transform and viewport of one caption pass.
#[derive(Clone, Copy)]
struct CaptionView {
    origin: bevy::math::Vec2,
    scale: f32,
    half: egui::Vec2,
    center: egui::Pos2,
}

impl CaptionView {
    fn new(rect: egui::Rect, view: PaneView) -> Self {
        Self {
            origin: view.translation,
            scale: view.scale,
            half: rect.size() / 2.0,
            center: rect.center(),
        }
    }

    /// World position in window pixels, y down.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "Caption layout uses egui's f32 points."
    )]
    fn to_screen(self, x: f64, y: f64) -> egui::Pos2 {
        egui::pos2(
            ((x - f64::from(self.origin.x)) / f64::from(self.scale) + f64::from(self.half.x))
                as f32
                + self.center.x
                - self.half.x,
            (f64::from(self.half.y) - (y - f64::from(self.origin.y)) / f64::from(self.scale))
                as f32
                + self.center.y
                - self.half.y,
        )
    }
}

/// Draws one pane's captions with flandre's automatic direction placement.
pub(super) fn draw_captions(
    ui: &egui::Ui,
    document: &Document,
    view: PaneView,
    rect: egui::Rect,
    typesetting: &crate::math::MathTypesetting,
    color: egui::Color32,
) {
    let Some(font) = typesetting.font.as_ref() else {
        return;
    };
    // Follow the shared drag preview, so a caption moves with its object.
    let Some(snapshot) = document.preview_snapshot.as_ref() else {
        return;
    };
    let view = CaptionView::new(rect, view);
    let obstacles = caption_obstacles(document, snapshot, view);
    let entries = caption_entries(document, snapshot, font, color, view);
    // Captions belong to their pane: never bleed into the neighbouring pane or
    // over the chrome.
    let painter = pane_painter(ui, rect);
    paint_captions(&painter, font, &entries, &obstacles, color);
}

/// Screen positions of visible points, which captions try to avoid.
fn caption_obstacles(
    document: &Document,
    snapshot: &GeometrySnapshot,
    view: CaptionView,
) -> Vec<(f64, f64)> {
    snapshot
        .iter()
        .filter(|(label, _)| document.project.is_visible(label))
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

/// Lays out every visible caption of the document.
fn caption_entries<'a>(
    document: &'a Document,
    snapshot: &GeometrySnapshot,
    font: &latex_rust::MathFont,
    color: egui::Color32,
    view: CaptionView,
) -> Vec<Entry<'a>> {
    let mut entries = Vec::new();
    for (label, caption) in &document.project.captions {
        if let Some(entry) = caption_entry(document, snapshot, font, color, view, label, caption) {
            entries.push(entry);
        }
    }
    entries
}

/// Lays out one caption, or drops it when its object has no anchor.
fn caption_entry<'a>(
    document: &Document,
    snapshot: &GeometrySnapshot,
    font: &latex_rust::MathFont,
    color: egui::Color32,
    view: CaptionView,
    label: &Label,
    caption: &'a str,
) -> Option<Entry<'a>> {
    if !document.project.is_visible(label) {
        return None;
    }
    let object = snapshot.object(label)?;
    let anchor = crate::canvas::caption_anchor(
        &document.project,
        snapshot,
        label,
        &object,
        view.origin,
        view.scale,
        bevy::math::Vec2::new(view.half.x, view.half.y),
    )?;
    let anchor = egui::pos2(view.center.x + anchor.x, view.center.y - anchor.y);
    let size = crate::geodesic_presentation::CAPTION_FONT_SIZE_PT;
    let (ink, ink_top, typeset) = crate::math::latex_metrics(font, caption, size, color)
        .map_or_else(
            || (plain_text_ink(caption, size), 0.0, false),
            |metrics| (metrics.rect, metrics.ink_top, true),
        );
    Some(Entry {
        caption,
        anchor,
        ink,
        ink_top,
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
    let position = caption_layout_origin(corner, entry.ink, entry.ink_top);
    if entry.typeset
        && crate::math::paint_latex_at(
            painter,
            font,
            entry.caption,
            crate::geodesic_presentation::CAPTION_FONT_SIZE_PT,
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
        egui::FontId::proportional(crate::geodesic_presentation::CAPTION_FONT_SIZE_PT as f32),
        color,
    );
}

/// Converts the desired ink corner into the layout origin expected by the
/// LaTeX painter.
fn caption_layout_origin(corner: egui::Pos2, ink: egui::Rect, ink_top: f32) -> egui::Pos2 {
    corner - ink.min.to_vec2() - egui::vec2(0.0, ink_top)
}

/// Painter restricted to one pane's rectangle.
fn pane_painter(ui: &egui::Ui, rect: egui::Rect) -> egui::Painter {
    ui.painter().with_clip_rect(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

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
