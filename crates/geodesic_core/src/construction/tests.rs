use crate::{
    Construction, GeoCommand, GeometricObject, Label, LocusParameter, ProjectiveLine,
    ProjectivePoint,
};

fn label(value: &str) -> Label {
    Label::parse(value).expect("test labels are valid")
}

#[test]
fn polygon_tracks_vertices_and_undo_without_creating_edges() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddFilledPolygon {
            label: label("P"),
            vertices: vec![label("A"), label("B"), label("C")],
        })
        .expect("polygon");
    assert_eq!(construction.definitions().count(), 4);
    let before = construction
        .evaluate()
        .expect("snapshot")
        .object(&label("P"))
        .expect("polygon");
    construction
        .apply(GeoCommand::MovePoint {
            label: label("C"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("move");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("P")).is_none());
    assert!(snapshot.undefined().any(|(name, error)| name == &label("P")
        && matches!(
            error,
            crate::EvaluationError::Polygon {
                source: crate::PolygonError::Degenerate,
                ..
            }
        )));
    construction.undo().expect("undo move");
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("P")),
        Some(before)
    );
    construction
        .apply(GeoCommand::Remove { label: label("A") })
        .expect("remove");
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("P"))
            .is_none()
    );
    construction.undo().expect("undo remove");
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("P"))
            .is_some()
    );
}

#[test]
fn polygon_translation_is_atomic_and_undoable() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddFilledPolygon {
            label: label("P"),
            vertices: vec![label("A"), label("B"), label("C")],
        })
        .expect("polygon");
    let before = construction.evaluate().expect("snapshot");
    construction
        .apply(GeoCommand::TranslateFilledPolygon {
            label: label("P"),
            dx: 2.0,
            dy: -1.0,
        })
        .expect("move polygon");
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("A")),
        Some(GeometricObject::Point(ProjectivePoint::real_affine(
            2.0, -1.0
        )))
    );
    construction.undo().expect("undo");
    assert_eq!(construction.evaluate().expect("snapshot"), before);
    let result = construction.apply(GeoCommand::TranslateFilledPolygon {
        label: label("P"),
        dx: f64::NAN,
        dy: 0.0,
    });
    assert!(matches!(
        result,
        Err(crate::CommandError::PolygonNotMovable { .. })
    ));
    assert_eq!(construction.evaluate().expect("snapshot"), before);
}

#[test]
fn translated_polygon_depends_on_source_without_mutating_it() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddFilledPolygon {
            label: label("P"),
            vertices: vec![label("A"), label("B"), label("C")],
        })
        .expect("polygon");
    construction
        .apply(GeoCommand::AddTranslatedPolygon {
            label: label("Q"),
            polygon: label("P"),
            dx: 2.0,
            dy: 3.0,
        })
        .expect("image");
    let snapshot = construction.evaluate().expect("snapshot");
    let Some(GeometricObject::FilledPolygon(image)) = snapshot.object(&label("Q")) else {
        panic!("image");
    };
    assert_eq!(
        image.vertices()[0],
        crate::RealAffinePoint { x: 2.0, y: 3.0 }
    );
    assert_eq!(
        snapshot.object(&label("A")),
        Some(GeometricObject::Point(ProjectivePoint::real_affine(
            0.0, 0.0
        )))
    );
    construction
        .apply(GeoCommand::MovePoint {
            label: label("A"),
            point: ProjectivePoint::real_affine(1.0, 1.0),
        })
        .expect("move");
    let Some(GeometricObject::FilledPolygon(image)) = construction
        .evaluate()
        .expect("snapshot")
        .object(&label("Q"))
    else {
        panic!("image");
    };
    assert_eq!(
        image.vertices()[0],
        crate::RealAffinePoint { x: 3.0, y: 4.0 }
    );
    construction.undo().expect("undo");
    assert_eq!(construction.evaluate().expect("snapshot"), snapshot);
    construction
        .apply(GeoCommand::Remove { label: label("P") })
        .expect("delete");
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("Q"))
            .is_none()
    );
}

