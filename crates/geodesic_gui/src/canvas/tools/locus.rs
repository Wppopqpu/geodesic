use crate::geodesic_core::GeometricObject;
use bevy::prelude::*;

use crate::state::SelectionRadius;

use super::super::selection::select_canvas_object;

pub(super) fn select_canvas_supporting_locus(
    project: &crate::geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> Option<crate::geodesic_core::Label> {
    let label = select_canvas_object(project, world, camera_scale, selection)?;
    matches!(
        project.construction.evaluate().ok()?.object(&label),
        Some(GeometricObject::Line(_) | GeometricObject::Segment(_) | GeometricObject::Ray(_)),
    )
    .then_some(label)
}

pub(super) fn select_canvas_point_path(
    project: &crate::geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
    selection: SelectionRadius,
) -> Option<crate::geodesic_core::Label> {
    let label = select_canvas_object(project, world, camera_scale, selection)?;
    matches!(
        project.construction.evaluate().ok()?.object(&label),
        Some(
            GeometricObject::Line(_)
                | GeometricObject::Segment(_)
                | GeometricObject::Ray(_)
                | GeometricObject::Conic(_)
        ),
    )
    .then_some(label)
}

pub(in crate::canvas) fn locus_parameter(
    construction: &crate::geodesic_core::Construction,
    label: &crate::geodesic_core::Label,
    world: Vec2,
) -> Option<f64> {
    match construction.evaluate().ok()?.object(label)? {
        GeometricObject::Line(line) => {
            line.affine_parameter(crate::geodesic_core::RealAffinePoint {
                x: f64::from(world.x),
                y: f64::from(world.y),
            })
        }
        GeometricObject::Segment(segment) => {
            Some(affine_locus_parameter(segment.start, segment.end, world).clamp(0.0, 1.0))
        }
        GeometricObject::Ray(ray) => {
            Some(affine_locus_parameter(ray.origin, ray.through, world).max(0.0))
        }
        GeometricObject::Conic(conic) => {
            if let crate::geodesic_core::ConicRenderability::Renderable(
                crate::geodesic_core::AffineConic::Circle(circle),
            ) = conic.renderability()
            {
                return Some(
                    (f64::from(world.y) - circle.center.y)
                        .atan2(f64::from(world.x) - circle.center.x),
                );
            }
            closest_conic_parameter(conic, world)
        }
        GeometricObject::Point(_)
        | GeometricObject::Vector(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::FilledPolygon(_)
        | GeometricObject::Measurement(_) => None,
    }
}

pub(super) fn affine_locus_parameter(
    start: crate::geodesic_core::RealAffinePoint,
    end: crate::geodesic_core::RealAffinePoint,
    world: Vec2,
) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    ((f64::from(world.x) - start.x) * dx + (f64::from(world.y) - start.y) * dy)
        / (dx * dx + dy * dy)
}

/// Number of uniform conic-parameter samples before refinement.
const CONIC_PARAMETER_SAMPLES: u32 = 128;
/// Golden-section iterations that remove the sample discretization.
const CONIC_PARAMETER_REFINEMENTS: usize = 32;
/// Golden-section interior ratio, `1 / phi`.
const GOLDEN_RATIO_COMPLEMENT: f64 = 0.618_033_988_749_894_9;

/// Samples a conic's locus parameter to find the point nearest the cursor.
///
/// The parameter is `tan(angle)` with the angle sampled uniformly in
/// `(-PI/2, PI/2)`; the best sample is then refined by golden-section search so
/// the result is continuous rather than quantized to the sample grid.
fn closest_conic_parameter(
    conic: crate::geodesic_core::ComplexProjectiveConic,
    world: Vec2,
) -> Option<f64> {
    let cursor = crate::geodesic_core::RealAffinePoint {
        x: f64::from(world.x),
        y: f64::from(world.y),
    };
    let parameterization = conic.locus_parameterization().ok()?;
    let (_, best_angle) = nearest_conic_sample(&parameterization, cursor)?;
    let step = std::f64::consts::PI / f64::from(CONIC_PARAMETER_SAMPLES);
    Some(refine_conic_angle(&parameterization, cursor, best_angle, step).tan())
}

/// Distance from the cursor to the conic point at `angle`, if it is renderable.
fn conic_distance_at(
    parameterization: &crate::geodesic_core::LocusParameterization,
    cursor: crate::geodesic_core::RealAffinePoint,
    angle: f64,
) -> Option<f64> {
    let parameter = angle.tan();
    if !parameter.is_finite() {
        return None;
    }
    let point = parameterization
        .point(crate::geodesic_core::LocusParameter::real(parameter).value())
        .ok()?;
    let crate::geodesic_core::Renderability::Renderable(point) = point.renderability() else {
        return None;
    };
    Some(point.distance_to(cursor))
}

/// The sampled angle whose conic point is nearest the cursor, with its distance.
fn nearest_conic_sample(
    parameterization: &crate::geodesic_core::LocusParameterization,
    cursor: crate::geodesic_core::RealAffinePoint,
) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for index in 0..=CONIC_PARAMETER_SAMPLES {
        let angle =
            std::f64::consts::PI * (f64::from(index) / f64::from(CONIC_PARAMETER_SAMPLES) - 0.5);
        if let Some(distance) = conic_distance_at(parameterization, cursor, angle)
            && best.is_none_or(|(best_distance, _)| distance < best_distance)
        {
            best = Some((distance, angle));
        }
    }
    best
}

/// Golden-section refinement of the angle around one sample.
fn refine_conic_angle(
    parameterization: &crate::geodesic_core::LocusParameterization,
    cursor: crate::geodesic_core::RealAffinePoint,
    best_angle: f64,
    step: f64,
) -> f64 {
    let mut low = (best_angle - step).max(-std::f64::consts::FRAC_PI_2);
    let mut high = (best_angle + step).min(std::f64::consts::FRAC_PI_2);
    let mut first = high - GOLDEN_RATIO_COMPLEMENT * (high - low);
    let mut second = low + GOLDEN_RATIO_COMPLEMENT * (high - low);
    let mut first_distance =
        conic_distance_at(parameterization, cursor, first).unwrap_or(f64::INFINITY);
    let mut second_distance =
        conic_distance_at(parameterization, cursor, second).unwrap_or(f64::INFINITY);
    for _ in 0..CONIC_PARAMETER_REFINEMENTS {
        if first_distance <= second_distance {
            high = second;
            second = first;
            second_distance = first_distance;
            first = high - GOLDEN_RATIO_COMPLEMENT * (high - low);
            first_distance =
                conic_distance_at(parameterization, cursor, first).unwrap_or(f64::INFINITY);
        } else {
            low = first;
            first = second;
            first_distance = second_distance;
            second = low + GOLDEN_RATIO_COMPLEMENT * (high - low);
            second_distance =
                conic_distance_at(parameterization, cursor, second).unwrap_or(f64::INFINITY);
        }
    }
    f64::midpoint(low, high)
}
