use bevy::prelude::*;
use geodesic_core::GeometricObject;

use crate::state::GuiState;

use super::CONTEXT_MENU_DRAG_THRESHOLD_PIXELS;
use super::extent::{LineExtent, line_extension, line_extent};
use super::hit::{
    arc_is_hit, bounded_is_hit, circle_is_hit, point_is_hit_radius, point_radius_pixels,
    ray_is_hit, sector_is_hit,
};
use super::paint::{affine_to_screen, affine_view};
use super::view::{clipped_line, clipped_ray};

/// Selects every object fully inside the marquee rectangle.
pub(super) fn apply_marquee_selection(
    state: &mut GuiState,
    marquee: crate::state::Marquee,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return;
    };
    let (minimum, maximum) = marquee.bounds();
    let labels: Vec<_> = snapshot
        .iter()
        .filter(|(label, object)| {
            state.project.is_visible(label)
                && marquee_captures(
                    &state.project,
                    &snapshot,
                    label,
                    object,
                    minimum,
                    maximum,
                    origin,
                    scale,
                    half,
                )
        })
        .map(|(label, _)| label.clone())
        .collect();
    if labels.is_empty() {
        state.clear_selection();
    } else {
        state.select_many(labels);
    }
}

/// Whether every sampled point of an object lies inside the marquee rectangle.
#[allow(
    clippy::too_many_arguments,
    reason = "The sampler needs the document, snapshot, object identity, and viewport."
)]
pub(super) fn marquee_captures(
    project: &geodesic_document::Project,
    snapshot: &geodesic_core::GeometrySnapshot,
    label: &geodesic_core::Label,
    object: &GeometricObject,
    minimum: Vec2,
    maximum: Vec2,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) -> bool {
    let Some(points) = marquee_sample_points(project, snapshot, label, object, origin, scale, half)
    else {
        return false;
    };
    !points.is_empty()
        && points.iter().all(|point| {
            point.x >= minimum.x
                && point.x <= maximum.x
                && point.y >= minimum.y
                && point.y <= maximum.y
        })
}

/// Viewport-local anchor where an object's caption is drawn.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "Caption anchors only need screen-space precision."
)]
pub(crate) fn caption_anchor(
    project: &geodesic_document::Project,
    snapshot: &geodesic_core::GeometrySnapshot,
    label: &geodesic_core::Label,
    object: &GeometricObject,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) -> Option<Vec2> {
    if let GeometricObject::Conic(conic) = object {
        let geodesic_core::ConicRenderability::Renderable(shape) = conic.renderability() else {
            return None;
        };
        let anchor = shape
            .sample_points(affine_view(origin, half, scale))
            .into_iter()
            .max_by(|left, right| left.x.total_cmp(&right.x))?;
        return Some(affine_to_screen(anchor, origin, scale));
    }
    let points = marquee_sample_points(project, snapshot, label, object, origin, scale, half)?;
    (!points.is_empty()).then(|| points.iter().copied().sum::<Vec2>() / points.len() as f32)
}

