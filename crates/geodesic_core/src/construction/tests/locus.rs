use super::*;

#[test]
fn point_on_locus_tracks_parent_and_clamps_bounded_parameters() {
    let mut construction = Construction::new();
    for (name, x, y) in [("a", 0.0, 0.0), ("b", 2.0, 0.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddSegment {
            label: label("segment"),
            start: label("a"),
            end: label("b"),
        })
        .expect("segment");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_segment"),
            locus: label("segment"),
            parameter: LocusParameter::real(2.0),
        })
        .expect("point on segment");
    assert_eq!(
        point_at(&construction, "on_segment").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 0.0 }),
    );
    construction
        .apply(GeoCommand::MovePoint {
            label: label("b"),
            point: ProjectivePoint::real_affine(4.0, 0.0),
        })
        .expect("move parent");
    assert_eq!(
        point_at(&construction, "on_segment").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 4.0, y: 0.0 }),
    );
    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_segment"),
            parameter: LocusParameter::real(0.25),
        })
        .expect("move constrained");
    assert_eq!(
        point_at(&construction, "on_segment").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 1.0, y: 0.0 }),
    );
}

#[test]
fn point_on_parabola_uses_projective_parameterization() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("focus", 0.0, 1.0),
        ("directrix_a", -1.0, -1.0),
        ("directrix_b", 1.0, -1.0),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("directrix"),
            first: label("directrix_a"),
            second: label("directrix_b"),
        })
        .expect("directrix");
    construction
        .apply(GeoCommand::AddParabolaFocusDirectrix {
            label: label("parabola"),
            focus: label("focus"),
            directrix: label("directrix"),
        })
        .expect("parabola");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_parabola"),
            locus: label("parabola"),
            parameter: LocusParameter::real(0.0),
        })
        .expect("point on parabola");

    let snapshot = construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Conic(parabola)) = snapshot.object(&label("parabola")) else {
        panic!("parabola");
    };
    let Some(GeometricObject::Point(point)) = snapshot.object(&label("on_parabola")) else {
        panic!("point on parabola");
    };
    assert!(parabola.is_incident_with(point), "{point:?}");
}

#[test]
fn point_on_locus_extends_lines_to_complex_parameters_only() {
    let mut construction = line_with_complex_point_on_locus();
    assert_complex_parameter_moves(&mut construction);
    assert_non_real_segment_parameter_is_undefined(&mut construction);
}

fn line_with_complex_point_on_locus() -> Construction {
    let mut construction = Construction::new();
    for (name, x, y) in [("a", 0.0, 0.0), ("b", 0.0, 2.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("line"),
            first: label("a"),
            second: label("b"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_line"),
            locus: label("line"),
            parameter: LocusParameter::complex(0.0, 0.5),
        })
        .expect("point on line");
    construction
}

fn assert_complex_parameter_moves(construction: &mut Construction) {
    // The line is x = 0, so point_at maps parameter t to (0, t, 1).
    let point = point_at(construction, "on_line");
    assert_eq!(
        point.coordinates()[1],
        num_complex::Complex64::new(0.0, 0.5),
    );
    assert_eq!(point.renderability(), crate::Renderability::NonReal);
    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_line"),
            parameter: LocusParameter::complex(1.0, 0.25),
        })
        .expect("move constrained");
    assert_eq!(
        point_at(construction, "on_line").coordinates()[1],
        num_complex::Complex64::new(1.0, 0.25),
    );
    assert!(
        construction
            .apply(GeoCommand::MovePointOnLocus {
                label: label("on_line"),
                parameter: LocusParameter::complex(f64::NAN, 0.0),
            })
            .is_err(),
    );
}

fn assert_non_real_segment_parameter_is_undefined(construction: &mut Construction) {
    construction
        .apply(GeoCommand::AddSegment {
            label: label("segment"),
            start: label("a"),
            end: label("b"),
        })
        .expect("segment");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_segment"),
            locus: label("segment"),
            parameter: LocusParameter::complex(0.5, 0.5),
        })
        .expect("definition accepts finite parameters");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("on_segment")).is_none());
    assert!(snapshot.undefined().any(|(name, error)| {
        name == &label("on_segment")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::NonRealLocusParameter,
                    ..
                }
            )
    }));
}

