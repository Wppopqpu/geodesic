use super::*;

#[test]
fn etc_extraversions_are_dynamic_excenters() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        add_point(&mut construction, name, x, y);
    }
    for (name, mode, x, y) in [
        ("I", crate::Extraversion::Central, 1.0, 1.0),
        ("Ia", crate::Extraversion::A, 6.0, 6.0),
        ("Ib", crate::Extraversion::B, -2.0, 2.0),
        ("Ic", crate::Extraversion::C, 3.0, -3.0),
    ] {
        construction
            .apply(GeoCommand::AddEtcCenterExtraversion {
                label: label(name),
                id: 1,
                first: label("A"),
                second: label("B"),
                third: label("C"),
                mode,
            })
            .expect("center");
        let point = crate::real_affine_point(point_at(&construction, name)).expect("point");
        assert!(
            (point.x - x).abs() < 1e-10 && (point.y - y).abs() < 1e-10,
            "{name}: {point:?}",
        );
    }
    move_etc_vertex(&mut construction, 0.0, 6.0);
    let moved = point_at(&construction, "Ia");
    move_etc_vertex(&mut construction, 2.0, 0.0);
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("Ia"))
            .is_none(),
    );
    construction.undo().expect("undo");
    assert!(point_at(&construction, "Ia").is_equivalent_to(moved));
    construction.redo().expect("redo");
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("Ia"))
            .is_none(),
    );
    move_etc_vertex(&mut construction, 0.0, 3.0);
    let point = crate::real_affine_point(point_at(&construction, "Ia")).expect("recovered");
    assert!((point.x - 6.0).abs() < 1e-10 && (point.y - 6.0).abs() < 1e-10);
}

#[test]
fn etc_center_tracks_vertices_and_recovers_from_degeneracy() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddEtcCenter {
            label: label("I"),
            id: 1,
            first: label("A"),
            second: label("B"),
            third: label("C"),
        })
        .expect("incenter");
    let position = |construction: &Construction| {
        crate::real_affine_point(point_at(construction, "I")).expect("affine center")
    };
    let first = position(&construction);
    assert!((first.x - 1.0).abs() < 1e-10 && (first.y - 1.0).abs() < 1e-10);
    move_etc_vertex(&mut construction, 0.0, 6.0);
    let moved = position(&construction);
    let expected = 24.0 / (52.0_f64.sqrt() + 10.0);
    assert!((moved.x - expected).abs() < 1e-10 && (moved.y - expected).abs() < 1e-10);
    move_etc_vertex(&mut construction, 2.0, 0.0);
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("I")).is_none());
    assert!(snapshot.undefined().any(|(name, error)| name == &label("I")
        && matches!(error, crate::EvaluationError::EtcCenter { .. })));
    construction.undo().expect("undo move");
    assert_eq!(position(&construction), moved);
    construction.redo().expect("redo move");
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("I"))
            .is_none(),
    );
    move_etc_vertex(&mut construction, 0.0, 3.0);
    assert_eq!(position(&construction), first);
}

fn move_etc_vertex(construction: &mut Construction, x: f64, y: f64) {
    construction
        .apply(GeoCommand::MovePoint {
            label: label("C"),
            point: ProjectivePoint::real_affine(x, y),
        })
        .expect("move vertex");
}

#[test]
fn etc_center_rejects_unknown_ids_and_incomplete_formulas() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        add_point(&mut construction, name, x, y);
    }
    for id in [0, u32::MAX] {
        assert!(
            matches!(
                construction.apply(GeoCommand::AddEtcCenter {
                    label: label("I"),
                    id,
                    first: label("A"),
                    second: label("B"),
                    third: label("C"),
                }),
                Err(crate::CommandError::InvalidEtcCenter { .. })
            ),
            "id {id}",
        );
    }
    assert!(matches!(
        construction.apply(GeoCommand::AddEtcCenter {
            label: label("I"),
            id: 1,
            first: label("missing"),
            second: label("B"),
            third: label("C"),
        }),
        Err(crate::CommandError::UnknownLabel { .. })
    ));
}

#[test]
fn etc_center_formula_singularity_is_recoverable() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 4.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddEtcCenter {
            label: label("X"),
            id: 101,
            first: label("A"),
            second: label("B"),
            third: label("C"),
        })
        .expect("singular definition");
    construction
        .apply(GeoCommand::AddEtcCenterExtraversion {
            label: label("Xa"),
            id: 101,
            first: label("A"),
            second: label("B"),
            third: label("C"),
            mode: crate::Extraversion::A,
        })
        .expect("singular extraversion definition");
    for name in ["X", "Xa"] {
        assert!(
            construction
                .evaluate()
                .expect("snapshot")
                .object(&label(name))
                .is_none(),
            "{name}",
        );
    }
    construction
        .apply(GeoCommand::MovePoint {
            label: label("C"),
            point: ProjectivePoint::real_affine(0.0, 3.0),
        })
        .expect("move");
    for name in ["X", "Xa"] {
        assert!(
            construction
                .evaluate()
                .expect("snapshot")
                .object(&label(name))
                .is_some(),
            "{name}",
        );
    }
}

