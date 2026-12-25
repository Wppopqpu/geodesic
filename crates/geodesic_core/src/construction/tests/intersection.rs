use super::*;

fn add_circle_pair(construction: &mut Construction) {
    for (name, center) in [("c", "A"), ("d", "B")] {
        construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label(name),
                center: label(center),
                radius: 2.0,
            })
            .expect("circle");
    }
}

fn circle_and_axis() -> (Construction, Vec<(u32, ProjectivePoint)>) {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("center"),
            radius: 2.0,
        })
        .expect("circle");
    add_point(&mut construction, "left", -1.0, 0.0);
    add_point(&mut construction, "right", 1.0, 0.0);
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("axis"),
            first: label("left"),
            second: label("right"),
        })
        .expect("axis");
    let branches = construction
        .intersection_candidates(&label("axis"), &label("circle"))
        .expect("branches");
    (construction, branches)
}

fn half_turn_preview(construction: &Construction, point: &str) -> Construction {
    let mut previous = None;
    for step in 1..=36 {
        let angle = f64::from(step) * std::f64::consts::PI / 36.0;
        previous = Some(
            construction
                .preview_construction(
                    GeoCommand::MovePoint {
                        label: label(point),
                        point: ProjectivePoint::real_affine(angle.cos(), angle.sin()),
                    },
                    previous.as_ref(),
                )
                .expect("preview"),
        );
    }
    previous.expect("preview")
}

#[test]
fn million_unit_line_circle_roots_and_exclusions_stay_distinct() {
    let mut construction = Construction::new();
    add_point(&mut construction, "O", 1e6, 0.0);
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("c"),
            center: label("O"),
            radius: 2.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddLine {
            label: label("l"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
        })
        .expect("line");
    for (name, branch) in [("X", 1), ("Y", 2)] {
        construction
            .apply(GeoCommand::AddIntersection {
                label: label(name),
                first: label("l"),
                second: label("c"),
                branch,
            })
            .expect("intersection");
    }
    for (name, excluded) in [("RX", "X"), ("RY", "Y")] {
        construction
            .apply(GeoCommand::AddRemainingIntersection {
                label: label(name),
                first: label("l"),
                second: label("c"),
                excluded: vec![label(excluded)],
                index: 1,
            })
            .expect("remaining intersection");
    }
    let x = point_at(&construction, "X");
    let y = point_at(&construction, "Y");
    let affine_x = |point: ProjectivePoint| {
        let [x, _, z] = point.coordinates();
        (x / z).re
    };
    assert!(!x.is_equivalent_to(y), "distinct roots were merged");
    let mut values = [affine_x(x), affine_x(y)];
    values.sort_by(f64::total_cmp);
    assert!((values[0] - 999_998.0).abs() < 1e-6);
    assert!((values[1] - 1_000_002.0).abs() < 1e-6);
    assert!((affine_x(point_at(&construction, "RX")) - affine_x(y)).abs() < 1e-6);
    assert!((affine_x(point_at(&construction, "RY")) - affine_x(x)).abs() < 1e-6);
}

#[test]
fn million_unit_tangency_keeps_both_coincident_occurrences() {
    let mut construction = Construction::new();
    add_point(&mut construction, "O", 1e6, 0.0);
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("c"),
            center: label("O"),
            radius: 2.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddLine {
            label: label("l"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-2.0).into()).expect("tangent"),
        })
        .expect("line");
    for (name, branch) in [("X", 1), ("Y", 2)] {
        construction
            .apply(GeoCommand::AddIntersection {
                label: label(name),
                first: label("l"),
                second: label("c"),
                branch,
            })
            .expect("intersection");
    }
    let x = point_at(&construction, "X");
    let y = point_at(&construction, "Y");
    assert!(x.is_equivalent_to(y));
    let remaining = construction
        .remaining_intersection_candidates(&label("l"), &label("c"), &[label("X")])
        .expect("one root remains");
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].1.is_equivalent_to(x));
    let remaining = construction
        .remaining_intersection_candidates(&label("l"), &label("c"), &[label("X"), label("Y")])
        .expect("both occurrences excluded");
    assert_eq!(remaining, Vec::new());
    let close = ProjectivePoint::real_affine(1e6 + 1e-4, 2.0);
    assert!(!x.is_equivalent_to(close));
}

