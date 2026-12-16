//! Mark-based extent of infinite lines.

use bevy::prelude::Vec2;
use geodesic_core::{
    GeometricObject, GeometrySnapshot, Label, ProjectiveLine, RealAffinePoint, Renderability,
    marked_line_span,
};
use geodesic_document::{Project, flandre, merged_marks};
use geodesic_presentation::{LOGICAL_PIXELS_PER_BP, clip_segment};

use super::hit::{bounded_is_hit, line_is_hit};
use super::paint::affine_to_screen;
use super::view::clipped_line;

/// How marks determine the visible part of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LineExtent {
    /// No mark references the line; keep the full viewport extent.
    Unmarked,
    /// Marks exist but none is visible and extent-participating.
    Hidden,
    /// The outermost marks with the printed extension applied.
    Span(RealAffinePoint, RealAffinePoint),
}

/// Physical extension in world units for the current camera scale.
pub(crate) fn line_extension(scale: f32) -> f64 {
    3.0 * flandre::ORDINARY_POINT_DIAMETER_BP * f64::from(LOGICAL_PIXELS_PER_BP) * f64::from(scale)
}

/// Resolves a line's extent from its automatic and explicit marks.
pub(crate) fn line_extent(
    project: &Project,
    snapshot: &GeometrySnapshot,
    label: &Label,
    line: ProjectiveLine,
    extension: f64,
) -> LineExtent {
    let mut has_mark = false;
    let mut marked_points = Vec::new();
    for (key, origin) in merged_marks(project) {
        if &key.track != label || !project.is_visible(&key.point) {
            continue;
        }
        has_mark = true;
        if !origin.participates_in_extent() {
            continue;
        }
        if let Some(GeometricObject::Point(point)) = snapshot.object(&key.point) {
            marked_points.push(point);
        }
    }
    if !has_mark {
        return LineExtent::Unmarked;
    }
    marked_line_span(line, marked_points, extension).map_or(LineExtent::Hidden, |(start, end)| {
        LineExtent::Span(start, end)
    })
}

/// Viewport-local endpoints of a line after mark trimming.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Viewport-local canvas coordinates are f32."
)]
pub(crate) fn rendered_line(
    project: &Project,
    snapshot: &GeometrySnapshot,
    label: &Label,
    line: ProjectiveLine,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) -> Option<(Vec2, Vec2)> {
    let Renderability::Renderable(affine) = line.renderability() else {
        return None;
    };
    match line_extent(project, snapshot, label, line, line_extension(scale)) {
        LineExtent::Hidden => None,
        LineExtent::Span(start, end) => {
            let start = affine_to_screen(start, origin, scale);
            let end = affine_to_screen(end, origin, scale);
            let ((x1, y1), (x2, y2)) = clip_segment(
                (f64::from(start.x), f64::from(start.y)),
                (f64::from(end.x), f64::from(end.y)),
                (
                    f64::from(-half.x),
                    f64::from(half.x),
                    f64::from(-half.y),
                    f64::from(half.y),
                ),
            )?;
            Some((
                Vec2::new(x1 as f32, y1 as f32),
                Vec2::new(x2 as f32, y2 as f32),
            ))
        }
        LineExtent::Unmarked => {
            let constant =
                (affine.a * f64::from(origin.x) + affine.b * f64::from(origin.y) + affine.c)
                    / f64::from(scale);
            if !constant.is_finite() || constant.abs() > f64::from(half.length()) {
                return None;
            }
            clipped_line(
                affine.a as f32,
                affine.b as f32,
                constant as f32,
                -half.x,
                half.x,
                -half.y,
                half.y,
            )
        }
    }
}

/// Hit test for a line that respects its mark-trimmed extent.
pub(crate) fn marked_line_is_hit(
    project: &Project,
    snapshot: &GeometrySnapshot,
    label: &Label,
    line: ProjectiveLine,
    world: Vec2,
    camera_scale: f32,
) -> bool {
    match line_extent(project, snapshot, label, line, line_extension(camera_scale)) {
        LineExtent::Hidden => false,
        LineExtent::Span(start, end) => bounded_is_hit(start, end, world, camera_scale),
        LineExtent::Unmarked => line_is_hit(line, world, camera_scale),
    }
}