#[test]
fn polygon_area_tracks_changes_and_recovers_from_degeneracy() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 4.0, 0.0), ("C", 0.0, 3.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddFilledPolygon {
            label: label("P"),
            vertices: vec![label("A"), label("B"), label("C")],
        })
        .expect("polygon");
    construction
        .apply(GeoCommand::AddPolygonArea {
            label: label("area"),
            polygon: label("P"),
        })
        .expect("area");
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("area")),
        Some(GeometricObject::Measurement(6.0))
    );
    construction
        .apply(GeoCommand::MovePoint {
            label: label("C"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("move");
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("area"))
            .is_none()
    );
    construction.undo().expect("undo");
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("area")),
        Some(GeometricObject::Measurement(6.0))
    );
}

#[test]
fn regular_polygon_recomputes_and_recovers_after_degenerate_side() {
    let mut construction = Construction::new();
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 2.0, 0.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddRegularPolygon {
            label: label("P"),
            first: label("A"),
            second: label("B"),
            sides: 4,
        })
        .expect("polygon");
    let original = construction.evaluate().expect("snapshot");
    construction
        .apply(GeoCommand::MovePoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("move");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("P")).is_none());
    assert!(snapshot.undefined().any(|(name, error)| name == &label("P")
        && matches!(
            error,
            crate::EvaluationError::Polygon {
                source: crate::PolygonError::Degenerate,
                ..
            }
        )));
    construction.undo().expect("undo");
    assert_eq!(construction.evaluate().expect("snapshot"), original);
    construction
        .apply(GeoCommand::Remove { label: label("A") })
        .expect("remove");
    assert!(
        construction
            .definitions()
            .all(|(name, _)| name != &label("P"))
    );
}

#[test]
fn regular_polygon_can_move_as_one_undo_unit() {
    let mut construction = Construction::new();
    for (name, x) in [("A", 0.0), ("B", 2.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, 0.0),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddRegularPolygon {
            label: label("P"),
            first: label("A"),
            second: label("B"),
            sides: 4,
        })
        .expect("polygon");
    let before = construction.evaluate().expect("snapshot");
    construction
        .apply(GeoCommand::TranslateFilledPolygon {
            label: label("P"),
            dx: 2.0,
            dy: 3.0,
        })
        .expect("translation");
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("A")),
        Some(GeometricObject::Point(ProjectivePoint::real_affine(
            2.0, 3.0
        )))
    );
    construction.undo().expect("undo");
    assert_eq!(construction.evaluate().expect("snapshot"), before);
}

#[test]
fn evaluates_a_line_and_intersection_from_dependencies() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("point_a"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("add point a");
    construction
        .apply(GeoCommand::AddPoint {
            label: label("point_b"),
            point: ProjectivePoint::real_affine(2.0, 2.0),
        })
        .expect("add point b");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("diagonal"),
            first: label("point_a"),
            second: label("point_b"),
        })
        .expect("add diagonal");
    construction
        .apply(GeoCommand::AddLine {
            label: label("horizontal"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-1.0).into())
                .expect("valid horizontal line"),
        })
        .expect("add horizontal line");
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("crossing"),
            first: label("diagonal"),
            second: label("horizontal"),
            branch: 1,
        })
        .expect("add intersection");
    let Some(GeometricObject::Point(crossing)) = construction
        .evaluate()
        .expect("construction is valid")
        .object(&label("crossing"))
    else {
        panic!("intersection should evaluate to a point");
    };
    assert_eq!(
        crossing.renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 1.0, y: 1.0 })
    );
}