#[test]
fn remaining_exclusion_matches_the_nearest_finite_occurrence_without_incidence() {
    let (mut construction, branches) = circle_and_axis();
    add_point(&mut construction, "near_left", -1.9, 0.0);
    let remaining = construction
        .remaining_intersection_candidates(&label("axis"), &label("circle"), &[label("near_left")])
        .expect("near exclusion");
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].1.is_equivalent_to(branches[1].1));
}

#[test]
fn remaining_exclusions_consume_nearest_occurrences_in_sequence() {
    let (mut construction, branches) = circle_and_axis();
    add_point(&mut construction, "near_left", -1.9, 0.0);
    add_point(&mut construction, "near_right", 1.9, 0.0);
    let remaining = construction
        .remaining_intersection_candidates(
            &label("axis"),
            &label("circle"),
            &[label("near_left"), label("near_right")],
        )
        .expect("sequential exclusions");
    assert_eq!(remaining.len(), 0);
    assert_ne!(branches[0].1, branches[1].1);
}

#[test]
fn remaining_near_exclusions_consume_tangent_occurrences_one_at_a_time() {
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
    add_point(&mut construction, "near", 0.0, 2.1);
    let remaining = construction
        .remaining_intersection_candidates(
            &label("tangent"),
            &label("circle"),
            &[label("near"), label("near")],
        )
        .expect("both tangent occurrences");
    assert_eq!(remaining.len(), 0);
}

#[test]
fn remaining_equal_distance_exclusion_uses_stable_view_order() {
    let (mut construction, branches) = circle_and_axis();
    add_point(&mut construction, "middle", 0.0, 0.0);
    let remaining = construction
        .remaining_intersection_candidates(&label("axis"), &label("circle"), &[label("middle")])
        .expect("tie exclusion");
    assert_eq!(remaining.len(), 1);
    assert!(
        remaining[0].1.is_equivalent_to(branches[1].1),
        "remaining occurrence must follow stable view order: {remaining:?}",
    );
}

#[test]
fn remaining_complex_and_infinite_candidates_use_projective_distance() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "through", 2.0, 0.0);
    add_circle(&mut construction, "circle", "center", "through");
    let complex = ProjectivePoint::new(
        crate::ComplexCoordinate::new(1.0, 1.0),
        0.0.into(),
        1.0.into(),
    )
    .expect("complex point");
    construction
        .apply(GeoCommand::AddPoint {
            label: label("complex"),
            point: complex,
        })
        .expect("complex point");
    let remaining = construction
        .remaining_intersection_candidates(
            &label("circle"),
            &label(crate::LINE_AT_INFINITY),
            &[label("complex")],
        )
        .expect("complex exclusion");
    assert_eq!(remaining.len(), 1);
}

fn distant_circle_and_ellipse(center: ProjectivePoint) -> Construction {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("O", 0.0, 0.0),
        ("F1", -1.0, 0.0),
        ("F2", 1.0, 0.0),
        ("P", 0.0, 2.0),
    ] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddPoint {
            label: label("A"),
            point: center,
        })
        .expect("center");
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("c"),
            center: label("A"),
            radius: 2.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddEllipseFociPoint {
            label: label("e0"),
            first_focus: label("F1"),
            second_focus: label("F2"),
            point: label("P"),
        })
        .expect("ellipse");
    construction
        .apply(GeoCommand::AddTransformed {
            label: label("e"),
            object: label("e0"),
            transform: crate::TransformDefinition::Translate {
                from: label("O"),
                to: label("A"),
            },
        })
        .expect("translated ellipse");
    construction
}

fn assert_distant_ellipse_incidence(snapshot: &crate::GeometrySnapshot, point: ProjectivePoint) {
    for locus in ["c", "e"] {
        assert!(
            snapshot
                .object(&label(locus))
                .expect("locus")
                .is_incident_with(point),
            "{point:?} is not on {locus}",
        );
    }
}

fn assert_distant_ellipse_candidates(
    snapshot: &crate::GeometrySnapshot,
    result: Result<Vec<(u32, ProjectivePoint)>, crate::EvaluationError>,
) {
    let roots = match result {
        Err(crate::EvaluationError::Projective {
            source: crate::ProjectiveError::UnreliableConicIntersection,
            ..
        }) => return,
        Ok(roots) => roots,
        Err(error) => panic!("unexpected error {error:?}"),
    };
    assert!(!roots.is_empty(), "missing intersections");
    for (_, point) in roots {
        assert_distant_ellipse_incidence(snapshot, point);
        let [x, y, z] = point.coordinates();
        if z.norm() > 0.0 {
            let x = x / z - 1e9;
            let y = y / z;
            let residual = x * x / 5.0 + y * y / 4.0 - 1.0;
            assert!(residual.norm() < 1e-6, "{point:?}");
        }
    }
}