/// Viewport-local sample points that bound an object for marquee selection.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas rendering uses Bevy f32 mesh coordinates."
)]
pub(super) fn marquee_sample_points(
    project: &geodesic_document::Project,
    snapshot: &geodesic_core::GeometrySnapshot,
    label: &geodesic_core::Label,
    object: &GeometricObject,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) -> Option<Vec<Vec2>> {
    let point = |point: geodesic_core::RealAffinePoint| affine_to_screen(point, origin, scale);
    match object {
        GeometricObject::Point(point_object) => {
            let geodesic_core::Renderability::Renderable(point_object) =
                point_object.renderability()
            else {
                return None;
            };
            Some(vec![affine_to_screen(point_object, origin, scale)])
        }
        GeometricObject::Line(line) => {
            match line_extent(project, snapshot, label, *line, line_extension(scale)) {
                LineExtent::Hidden => None,
                LineExtent::Span(start, end) => Some(vec![point(start), point(end)]),
                LineExtent::Unmarked => {
                    let geodesic_core::Renderability::Renderable(line) = line.renderability()
                    else {
                        return None;
                    };
                    let constant =
                        (line.a * f64::from(origin.x) + line.b * f64::from(origin.y) + line.c)
                            / f64::from(scale);
                    if !constant.is_finite() || constant.abs() > f64::from(half.length()) {
                        return None;
                    }
                    let (start, end) = clipped_line(
                        line.a as f32,
                        line.b as f32,
                        constant as f32,
                        -half.x,
                        half.x,
                        -half.y,
                        half.y,
                    )?;
                    Some(vec![start, end])
                }
            }
        }
        GeometricObject::Segment(segment) => Some(vec![point(segment.start), point(segment.end)]),
        GeometricObject::Ray(ray) => {
            let start = point(ray.origin);
            let through = point(ray.through);
            let end = clipped_ray(start, through, half)?;
            Some(vec![start, end])
        }
        GeometricObject::Vector(vector) => Some(vec![point(vector.start), point(vector.end)]),
        GeometricObject::Conic(conic) => {
            let geodesic_core::ConicRenderability::Renderable(shape) = conic.renderability() else {
                return None;
            };
            Some(
                shape
                    .sample_points(affine_view(origin, half, scale))
                    .into_iter()
                    .map(|point| affine_to_screen(point, origin, scale))
                    .collect(),
            )
        }
        GeometricObject::CircularArc(arc) => {
            Some(vec![point(arc.center), point(arc.start), point(arc.end)])
        }
        GeometricObject::CircularSector(sector) => Some(vec![
            point(sector.center),
            point(sector.start),
            point(sector.end),
        ]),
        GeometricObject::FilledPolygon(polygon) => {
            Some(polygon.vertices().iter().copied().map(point).collect())
        }
        GeometricObject::Measurement(_) => None,
    }
}

pub(super) fn select_canvas_object(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    select_canvas_object_with(project, world, camera_scale, false)
}

/// Like [`select_canvas_object`] but also hits hidden objects, so the
/// show/hide tool can restore them.
pub(super) fn select_canvas_object_including_hidden(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    select_canvas_object_with(project, world, camera_scale, true)
}