#[test]
fn temporarily_degenerate_objects_are_undefined_and_recover() {
    let mut construction = Construction::new();
    for (name, x, y) in [("point_a", 0.0, 0.0), ("point_b", 1.0, 0.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("moving_line"),
            first: label("point_a"),
            second: label("point_b"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddLine {
            label: label("vertical"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), (-0.5).into()).expect("line"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("crossing"),
            first: label("moving_line"),
            second: label("vertical"),
            branch: 1,
        })
        .expect("intersection");

    construction
        .apply(GeoCommand::MovePoint {
            label: label("point_b"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("move");
    let snapshot = construction
        .evaluate()
        .expect("structurally valid snapshot");
    assert!(snapshot.object(&label("moving_line")).is_none());
    assert!(snapshot.object(&label("crossing")).is_none());
    assert_eq!(snapshot.undefined().count(), 2);

    construction
        .apply(GeoCommand::MovePoint {
            label: label("point_b"),
            point: ProjectivePoint::real_affine(1.0, 0.0),
        })
        .expect("move");
    let snapshot = construction.evaluate().expect("recovered snapshot");
    assert!(matches!(
        snapshot.object(&label("moving_line")),
        Some(GeometricObject::Line(_))
    ));
    assert!(matches!(
        snapshot.object(&label("crossing")),
        Some(GeometricObject::Point(_))
    ));
    assert_eq!(snapshot.undefined().count(), 0);
}

#[test]
fn rejects_duplicate_public_labels() {
    let mut construction = Construction::new();
    let command = GeoCommand::AddPoint {
        label: label("point_a"),
        point: ProjectivePoint::real_affine(0.0, 0.0),
    };
    construction
        .apply(command.clone())
        .expect("first label is free");
    assert!(matches!(
        construction.apply(command),
        Err(crate::CommandError::DuplicateLabel { .. })
    ));
}

#[test]
fn restores_commands_through_undo_and_redo() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("point_a"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("command");
    assert!(construction.can_undo());
    construction.undo().expect("undo");
    assert_eq!(
        construction
            .evaluate()
            .expect("empty construction")
            .iter()
            .count(),
        0
    );
    assert!(construction.can_redo());
    construction.redo().expect("redo");
    assert_eq!(
        construction
            .evaluate()
            .expect("restored point")
            .iter()
            .count(),
        1
    );
}

#[test]
fn moves_a_free_point_and_records_the_change() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("point_a"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("create");
    construction
        .apply(GeoCommand::MovePoint {
            label: label("point_a"),
            point: ProjectivePoint::real_affine(2.0, 3.0),
        })
        .expect("move");
    let point = point_at(&construction, "point_a");
    assert_eq!(
        point.renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 3.0 })
    );
    construction.undo().expect("undo move");
    assert_eq!(
        point_at(&construction, "point_a").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 0.0, y: 0.0 })
    );
}

#[test]
fn moves_a_free_line_and_records_the_change() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddLine {
            label: label("vertical"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), (-1.0).into())
                .expect("valid vertical line"),
        })
        .expect("create");
    construction
        .apply(GeoCommand::MoveLine {
            label: label("vertical"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), (-3.0).into())
                .expect("valid translated line"),
        })
        .expect("move");

    assert!(
        line_at(&construction, "vertical").is_incident_with(ProjectivePoint::real_affine(3.0, 0.0))
    );
    construction.undo().expect("undo move");
    assert!(
        line_at(&construction, "vertical").is_incident_with(ProjectivePoint::real_affine(1.0, 0.0))
    );
}