#[test]
fn distant_circle_and_translated_ellipse_never_return_unrelated_roots() {
    let mut construction = distant_circle_and_ellipse(ProjectivePoint::real_affine(1e9, 0.0));
    add_point(&mut construction, "E", 1e9, 2.0);
    for (name, first, second) in [("X", "c", "e"), ("Y", "e", "c")] {
        construction
            .apply(GeoCommand::AddIntersection {
                label: label(name),
                first: label(first),
                second: label(second),
                branch: 1,
            })
            .expect("intersection");
    }
    let snapshot = construction.evaluate().expect("snapshot");
    for name in ["X", "Y"] {
        if let Some(GeometricObject::Point(point)) = snapshot.object(&label(name)) {
            assert_distant_ellipse_incidence(&snapshot, point);
        } else {
            assert!(
                snapshot.undefined().any(|(object, error)| {
                    object == &label(name)
                        && matches!(
                            error,
                            crate::EvaluationError::Projective {
                                source: crate::ProjectiveError::UnreliableConicIntersection,
                                ..
                            }
                        )
                }),
                "{name}: {:?}",
                snapshot.undefined().collect::<Vec<_>>(),
            );
        }
    }
    for (first, second) in [("c", "e"), ("e", "c")] {
        for result in [
            construction.intersection_candidates(&label(first), &label(second)),
            construction.remaining_intersection_candidates(
                &label(first),
                &label(second),
                &[label("E")],
            ),
        ] {
            assert_distant_ellipse_candidates(&snapshot, result);
        }
    }
}

#[test]
fn complex_translation_of_distant_circle_and_ellipse_fails_closed() {
    let center = ProjectivePoint::new(
        crate::ComplexCoordinate::new(1e9, 1.0),
        0.0.into(),
        1.0.into(),
    )
    .expect("complex center");
    let construction = distant_circle_and_ellipse(center);
    for (first, second) in [("c", "e"), ("e", "c")] {
        assert!(matches!(
            construction.intersection_candidates(&label(first), &label(second)),
            Err(crate::EvaluationError::Projective {
                source: crate::ProjectiveError::UnreliableConicIntersection,
                ..
            })
        ));
    }
}

#[test]
fn well_conditioned_circle_and_ellipse_still_return_four_real_roots() {
    let mut construction = Construction::new();
    let focus = 8.0_f64.sqrt();
    for (name, x, y) in [
        ("O", 0.0, 0.0),
        ("F1", -focus, 0.0),
        ("F2", focus, 0.0),
        ("P", 0.0, 1.0),
    ] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("c"),
            center: label("O"),
            radius: 2.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddEllipseFociPoint {
            label: label("e"),
            first_focus: label("F1"),
            second_focus: label("F2"),
            point: label("P"),
        })
        .expect("ellipse");
    for (first, second) in [("c", "e"), ("e", "c")] {
        let roots = construction
            .intersection_candidates(&label(first), &label(second))
            .expect("intersections");
        assert_eq!(roots.len(), 4, "{first}/{second}: {roots:?}");
        for (_, point) in roots {
            let [x, y, z] = point.coordinates();
            let x = x / z;
            let y = y / z;
            assert!((x.re.abs() - (27.0_f64 / 8.0).sqrt()).abs() < 1e-6);
            assert!((y.re.abs() - (5.0_f64 / 8.0).sqrt()).abs() < 1e-6);
            assert!(x.im.abs() < 1e-6 && y.im.abs() < 1e-6);
        }
    }
}

#[test]
fn distant_line_and_unit_circle_keep_both_complex_intersection_branches() {
    let mut construction = Construction::new();
    add_point(&mut construction, "O", 0.0, 0.0);
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("O"),
            radius: 1.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddLine {
            label: label("line"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-20_000.0).into()).expect("line"),
        })
        .expect("add line");
    for (name, branch) in [("X", 1), ("Y", 2)] {
        construction
            .apply(GeoCommand::AddIntersection {
                label: label(name),
                first: label("line"),
                second: label("circle"),
                branch,
            })
            .expect("intersection");
    }
    assert_distant_complex_roots(&construction);
}