#[test]
fn point_on_locus_stays_on_the_same_side_when_its_line_translates() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddLine {
            label: label("line"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), (-2.0).into()).expect("line"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_line"),
            locus: label("line"),
            parameter: LocusParameter::real(1.0),
        })
        .expect("point on line");
    let position = |construction: &Construction| {
        let crate::Renderability::Renderable(point) =
            point_at(construction, "on_line").renderability()
        else {
            panic!("real affine point");
        };
        point
    };
    assert_eq!(
        position(&construction),
        crate::RealAffinePoint { x: 2.0, y: -1.0 },
    );
    construction
        .apply(GeoCommand::MoveLine {
            label: label("line"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), (-1.0).into()).expect("line"),
        })
        .expect("move line");
    assert_eq!(
        position(&construction),
        crate::RealAffinePoint { x: 1.0, y: -1.0 },
    );
}

#[test]
fn point_on_locus_follows_a_rotating_line_without_flipping() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddLine {
            label: label("line"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), 0.0.into()).expect("line"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_line"),
            locus: label("line"),
            parameter: LocusParameter::real(1.0),
        })
        .expect("point on line");
    let mut previous = None;
    for step in 0..=720 {
        let angle = f64::from(step) * std::f64::consts::TAU / 720.0;
        let (sin, cos) = angle.sin_cos();
        construction
            .apply(GeoCommand::MoveLine {
                label: label("line"),
                line: ProjectiveLine::new(cos.into(), sin.into(), 0.0.into()).expect("line"),
            })
            .expect("move line");
        let crate::Renderability::Renderable(point) =
            point_at(&construction, "on_line").renderability()
        else {
            panic!("real affine point at angle {angle}");
        };
        assert!(
            (point.x.hypot(point.y) - 1.0).abs() < 1e-9,
            "locus point must stay on the unit circle at angle {angle}",
        );
        if let Some(previous) = previous {
            let previous: crate::RealAffinePoint = previous;
            assert!(
                previous.distance_to(point) < 0.05,
                "locus point jumped at angle {angle}: {previous:?} -> {point:?}",
            );
        }
        previous = Some(point);
    }
}

#[test]
fn point_on_locus_follows_a_line_whose_defining_point_crosses_a_seam() {
    let mut construction = Construction::new();
    for (name, x, y) in [("a", 2.0, 0.0), ("b", 0.0, 1.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("line"),
            first: label("a"),
            second: label("b"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_line"),
            locus: label("line"),
            parameter: LocusParameter::real(1.0),
        })
        .expect("point on line");
    let mut previous = None;
    for step in 0..=40 {
        let x = 2.0 - 4.0 * f64::from(step) / 40.0;
        construction
            .apply(GeoCommand::MovePoint {
                label: label("a"),
                point: ProjectivePoint::real_affine(x, 0.0),
            })
            .expect("move defining point");
        let crate::Renderability::Renderable(point) =
            point_at(&construction, "on_line").renderability()
        else {
            panic!("real affine point at x={x}");
        };
        if let Some(previous) = previous {
            let previous: crate::RealAffinePoint = previous;
            assert!(
                previous.distance_to(point) < 0.5,
                "locus point jumped at x={x}: {previous:?} -> {point:?}",
            );
        }
        previous = Some(point);
    }
}

#[test]
fn point_on_locus_accepts_circles_with_angle_parameters() {
    let mut construction = circle_with_point_on_locus();
    assert_real_angle_moves(&mut construction);
    assert_complex_angle_stays_on_circle(&mut construction);
}

fn circle_with_point_on_locus() -> Construction {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("center"),
            point: ProjectivePoint::real_affine(1.0, 2.0),
        })
        .expect("center");
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("center"),
            radius: 3.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_circle"),
            locus: label("circle"),
            parameter: LocusParameter::real(0.0),
        })
        .expect("point on circle");
    construction
}

fn assert_real_angle_moves(construction: &mut Construction) {
    assert_eq!(
        point_at(construction, "on_circle").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 4.0, y: 2.0 }),
    );
    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_circle"),
            parameter: LocusParameter::real(std::f64::consts::FRAC_PI_2),
        })
        .expect("move on circle");
    let crate::Renderability::Renderable(quarter) =
        point_at(construction, "on_circle").renderability()
    else {
        panic!("quarter turn should stay real");
    };
    assert!((quarter.x - 1.0).abs() < 1e-12 && (quarter.y - 5.0).abs() < 1e-12);
}

fn assert_complex_angle_stays_on_circle(construction: &mut Construction) {
    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_circle"),
            parameter: LocusParameter::complex(0.0, 0.5),
        })
        .expect("complex angle");
    let complex_point = point_at(construction, "on_circle");
    assert_eq!(complex_point.renderability(), crate::Renderability::NonReal);
    let Some(GeometricObject::Conic(conic)) = construction
        .evaluate()
        .expect("snapshot")
        .object(&label("circle"))
    else {
        panic!("circle conic");
    };
    assert!(
        conic.is_incident_with(complex_point),
        "complex angle must stay on the circle",
    );
}
