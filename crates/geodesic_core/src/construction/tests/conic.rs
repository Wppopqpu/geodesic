use super::*;

#[test]
fn constructs_circles_with_complex_projective_invariants() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("center", 1.0, 2.0),
        ("point", 4.0, 2.0),
        ("third", 1.0, 5.0),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label("circle_by_center"),
            center: label("center"),
            point: label("point"),
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddCircleThreePoints {
            label: label("circle_by_three"),
            first: label("center"),
            second: label("point"),
            third: label("third"),
        })
        .expect("circle");
    let snapshot = construction.evaluate().expect("evaluation");
    for circle_label in ["circle_by_center", "circle_by_three"] {
        let Some(GeometricObject::Conic(circle)) = snapshot.object(&label(circle_label)) else {
            panic!("circle");
        };
        let crate::ConicRenderability::Renderable(crate::AffineConic::Circle(circle_value)) =
            circle.circle_renderability()
        else {
            panic!("real circle: {:?}", circle.renderability());
        };
        let expected_radius = if circle_label == "circle_by_center" {
            3.0
        } else {
            4.5_f64.sqrt()
        };
        assert!((circle_value.radius - expected_radius).abs() < 1e-8);
        assert!(circle.is_incident_with(ProjectivePoint::real_affine(4.0, 2.0)));
    }
}

#[test]
fn circle_construction_and_incidence_are_invariant_under_point_scaling() {
    use num_complex::Complex64;

    for scale in [Complex64::new(1e-12, 2e-12), Complex64::new(1e12, -2e12)] {
        let point = |x: f64, y: f64| {
            ProjectivePoint::new(scale * x, scale * y, scale).expect("scaled point")
        };
        let mut construction = Construction::new();
        for (name, x, y) in [("o", 0.0, 0.0), ("a", 2.0, 0.0), ("b", 0.0, 2.0)] {
            construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: point(x, y),
                })
                .expect("point");
        }
        construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: label("circle"),
                center: label("o"),
                point: label("a"),
            })
            .expect("circle");
        construction
            .apply(GeoCommand::AddCircleThreePoints {
                label: label("three"),
                first: label("o"),
                second: label("a"),
                third: label("b"),
            })
            .expect("circle");
        let snapshot = construction.evaluate().expect("evaluation");
        for name in ["circle", "three"] {
            let Some(GeometricObject::Conic(circle)) = snapshot.object(&label(name)) else {
                panic!("{name} undefined for {scale}");
            };
            assert!(
                circle.is_incident_with(point(2.0, 0.0)),
                "{name}: scaled incident point",
            );
            assert!(
                !circle.is_incident_with(point(10.0, 10.0)),
                "{name}: scaled non-incident point",
            );
        }
    }
}

#[test]
fn diameter_circles_keep_a_complex_center_and_both_ends_incident() {
    use num_complex::Complex64;

    let first = ProjectivePoint::new(
        Complex64::new(1.0, 1.0),
        Complex64::new(2.0, -1.0),
        Complex64::new(1.0, 0.0),
    )
    .expect("first");
    let second = ProjectivePoint::new(
        Complex64::new(3.0, -1.0),
        Complex64::new(4.0, 2.0),
        Complex64::new(1.0, 0.0),
    )
    .expect("second");
    let mut construction = Construction::new();
    for (name, point) in [("first", first), ("second", second)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point,
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircleDiameter {
            label: label("diameter"),
            first: label("first"),
            second: label("second"),
        })
        .expect("circle");
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Conic(circle)) = snapshot.object(&label("diameter")) else {
        panic!("diameter circle");
    };
    let expected_center = ProjectivePoint::new(
        Complex64::new(2.0, 0.0),
        Complex64::new(3.0, 0.5),
        Complex64::new(1.0, 0.0),
    )
    .expect("expected center");
    assert!(
        circle
            .center()
            .expect("center")
            .is_equivalent_to(expected_center),
        "complex midpoint must be exact",
    );
    assert!(circle.is_incident_with(first));
    assert!(circle.is_incident_with(second));
}

#[test]
fn diameter_circles_with_coincident_ends_are_undefined() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("A"),
            point: ProjectivePoint::real_affine(1.0, 2.0),
        })
        .expect("point");
    construction
        .apply(GeoCommand::AddCircleDiameter {
            label: label("degenerate"),
            first: label("A"),
            second: label("A"),
        })
        .expect("definition remains structurally valid");
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(snapshot.object(&label("degenerate")).is_none());
    assert!(snapshot.undefined().any(|(name, error)| {
        name == &label("degenerate")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::DegenerateConic,
                    ..
                }
            )
    }));
}

#[test]
fn circular_arcs_reject_mismatched_radii_and_persist_valid_objects() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("o", 0.0, 0.0),
        ("a", 2.0, 0.0),
        ("b", 0.0, 2.0),
        ("bad", 0.0, 3.0),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircularArc {
            label: label("arc"),
            center: label("o"),
            start: label("a"),
            end: label("b"),
        })
        .expect("arc");
    construction
        .apply(GeoCommand::AddCircularArc {
            label: label("invalid_arc"),
            center: label("o"),
            start: label("a"),
            end: label("bad"),
        })
        .expect("definition remains structurally valid");
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(matches!(
        snapshot.object(&label("arc")),
        Some(GeometricObject::CircularArc(_))
    ));
    assert!(snapshot.undefined().any(|(name, error)| {
        name == &label("invalid_arc")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::InvalidCircularArc,
                    ..
                }
            )
    }));
}