fn assert_distant_complex_roots(construction: &Construction) {
    let snapshot = construction.evaluate().expect("snapshot");
    let first = point_at(construction, "X");
    let second = point_at(construction, "Y");
    let expected = (20_000.0_f64.powi(2) - 1.0).sqrt();
    for point in [first, second] {
        let [x, y, z] = point.coordinates();
        assert!(z.norm() > 0.0, "intersection must be finite");
        assert_eq!(point.renderability(), crate::Renderability::NonReal);
        assert!(((y / z).re - 20_000.0).abs() < 1e-8);
        assert!((x / z).re.abs() < 1e-8);
        assert!(((x / z).im.abs() - expected).abs() < 1e-8);
        for locus in ["line", "circle"] {
            assert!(
                snapshot
                    .object(&label(locus))
                    .expect("locus")
                    .is_incident_with(point),
                "{locus} must contain {point:?}",
            );
        }
    }
    assert!(
        (first.coordinates()[0] / first.coordinates()[2]).im
            * (second.coordinates()[0] / second.coordinates()[2]).im
            < 0.0,
    );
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
fn tangent_intersection_has_two_coincident_branches() {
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
    let Some(GeometricObject::Point(touch)) = snapshot.object(&label("touch")) else {
        panic!("missing tangent");
    };
    let Some(GeometricObject::Point(duplicate)) = snapshot.object(&label("duplicate")) else {
        panic!("missing repeated tangent");
    };
    assert!(touch.is_equivalent_to(duplicate));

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
fn translated_circle_branches_do_not_swap_on_small_center_motion() {
    for (first, second) in [("c", "d"), ("d", "c")] {
        let mut construction = Construction::new();
        add_point(&mut construction, "A", 10_000.0, 0.0);
        add_point(&mut construction, "B", 10_000.0, 2.0);
        for (name, center) in [("c", "A"), ("d", "B")] {
            construction
                .apply(GeoCommand::AddCircleCenterRadius {
                    label: label(name),
                    center: label(center),
                    radius: 2.0,
                })
                .expect("circle");
        }
        construction
            .apply(GeoCommand::AddIntersections {
                labels: vec![label("X"), label("Y")],
                first: label(first),
                second: label(second),
            })
            .expect("intersections");
        let position = |construction: &Construction, name: &str| {
            let [x, y, z] = point_at(construction, name).coordinates();
            ((x / z).re, (y / z).re)
        };
        let before = [position(&construction, "X"), position(&construction, "Y")];
        construction
            .apply(GeoCommand::MovePoint {
                label: label("B"),
                point: ProjectivePoint::real_affine(9_999.996_093_75, 1.999_996_900_558_471_7),
            })
            .expect("move");
        for (index, name) in ["X", "Y"].into_iter().enumerate() {
            let after = position(&construction, name);
            assert!(
                (before[index].0 - after.0).hypot(before[index].1 - after.1) < 0.01,
                "{first}/{second} {name}: {:?} -> {after:?}",
                before[index],
            );
        }
    }
}

#[test]
fn circle_branches_survive_tangency_and_become_complex() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", 3.9, 0.0);
    for (name, center) in [("c", "A"), ("d", "B")] {
        construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label(name),
                center: label(center),
                radius: 2.0,
            })
            .expect("circle");
    }
    construction
        .apply(GeoCommand::AddIntersections {
            labels: vec![label("X"), label("Y")],
            first: label("c"),
            second: label("d"),
        })
        .expect("intersections");
    for name in ["X", "Y"] {
        assert!(matches!(
            point_at(&construction, name).renderability(),
            crate::Renderability::Renderable(_)
        ));
    }
    construction
        .apply(GeoCommand::MovePoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(4.0, 0.0),
        })
        .expect("tangent");
    assert!(point_at(&construction, "X").is_equivalent_to(point_at(&construction, "Y")));
    construction
        .apply(GeoCommand::MovePoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(4.1, 0.0),
        })
        .expect("separated");
    for name in ["X", "Y"] {
        assert_eq!(
            point_at(&construction, name).renderability(),
            crate::Renderability::NonReal,
        );
    }
    construction.undo().expect("undo");
    assert!(point_at(&construction, "X").is_equivalent_to(point_at(&construction, "Y")));
}