#[test]
fn evaluates_bounded_objects_and_affine_constructions() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("point_a", 0.0, 0.0),
        ("point_b", 4.0, 0.0),
        ("point_c", 2.0, 2.0),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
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
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(
        matches!(snapshot.object(&label("segment_ab")), Some(GeometricObject::Segment(segment)) if segment.start == crate::RealAffinePoint { x: 0.0, y: 0.0 } && segment.end == crate::RealAffinePoint { x: 4.0, y: 0.0 })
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
        point_at(&construction, "mid_ab").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 0.0 })
    );
    assert!(
        line_at(&construction, "perp_ab").is_incident_with(ProjectivePoint::real_affine(2.0, 10.0))
    );
    assert!(
        line_at(&construction, "angle").is_incident_with(ProjectivePoint::real_affine(2.0, 1.0))
    );
    construction.undo().expect("undo");
    assert!(
        construction
            .evaluate()
            .expect("evaluation")
            .object(&label("angle"))
            .is_none()
    );
}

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
        let crate::ConicRenderability::Renderable(circle_value) = circle.circle_renderability()
        else {
            panic!("real circle");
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
                "{name}: scaled incident point"
            );
            assert!(
                !circle.is_incident_with(point(10.0, 10.0)),
                "{name}: scaled non-incident point"
            );
        }
    }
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
fn supporting_lines_accept_segments_and_rays_but_intersections_respect_bounds() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("origin", 0.0, 0.0),
        ("right", 2.0, 0.0),
        ("above", 1.0, 2.0),
        ("far_left", -1.0, 1.0),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    for command in [
        GeoCommand::AddSegment {
            label: label("segment"),
            start: label("origin"),
            end: label("right"),
        },
        GeoCommand::AddRay {
            label: label("ray"),
            origin: label("origin"),
            through: label("above"),
        },
        GeoCommand::AddLineThrough {
            label: label("crosses_segment"),
            first: label("above"),
            second: label("far_left"),
        },
        GeoCommand::AddParallelThrough {
            label: label("parallel"),
            point: label("above"),
            line: label("segment"),
        },
        GeoCommand::AddPerpendicularThrough {
            label: label("perpendicular"),
            point: label("right"),
            line: label("ray"),
        },
        GeoCommand::AddIntersection {
            label: label("outside"),
            first: label("segment"),
            second: label("crosses_segment"),
            branch: 1,
        },
    ] {
        construction.apply(command).expect("construction");
    }
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(snapshot.object(&label("parallel")).is_some());
    assert!(snapshot.object(&label("perpendicular")).is_some());
    assert!(snapshot.object(&label("outside")).is_none());
    assert!(snapshot.undefined().any(|(undefined_label, error)| {
        undefined_label == &label("outside")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::IntersectionOutsideLocus,
                    ..
                }
            )
    }));
}

#[test]
fn two_line_angle_bisectors_share_undo_and_delete_as_a_group() {
    let mut construction = Construction::new();
    for (name, line) in [
        (
            "horizontal",
            ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
        ),
        (
            "vertical",
            ProjectiveLine::new(1.0.into(), 0.0.into(), 0.0.into()).expect("line"),
        ),
    ] {
        construction
            .apply(GeoCommand::AddLine {
                label: label(name),
                line,
            })
            .expect("line");
    }
    construction
        .apply(GeoCommand::AddLineAngleBisectors {
            first_label: label("bisector_sum"),
            second_label: label("bisector_difference"),
            first: label("horizontal"),
            second: label("vertical"),
        })
        .expect("bisectors");
    let snapshot = construction.evaluate().expect("evaluation");
    for label_name in ["bisector_sum", "bisector_difference"] {
        assert!(matches!(
            snapshot.object(&label(label_name)),
            Some(GeometricObject::Line(_))
        ));
    }
    construction
        .apply(GeoCommand::AddPoint {
            label: label("point_a"),
            point: ProjectivePoint::real_affine(1.0, 1.0),
        })
        .expect("point");
    construction
        .apply(GeoCommand::AddParallelThrough {
            label: label("dependent"),
            point: label("point_a"),
            line: label("bisector_sum"),
        })
        .expect("dependent");
    construction
        .apply(GeoCommand::Remove {
            label: label("bisector_difference"),
        })
        .expect("remove group");
    let snapshot = construction.evaluate().expect("evaluation");
    for label_name in ["bisector_sum", "bisector_difference", "dependent"] {
        assert!(snapshot.object(&label(label_name)).is_none());
    }
    construction.undo().expect("undo group removal");
    assert!(
        construction
            .evaluate()
            .expect("evaluation")
            .object(&label("dependent"))
            .is_some()
    );
}

#[test]
fn history_depth_tracks_commands_and_can_discard_redo() {
    let mut construction = Construction::new();
    assert_eq!(construction.undo_len(), 0);
    construction
        .apply(GeoCommand::AddPoint {
            label: label("point_a"),
            point: ProjectivePoint::real_affine(1.0, 2.0),
        })
        .expect("point");
    assert_eq!(construction.undo_len(), 1);
    construction.undo().expect("undo");
    assert_eq!(construction.undo_len(), 0);
    assert!(construction.can_redo());
    construction.discard_redo();
    assert!(!construction.can_redo());
}

