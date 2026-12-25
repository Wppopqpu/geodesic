//! Mark-based extent of infinite lines.

use crate::geodesic_core::{
    GeometricObject, GeometrySnapshot, Label, ProjectiveLine, RealAffinePoint, Renderability,
    marked_line_span,
};
use crate::geodesic_document::{Project, flandre, merged_marks};
use crate::geodesic_presentation::{LOGICAL_PIXELS_PER_BP, clip_segment};
use bevy::prelude::Vec2;

use crate::state::SelectionRadius;

use super::hit::{bounded_is_hit, line_is_hit};
use super::paint::affine_to_screen;
use super::view::clipped_line;

/// Screen-pixel radius in which a trimmed line reveals its hidden extent.
pub(crate) const LINE_REVEAL_RADIUS_PIXELS: f32 = 28.0;
/// Maximum revealed opacity as a fraction of the line's own opacity.
pub(crate) const LINE_REVEAL_OPACITY: f32 = 0.5;
/// Minimum revealed opacity as a fraction of the line's own opacity.
pub(crate) const LINE_REVEAL_MIN_OPACITY: f32 = 0.1;

/// Opacity fraction of a hidden line part for a proximity factor in `[0, 1]`.
pub(crate) fn reveal_opacity(factor: f32) -> f32 {
    let factor = factor.clamp(0.0, 1.0);
    LINE_REVEAL_MIN_OPACITY + (LINE_REVEAL_OPACITY - LINE_REVEAL_MIN_OPACITY) * factor
}