#[test]
fn ordinary_and_remaining_branches_recover_after_real_complex_round_trip() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", 3.9, 0.0);
    add_circle_pair(&mut construction);
    for (name, first, second, branch) in [("X", "c", "d", 1), ("Y", "d", "c", 2)] {
        construction
            .apply(GeoCommand::AddIntersection {
                label: label(name),
                first: label(first),
                second: label(second),
                branch,
            })
            .expect("ordinary");
    }
    for (name, index) in [("R", 1), ("S", 2)] {
        construction
            .apply(GeoCommand::AddRemainingIntersection {
                label: label(name),
                first: label("c"),
                second: label("d"),
                excluded: vec![
                    label(crate::CIRCULAR_POINT_I),
                    label(crate::CIRCULAR_POINT_J),
                ],
                index,
            })
            .expect("remaining");
    }
    let names = ["X", "Y", "R", "S"];
    let before = names.map(|name| point_at(&construction, name));
    for distance in [4.0, 4.1, 4.0, 3.9] {
        construction
            .apply(GeoCommand::MovePoint {
                label: label("B"),
                point: ProjectivePoint::real_affine(distance, 0.0),
            })
            .expect("move");
    }
    for (name, expected) in names.into_iter().zip(before) {
        let point = point_at(&construction, name);
        assert!(
            point.is_equivalent_to(expected),
            "{name}: {expected:?} -> {point:?}",
        );
    }
}

#[test]
fn shared_circle_roots_reselect_when_excluded_point_switches_branches() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", 2.0, 0.0);
    add_point(&mut construction, "E", 1.0, 3.0_f64.sqrt());
    add_circle_pair(&mut construction);
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("X"),
            first: label("c"),
            second: label("d"),
            branch: 1,
        })
        .expect("ordinary");
    for (name, first, second) in [("R", "c", "d"), ("S", "d", "c")] {
        construction
            .apply(GeoCommand::AddRemainingIntersection {
                label: label(name),
                first: label(first),
                second: label(second),
                excluded: vec![
                    label("E"),
                    label(crate::CIRCULAR_POINT_I),
                    label(crate::CIRCULAR_POINT_J),
                ],
                index: 1,
            })
            .expect("remaining");
    }
    let x_before = point_at(&construction, "X");
    let lower = ProjectivePoint::real_affine(1.0, -3.0_f64.sqrt());
    for name in ["R", "S"] {
        assert!(point_at(&construction, name).is_equivalent_to(lower));
    }
    construction
        .apply(GeoCommand::MovePoint {
            label: label("E"),
            point: lower,
        })
        .expect("switch exclusion");
    let upper = ProjectivePoint::real_affine(1.0, 3.0_f64.sqrt());
    for name in ["R", "S"] {
        assert!(point_at(&construction, name).is_equivalent_to(upper));
    }
    assert!(point_at(&construction, "X").is_equivalent_to(x_before));
}

#[test]
fn circle_branch_recovers_after_coincident_circles() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", 2.0, 0.0);
    for (name, center) in [("c", "A"), ("d", "B")] {
        construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label(name),
                center: label(center),
                radius: 2.0,
            })
            .expect("circle");
    }
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("X"),
            first: label("c"),
            second: label("d"),
            branch: 1,
        })
        .expect("intersection");
    let before = point_at(&construction, "X");
    construction
        .apply(GeoCommand::MovePoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("coincident");
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("X"))
            .is_none(),
    );
    construction
        .apply(GeoCommand::MovePoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(2.0, 0.0),
        })
        .expect("separate");
    assert!(point_at(&construction, "X").is_equivalent_to(before));
}

fn circle_intersection_side(construction: &Construction, name: &str, degrees: f64) -> f64 {
    let crate::Renderability::Renderable(point) = point_at(construction, name).renderability()
    else {
        panic!("expected a finite real intersection");
    };
    let angle = degrees.to_radians();
    let (x, y) = (2.0 * angle.cos(), 2.0 * angle.sin());
    x * point.y - y * point.x
}

