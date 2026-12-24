use bevy::prelude::*;

use crate::state::{GuiState, PaneSlot, PaneView, UiPlatform};

use super::CANVAS_CHROME_GUTTER;

/// Gap between the two panes, in logical pixels.
pub(crate) const PANE_GAP: f32 = 2.0;

/// Canvas area left by the toolbar, tab strip, side panels and bottom chrome.
pub(crate) fn canvas_area(window: &Window, state: &GuiState, platform: UiPlatform) -> Rect {
    let left = state.algebra_panel_width(platform) + CANVAS_CHROME_GUTTER;
    let right =
        (window.width() - state.style_panel_width(platform) - CANVAS_CHROME_GUTTER).max(left);
    let top = platform.toolbar_height() + platform.tab_strip_height() + CANVAS_CHROME_GUTTER;
    let bottom = (window.height() - state.bottom_ui_height - CANVAS_CHROME_GUTTER).max(top);
    Rect::from_corners(Vec2::new(left, top), Vec2::new(right, bottom))
}

/// Logical rectangles of the visible panes, in left-to-right order.
///
/// The split is fixed: the two panes share the canvas area evenly and the right
/// entry is absent while the split is hidden.
pub(crate) fn pane_rects(
    window: &Window,
    state: &GuiState,
    platform: UiPlatform,
) -> [Option<Rect>; 2] {
    let area = canvas_area(window, state, platform);
    if !state.right_pane_visible() {
        return [Some(area), None];
    }
    let width = ((area.width() - PANE_GAP) / 2.0).max(0.0);
    let left = Rect::from_corners(area.min, area.min + Vec2::new(width, area.height()));
    let right = Rect::from_corners(
        Vec2::new(left.max.x + PANE_GAP, area.min.y),
        Vec2::new(area.max.x.max(left.max.x + PANE_GAP), area.max.y),
    );
    [Some(left), Some(right)]
}

/// Full-window rectangles each pane camera renders into.
///
/// The canvas runs under the chrome, so a pane renders its half of the whole
/// window instead of only its visible rectangle. Interaction, active-pane
/// indication, and SVG export keep using [`pane_rects`] and [`canvas_area`].
pub(crate) fn render_rects(window: &Window, state: &GuiState) -> [Option<Rect>; 2] {
    let full = Rect::from_corners(Vec2::ZERO, Vec2::new(window.width(), window.height()));
    if !state.right_pane_visible() {
        return [Some(full), None];
    }
    let left = state.pane(PaneSlot::Left).rect;
    let right = state.pane(PaneSlot::Right).rect;
    let split = f32::midpoint(left.max.x, right.min.x).clamp(full.min.x, full.max.x);
    [
        Some(Rect::from_corners(full.min, Vec2::new(split, full.max.y))),
        Some(Rect::from_corners(Vec2::new(split, full.min.y), full.max)),
    ]
}

/// Camera translation that keeps the visible pane centre fixed while the
/// camera renders a larger, full-window rectangle.
///
/// The projection maps the render rectangle's centre to the translation, so
/// the offset to the pane centre is compensated in world units.
pub(crate) fn render_origin(pane: Rect, render: Rect, view: PaneView) -> Vec2 {
    let delta = pane.center() - render.center();
    Vec2::new(
        view.translation.x - delta.x * view.scale,
        view.translation.y + delta.y * view.scale,
    )
}

/// The visible pane containing a window position.
pub(crate) fn pane_at(
    cursor: Vec2,
    window: &Window,
    state: &GuiState,
    platform: UiPlatform,
) -> Option<PaneSlot> {
    let rects = pane_rects(window, state, platform);
    PaneSlot::ALL
        .into_iter()
        .find(|slot| rects[slot.index()].is_some_and(|rect| rect.contains(cursor)))
}

pub(crate) fn canvas_contains(
    cursor: Vec2,
    window: &Window,
    state: &GuiState,
    platform: UiPlatform,
) -> bool {
    pane_at(cursor, window, state, platform).is_some()
}

/// Window position of a world position through one pane's view.
#[cfg(test)]
pub(crate) fn world_to_screen(world: Vec2, rect: Rect, translation: Vec2, scale: f32) -> Vec2 {
    let center = rect.center();
    Vec2::new(
        (world.x - translation.x) / scale + center.x,
        center.y - (world.y - translation.y) / scale,
    )
}