#[test]
fn batch_commands_share_one_undo_unit() {
    let mut construction = Construction::new();
    construction
        .apply_batch([
            GeoCommand::AddPoint {
                label: label("first"),
                point: ProjectivePoint::real_affine(0.0, 0.0),
            },
            GeoCommand::AddPoint {
                label: label("second"),
                point: ProjectivePoint::real_affine(1.0, 1.0),
            },
        ])
        .expect("batch");
    assert_eq!(construction.definitions().count(), 2);
    assert_eq!(construction.undo_len(), 1);
    construction.undo().expect("undo batch");
    assert_eq!(construction.definitions().count(), 0);
    assert_eq!(construction.undo_len(), 0);
}

#[test]
fn a_failing_batch_rolls_back_every_command() {
    let mut construction = Construction::new();
    let error = construction
        .apply_batch([
            GeoCommand::AddPoint {
                label: label("kept"),
                point: ProjectivePoint::real_affine(0.0, 0.0),
            },
            GeoCommand::MovePoint {
                label: label("missing"),
                point: ProjectivePoint::real_affine(1.0, 1.0),
            },
        ])
        .expect_err("second command fails");
    assert!(matches!(error, crate::CommandError::UnknownLabel { .. }));
    assert_eq!(construction.definitions().count(), 0);
    assert_eq!(construction.undo_len(), 0);
}

#[test]
fn preview_evaluates_a_command_without_committing_it() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("A"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("point");
    let preview = construction
        .evaluate_preview(GeoCommand::MovePoint {
            label: label("A"),
            point: ProjectivePoint::real_affine(3.0, 4.0),
        })
        .expect("preview");
    assert_eq!(
        preview.object(&label("A")),
        Some(GeometricObject::Point(ProjectivePoint::real_affine(
            3.0, 4.0
        )))
    );
    assert_eq!(
        construction
            .evaluate()
            .expect("committed")
            .object(&label("A")),
        Some(GeometricObject::Point(ProjectivePoint::real_affine(
            0.0, 0.0
        )))
    );
    assert_eq!(construction.undo_len(), 1);
}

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
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 0.0 })
    );
    construction
        .apply(GeoCommand::MovePoint {
            label: label("b"),
            point: ProjectivePoint::real_affine(4.0, 0.0),
        })
        .expect("move parent");
    assert_eq!(
        point_at(&construction, "on_segment").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 4.0, y: 0.0 })
    );
    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_segment"),
            parameter: LocusParameter::real(0.25),
        })
        .expect("move constrained");
    assert_eq!(
        point_at(&construction, "on_segment").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 1.0, y: 0.0 })
    );
}

#[test]
fn point_on_locus_extends_lines_to_complex_parameters_only() {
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
    // The line is x = 0, so point_at maps parameter t to (0, t, 1).
    let point = point_at(&construction, "on_line");
    assert_eq!(
        point.coordinates()[1],
        num_complex::Complex64::new(0.0, 0.5)
    );
    assert_eq!(point.renderability(), crate::Renderability::NonReal);
    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_line"),
            parameter: LocusParameter::complex(1.0, 0.25),
        })
        .expect("move constrained");
    assert_eq!(
        point_at(&construction, "on_line").coordinates()[1],
        num_complex::Complex64::new(1.0, 0.25)
    );
    assert!(
        construction
            .apply(GeoCommand::MovePointOnLocus {
                label: label("on_line"),
                parameter: LocusParameter::complex(f64::NAN, 0.0),
            })
            .is_err()
    );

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
        crate::RealAffinePoint { x: 2.0, y: -1.0 }
    );
    construction
        .apply(GeoCommand::MoveLine {
            label: label("line"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), (-1.0).into()).expect("line"),
        })
        .expect("move line");
    assert_eq!(
        position(&construction),
        crate::RealAffinePoint { x: 1.0, y: -1.0 }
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
            "locus point must stay on the unit circle at angle {angle}"
        );
        if let Some(previous) = previous {
            let previous: crate::RealAffinePoint = previous;
            assert!(
                previous.distance_to(point) < 0.05,
                "locus point jumped at angle {angle}: {previous:?} -> {point:?}"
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
                "locus point jumped at x={x}: {previous:?} -> {point:?}"
            );
        }
        previous = Some(point);
    }
}