#[test]
fn points_on_a_non_circle_conic_follow_the_locus() {
    let mut construction = Construction::new();
    for (name, x, y) in [("f1", -1.0, 0.0), ("f2", 1.0, 0.0), ("through", 0.0, 2.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddEllipseFociPoint {
            label: label("ellipse"),
            first_focus: label("f1"),
            second_focus: label("f2"),
            point: label("through"),
        })
        .expect("ellipse");
    for (name, parameter) in [("p0", 0.0), ("p1", 1.0), ("p2", -2.5)] {
        construction
            .apply(GeoCommand::AddPointOnLocus {
                label: label(name),
                locus: label("ellipse"),
                parameter: LocusParameter::real(parameter),
            })
            .expect("point on ellipse");
    }
    let snapshot = construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Conic(ellipse)) = snapshot.object(&label("ellipse")) else {
        panic!("ellipse");
    };
    for name in ["p0", "p1", "p2"] {
        let Some(GeometricObject::Point(point)) = snapshot.object(&label(name)) else {
            panic!("{name}");
        };
        assert!(ellipse.is_incident_with(point), "{name}");
    }
}

#[test]
fn conic_center_stands_in_point_positions() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 2.0, 0.0);
    add_circle(&mut construction, "c", "o", "a");
    construction
        .apply(GeoCommand::AddConicCenter {
            label: label("center"),
            conic: label("c"),
        })
        .expect("center");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("l"),
            first: label("center"),
            second: label("a"),
        })
        .expect("line through the center");
    let center = point_at(&construction, "center");
    assert!(center.is_equivalent_to(ProjectivePoint::real_affine(0.0, 0.0)));
    assert!(line_at(&construction, "l").is_incident_with(center));
}

#[test]
fn prepared_locus_parameterization_matches_point_at_locus_parameter() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 2.0, 0.0);
    add_circle(&mut construction, "c", "o", "a");
    add_point(&mut construction, "f1", -1.0, 0.0);
    add_point(&mut construction, "f2", 1.0, 0.0);
    add_point(&mut construction, "p", 0.0, 2.0);
    construction
        .apply(GeoCommand::AddEllipseFociPoint {
            label: label("e"),
            first_focus: label("f1"),
            second_focus: label("f2"),
            point: label("p"),
        })
        .expect("ellipse");
    let snapshot = construction.evaluate().expect("snapshot");
    for name in ["c", "e"] {
        let Some(GeometricObject::Conic(conic)) = snapshot.object(&label(name)) else {
            panic!("{name}");
        };
        let prepared = conic.locus_parameterization().expect("parameterization");
        for value in [-2.0, -0.5, 0.0, 0.5, 2.0] {
            let parameter = LocusParameter::real(value);
            let expected = conic.point_at_locus_parameter(parameter).expect("point");
            let actual = prepared.point(parameter.value()).expect("prepared point");
            assert!(actual.is_equivalent_to(expected), "{name} at {value}");
        }
    }
}

#[test]
fn open_conic_branches_span_the_view() {
    let view = crate::AffineView {
        center: crate::RealAffinePoint { x: 0.0, y: 0.0 },
        half_width: 100.0,
        half_height: 100.0,
    };
    let shapes = [
        crate::AffineConic::Parabola(crate::AffineParabola {
            vertex: crate::RealAffinePoint { x: 0.0, y: 0.0 },
            focal_length: 0.1,
            rotation: 0.0,
        }),
        crate::AffineConic::Hyperbola(crate::AffineHyperbola {
            center: crate::RealAffinePoint { x: 0.0, y: 0.0 },
            semi_transverse: 0.1,
            semi_conjugate: 0.1,
            rotation: 0.0,
        }),
    ];
    for shape in shapes {
        let polylines = shape.polylines(view);
        assert!(!polylines.is_empty(), "{shape:?}");
        for polyline in polylines {
            for point in [
                polyline.first().expect("start"),
                polyline.last().expect("end"),
            ] {
                assert!(
                    point.x.abs() >= view.half_width - 1e-9
                        || point.y.abs() >= view.half_height - 1e-9,
                    "{shape:?} ends inside the view at {point:?}",
                );
            }
        }
    }
    // A huge branch whose vertex is far from the view still reaches it.
    let far = crate::AffineConic::Hyperbola(crate::AffineHyperbola {
        center: crate::RealAffinePoint { x: 1000.0, y: 0.0 },
        semi_transverse: 1000.0,
        semi_conjugate: 1.0,
        rotation: 0.0,
    });
    let min_x = far
        .sample_points(view)
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    assert!(
        min_x <= -view.half_width,
        "the far branch must reach the left view edge, got {min_x}",
    );
}
