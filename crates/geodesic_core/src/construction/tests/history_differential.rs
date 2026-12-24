use super::*;
use crate::construction::{BranchMemory, ObjectDefinition};
use std::collections::BTreeMap;

type VisibleState = (BTreeMap<Label, ObjectDefinition>, BranchMemory);

fn visible(construction: &Construction) -> VisibleState {
    (
        construction.definitions.clone(),
        construction.branches.clone(),
    )
}

fn trajectory(construction: &Construction, redo: bool) -> Vec<VisibleState> {
    let mut copy = construction.clone();
    let mut states = vec![visible(&copy)];
    while if redo {
        copy.redo().is_ok()
    } else {
        copy.undo().is_ok()
    } {
        states.push(visible(&copy));
    }
    states
}

fn assert_equivalent(constructions: &[Construction; 3]) {
    let [compact, snapshots, mixed] = constructions;
    assert_eq!(compact, snapshots);
    assert_eq!(snapshots, compact);
    assert_eq!(snapshots, mixed);
    assert_eq!(mixed, snapshots);
    assert_eq!(compact, mixed);
    assert_eq!(mixed, compact);
    for redo in [false, true] {
        assert_eq!(trajectory(compact, redo), trajectory(snapshots, redo));
        assert_eq!(trajectory(snapshots, redo), trajectory(mixed, redo));
    }
}

fn apply_variants(constructions: &mut [Construction; 3], command: GeoCommand) {
    constructions[0].apply(command.clone()).expect("compact");
    constructions[1]
        .apply_batch([command.clone()])
        .expect("snapshot");
    if constructions[2].undo_len().is_multiple_of(2) {
        constructions[2].apply(command).expect("mixed point");
    } else {
        constructions[2]
            .apply_batch([command])
            .expect("mixed snapshot");
    }
    assert_equivalent(constructions);
}

fn point(name: &str, x: f64) -> GeoCommand {
    GeoCommand::AddPoint {
        label: label(name),
        point: ProjectivePoint::real_affine(x, 0.0),
    }
}

fn move_point(name: &str, x: f64, y: f64) -> GeoCommand {
    GeoCommand::MovePoint {
        label: label(name),
        point: ProjectivePoint::real_affine(x, y),
    }
}

#[test]
fn mixed_point_and_snapshot_history_matches_at_partial_redo_positions() {
    let mut constructions = std::array::from_fn(|_| Construction::new());
    for command in [
        point("A", 0.0),
        point("B", 1.0),
        move_point("A", 2.0, 0.0),
        point("C", 3.0),
    ] {
        apply_variants(&mut constructions, command);
    }
    for construction in &mut constructions {
        construction
            .apply_batch([point("D", 4.0), point("E", 5.0)])
            .expect("batch");
        construction.undo().expect("undo batch");
        construction.undo().expect("undo point");
        construction.undo().expect("undo move");
        construction.redo().expect("redo move");
    }
    assert_equivalent(&constructions);
    assert!(constructions[0].can_undo() && constructions[0].can_redo());
    for construction in &mut constructions {
        let before = construction.clone();
        assert!(construction.apply(point("A", 9.0)).is_err());
        assert!(
            construction
                .apply_batch([point("F", 6.0), point("A", 9.0)])
                .is_err(),
        );
        assert_eq!(*construction, before);
        assert!(construction.can_redo());
    }
    assert_equivalent(&constructions);
}

#[test]
fn equal_current_definitions_do_not_hide_different_undo_or_redo_histories() {
    let mut left = Construction::new();
    let mut right = Construction::new();
    for command in [point("A", 0.0), point("B", 1.0)] {
        left.apply(command).expect("left point");
    }
    for command in [point("B", 1.0), point("A", 0.0)] {
        right.apply_batch([command]).expect("right point");
    }
    assert_eq!(visible(&left), visible(&right));
    assert_ne!(left, right);
    assert_ne!(right, left);
    left.undo().expect("undo B");
    right.undo().expect("undo A");
    assert_ne!(left, right);
    left.redo().expect("redo B");
    right.redo().expect("redo A");
    assert_ne!(left, right);
}

#[test]
fn equal_current_state_and_undo_history_still_compare_redo_entries() {
    let mut left = Construction::new();
    let mut right = Construction::new();
    left.apply(point("A", 0.0)).expect("left base");
    right
        .apply_batch([point("A", 0.0)])
        .expect("right base snapshot");
    left.apply(point("B", 1.0)).expect("left future");
    right
        .apply_batch([point("C", 2.0)])
        .expect("right future snapshot");
    left.undo().expect("undo B");
    right.undo().expect("undo C");
    assert_eq!(visible(&left), visible(&right));
    assert_eq!(trajectory(&left, false), trajectory(&right, false));
    assert_ne!(trajectory(&left, true), trajectory(&right, true));
    assert_ne!(left, right);
    assert_ne!(right, left);
}

#[test]
fn preview_commit_and_branch_history_match_snapshot_reference() {
    let mut constructions = std::array::from_fn(|_| Construction::new());
    for command in [
        point("O", 0.0),
        point("A", 1.0),
        GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("O"),
            radius: 2.0,
        },
        GeoCommand::AddLineThrough {
            label: label("line"),
            first: label("O"),
            second: label("A"),
        },
        GeoCommand::AddIntersection {
            label: label("X"),
            first: label("line"),
            second: label("circle"),
            branch: 1,
        },
        point("extra", 3.0),
    ] {
        apply_variants(&mut constructions, command);
    }
    for construction in &mut constructions {
        let first = construction
            .preview_construction(move_point("A", 0.0, 1.0), None)
            .expect("preview");
        let second = construction
            .preview_construction(move_point("A", -1.0, 0.0), Some(&first))
            .expect("continued preview");
        construction
            .apply_with_preview(move_point("A", -1.0, 0.0), &second)
            .expect("commit");
        construction.undo().expect("undo preview commit");
    }
    assert_equivalent(&constructions);
    for construction in &mut constructions {
        construction.redo().expect("redo preview commit");
    }
    assert_equivalent(&constructions);
}
