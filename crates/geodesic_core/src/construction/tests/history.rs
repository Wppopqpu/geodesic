use super::*;

#[test]
fn point_history_matches_snapshot_history_through_undo_and_redo() {
    let commands = [
        GeoCommand::AddPoint {
            label: label("A"),
            point: ProjectivePoint::real_affine(1.0, 2.0),
        },
        GeoCommand::AddPoint {
            label: label("B"),
            point: ProjectivePoint::real_affine(3.0, 4.0),
        },
        GeoCommand::MovePoint {
            label: label("A"),
            point: ProjectivePoint::real_affine(5.0, 6.0),
        },
        GeoCommand::AddPoint {
            label: label("C"),
            point: ProjectivePoint::real_affine(7.0, 8.0),
        },
    ];
    let mut compact = Construction::new();
    let mut snapshots = Construction::new();
    for command in commands {
        compact.apply(command.clone()).expect("command");
        snapshots.apply_batch([command]).expect("snapshot command");
        assert_eq!(compact, snapshots);
    }
    for _ in 0..4 {
        compact.undo().expect("undo");
        snapshots.undo().expect("snapshot undo");
        assert_eq!(compact, snapshots);
    }
    for _ in 0..4 {
        compact.redo().expect("redo");
        snapshots.redo().expect("snapshot redo");
        assert_eq!(compact, snapshots);
    }
}

#[test]
fn point_history_preserves_duplicate_failure_and_redo() {
    let mut construction = Construction::new();
    let point = GeoCommand::AddPoint {
        label: label("A"),
        point: ProjectivePoint::real_affine(1.0, 2.0),
    };
    construction.apply(point.clone()).expect("point");
    construction.undo().expect("undo");
    construction.redo().expect("redo");
    let before = construction.clone();
    assert!(construction.apply(point).is_err());
    assert_eq!(construction, before);
    construction.undo().expect("undo");
    assert!(construction.can_redo());
}

#[test]
fn point_history_preserves_existing_intersection_branch_state() {
    let mut compact = Construction::new();
    add_point(&mut compact, "O", 0.0, 0.0);
    add_point(&mut compact, "A", 1.0, 0.0);
    compact
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("O"),
            radius: 2.0,
        })
        .expect("circle");
    compact
        .apply(GeoCommand::AddLineThrough {
            label: label("line"),
            first: label("O"),
            second: label("A"),
        })
        .expect("line");
    compact
        .apply(GeoCommand::AddIntersection {
            label: label("X"),
            first: label("line"),
            second: label("circle"),
            branch: 1,
        })
        .expect("intersection");
    let mut snapshots = compact.clone();
    let command = GeoCommand::AddPoint {
        label: label("extra"),
        point: ProjectivePoint::real_affine(3.0, 4.0),
    };
    compact.apply(command.clone()).expect("point");
    snapshots.apply_batch([command]).expect("point snapshot");
    assert_eq!(compact, snapshots);
    compact.undo().expect("undo");
    snapshots.undo().expect("snapshot undo");
    assert_eq!(compact, snapshots);
    compact.redo().expect("redo");
    snapshots.redo().expect("snapshot redo");
    assert_eq!(compact, snapshots);
    assert!(point_at(&compact, "X").is_equivalent_to(point_at(&snapshots, "X")));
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
    let snapshot = construction.evaluate().expect("empty construction");
    assert_eq!(
        snapshot
            .iter()
            .filter(|(label, _)| !construction.is_builtin(label))
            .count(),
        0,
    );
    assert!(construction.can_redo());
    construction.redo().expect("redo");
    let snapshot = construction.evaluate().expect("restored point");
    assert_eq!(
        snapshot
            .iter()
            .filter(|(label, _)| !construction.is_builtin(label))
            .count(),
        1,
    );
}

