use crate::{
    CIRCULAR_POINT_I, CIRCULAR_POINT_J, CommandError, EvaluationError, LINE_AT_INFINITY,
    ProjectiveError, Renderability,
};

use super::{
    Construction, GeoCommand, GeometricObject, ProjectivePoint, add_circle, add_point, label,
    line_at, point_at,
};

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
            .any(|(_, point)| point.is_equivalent_to(circular_i))
    );
    assert!(
        candidates
            .iter()
            .any(|(_, point)| point.is_equivalent_to(circular_j))
    );
}

#[test]
fn directed_objects_stand_for_their_point_at_infinity() {
    let mut construction = Construction::new();
    add_point(&mut construction, "origin", 0.0, 0.0);
    add_point(&mut construction, "through", 2.0, 0.0);
    add_point(&mut construction, "other", 0.0, 3.0);
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("horizontal"),
            first: label("origin"),
            second: label("through"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("parallel"),
            first: label("other"),
            second: label("horizontal"),
        })
        .expect("line through a line's infinity point");
    assert!(
        line_at(&construction, "parallel").is_incident_with(ProjectivePoint::real_affine(5.0, 3.0))
    );

    construction
        .apply(GeoCommand::AddSegment {
            label: label("segment"),
            start: label("origin"),
            end: label("through"),
        })
        .expect("segment");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("parallel_segment"),
            first: label("other"),
            second: label("segment"),
        })
        .expect("segment direction");
    assert!(
        line_at(&construction, "parallel_segment")
            .is_incident_with(ProjectivePoint::real_affine(-4.0, 3.0))
    );

    assert!(matches!(
        construction.apply(GeoCommand::AddSegment {
            label: label("rejected"),
            start: label(LINE_AT_INFINITY),
            end: label("other"),
        }),
        Err(CommandError::NotRealAffinePoint { .. })
    ));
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
                ))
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
        Vec::new()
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
                ))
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