#[test]
fn point_on_locus_accepts_circles_with_angle_parameters() {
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
    assert_eq!(
        point_at(&construction, "on_circle").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 4.0, y: 2.0 })
    );
    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_circle"),
            parameter: LocusParameter::real(std::f64::consts::FRAC_PI_2),
        })
        .expect("move on circle");
    let crate::Renderability::Renderable(quarter) =
        point_at(&construction, "on_circle").renderability()
    else {
        panic!("quarter turn should stay real");
    };
    assert!((quarter.x - 1.0).abs() < 1e-12 && (quarter.y - 5.0).abs() < 1e-12);

    construction
        .apply(GeoCommand::MovePointOnLocus {
            label: label("on_circle"),
            parameter: LocusParameter::complex(0.0, 0.5),
        })
        .expect("complex angle");
    let complex_point = point_at(&construction, "on_circle");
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
        "complex angle must stay on the circle"
    );
}

#[test]
fn line_and_circle_intersections_fill_every_branch() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "rim", 2.0, 0.0);
    add_circle(&mut construction, "circle", "center", "rim");
    construction
        .apply(GeoCommand::AddLine {
            label: label("axis"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
        })
        .expect("line");
    assert_eq!(
        construction.intersection_branch_limit(&label("axis"), &label("circle")),
        Ok(2)
    );
    construction
        .apply(GeoCommand::AddIntersections {
            labels: vec![label("left"), label("right")],
            first: label("axis"),
            second: label("circle"),
        })
        .expect("intersections");
    let mut xs = [
        point_at(&construction, "left"),
        point_at(&construction, "right"),
    ]
    .map(|point| match point.renderability() {
        crate::Renderability::Renderable(point) => point.x,
        other => panic!("expected a renderable point, got {other:?}"),
    });
    xs.sort_by(f64::total_cmp);
    assert!((xs[0] + 2.0).abs() < 1e-9);
    assert!((xs[1] - 2.0).abs() < 1e-9);
    construction.undo().expect("undo");
    assert!(
        construction
            .definitions()
            .all(|(existing, _)| existing != &label("left") && existing != &label("right")),
        "both branches share one undo unit"
    );
}

#[test]
fn tangent_intersection_leaves_the_duplicate_branch_undefined() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "rim", 2.0, 0.0);
    add_circle(&mut construction, "circle", "center", "rim");
    construction
        .apply(GeoCommand::AddLine {
            label: label("tangent"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-2.0).into()).expect("line"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddIntersections {
            labels: vec![label("touch"), label("duplicate")],
            first: label("tangent"),
            second: label("circle"),
        })
        .expect("intersections");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(matches!(
        snapshot.object(&label("touch")),
        Some(GeometricObject::Point(_))
    ));
    assert!(snapshot.object(&label("duplicate")).is_none());
    assert!(snapshot.undefined().any(|(undefined, error)| {
        undefined == &label("duplicate")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::IntersectionBranchMissing,
                    ..
                }
            )
    }));

    construction
        .apply(GeoCommand::MoveLine {
            label: label("tangent"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
        })
        .expect("move");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(matches!(
        snapshot.object(&label("duplicate")),
        Some(GeometricObject::Point(_))
    ));
}

#[test]
fn two_circles_intersect_in_two_branches() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center_a", 0.0, 0.0);
    add_point(&mut construction, "rim_a", 2.0, 0.0);
    add_point(&mut construction, "center_b", 2.0, 0.0);
    add_point(&mut construction, "rim_b", 4.0, 0.0);
    add_circle(&mut construction, "circle_a", "center_a", "rim_a");
    add_circle(&mut construction, "circle_b", "center_b", "rim_b");
    construction
        .apply(GeoCommand::AddIntersections {
            labels: vec![label("upper"), label("lower")],
            first: label("circle_a"),
            second: label("circle_b"),
        })
        .expect("intersections");
    let mut ys = [
        point_at(&construction, "upper"),
        point_at(&construction, "lower"),
    ]
    .map(|point| match point.renderability() {
        crate::Renderability::Renderable(point) => {
            assert!((point.x - 1.0).abs() < 1e-9);
            point.y
        }
        other => panic!("expected a renderable point, got {other:?}"),
    });
    ys.sort_by(f64::total_cmp);
    assert!((ys[0] + 3.0_f64.sqrt()).abs() < 1e-9);
    assert!((ys[1] - 3.0_f64.sqrt()).abs() < 1e-9);
}

