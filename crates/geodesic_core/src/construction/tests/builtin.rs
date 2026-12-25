use crate::{
    CIRCULAR_POINT_I, CIRCULAR_POINT_J, CommandError, Construction, EvaluationError, GeoCommand,
    GeometricObject, LINE_AT_INFINITY, ProjectiveError, ProjectiveLine, ProjectivePoint,
    Renderability,
};

use super::{add_circle, add_point, label, line_at, point_at};

#[test]
fn builtins_exist_without_commands_and_are_immutable() {
    let mut construction = Construction::new();
    assert_eq!(construction.definitions().count(), 0);

    let circular_i = point_at(&construction, CIRCULAR_POINT_I);
    let circular_j = point_at(&construction, CIRCULAR_POINT_J);
    assert!(!circular_i.is_equivalent_to(circular_j));
    assert!(matches!(circular_i.renderability(), Renderability::NonReal));
    assert!(matches!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label(LINE_AT_INFINITY)),
        Some(GeometricObject::Line(_))
    ));

    for command in [
        GeoCommand::AddPoint {
            label: label(CIRCULAR_POINT_I),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        },
        GeoCommand::MovePoint {
            label: label(CIRCULAR_POINT_I),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        },
        GeoCommand::Remove {
            label: label(LINE_AT_INFINITY),
        },
    ] {
        assert!(matches!(
            construction.apply(command),
            Err(CommandError::ReservedLabel { .. })
        ));
    }
    assert_eq!(construction.definitions().count(), 0);
}

#[test]
fn a_circle_meets_the_line_at_infinity_in_the_circular_points() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "through", 2.0, 0.0);
    add_circle(&mut construction, "circle", "center", "through");

    let candidates = construction
        .intersection_candidates(&label("circle"), &label(LINE_AT_INFINITY))
        .expect("candidates");
    assert_eq!(candidates.len(), 2);
    let circular_i = point_at(&construction, CIRCULAR_POINT_I);
    let circular_j = point_at(&construction, CIRCULAR_POINT_J);
    assert!(
        candidates
            .iter()
            .any(|(_, point)| point.is_equivalent_to(circular_i)),
    );
    assert!(
        candidates
            .iter()
            .any(|(_, point)| point.is_equivalent_to(circular_j)),
    );
}

#[test]
fn directed_objects_stand_for_their_point_at_infinity() {
    let mut construction = Construction::new();
    add_point(&mut construction, "origin", 0.0, 0.0);
    add_point(&mut construction, "through", 2.0, 0.0);
    add_point(&mut construction, "other", 0.0, 3.0);
    add_line_through(&mut construction, "horizontal", "origin", "through");
    add_line_through(&mut construction, "parallel", "other", "horizontal");
    assert!(
        line_at(&construction, "parallel").is_incident_with(ProjectivePoint::real_affine(5.0, 3.0)),
    );

    construction
        .apply(GeoCommand::AddSegment {
            label: label("segment"),
            start: label("origin"),
            end: label("through"),
        })
        .expect("segment");
    add_line_through(&mut construction, "parallel_segment", "other", "segment");
    assert!(
        line_at(&construction, "parallel_segment")
            .is_incident_with(ProjectivePoint::real_affine(-4.0, 3.0)),
    );

    assert_rejected_segment(&mut construction);
    assert_undefined_line(&mut construction);
}

fn add_line_through(construction: &mut Construction, name: &str, first: &str, second: &str) {
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label(name),
            first: label(first),
            second: label(second),
        })
        .expect("line");
}

fn assert_rejected_segment(construction: &mut Construction) {
    assert!(matches!(
        construction.apply(GeoCommand::AddSegment {
            label: label("rejected"),
            start: label(LINE_AT_INFINITY),
            end: label("other"),
        }),
        Err(CommandError::NotRealAffinePoint { .. })
    ));
}