#[test]
fn etc_center_expands_cyclic_archive_formula() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddEtcCenter {
            label: label("X"),
            id: 100,
            first: label("A"),
            second: label("B"),
            third: label("C"),
        })
        .expect("cyclic center");
    let point = crate::real_affine_point(point_at(&construction, "X")).expect("point");
    assert!((point.x - 2.0).abs() < 1e-10 && (point.y + 1.0).abs() < 1e-10);
}

#[test]
fn evaluates_bounded_objects_and_affine_constructions() {
    let mut construction = bounded_construction();
    assert_bounded_objects(&construction);
    construction.undo().expect("undo");
    assert!(
        construction
            .evaluate()
            .expect("evaluation")
            .object(&label("angle"))
            .is_none(),
    );
}

fn bounded_construction() -> Construction {
    let mut construction = Construction::new();
    add_point(&mut construction, "point_a", 0.0, 0.0);
    add_point(&mut construction, "point_b", 4.0, 0.0);
    add_point(&mut construction, "point_c", 2.0, 2.0);
    for command in [
        GeoCommand::AddSegment {
            label: label("segment_ab"),
            start: label("point_a"),
            end: label("point_b"),
        },
        GeoCommand::AddRay {
            label: label("ray_ab"),
            origin: label("point_a"),
            through: label("point_b"),
        },
        GeoCommand::AddVector {
            label: label("vector_ac"),
            start: label("point_a"),
            end: label("point_c"),
        },
        GeoCommand::AddMidpoint {
            label: label("mid_ab"),
            first: label("point_a"),
            second: label("point_b"),
        },
        GeoCommand::AddPerpendicularBisector {
            label: label("perp_ab"),
            first: label("point_a"),
            second: label("point_b"),
        },
        GeoCommand::AddAngleBisector {
            label: label("angle"),
            first: label("point_a"),
            vertex: label("point_c"),
            second: label("point_b"),
        },
    ] {
        construction.apply(command).expect("construction");
    }
    construction
}

fn assert_bounded_objects(construction: &Construction) {
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(
        matches!(snapshot.object(&label("segment_ab")), Some(GeometricObject::Segment(segment)) if segment.start == crate::RealAffinePoint { x: 0.0, y: 0.0 } && segment.end == crate::RealAffinePoint { x: 4.0, y: 0.0 }),
    );
    assert!(matches!(
        snapshot.object(&label("ray_ab")),
        Some(GeometricObject::Ray(_))
    ));
    assert!(matches!(
        snapshot.object(&label("vector_ac")),
        Some(GeometricObject::Vector(_))
    ));
    assert_eq!(
        point_at(construction, "mid_ab").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 0.0 }),
    );
    assert!(
        line_at(construction, "perp_ab").is_incident_with(ProjectivePoint::real_affine(2.0, 10.0)),
    );
    assert!(
        line_at(construction, "angle").is_incident_with(ProjectivePoint::real_affine(2.0, 1.0)),
    );
}

#[test]
fn perpendicular_feet_project_onto_supporting_lines() {
    let construction = perpendicular_foot_construction();
    let snapshot = construction.evaluate().expect("evaluation");
    for (name, expected) in [
        ("foot_line", (1.0, 0.0)),
        ("foot_segment", (1.0, 0.0)),
        // The foot of a point beyond a segment is its projection on the
        // supporting line, not clamped to the segment.
        ("foot_beyond_segment", (6.0, 0.0)),
        ("foot_ray", (6.0, 0.0)),
    ] {
        let Some(GeometricObject::Point(point)) = snapshot.object(&label(name)) else {
            panic!("{name}");
        };
        assert!(
            point.is_equivalent_to(ProjectivePoint::real_affine(expected.0, expected.1)),
            "{name}: {point:?}",
        );
    }
}

fn perpendicular_foot_construction() -> Construction {
    let mut construction = Construction::new();
    add_point(&mut construction, "point_a", 0.0, 0.0);
    add_point(&mut construction, "point_b", 4.0, 0.0);
    add_point(&mut construction, "above", 1.0, 3.0);
    add_point(&mut construction, "beyond", 6.0, 3.0);
    for command in [
        GeoCommand::AddLineThrough {
            label: label("line_ab"),
            first: label("point_a"),
            second: label("point_b"),
        },
        GeoCommand::AddSegment {
            label: label("segment_ab"),
            start: label("point_a"),
            end: label("point_b"),
        },
        GeoCommand::AddRay {
            label: label("ray_ab"),
            origin: label("point_a"),
            through: label("point_b"),
        },
        GeoCommand::AddPerpendicularFoot {
            label: label("foot_line"),
            point: label("above"),
            line: label("line_ab"),
        },
        GeoCommand::AddPerpendicularFoot {
            label: label("foot_segment"),
            point: label("above"),
            line: label("segment_ab"),
        },
        GeoCommand::AddPerpendicularFoot {
            label: label("foot_beyond_segment"),
            point: label("beyond"),
            line: label("segment_ab"),
        },
        GeoCommand::AddPerpendicularFoot {
            label: label("foot_ray"),
            point: label("beyond"),
            line: label("ray_ab"),
        },
    ] {
        construction.apply(command).expect("construction");
    }
    construction
}

