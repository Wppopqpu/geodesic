use super::{
    LOGICAL_PIXELS_PER_BP, MAX_POINT_RADIUS_PIXELS, MIN_POINT_RADIUS_PIXELS,
    SELECTION_EXTRA_PIXELS, SELECTION_STROKE_EXTRA_PIXELS,
};
use crate::geodesic_core::ProjectiveLine;
use crate::state::SelectionRadius;
use bevy::prelude::*;

#[allow(
    clippy::cast_possible_truncation,
    reason = "Bevy's 2D renderer uses f32 coordinates."
)]
#[cfg(test)]
pub(crate) fn point_radius_world(diameter_bp: f64, camera_scale: f32) -> f32 {
    point_radius_pixels_from_diameter(diameter_bp) * camera_scale
}

#[cfg(test)]
pub(crate) fn point_selection_radius_world(
    diameter_bp: f64,
    camera_scale: f32,
    selection: SelectionRadius,
) -> f32 {
    point_selection_radius_pixels(point_radius_pixels_from_diameter(diameter_bp), selection)
        * camera_scale
}

#[cfg(test)]
pub(crate) fn point_is_hit(
    point: Vec2,
    cursor: Vec2,
    diameter_bp: f64,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    point_is_hit_radius(
        point,
        cursor,
        point_radius_pixels_from_diameter(diameter_bp),
        camera_scale,
        selection,
    )
}

pub(super) fn point_is_hit_radius(
    point: Vec2,
    cursor: Vec2,
    radius_pixels: f32,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    point.distance(cursor) <= point_selection_radius_pixels(radius_pixels, selection) * camera_scale
}

pub(super) fn point_selection_radius_pixels(radius_pixels: f32, selection: SelectionRadius) -> f32 {
    radius_pixels.max(selection.point_pixels)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas rendering uses f32 screen-pixel dimensions."
)]
pub(super) fn bp_to_pixels(points: f64) -> f32 {
    points as f32 * LOGICAL_PIXELS_PER_BP
}

pub(crate) fn point_radius_pixels_from_diameter(diameter_bp: f64) -> f32 {
    (bp_to_pixels(diameter_bp) / 2.0).clamp(MIN_POINT_RADIUS_PIXELS, MAX_POINT_RADIUS_PIXELS)
}

/// Radius of the selection halo around a point marker.
///
/// The halo adds a fixed amount of logical pixels instead of scaling the
/// marker, so small and large points both get the same visible margin.
pub(crate) fn selection_highlight_radius(radius: f32) -> f32 {
    radius + SELECTION_EXTRA_PIXELS
}

/// Width of the selection halo around a stroke.
///
/// Like [`selection_highlight_radius`], the extra width is additive.
pub(crate) fn selection_highlight_width(width: f32) -> f32 {
    width + SELECTION_STROKE_EXTRA_PIXELS
}

pub(crate) fn line_width_pixels(line_width_bp: f64) -> f32 {
    bp_to_pixels(line_width_bp).max(0.0)
}

pub(crate) fn point_radius_pixels(
    project: &crate::geodesic_document::Project,
    label: &crate::geodesic_core::Label,
) -> f32 {
    point_radius_pixels_from_diameter(
        crate::geodesic_document::effective_style(project, label).point_diameter,
    )
}

pub(crate) fn line_is_hit(
    line: ProjectiveLine,
    cursor: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    let crate::geodesic_core::Renderability::Renderable(line) = line.renderability() else {
        return false;
    };
    (line.a * f64::from(cursor.x) + line.b * f64::from(cursor.y) + line.c).abs()
        <= f64::from(selection.line_pixels * camera_scale)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
pub(super) fn bounded_is_hit(
    start: crate::geodesic_core::RealAffinePoint,
    end: crate::geodesic_core::RealAffinePoint,
    cursor: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    let start = Vec2::new(start.x as f32, start.y as f32);
    let end = Vec2::new(end.x as f32, end.y as f32);
    let direction = end - start;
    let parameter = (cursor - start).dot(direction) / direction.length_squared();
    let nearest = start + direction * parameter.clamp(0.0, 1.0);
    cursor.distance(nearest) <= selection.line_pixels * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
pub(super) fn ray_is_hit(
    ray: &crate::geodesic_core::AffineRay,
    cursor: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    let origin = Vec2::new(ray.origin.x as f32, ray.origin.y as f32);
    let through = Vec2::new(ray.through.x as f32, ray.through.y as f32);
    let direction = through - origin;
    let parameter = (cursor - origin).dot(direction) / direction.length_squared();
    let nearest = origin + direction * parameter.max(0.0);
    cursor.distance(nearest) <= selection.line_pixels * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing uses Bevy f32 world coordinates."
)]
pub(super) fn circle_is_hit(
    center: crate::geodesic_core::RealAffinePoint,
    radius: f64,
    cursor: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    let center = Vec2::new(center.x as f32, center.y as f32);
    let distance = center.distance(cursor);
    (distance - radius as f32).abs() <= selection.line_pixels * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing uses Bevy f32 world coordinates."
)]
pub(super) fn arc_is_hit(
    center: crate::geodesic_core::RealAffinePoint,
    start: crate::geodesic_core::RealAffinePoint,
    end: crate::geodesic_core::RealAffinePoint,
    cursor: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    let center_vec = Vec2::new(center.x as f32, center.y as f32);
    let start_vec = Vec2::new(start.x as f32, start.y as f32);
    let end_vec = Vec2::new(end.x as f32, end.y as f32);
    let radius = center_vec.distance(start_vec);
    let cursor_angle = (cursor.y - center_vec.y).atan2(cursor.x - center_vec.x);
    let start_angle = (start_vec.y - center_vec.y).atan2(start_vec.x - center_vec.x);
    let end_angle = (end_vec.y - center_vec.y).atan2(end_vec.x - center_vec.x);
    let tau = std::f32::consts::TAU;
    let sweep = (end_angle - start_angle).rem_euclid(tau);
    let cursor_sweep = (cursor_angle - start_angle).rem_euclid(tau);
    let angular_tolerance = if radius > f32::EPSILON {
        (selection.line_pixels * camera_scale / radius).min(1.0)
    } else {
        0.0
    };
    let on_arc = cursor_sweep <= sweep + angular_tolerance
        || (sweep < tau && cursor_sweep >= tau - angular_tolerance);
    on_arc && (center_vec.distance(cursor) - radius).abs() <= selection.line_pixels * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing uses Bevy f32 world coordinates."
)]
pub(super) fn sector_is_hit(
    sector: &crate::geodesic_core::AffineCircularSector,
    cursor: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    if arc_is_hit(
        sector.center,
        sector.start,
        sector.end,
        cursor,
        camera_scale,
        selection,
    ) || bounded_is_hit(sector.center, sector.start, cursor, camera_scale, selection)
        || bounded_is_hit(sector.center, sector.end, cursor, camera_scale, selection)
    {
        return true;
    }
    let center = Vec2::new(sector.center.x as f32, sector.center.y as f32);
    let start = Vec2::new(sector.start.x as f32, sector.start.y as f32) - center;
    let end = Vec2::new(sector.end.x as f32, sector.end.y as f32) - center;
    let offset = cursor - center;
    if offset.length_squared() > start.length_squared() {
        return false;
    }
    let start_angle = start.y.atan2(start.x);
    let sweep = (end.y.atan2(end.x) - start_angle).rem_euclid(std::f32::consts::TAU);
    let offset_angle = (offset.y.atan2(offset.x) - start_angle).rem_euclid(std::f32::consts::TAU);
    offset_angle <= sweep
}