fn assert_undefined_line(construction: &mut Construction) {
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("undefined"),
            first: label(LINE_AT_INFINITY),
            second: label("other"),
        })
        .expect("validation accepts the line");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("undefined")).is_none());
    assert!(
        snapshot
            .undefined()
            .any(|(name, error)| name == &label("undefined")
                && matches!(
                    error,
                    EvaluationError::Projective {
                        source: ProjectiveError::UndefinedInfinityPoint,
                        ..
                    }
                )),
    );
}

#[test]
fn remaining_intersections_skip_excluded_points_and_keep_branch_order() {
    let (mut construction, branches) = circle_and_axis();
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("first"),
            first: label("axis"),
            second: label("circle"),
            branch: branches[0].0,
        })
        .expect("first intersection");

    let remaining = construction
        .remaining_intersection_candidates(&label("axis"), &label("circle"), &[label("first")])
        .expect("remaining");
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].1.is_equivalent_to(branches[1].1));

    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("second"),
            first: label("axis"),
            second: label("circle"),
            excluded: vec![label("first")],
            index: 1,
        })
        .expect("remaining intersection");
    assert!(point_at(&construction, "second").is_equivalent_to(branches[1].1));
    assert_eq!(
        construction
            .remaining_intersection_candidates(
                &label("axis"),
                &label("circle"),
                &[label("first"), label("second")],
            )
            .expect("none left"),
        Vec::new(),
    );
}

#[test]
fn remaining_line_intersection_can_exclude_its_subnormal_finite_point() {
    let mut construction = Construction::new();
    for (name, coefficients) in [("l", [0.0, 1.0, 0.0]), ("m", [-1e-320, 0.0, 1.0])] {
        construction
            .apply(GeoCommand::AddLine {
                label: label(name),
                line: ProjectiveLine::new(
                    coefficients[0].into(),
                    coefficients[1].into(),
                    coefficients[2].into(),
                )
                .expect("line"),
            })
            .expect("add line");
    }
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("E"),
            first: label("l"),
            second: label("m"),
            branch: 1,
        })
        .expect("intersection");
    let point = point_at(&construction, "E");
    assert!(point.coordinates()[2].norm() > 0.0);
    let remaining = construction
        .remaining_intersection_candidates(&label("l"), &label("m"), &[label("E")])
        .expect("exclude the intersection");
    assert_eq!(remaining, Vec::new());
}

#[test]
fn remaining_two_circle_intersections_accept_builtin_exclusions_and_undo() {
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
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("X"),
            first: label("c"),
            second: label("d"),
            excluded: vec![label("builtin::I"), label("builtin::J")],
            index: 1,
        })
        .expect("remaining intersection");
    let before = point_at(&construction, "X");
    construction.undo().expect("undo");
    assert!(construction.definition(&label("X")).is_none());
    construction.redo().expect("redo");
    assert!(point_at(&construction, "X").is_equivalent_to(before));
    assert!(matches!(
        construction.apply(GeoCommand::AddRemainingIntersection {
            label: label("bad"),
            first: label("c"),
            second: label("d"),
            excluded: vec![label("builtin::missing")],
            index: 1,
        }),
        Err(crate::CommandError::UnknownLabel { .. })
    ));
}

#[test]
fn remaining_intersection_follows_the_nearest_excluded_point() {
    let (mut construction, _) = circle_and_axis();
    add_point(&mut construction, "excluded", -2.0, 0.0);
    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("remaining"),
            first: label("axis"),
            second: label("circle"),
            excluded: vec![label("excluded")],
            index: 1,
        })
        .expect("remaining");
    assert!(
        point_at(&construction, "remaining")
            .is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)),
    );
    construction
        .apply(GeoCommand::MovePoint {
            label: label("excluded"),
            point: ProjectivePoint::real_affine(2.0, 0.0),
        })
        .expect("switch excluded intersection");
    assert!(
        point_at(&construction, "remaining")
            .is_equivalent_to(ProjectivePoint::real_affine(-2.0, 0.0)),
    );
    construction
        .apply(GeoCommand::MovePoint {
            label: label("excluded"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("move off intersection");
    assert!(
        point_at(&construction, "remaining")
            .is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)),
        "an off-locus exclusion consumes the nearest stable occurrence",
    );
    construction.undo().expect("undo");
    assert!(
        point_at(&construction, "remaining")
            .is_equivalent_to(ProjectivePoint::real_affine(-2.0, 0.0)),
    );
    construction.redo().expect("redo");
    assert!(
        point_at(&construction, "remaining")
            .is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)),
        "the nearest exclusion remains stable after redo",
    );
}