#[test]
fn tangent_at_point_is_undoable_and_redoable() {
    let mut construction = Construction::new();
    for (name, point) in [
        ("O", ProjectivePoint::real_affine(0.0, 0.0)),
        ("A", ProjectivePoint::real_affine(1.0, 0.0)),
        ("P", ProjectivePoint::real_affine(0.0, 1.0)),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point,
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label("circle"),
            center: label("O"),
            point: label("A"),
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddTangentAtPoint {
            label: label("tangent"),
            point: label("P"),
            conic: label("circle"),
        })
        .expect("tangent");
    assert!(construction.contains_label(&label("tangent")));
    construction.undo().expect("undo tangent");
    assert!(!construction.contains_label(&label("tangent")));
    construction.redo().expect("redo tangent");
    assert!(construction.contains_label(&label("tangent")));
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
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 2.0, y: 3.0 }),
    );
    construction.undo().expect("undo move");
    assert_eq!(
        point_at(&construction, "point_a").renderability(),
        crate::Renderability::Renderable(crate::RealAffinePoint { x: 0.0, y: 0.0 }),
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
        line_at(&construction, "vertical").is_incident_with(ProjectivePoint::real_affine(3.0, 0.0)),
    );
    construction.undo().expect("undo move");
    assert!(
        line_at(&construction, "vertical").is_incident_with(ProjectivePoint::real_affine(1.0, 0.0)),
    );
}

#[test]
fn two_line_angle_bisectors_share_undo_and_delete_as_a_group() {
    let mut construction = construction_with_angle_bisectors();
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
            .is_some(),
    );
}

fn construction_with_angle_bisectors() -> Construction {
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
    construction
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
        ))),
    );
    assert_eq!(
        construction
            .evaluate()
            .expect("committed")
            .object(&label("A")),
        Some(GeometricObject::Point(ProjectivePoint::real_affine(
            0.0, 0.0
        ))),
    );
    assert_eq!(construction.undo_len(), 1);
}

#[test]
fn stale_preview_cannot_replace_an_edited_construction() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    let preview = construction
        .preview_construction(
            GeoCommand::MovePoint {
                label: label("A"),
                point: ProjectivePoint::real_affine(1.0, 0.0),
            },
            None,
        )
        .expect("preview");
    add_point(&mut construction, "B", 2.0, 0.0);
    let before = construction.clone();
    let error = construction
        .apply_with_preview(
            GeoCommand::MovePoint {
                label: label("A"),
                point: ProjectivePoint::real_affine(3.0, 0.0),
            },
            &preview,
        )
        .expect_err("stale preview");
    assert!(matches!(
        error,
        crate::CommandError::InvalidIntersectionState { .. }
    ));
    assert_eq!(construction, before);
    assert!(
        construction
            .preview_construction(
                GeoCommand::MovePoint {
                    label: label("A"),
                    point: ProjectivePoint::real_affine(3.0, 0.0),
                },
                Some(&preview)
            )
            .is_err(),
    );
}

#[test]
fn preview_path_cannot_switch_targets_but_release_can_move_further() {
    let mut construction = Construction::new();
    add_point(&mut construction, "A", 0.0, 0.0);
    add_point(&mut construction, "B", 0.0, 1.0);
    let move_to = |name, x| GeoCommand::MovePoint {
        label: label(name),
        point: ProjectivePoint::real_affine(x, 0.0),
    };
    let preview = construction
        .preview_construction(move_to("A", 1.0), None)
        .expect("preview");
    assert!(
        construction
            .preview_construction(move_to("B", 1.0), Some(&preview))
            .is_err(),
    );
    let before = construction.clone();
    assert!(
        construction
            .apply_with_preview(move_to("B", 1.0), &preview)
            .is_err(),
    );
    assert_eq!(construction, before);
    construction
        .apply_with_preview(move_to("A", 1.1), &preview)
        .expect("later release");
    assert!(point_at(&construction, "A").is_equivalent_to(ProjectivePoint::real_affine(1.1, 0.0)));
}