#[test]
fn circle_intersection_branch_stays_on_same_side_while_centers_move() {
    let mut construction = Construction::new();
    let center = |degrees: f64| {
        let angle = degrees.to_radians();
        (2.0 * angle.cos(), 2.0 * angle.sin())
    };
    let (x, y) = center(14.0);
    add_point(&mut construction, "center_a", 0.0, 0.0);
    add_point(&mut construction, "center_b", x, y);
    for (circle, center) in [("circle_a", "center_a"), ("circle_b", "center_b")] {
        construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label(circle),
                center: label(center),
                radius: 2.0,
            })
            .expect("circle");
    }
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("crossing"),
            first: label("circle_a"),
            second: label("circle_b"),
            branch: 1,
        })
        .expect("intersection");
    let before = circle_intersection_side(&construction, "crossing", 14.0);
    let (x, y) = center(16.0);
    construction
        .apply(GeoCommand::MovePoint {
            label: label("center_b"),
            point: ProjectivePoint::real_affine(x, y),
        })
        .expect("move");
    let after = circle_intersection_side(&construction, "crossing", 16.0);
    assert!(
        before * after > 0.0,
        "intersection changed sides: {before} and {after}",
    );
}

#[test]
fn far_circle_branch_stays_on_same_side_while_centers_move() {
    let mut construction = Construction::new();
    let center = |degrees: f64| {
        let angle = degrees.to_radians();
        (1e9 + 2.0 * angle.cos(), 2.0 * angle.sin())
    };
    let (x, y) = center(14.0);
    add_point(&mut construction, "A", 1e9, 0.0);
    add_point(&mut construction, "B", x, y);
    for (name, center) in [("c", "A"), ("d", "B")] {
        construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label(name),
                center: label(center),
                radius: 2.0,
            })
            .expect("circle");
    }
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("X"),
            first: label("c"),
            second: label("d"),
            branch: 1,
        })
        .expect("intersection");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(
        snapshot.object(&label("X")).is_some(),
        "undefined: {:?}",
        snapshot.undefined().collect::<Vec<_>>(),
    );
    let side = |construction: &Construction, degrees| {
        let [x, y, z] = point_at(construction, "X").coordinates();
        let (center_x, center_y) = center(degrees);
        (center_x - 1e9) * (y / z).re - center_y * ((x / z).re - 1e9)
    };
    let before = side(&construction, 14.0);
    let (x, y) = center(16.0);
    construction
        .apply(GeoCommand::MovePoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(x, y),
        })
        .expect("move");
    let after = side(&construction, 16.0);
    assert!(
        before * after > 0.0,
        "branch switched sides: {before}, {after}",
    );
}

#[test]
fn far_circle_intersections_remain_distinct_and_excludable() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 1e9, 0.0);
    add_point(&mut construction, "B", 1e9 + 2.0, 0.0);
    add_circle_pair(&mut construction);
    for (name, branch) in [("E", 1), ("F", 2)] {
        construction
            .apply(GeoCommand::AddIntersection {
                label: label(name),
                first: label("c"),
                second: label("d"),
                branch,
            })
            .expect("intersection");
    }
    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("R"),
            first: label("c"),
            second: label("d"),
            excluded: vec![
                label("E"),
                label(crate::CIRCULAR_POINT_I),
                label(crate::CIRCULAR_POINT_J),
            ],
            index: 1,
        })
        .expect("remaining intersection");
    let first = point_at(&construction, "E");
    let second = point_at(&construction, "F");
    let remaining = point_at(&construction, "R");
    assert!(
        !first.is_equivalent_to(second),
        "distinct roots were merged",
    );
    assert!(remaining.is_equivalent_to(second));
    let affine_y = |point: ProjectivePoint| {
        let [_, y, z] = point.coordinates();
        (y / z).re
    };
    assert!((affine_y(first).abs() - 3.0_f64.sqrt()).abs() < 1e-6);
    assert!((affine_y(second).abs() - 3.0_f64.sqrt()).abs() < 1e-6);
    assert!(affine_y(first) * affine_y(second) < 0.0);
    assert!((affine_y(remaining) - affine_y(second)).abs() < 1e-6);
}

#[test]
fn translated_circle_pairs_at_both_scales_have_two_incident_real_roots() {
    for base in [1e6, 1e9] {
        let mut construction = Construction::new();
        add_point(&mut construction, "A", base, 0.0);
        add_point(&mut construction, "B", base + 2.0, 0.0);
        for (name, center) in [("c", "A"), ("d", "B")] {
            construction
                .apply(GeoCommand::AddCircleCenterRadius {
                    label: label(name),
                    center: label(center),
                    radius: 2.0,
                })
                .expect("circle");
        }
        let snapshot = construction.evaluate().expect("snapshot");
        let roots = construction
            .intersection_candidates(&label("c"), &label("d"))
            .expect("intersections");
        assert_eq!(roots.len(), 4, "base {base}");
        for (_, point) in roots.iter().take(2) {
            let [x, y, z] = point.coordinates();
            assert!(z.norm() > 0.0, "base {base}");
            assert!(((x / z).re - (base + 1.0)).abs() < 1e-5);
            assert!(((y / z).re.abs() - 3.0_f64.sqrt()).abs() < 1e-6);
            for name in ["c", "d"] {
                assert!(
                    snapshot
                        .object(&label(name))
                        .expect("circle")
                        .is_incident_with(*point),
                );
            }
        }
        assert!(!roots[0].1.is_equivalent_to(roots[1].1), "base {base}");
        assert!(
            roots
                .iter()
                .skip(2)
                .all(|(_, point)| point.coordinates()[2].norm() == 0.0),
        );
    }
}