#[test]
fn remaining_intersection_is_undefined_when_the_excluded_point_is_undefined() {
    let (mut construction, _) = circle_and_axis();
    construction
        .apply(GeoCommand::AddLine {
            label: label("cross"),
            line: ProjectiveLine::new(1.0.into(), 0.0.into(), 2.0.into()).expect("line"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("E"),
            first: label("axis"),
            second: label("cross"),
            branch: 1,
        })
        .expect("known intersection");
    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("R"),
            first: label("axis"),
            second: label("circle"),
            excluded: vec![label("E")],
            index: 1,
        })
        .expect("remaining");
    assert!(point_at(&construction, "R").is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)));
    construction
        .apply(GeoCommand::MoveLine {
            label: label("cross"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
        })
        .expect("coincident lines");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("E")).is_none());
    assert!(snapshot.object(&label("R")).is_none());
    construction.undo().expect("undo");
    assert!(point_at(&construction, "R").is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)));
}

#[test]
fn tangent_remaining_intersection_consumes_one_multiplicity_per_exclusion() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "touch", 0.0, 2.0);
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("center"),
            radius: 2.0,
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddLine {
            label: label("tangent"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-2.0).into()).expect("line"),
        })
        .expect("line");
    for (name, excluded) in [
        ("once", vec![label("touch")]),
        ("twice", vec![label("touch"), label("touch")]),
    ] {
        construction
            .apply(GeoCommand::AddRemainingIntersection {
                label: label(name),
                first: label("tangent"),
                second: label("circle"),
                excluded,
                index: 1,
            })
            .expect("remaining");
    }
    assert!(
        point_at(&construction, "once").is_equivalent_to(ProjectivePoint::real_affine(0.0, 2.0)),
    );
    assert!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&label("twice"))
            .is_none(),
    );
}

#[test]
fn remaining_intersection_out_of_range_is_undefined() {
    let (mut construction, _) = circle_and_axis();
    construction
        .apply(GeoCommand::AddIntersection {
            label: label("first"),
            first: label("axis"),
            second: label("circle"),
            branch: 1,
        })
        .expect("first intersection");
    construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label("missing"),
            first: label("axis"),
            second: label("circle"),
            excluded: vec![label("first")],
            index: 2,
        })
        .expect("structurally valid");
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(snapshot.object(&label("missing")).is_none());
    assert!(
        snapshot
            .undefined()
            .any(|(name, error)| name == &label("missing")
                && matches!(
                    error,
                    EvaluationError::Projective {
                        source: ProjectiveError::IntersectionBranchMissing,
                        ..
                    }
                )),
    );
}

#[test]
fn circular_point_exclusions_empty_the_circle_and_infinity_line() {
    let mut construction = Construction::new();
    add_point(&mut construction, "center", 0.0, 0.0);
    add_point(&mut construction, "through", 2.0, 0.0);
    add_circle(&mut construction, "circle", "center", "through");
    let remaining = construction
        .remaining_intersection_candidates(
            &label("circle"),
            &label(LINE_AT_INFINITY),
            &[label(CIRCULAR_POINT_I), label(CIRCULAR_POINT_J)],
        )
        .expect("remaining");
    assert_eq!(remaining, Vec::new());
}

/// Builds a circle of radius two and its horizontal diameter line.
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
    assert_eq!(branches.len(), 2);
    (construction, branches)
}
