use bevy_egui::egui;

use crate::state::{DocumentId, GuiState};

use super::{DIRTY_DOT_DIAMETER, TAB_CLOSE_FONT, TabSlot, tab_visual_offset};

/// Background behind the tabs, a shade below the panel surface.
pub(crate) fn tab_strip_fill(visuals: &egui::Visuals) -> egui::Color32 {
    shade(visuals.panel_fill, 0.80)
}

/// Tab tint: both tab states let the shared frosted strip show through.
pub(crate) fn tab_fill(visuals: &egui::Visuals, active: bool) -> egui::Color32 {
    let (color, alpha) = if active {
        (visuals.panel_fill, 128)
    } else {
        (shade(visuals.panel_fill, 0.72), 56)
    };
    egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub(super) fn paint_tabs(
    ui: &egui::Ui,
    slots: &[TabSlot],
    state: &GuiState,
    dragged_id: Option<DocumentId>,
) {
    for slot in slots
        .iter()
        .filter(|slot| !slot.active)
        .filter(|slot| Some(slot.id) != dragged_id)
    {
        paint_tab(
            ui,
            slot,
            tab_visual_offset(ui, slots, state, slot.id),
            false,
        );
    }
    for slot in slots
        .iter()
        .filter(|slot| slot.active)
        .filter(|slot| Some(slot.id) != dragged_id)
    {
        paint_tab(
            ui,
            slot,
            tab_visual_offset(ui, slots, state, slot.id),
            false,
        );
    }
    if let Some(id) = dragged_id
        && let Some(slot) = slots.iter().find(|slot| slot.id == id)
    {
        paint_tab(ui, slot, tab_visual_offset(ui, slots, state, id), true);
    }
}

fn paint_tab(ui: &egui::Ui, slot: &TabSlot, offset: egui::Vec2, dragged: bool) {
    let painter = ui.painter();
    let visuals = ui.visuals();
    let points: Vec<_> = slot
        .paint_points
        .iter()
        .map(|point| *point + offset)
        .collect();
    let outline_points = dragged.then(|| points.clone());
    painter.add(egui::Shape::convex_polygon(
        points,
        tab_fill(visuals, slot.active),
        egui::Stroke::NONE,
    ));
    if let Some(stroke) = dragged_tab_stroke(visuals, dragged)
        && let Some(points) = outline_points
    {
        painter.add(egui::Shape::closed_line(points, stroke));
    }
    let text_color = if slot.active {
        visuals.strong_text_color()
    } else {
        visuals.text_color()
    };
    painter.galley(slot.title_pos + offset, slot.title.clone(), text_color);
    if let Some(center) = slot.dirty_center.map(|center| center + offset) {
        painter.circle_filled(
            center,
            DIRTY_DOT_DIAMETER / 2.0,
            visuals.strong_text_color(),
        );
    }
    let close = ui.style().interact(&slot.close);
    let close_rect = slot.close_rect.translate(offset);
    if slot.close.hovered() {
        painter.rect_filled(close_rect.shrink(4.0), 4.0, close.bg_fill);
    }
    painter.text(
        close_rect.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(TAB_CLOSE_FONT),
        close.fg_stroke.color,
    );
}

pub(super) fn dragged_tab_stroke(visuals: &egui::Visuals, dragged: bool) -> Option<egui::Stroke> {
    dragged.then(|| {
        egui::Stroke::new(
            visuals.selection.stroke.width.max(2.0),
            visuals.selection.stroke.color,
        )
    })
}

/// Darkens a color by multiplying its channels.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Shaded channels are clamped to 0..=255 before the cast."
)]
fn shade(color: egui::Color32, factor: f32) -> egui::Color32 {
    let channel = |value: u8| (f32::from(value) * factor).round().clamp(0.0, 255.0) as u8;
    egui::Color32::from_rgb(channel(color.r()), channel(color.g()), channel(color.b()))
}
