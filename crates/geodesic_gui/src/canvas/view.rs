use bevy::prelude::*;

use crate::state::{GuiState, UiPlatform};

use super::CANVAS_CHROME_GUTTER;

pub(crate) fn canvas_contains(
    cursor: Vec2,
    window: &Window,
    state: &GuiState,
    platform: UiPlatform,
) -> bool {
    let bottom = window.height() - state.bottom_ui_height;
    cursor.x > state.algebra_width + CANVAS_CHROME_GUTTER
        && cursor.x < window.width() - state.style_width - CANVAS_CHROME_GUTTER
        && cursor.y > platform.toolbar_height() + CANVAS_CHROME_GUTTER
        && cursor.y < bottom - CANVAS_CHROME_GUTTER
}

pub(crate) fn screen_to_world(
    cursor: Vec2,
    window: &Window,
    translation: Vec3,
    scale: f32,
) -> Vec2 {
    Vec2::new(
        (cursor.x - window.width() / 2.0) * scale + translation.x,
        (window.height() / 2.0 - cursor.y) * scale + translation.y,
    )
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
    pub(super) translation: Vec3,
}

/// Zooms about a screen anchor, keeping the world point under it fixed.
///
/// Shared by the mouse wheel and the two-finger pinch so both anchor the same
/// way. Returns `None` when the factor would produce an unusable scale.
pub(super) fn zoom_about(
    anchor: Vec2,
    window: &Window,
    translation: Vec3,
    scale: f32,
    factor: f32,
) -> Option<ZoomStep> {
    let next_scale = next_zoom_scale(scale, factor)?;
    let before = screen_to_world(anchor, window, translation, scale);
    let after = screen_to_world(anchor, window, translation, next_scale);
    let correction = before - after;
    Some(ZoomStep {
        scale: next_scale,
        translation: Vec3::new(
            translation.x + correction.x,
            translation.y + correction.y,
            translation.z,
        ),
    })
}

/// Camera translation after dragging the world under a screen-space delta.
pub(super) fn pan_camera(translation: Vec3, scale: f32, delta: Vec2) -> Vec3 {
    Vec3::new(
        translation.x - delta.x * scale,
        translation.y + delta.y * scale,
        translation.z,
    )
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are owned wrappers."
)]
pub(super) fn clipped_ray(origin: Vec2, through: Vec2, half: Vec2) -> Option<Vec2> {
    let direction = through - origin;
    let mut parameters = Vec::with_capacity(4);
    if direction.x.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
        parameters.extend([-half.x, half.x].into_iter().filter_map(|x| {
            let parameter = (x - origin.x) / direction.x;
            let y = origin.y + parameter * direction.y;
            (parameter >= 0.0 && (-half.y..=half.y).contains(&y)).then_some(parameter)
        }));
    }
    if direction.y.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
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

pub(crate) use geodesic_presentation::grid_step;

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
    if b.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
        for x in [left, right] {
            let y = -(a * x + c) / b;
            if (bottom..=top).contains(&y) {
                points.push(Vec2::new(x, y));
            }
        }
    }
    if a.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
        for y in [bottom, top] {
            let x = -(b * y + c) / a;
            if (left..=right).contains(&x)
                && !points.iter().any(|point| {
                    point.distance(Vec2::new(x, y)) < geodesic_core::STANDARD_PRECISION_F32
                })
            {
                points.push(Vec2::new(x, y));
            }
        }
    }
    points.first().copied().zip(points.get(1).copied())
}