#[test]
fn bounded_loci_keep_branch_numbers_when_one_point_is_outside() {
    let mut construction = Construction::new();
    add_point(&mut construction, "origin", 0.0, 0.0);
    add_point(&mut construction, "right", 3.0, 0.0);
    add_point(&mut construction, "rim", 2.0, 0.0);
    construction
        .apply(GeoCommand::AddSegment {
            label: label("segment"),
            start: label("origin"),
            end: label("right"),
        })
        .expect("segment");
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label("circle"),
            center: label("origin"),
            point: label("rim"),
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddIntersections {
            labels: vec![label("outside"), label("inside")],
            first: label("segment"),
            second: label("circle"),
        })
        .expect("intersections");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("outside")).is_none());
    assert!(snapshot.undefined().any(|(undefined, error)| {
        undefined == &label("outside")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::IntersectionOutsideLocus,
                    ..
                }
            )
    }));
    assert!(matches!(
        snapshot.object(&label("inside")),
        Some(GeometricObject::Point(_))
    ));
    assert_eq!(
        construction
            .intersection_candidates(&label("segment"), &label("circle"))
            .expect("candidates"),
        vec![(2, point_at(&construction, "inside"))]
    );
}

#[test]
fn non_real_line_circle_intersections_stay_in_the_snapshot() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "rim", 2.0, 0.0);
    add_circle(&mut construction, "circle", "center", "rim");
    construction
        .apply(GeoCommand::AddLine {
            label: label("missing"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-3.0).into()).expect("line"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddIntersections {
            labels: vec![label("first"), label("second")],
            first: label("missing"),
            second: label("circle"),
        })
        .expect("intersections");
    for name in ["first", "second"] {
        assert_eq!(
            point_at(&construction, name).renderability(),
            crate::Renderability::NonReal,
            "complex intersections remain available to algebra and scripts"
        );
    }
}

#[test]
fn intersection_branches_are_validated_against_the_pair_kind() {
    let mut construction = Construction::new();
    for (name, x) in [("horizontal", 0.0), ("vertical", 1.0)] {
        construction
            .apply(GeoCommand::AddLine {
                label: label(name),
                line: if name == "horizontal" {
                    ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line")
                } else {
                    ProjectiveLine::new(1.0.into(), 0.0.into(), (-x).into()).expect("line")
                },
            })
            .expect("line");
    }
    for branch in [0, 2] {
        assert!(matches!(
            construction.apply(GeoCommand::AddIntersection {
                label: label("bad"),
                first: label("horizontal"),
                second: label("vertical"),
                branch,
            }),
            Err(crate::CommandError::InvalidIntersectionBranch { .. })
        ));
    }
    assert!(matches!(
        construction.apply(GeoCommand::AddIntersections {
            labels: vec![label("one"), label("two")],
            first: label("horizontal"),
            second: label("vertical"),
        }),
        Err(crate::CommandError::InvalidIntersectionLabels { .. })
    ));
}

fn add_point(construction: &mut Construction, name: &str, x: f64, y: f64) {
    construction
        .apply(GeoCommand::AddPoint {
            label: label(name),
            point: ProjectivePoint::real_affine(x, y),
        })
        .expect("point");
}

fn add_circle(construction: &mut Construction, name: &str, center: &str, through: &str) {
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label(name),
            center: label(center),
            point: label(through),
        })
        .expect("circle");
}

fn point_at(construction: &Construction, name: &str) -> ProjectivePoint {
    let Some(GeometricObject::Point(point)) = construction
        .evaluate()
        .expect("evaluation")
        .object(&label(name))
    else {
        panic!("point");
    };
    point
}

fn line_at(construction: &Construction, name: &str) -> ProjectiveLine {
    let Some(GeometricObject::Line(line)) = construction
        .evaluate()
        .expect("evaluation")
        .object(&label(name))
    else {
        panic!("line");
    };
    line
}