#[test]
fn remaining_circle_intersection_follows_a_continuous_known_intersection() {
    let mut construction = Construction::new();
    let center = |degrees: f64| {
        let angle = degrees.to_radians();
        (2.0 * angle.cos(), 2.0 * angle.sin())
    };
    let (x, y) = center(14.0);
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", x, y);
    add_circle_pair(&mut construction);
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("E"),
            first: label("c"),
            second: label("d"),
            branch: 1,
        })
        .expect("known intersection");
    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("R"),
            first: label("c"),
            second: label("d"),
            excluded: vec![label("E")],
            index: 1,
        })
        .expect("remaining intersection");
    let (known_before, remaining_before) = (
        circle_intersection_side(&construction, "E", 14.0),
        circle_intersection_side(&construction, "R", 14.0),
    );
    let (x, y) = center(16.0);
    construction
        .apply(GeoCommand::MovePoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(x, y),
        })
        .expect("move");
    let (known_after, remaining_after) = (
        circle_intersection_side(&construction, "E", 16.0),
        circle_intersection_side(&construction, "R", 16.0),
    );
    assert!(known_before * known_after > 0.0);
    assert!(remaining_before * remaining_after > 0.0);
    assert!(known_after * remaining_after < 0.0);
}

#[test]
fn preview_path_commit_and_history_keep_the_same_intersection() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "direction", 1.0, 0.0);
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("center"),
            radius: 2.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("line"),
            first: label("center"),
            second: label("direction"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("intersection"),
            first: label("line"),
            second: label("circle"),
            branch: 1,
        })
        .expect("intersection");
    let initial = point_at(&construction, "intersection");
    let preview = half_turn_preview(&construction, "direction");
    let preview_point = point_at(&preview, "intersection");
    assert!(
        !preview_point.is_equivalent_to(initial),
        "the line has rotated through half a turn",
    );
    construction
        .apply_with_preview(
            GeoCommand::MovePoint {
                label: label("direction"),
                point: ProjectivePoint::real_affine(-1.0, 0.0),
            },
            &preview,
        )
        .expect("commit");
    assert!(point_at(&construction, "intersection").is_equivalent_to(preview_point));
    construction.undo().expect("undo");
    assert!(point_at(&construction, "intersection").is_equivalent_to(initial));
    construction.redo().expect("redo");
    assert!(point_at(&construction, "intersection").is_equivalent_to(preview_point));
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

#[test]
fn records_remaining_intersection_outside_a_segment() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", 2.0, 0.0);
    add_point(&mut construction, "E", 1.0, 0.0);
    construction
        .apply(GeoCommand::AddSegment {
            label: label("segment"),
            start: label("A"),
            end: label("B"),
        })
        .expect("segment");
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("A"),
            radius: 1.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("X"),
            first: label("segment"),
            second: label("circle"),
            excluded: vec![label("E")],
            index: 1,
        })
        .expect("remaining");
    assert!(point_at(&construction, "X").is_equivalent_to(ProjectivePoint::real_affine(-1.0, 0.0)));
}

#[test]
fn remaining_intersection_can_use_the_supporting_line_outside_a_ray() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", 2.0, 0.0);
    add_point(&mut construction, "E", 1.0, 0.0);
    construction
        .apply(GeoCommand::AddRay {
            label: label("ray"),
            origin: label("A"),
            through: label("B"),
        })
        .expect("ray");
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("A"),
            radius: 1.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("X"),
            first: label("ray"),
            second: label("circle"),
            excluded: vec![label("E")],
            index: 1,
        })
        .expect("remaining");
    assert!(point_at(&construction, "X").is_equivalent_to(ProjectivePoint::real_affine(-1.0, 0.0)));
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