/// Final opacity fraction for a hidden object.
///
/// `baseline` is the ghost kept by the active tool or pointer presence.
/// Proximity can only raise it, so a near pointer reveals more than the floor
/// instead of being capped by it.
pub(crate) fn hidden_reveal_opacity(baseline: f32, proximity: Option<f32>) -> f32 {
    let proximity = proximity.map_or(0.0, reveal_opacity);
    baseline.max(proximity)
}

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
    for (relation, origin) in merged_marks(project) {
        let Some(contribution) = (match relation {
            crate::geodesic_document::MarkRelation::Incidence(key) => {
                extent_incidence_point(snapshot, project, label, &key, origin)
            }
            crate::geodesic_document::MarkRelation::Tangency { tangent, conic } => {
                extent_tangency_point(snapshot, project, label, &tangent, &conic, origin)
            }
        }) else {
            continue;
        };
        has_mark = true;
        if let Some(point) = contribution.point {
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

struct ExtentMarkContribution {
    point: Option<crate::geodesic_core::ProjectivePoint>,
}

fn extent_incidence_point(
    snapshot: &GeometrySnapshot,
    project: &Project,
    label: &Label,
    key: &crate::geodesic_document::MarkKey,
    origin: crate::geodesic_document::MarkOrigin,
) -> Option<ExtentMarkContribution> {
    if &key.track != label || !project.is_visible(&key.point) {
        return None;
    }
    let point = origin
        .participates_in_extent()
        .then(|| snapshot.object(&key.point))
        .flatten()
        .and_then(|object| object.point_value());
    Some(ExtentMarkContribution { point })
}

fn extent_tangency_point(
    snapshot: &GeometrySnapshot,
    project: &Project,
    label: &Label,
    tangent: &Label,
    conic: &Label,
    origin: crate::geodesic_document::MarkOrigin,
) -> Option<ExtentMarkContribution> {
    if tangent != label || !project.is_visible(conic) {
        return None;
    }
    let point = if origin.participates_in_extent() {
        match (snapshot.object(tangent), snapshot.object(conic)) {
            (Some(GeometricObject::Line(tangent)), Some(GeometricObject::Conic(conic))) => {
                conic.tangent_point(tangent).ok()
            }
            _ => None,
        }
    } else {
        None
    };
    Some(ExtentMarkContribution { point })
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
    match line_extent(project, snapshot, label, line, line_extension(scale)) {
        LineExtent::Hidden | LineExtent::Unmarked => None,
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
    }
}

/// Segments of a line that mark trimming hides inside the viewport.
pub(crate) fn hidden_line_segments(
    project: &Project,
    snapshot: &GeometrySnapshot,
    label: &Label,
    line: ProjectiveLine,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) -> Vec<(Vec2, Vec2)> {
    let Some(full) = full_view_span(line, half, origin, scale) else {
        return Vec::new();
    };
    let visible = match line_extent(project, snapshot, label, line, line_extension(scale)) {
        LineExtent::Unmarked | LineExtent::Hidden => None,
        LineExtent::Span(start, end) => Some((
            affine_to_screen(start, origin, scale),
            affine_to_screen(end, origin, scale),
        )),
    };
    subtract_span(full, visible)
}

/// The line clipped to the viewport, in viewport-local coordinates.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Viewport-local canvas coordinates are f32."
)]
fn full_view_span(
    line: ProjectiveLine,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) -> Option<(Vec2, Vec2)> {
    let Renderability::Renderable(affine) = line.renderability() else {
        return None;
    };
    let constant = (affine.a * f64::from(origin.x) + affine.b * f64::from(origin.y) + affine.c)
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

/// Removes the visible interval from a full line segment.
fn subtract_span(full: (Vec2, Vec2), visible: Option<(Vec2, Vec2)>) -> Vec<(Vec2, Vec2)> {
    let delta = full.1 - full.0;
    let length = delta.length();
    if length <= f32::EPSILON {
        return Vec::new();
    }
    let direction = delta / length;
    let at = |parameter: f32| full.0 + direction * parameter;
    let Some((visible_start, visible_end)) = visible else {
        return vec![full];
    };
    let project = |point: Vec2| (point - full.0).dot(direction).clamp(0.0, length);
    let first = project(visible_start);
    let second = project(visible_end);
    let (low, high) = (f32::min(first, second), f32::max(first, second));
    let mut segments = Vec::new();
    if low > 0.0 {
        segments.push((at(0.0), at(low)));
    }
    if high < length {
        segments.push((at(high), at(length)));
    }
    segments
}

/// Fades a revealed line part in as the cursor approaches the supporting line.
///
/// `segments` are the hidden parts in viewport-local points; they only need to
/// lie on the line. The distance is measured to the line itself, so the hidden
/// part reveals even while the cursor is over the visible part. The cursor is
/// converted from world coordinates with the same `origin` and `scale` as the
/// canvas.
pub(crate) fn reveal_factor(
    cursor_world: Option<Vec2>,
    origin: Vec2,
    scale: f32,
    segments: &[(Vec2, Vec2)],
) -> f32 {
    let Some(cursor) = cursor_world else {
        return 0.0;
    };
    if segments.is_empty() {
        return 0.0;
    }
    let cursor = Vec2::new((cursor.x - origin.x) / scale, (cursor.y - origin.y) / scale);
    let distance = segments
        .iter()
        .map(|(start, end)| distance_to_line(cursor, *start, *end))
        .fold(f32::INFINITY, f32::min);
    if !distance.is_finite() {
        return 0.0;
    }
    let falloff = (1.0 - distance / LINE_REVEAL_RADIUS_PIXELS).clamp(0.0, 1.0);
    falloff * falloff * (3.0 - 2.0 * falloff)
}

fn distance_to_line(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    let delta = end - start;
    let length = delta.length();
    if length <= f32::EPSILON {
        return point.distance(start);
    }
    delta.perp_dot(point - start).abs() / length
}

/// Hit test for a line that respects its mark-trimmed extent.
///
/// The trimmed-away continuation stays hittable along the supporting line so
/// the faded part can be selected and manipulated.
pub(crate) fn marked_line_is_hit(
    project: &Project,
    snapshot: &GeometrySnapshot,
    label: &Label,
    line: ProjectiveLine,
    world: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> bool {
    match line_extent(project, snapshot, label, line, line_extension(camera_scale)) {
        LineExtent::Span(start, end) => {
            bounded_is_hit(start, end, world, camera_scale, selection)
                || line_is_hit(line, world, camera_scale, selection)
        }
        LineExtent::Hidden | LineExtent::Unmarked => {
            line_is_hit(line, world, camera_scale, selection)
        }
    }
}
