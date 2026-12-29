//! Floating canvas view buttons: zoom in, zoom out, and reset view.
//!
//! The icons are painted as vectors instead of text glyphs so they render
//! independently of the configured UI font.

use bevy_egui::egui;

use super::glass::{self, GlassSurface};
use super::touch;
use crate::state::{GuiState, PaneSlot, UiPlatform, ViewRequest};

/// Distance from the canvas corner to the button group.
const OVERLAY_MARGIN: f32 = 12.0;
/// Square button edge in logical pixels on desktop.
const BUTTON_SIZE: f32 = 24.0;
/// Hover backdrop corner radius.
const BUTTON_CORNER_RADIUS: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewIcon {
    ZoomIn,
    ZoomOut,
    Reset,
}

/// Anchor of the overlay's bottom-right corner inside the canvas.
pub(super) fn overlay_anchor(canvas: egui::Rect, margin: f32) -> egui::Pos2 {
    egui::pos2(canvas.right() - margin, canvas.bottom() - margin)
}

/// Draws one pane's zoom/reset group at its bottom-right corner.
pub(super) fn show_view_overlay(
    ui: &egui::Ui,
    state: &mut GuiState,
    platform: UiPlatform,
    canvas: egui::Rect,
    slot: PaneSlot,
) {
    let anchor = overlay_anchor(canvas, OVERLAY_MARGIN);
    let id = egui::Id::new(("canvas_view_controls", slot.index()));
    let style = ui.ctx().style_of(ui.ctx().theme());
    glass::area_glass(
        ui.ctx(),
        egui::LayerId::new(glass::VIEW_CONTROLS_ORDER, id),
        GlassSurface::Popup,
        style.visuals.menu_corner_radius,
        || {
            Some(
                egui::Area::new(id)
                    .order(glass::VIEW_CONTROLS_ORDER)
                    .pivot(egui::Align2::RIGHT_BOTTOM)
                    .fixed_pos(anchor)
                    .show(ui.ctx(), |ui| {
                        super::glass_popup_frame(ui).show(ui, |ui| {
                            view_buttons(ui, state, platform, slot);
                        });
                    })
                    .response
                    .rect,
            )
        },
    );
}

/// One button per deferred view request, applied to the pane that owns it.
fn view_buttons(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform, slot: PaneSlot) {
    ui.horizontal(|ui| {
        for (icon, request, hint) in [
            (
                ViewIcon::ZoomOut,
                ViewRequest::ZoomOut,
                state.text("zoom-out"),
            ),
            (ViewIcon::ZoomIn, ViewRequest::ZoomIn, state.text("zoom-in")),
            (
                ViewIcon::Reset,
                ViewRequest::Reset,
                state.text("reset-view"),
            ),
        ] {
            if view_icon_button(ui, icon, platform)
                .on_hover_text(hint)
                .clicked()
            {
                state.activate_pane(slot);
                state.view_request = Some(request);
            }
        }
    });
}

fn view_icon_button(ui: &mut egui::Ui, icon: ViewIcon, platform: UiPlatform) -> egui::Response {
    let size = if platform.touch {
        touch::icon_button_size(platform)
    } else {
        BUTTON_SIZE
    };
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    ui.painter()
        .rect_filled(rect, BUTTON_CORNER_RADIUS, visuals.bg_fill);
    let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
    // The glyph geometry was drawn for a 24-point button.
    paint_view_icon(
        ui.painter(),
        rect.center(),
        size / BUTTON_SIZE,
        icon,
        stroke,
    );
    response
}

/// Paints one view glyph scaled around `center`.
fn paint_view_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    scale: f32,
    icon: ViewIcon,
    stroke: egui::Stroke,
) {
    match icon {
        ViewIcon::ZoomIn | ViewIcon::ZoomOut => {
            let lens = center + egui::vec2(-1.5, -1.5) * scale;
            painter.circle_stroke(lens, 5.5 * scale, stroke);
            painter.line_segment(
                [
                    lens + egui::vec2(4.0, 4.0) * scale,
                    lens + egui::vec2(8.0, 8.0) * scale,
                ],
                stroke,
            );
            painter.line_segment(
                [
                    lens + egui::vec2(-3.0, 0.0) * scale,
                    lens + egui::vec2(3.0, 0.0) * scale,
                ],
                stroke,
            );
            if icon == ViewIcon::ZoomIn {
                painter.line_segment(
                    [
                        lens + egui::vec2(0.0, -3.0) * scale,
                        lens + egui::vec2(0.0, 3.0) * scale,
                    ],
                    stroke,
                );
            }
        }
        ViewIcon::Reset => {
            let roof = center + egui::vec2(0.0, -7.0) * scale;
            painter.line_segment([center + egui::vec2(-7.0, -1.0) * scale, roof], stroke);
            painter.line_segment([roof, center + egui::vec2(7.0, -1.0) * scale], stroke);
            painter.add(egui::Shape::closed_line(
                vec![
                    center + egui::vec2(-5.0, -1.0) * scale,
                    center + egui::vec2(-5.0, 7.0) * scale,
                    center + egui::vec2(5.0, 7.0) * scale,
                    center + egui::vec2(5.0, -1.0) * scale,
                ],
                stroke,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::overlay_anchor;
    use bevy_egui::egui;

    #[test]
    fn overlay_sits_inside_the_canvas_corner() {
        let canvas = egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 70.0));
        assert_eq!(overlay_anchor(canvas, 8.0), egui::pos2(102.0, 62.0));
    }
}
