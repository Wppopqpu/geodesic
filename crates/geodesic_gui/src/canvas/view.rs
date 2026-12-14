use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::state::{GuiState, TOOLBAR_HEIGHT};

use super::CANVAS_CHROME_GUTTER;

pub(crate) fn canvas_contains(cursor: Vec2, window: &Window, state: &GuiState) -> bool {
    let bottom = window.height() - state.bottom_ui_height;
    cursor.x > state.algebra_width + CANVAS_CHROME_GUTTER
        && cursor.x < window.width() - state.style_width - CANVAS_CHROME_GUTTER
        && cursor.y > TOOLBAR_HEIGHT + CANVAS_CHROME_GUTTER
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

#[allow(
    clippy::cast_possible_truncation,
    reason = "Convert only viewport-local positions to mesh precision."
)]
pub(crate) fn visible_world_bounds(
    windows: &Query<&Window, With<PrimaryWindow>>,
    camera: &Query<(&Transform, &Projection), With<Camera2d>>,
) -> Option<(f32, f32, f32, f32, f32)> {
    let window = windows.single().ok()?;
    let (transform, projection) = camera.single().ok()?;
    let Projection::Orthographic(orthographic) = projection else {
        return None;
    };
    let half_width = window.width() * orthographic.scale / 2.0;
    let half_height = window.height() * orthographic.scale / 2.0;
    Some((
        transform.translation.x - half_width,
        transform.translation.x + half_width,
        transform.translation.y - half_height,
        transform.translation.y + half_height,
        orthographic.scale,
    ))
}

/// Chooses a 1/2/5 grid step that keeps adjacent grid lines about 50 pixels apart.
pub(crate) fn grid_step(scale: f32) -> f32 {
    nice_step((50.0 * scale).max(f32::MIN_POSITIVE))
}

pub(crate) fn nice_step(minimum: f32) -> f32 {
    let exponent = minimum.log10().floor();
    let magnitude = 10.0_f32.powf(exponent);
    let normalized = minimum / magnitude;
    let multiplier = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    multiplier * magnitude
}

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
