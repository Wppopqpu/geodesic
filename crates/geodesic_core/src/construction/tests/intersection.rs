use super::*;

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
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 1.0, y: 1.0 }),
    );
}

#[test]
fn temporarily_degenerate_objects_are_undefined_and_recover() {
    let mut construction = construction_with_movable_intersection();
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

fn construction_with_movable_intersection() -> Construction {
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
}

#[test]
fn supporting_lines_accept_segments_and_rays_but_intersections_respect_bounds() {
    let mut construction = Construction::new();
    add_bounded_loci(&mut construction);
    assert_bounded_locus_intersections(&construction);
}

fn add_bounded_loci(construction: &mut Construction) {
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
}

fn assert_bounded_locus_intersections(construction: &Construction) {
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
        Ok(2),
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
        "both branches share one undo unit",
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
fn bounded_loci_order_contained_branches_before_outside_points() {
    let mut construction = bounded_segment_and_circle();
    let inside = ProjectivePoint::real_affine(2.0, 0.0);
    let outside = ProjectivePoint::real_affine(-2.0, 0.0);
    let candidates = construction
        .intersection_candidates(&label("segment"), &label("circle"))
        .expect("candidates");
    assert_eq!(candidates.len(), 2, "{candidates:?}");
    assert_eq!(candidates[0].0, 1);
    assert!(candidates[0].1.is_equivalent_to(inside), "{candidates:?}");
    assert_eq!(candidates[1].0, 2);
    assert!(candidates[1].1.is_equivalent_to(outside), "{candidates:?}");

    add_intersection_branch(&mut construction, "first", 1);
    assert!(point_at(&construction, "first").is_equivalent_to(inside));

    add_intersection_branch(&mut construction, "second", 2);
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("second")).is_none());
    assert!(snapshot.undefined().any(|(undefined, error)| {
        undefined == &label("second")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::IntersectionOutsideLocus,
                    ..
                }
            )
    }));
}

fn bounded_segment_and_circle() -> Construction {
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
}

fn add_intersection_branch(construction: &mut Construction, name: &str, branch: u32) {
    construction
        .apply(GeoCommand::AddIntersection {
            label: label(name),
            first: label("segment"),
            second: label("circle"),
            branch,
        })
        .expect("intersection");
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
            "complex intersections remain available to algebra and scripts",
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