#[test]
fn rejects_non_real_points_for_bounded_constructions() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("complex_point"),
            point: ProjectivePoint::new(
                num_complex::Complex64::new(1.0, 1.0),
                0.0.into(),
                1.0.into(),
            )
            .expect("point"),
        })
        .expect("point");
    construction
        .apply(GeoCommand::AddPoint {
            label: label("real_point"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("point");
    assert!(matches!(
        construction.apply(GeoCommand::AddSegment {
            label: label("invalid_segment"),
            start: label("complex_point"),
            end: label("real_point"),
        }),
        Err(crate::CommandError::NotRealAffinePoint { .. })
    ));
}

#[test]
fn triangle_centers_combine_homogeneous_barycentric_weights() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 6.0, 0.0), ("C", 0.0, 6.0)] {
        add_point(&mut construction, name, x, y);
    }
    for (name, weights) in [("centroid", [1.0, 1.0, 1.0]), ("weighted", [1.0, 2.0, 3.0])] {
        construction
            .apply(GeoCommand::AddTriangleCenter {
                label: label(name),
                first: label("A"),
                second: label("B"),
                third: label("C"),
                weights,
            })
            .expect("triangle center");
    }
    assert_eq!(
        point_at(&construction, "centroid").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 2.0 }),
    );
    // The weights are homogeneous: 1:2:3 divides by the weight sum 6.
    assert_eq!(
        point_at(&construction, "weighted").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 3.0 }),
    );
}

#[test]
fn triangle_center_allows_collinear_vertices_and_a_zero_weight_sum() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 2.0, 0.0), ("C", 4.0, 0.0)] {
        add_point(&mut construction, name, x, y);
    }
    for (name, weights) in [
        ("collinear", [1.0, 1.0, 1.0]),
        ("at_infinity", [1.0, 1.0, -2.0]),
    ] {
        construction
            .apply(GeoCommand::AddTriangleCenter {
                label: label(name),
                first: label("A"),
                second: label("B"),
                third: label("C"),
                weights,
            })
            .expect("triangle center");
    }
    assert_eq!(
        point_at(&construction, "collinear").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 0.0 }),
    );
    // A zero weight sum stays a homogeneous point instead of being divided.
    assert_eq!(
        point_at(&construction, "at_infinity").renderability(),
        crate::Renderability::AtInfinity,
    );
}

#[test]
fn triangle_center_near_degenerate_weights_stay_projective() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 6.0, 0.0), ("C", 0.0, 6.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddTriangleCenter {
            label: label("near_infinity"),
            first: label("A"),
            second: label("B"),
            third: label("C"),
            weights: [1.0, 1.0, -2.0 + 1e-12],
        })
        .expect("triangle center");
    assert_eq!(
        point_at(&construction, "near_infinity").renderability(),
        crate::Renderability::NumericallyUncertain,
    );
}

#[test]
fn triangle_center_rejects_infinite_vertices_and_reports_zero_weights_undefined() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 2.0, 0.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddPoint {
            label: label("at_infinity"),
            point: ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("point"),
        })
        .expect("point");
    assert!(matches!(
        construction.apply(GeoCommand::AddTriangleCenter {
            label: label("invalid"),
            first: label("A"),
            second: label("B"),
            third: label("at_infinity"),
            weights: [1.0, 1.0, 1.0],
        }),
        Err(crate::CommandError::NotRealAffinePoint { .. })
    ));
    assert!(matches!(
        construction.apply(GeoCommand::AddTriangleCenter {
            label: label("non_finite"),
            first: label("A"),
            second: label("B"),
            third: label("B"),
            weights: [f64::NAN, 1.0, 1.0],
        }),
        Err(crate::CommandError::WrongObjectKind { .. })
    ));

    construction
        .apply(GeoCommand::AddTriangleCenter {
            label: label("zero"),
            first: label("A"),
            second: label("B"),
            third: label("B"),
            weights: [0.0, 0.0, 0.0],
        })
        .expect("definition");
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(snapshot.object(&label("zero")).is_none());
    assert!(
        snapshot
            .undefined()
            .any(|(undefined, _)| undefined == &label("zero")),
    );
}