#[allow(
    clippy::too_many_lines,
    reason = "Tool input selection and one-command construction remain together."
)]
#[allow(
    clippy::cast_possible_truncation,
    reason = "Bevy's 2D renderer uses f32 coordinates."
)]
fn select_canvas_object_with(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
    include_hidden: bool,
) -> Option<geodesic_core::Label> {
    let snapshot = project.construction.evaluate().ok()?;
    snapshot
        .iter()
        .filter(|(label, _)| include_hidden || project.is_visible(label))
        .find_map(|(label, object)| match object {
            GeometricObject::Point(point) => match point.renderability() {
                geodesic_core::Renderability::Renderable(point)
                    if point_is_hit_radius(
                        Vec2::new(point.x as f32, point.y as f32),
                        world,
                        point_radius_pixels(project, label),
                        camera_scale,
                    ) =>
                {
                    Some(label.clone())
                }
                _ => None,
            },
            GeometricObject::Line(_)
            | GeometricObject::Segment(_)
            | GeometricObject::Ray(_)
            | GeometricObject::Vector(_)
            | GeometricObject::Conic(_)
            | GeometricObject::CircularArc(_)
            | GeometricObject::CircularSector(_)
            | GeometricObject::FilledPolygon(_)
            | GeometricObject::Measurement(_) => None,
        })
        .or_else(|| {
            snapshot
                .iter()
                .filter(|(label, _)| include_hidden || project.is_visible(label))
                .find_map(|(label, object)| match object {
                    GeometricObject::Line(line)
                        if super::extent::marked_line_is_hit(
                            project,
                            &snapshot,
                            label,
                            *line,
                            world,
                            camera_scale,
                        ) =>
                    {
                        Some(label.clone())
                    }
                    GeometricObject::Segment(segment)
                        if bounded_is_hit(segment.start, segment.end, world, camera_scale) =>
                    {
                        Some(label.clone())
                    }
                    GeometricObject::Vector(vector)
                        if bounded_is_hit(vector.start, vector.end, world, camera_scale) =>
                    {
                        Some(label.clone())
                    }
                    GeometricObject::Ray(ray) if ray_is_hit(ray, world, camera_scale) => {
                        Some(label.clone())
                    }
                    GeometricObject::Conic(conic)
                        if matches!(
                            conic.renderability(),
                            geodesic_core::ConicRenderability::Renderable(shape)
                                if conic_is_hit(shape, world, camera_scale),
                        ) =>
                    {
                        Some(label.clone())
                    }
                    GeometricObject::CircularArc(arc)
                        if arc_is_hit(arc.center, arc.start, arc.end, world, camera_scale) =>
                    {
                        Some(label.clone())
                    }
                    GeometricObject::CircularSector(sector)
                        if sector_is_hit(sector, world, camera_scale) =>
                    {
                        Some(label.clone())
                    }
                    GeometricObject::FilledPolygon(polygon)
                        if polygon.contains(geodesic_core::RealAffinePoint {
                            x: f64::from(world.x),
                            y: f64::from(world.y),
                        }) =>
                    {
                        Some(label.clone())
                    }
                    GeometricObject::Point(_)
                    | GeometricObject::Line(_)
                    | GeometricObject::Segment(_)
                    | GeometricObject::Ray(_)
                    | GeometricObject::Vector(_)
                    | GeometricObject::Conic(_)
                    | GeometricObject::CircularArc(_)
                    | GeometricObject::CircularSector(_)
                    | GeometricObject::FilledPolygon(_)
                    | GeometricObject::Measurement(_) => None,
                })
        })
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
/// Whether the cursor is near a conic's real affine locus.
fn conic_is_hit(shape: geodesic_core::AffineConic, world: Vec2, camera_scale: f32) -> bool {
    use geodesic_core::AffineConic;
    let cursor = geodesic_core::RealAffinePoint {
        x: f64::from(world.x),
        y: f64::from(world.y),
    };
    let tolerance = f64::from(super::LINE_SELECTION_RADIUS_PIXELS * camera_scale);
    let anchor = match shape {
        AffineConic::Circle(circle) => {
            if circle_is_hit(circle.center, circle.radius, world, camera_scale) {
                return true;
            }
            circle.center
        }
        AffineConic::Ellipse(ellipse) => ellipse.center,
        AffineConic::Hyperbola(hyperbola) => hyperbola.center,
        AffineConic::Parabola(parabola) => parabola.vertex,
        AffineConic::LinePair(pair) => {
            return [pair.first, pair.second]
                .into_iter()
                .any(|line| line_distance(line, cursor) <= tolerance);
        }
        AffineConic::DoubleLine(line) => return line_distance(line, cursor) <= tolerance,
        AffineConic::Point(point) => return point.distance_to(cursor) <= tolerance,
    };
    let reach = anchor.distance_to(cursor) + 1.0;
    let view = geodesic_core::AffineView {
        center: anchor,
        half_width: reach * 2.0,
        half_height: reach * 2.0,
    };
    shape.polylines(view).into_iter().any(|polyline| {
        polyline.windows(2).any(|pair| {
            segment_distance(
                (cursor.x, cursor.y),
                (pair[0].x, pair[0].y),
                (pair[1].x, pair[1].y),
            ) <= tolerance
        })
    })
}

fn line_distance(
    line: geodesic_core::RealAffineLine,
    point: geodesic_core::RealAffinePoint,
) -> f64 {
    (line.a * point.x + line.b * point.y + line.c).abs()
}

/// Euclidean distance from a point to a segment.
fn segment_distance(point: (f64, f64), start: (f64, f64), end: (f64, f64)) -> f64 {
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f64::EPSILON {
        return (point.0 - start.0).hypot(point.1 - start.1);
    }
    let parameter =
        (((point.0 - start.0) * dx + (point.1 - start.1) * dy) / length_squared).clamp(0.0, 1.0);
    (point.0 - (start.0 + parameter * dx)).hypot(point.1 - (start.1 + parameter * dy))
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing uses Bevy's f32 world coordinates."
)]
pub(super) fn canvas_candidates(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Vec<geodesic_core::Label> {
    let Ok(snapshot) = project.construction.evaluate() else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for (label, object) in snapshot.iter() {
        if !project.is_visible(label) {
            continue;
        }
        let hit = match object {
            GeometricObject::Measurement(_) => false,
            GeometricObject::Point(point) => matches!(
                point.renderability(),
                geodesic_core::Renderability::Renderable(point)
                    if point_is_hit_radius(
                        Vec2::new(point.x as f32, point.y as f32),
                        world,
                        point_radius_pixels(project, label),
                        camera_scale,
                    ),
            ),
            GeometricObject::Line(line) => super::extent::marked_line_is_hit(
                project,
                &snapshot,
                label,
                *line,
                world,
                camera_scale,
            ),
            GeometricObject::Segment(segment) => {
                bounded_is_hit(segment.start, segment.end, world, camera_scale)
            }
            GeometricObject::Ray(ray) => ray_is_hit(ray, world, camera_scale),
            GeometricObject::Vector(vector) => {
                bounded_is_hit(vector.start, vector.end, world, camera_scale)
            }
            GeometricObject::Conic(conic) => matches!(
                conic.renderability(),
                geodesic_core::ConicRenderability::Renderable(shape)
                    if conic_is_hit(shape, world, camera_scale),
            ),
            GeometricObject::CircularArc(arc) => {
                arc_is_hit(arc.center, arc.start, arc.end, world, camera_scale)
            }
            GeometricObject::CircularSector(sector) => sector_is_hit(sector, world, camera_scale),
            GeometricObject::FilledPolygon(polygon) => {
                polygon.contains(geodesic_core::RealAffinePoint {
                    x: f64::from(world.x),
                    y: f64::from(world.y),
                })
            }
        };
        if hit {
            candidates.push(label.clone());
        }
    }
    if let Some(primary) = select_canvas_object(project, world, camera_scale)
        && let Some(position) = candidates
            .iter()
            .position(|candidate| candidate == &primary)
    {
        candidates.swap(0, position);
    }
    candidates
}

pub(crate) fn context_menu_is_click(origin: Vec2, cursor: Vec2) -> bool {
    origin.distance(cursor) <= CONTEXT_MENU_DRAG_THRESHOLD_PIXELS
}

pub(crate) fn context_menu_target(
    selected: Option<&geodesic_core::Label>,
    candidates: &[geodesic_core::Label],
) -> Option<geodesic_core::Label> {
    selected
        .filter(|selected| candidates.contains(selected))
        .cloned()
        .or_else(|| candidates.first().cloned())
}

pub(crate) fn context_menu_alternatives(
    candidates: &[geodesic_core::Label],
    target: &geodesic_core::Label,
) -> Vec<geodesic_core::Label> {
    candidates
        .iter()
        .filter(|candidate| *candidate != target)
        .cloned()
        .collect()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
pub(super) fn select_canvas_point(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    let snapshot = project.construction.evaluate().ok()?;
    snapshot.iter().find_map(|(label, object)| match object {
        GeometricObject::Point(point) => match point.renderability() {
            geodesic_core::Renderability::Renderable(point)
                if point_is_hit_radius(
                    Vec2::new(point.x as f32, point.y as f32),
                    world,
                    point_radius_pixels(project, label),
                    camera_scale,
                ) =>
            {
                Some(label.clone())
            }
            _ => None,
        },
        GeometricObject::Line(_)
        | GeometricObject::Segment(_)
        | GeometricObject::Ray(_)
        | GeometricObject::Vector(_)
        | GeometricObject::Conic(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::FilledPolygon(_)
        | GeometricObject::Measurement(_) => None,
    })
}