/// World position of a window position through one pane's view.
pub(crate) fn screen_to_world(cursor: Vec2, rect: Rect, translation: Vec2, scale: f32) -> Vec2 {
    let center = rect.center();
    Vec2::new(
        (cursor.x - center.x) * scale + translation.x,
        (center.y - cursor.y) * scale + translation.y,
    )
}

/// Converts a window cursor position to pane-local canvas pixels, y up.
pub(crate) fn cursor_to_pane(cursor: Vec2, rect: Rect) -> Vec2 {
    let center = rect.center();
    Vec2::new(cursor.x - center.x, center.y - cursor.y)
}

/// Applies the pane layout to the workspace.
pub(crate) fn layout_panes(window: &Window, state: &mut GuiState, platform: UiPlatform) {
    for (slot, rect) in PaneSlot::ALL
        .into_iter()
        .zip(pane_rects(window, state, platform))
    {
        let Some(rect) = rect else {
            continue;
        };
        state.workspace.panes_mut().set_rect(slot, rect);
    }
}

pub(crate) fn next_zoom_scale(current: f32, factor: f32) -> Option<f32> {
    let next = current * factor;
    (current.is_finite()
        && current > 0.0
        && factor.is_finite()
        && factor > 0.0
        && next.is_finite()
        && next > f32::MIN_POSITIVE)
        .then_some(next)
}

/// Camera scale and translation after one zoom step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ZoomStep {
    pub(super) scale: f32,
    pub(super) translation: Vec2,
}

/// Zooms about a screen anchor, keeping the world point under it fixed.
///
/// Shared by the mouse wheel and the two-finger pinch so both anchor the same
/// way. Returns `None` when the factor would produce an unusable scale.
pub(super) fn zoom_about(
    anchor: Vec2,
    rect: Rect,
    translation: Vec2,
    scale: f32,
    factor: f32,
) -> Option<ZoomStep> {
    let next_scale = next_zoom_scale(scale, factor)?;
    let before = screen_to_world(anchor, rect, translation, scale);
    let after = screen_to_world(anchor, rect, translation, next_scale);
    let correction = before - after;
    Some(ZoomStep {
        scale: next_scale,
        translation: translation + correction,
    })
}

/// Camera translation after dragging the world under a screen-space delta.
pub(super) fn pan_camera(translation: Vec2, scale: f32, delta: Vec2) -> Vec2 {
    Vec2::new(
        translation.x - delta.x * scale,
        translation.y + delta.y * scale,
    )
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are owned wrappers."
)]
pub(super) fn clipped_ray(origin: Vec2, through: Vec2, half: Vec2) -> Option<Vec2> {
    let direction = through - origin;
    let mut parameters = Vec::with_capacity(4);
    if direction.x.abs() >= crate::geodesic_core::STANDARD_PRECISION_F32 {
        parameters.extend([-half.x, half.x].into_iter().filter_map(|x| {
            let parameter = (x - origin.x) / direction.x;
            let y = origin.y + parameter * direction.y;
            (parameter >= 0.0 && (-half.y..=half.y).contains(&y)).then_some(parameter)
        }));
    }
    if direction.y.abs() >= crate::geodesic_core::STANDARD_PRECISION_F32 {
        parameters.extend([-half.y, half.y].into_iter().filter_map(|y| {
            let parameter = (y - origin.y) / direction.y;
            let x = origin.x + parameter * direction.x;
            (parameter >= 0.0 && (-half.x..=half.x).contains(&x)).then_some(parameter)
        }));
    }
    parameters
        .into_iter()
        .reduce(f32::max)
        .map(|parameter| origin + direction * parameter)
}

pub(crate) use crate::geodesic_presentation::grid_step;

pub(crate) fn clipped_line(
    a: f32,
    b: f32,
    c: f32,
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
) -> Option<(Vec2, Vec2)> {
    let mut points = Vec::with_capacity(4);
    if b.abs() >= crate::geodesic_core::STANDARD_PRECISION_F32 {
        for x in [left, right] {
            let y = -(a * x + c) / b;
            if (bottom..=top).contains(&y) {
                points.push(Vec2::new(x, y));
            }
        }
    }
    if a.abs() >= crate::geodesic_core::STANDARD_PRECISION_F32 {
        for y in [bottom, top] {
            let x = -(b * y + c) / a;
            if (left..=right).contains(&x)
                && !points.iter().any(|point| {
                    point.distance(Vec2::new(x, y)) < crate::geodesic_core::STANDARD_PRECISION_F32
                })
            {
                points.push(Vec2::new(x, y));
            }
        }
    }
    points.first().copied().zip(points.get(1).copied())
}
