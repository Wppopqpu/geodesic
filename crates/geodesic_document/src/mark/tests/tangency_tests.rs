use super::*;

#[test]
fn non_tangent_complex_and_undefined_geometry_produce_no_tangency_mark() {
    let mut project = Project::default();
    add_point(&mut project, "O", 0.0, 0.0);
    add_point(&mut project, "P", 2.0, 0.0);
    project
        .construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("O"),
            radius: 1.0,
        })
        .expect("circle");
    project
        .construction
        .apply(GeoCommand::AddLine {
            label: label("secant"),
            line: geodesic_core::ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into())
                .expect("line"),
        })
        .expect("line");
    assert!(
        automatic_tangency_marks(&project.construction).is_empty(),
        "a secant must not be marked tangent",
    );

    add_complex_tangent(&mut project);
    assert!(
        !automatic_tangency_marks(&project.construction).contains(&MarkRelation::tangency(
            label("complex_tangent"),
            label("circle"),
        )),
        "complex tangent candidates are not automatic real marks",
    );

    make_circle_undefined(&mut project);
    assert!(
        !automatic_tangency_marks(&project.construction)
            .contains(&MarkRelation::tangency(label("tangent"), label("circle"))),
        "undefined conics must recover without an automatic mark",
    );
}

fn add_complex_tangent(project: &mut Project) {
    project
        .construction
        .apply(GeoCommand::AddPoint {
            label: label("complex_p"),
            point: ProjectivePoint::new(
                geodesic_core::ComplexCoordinate::new(2.0, 1.0),
                geodesic_core::ComplexCoordinate::new(0.0, 0.0),
                geodesic_core::ComplexCoordinate::new(1.0, 0.0),
            )
            .expect("complex point"),
        })
        .expect("complex point");
    project
        .construction
        .apply(GeoCommand::AddTangentFromPoint {
            label: label("complex_tangent"),
            point: label("complex_p"),
            conic: label("circle"),
            index: 1,
        })
        .expect("complex tangent");
}

fn make_circle_undefined(project: &mut Project) {
    project
        .construction
        .apply(GeoCommand::MovePoint {
            label: label("O"),
            point: ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into())
                .expect("infinite center"),
        })
        .expect("undefined circle");
}

#[test]
fn explicit_tangency_commands_preserve_automatic_and_duplicate_invariants() {
    let mut project = manual_tangent_project();
    assert_manual_tangency_is_duplicate_safe(&mut project);
    assert_automatic_tangency_is_rejected(&mut project);
}

fn manual_tangent_project() -> Project {
    let mut project = Project::default();
    add_point(&mut project, "O", 0.0, 0.0);
    add_point(&mut project, "P", 2.0, 0.0);
    project
        .construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("circle"),
            center: label("O"),
            radius: 1.0,
        })
        .expect("circle");
    project
        .construction
        .apply(GeoCommand::AddLine {
            label: label("manual_tangent"),
            line: geodesic_core::ProjectiveLine::new(0.0.into(), 1.0.into(), (-1.0).into())
                .expect("line"),
        })
        .expect("line");
    project
}

fn assert_manual_tangency_is_duplicate_safe(project: &mut Project) {
    apply_mark_command(
        project,
        MarkCommand::AddTangency {
            tangent: label("manual_tangent"),
            conic: label("circle"),
            kind: MarkKind::Ignored,
        },
    )
    .expect("manual tangency");
    let relation = MarkRelation::tangency(label("manual_tangent"), label("circle"));
    assert_eq!(project.marks.get(&relation), Some(&MarkKind::Ignored));
    assert!(matches!(
        apply_mark_command(
            project,
            MarkCommand::AddTangency {
                tangent: label("manual_tangent"),
                conic: label("circle"),
                kind: MarkKind::Ordinary,
            },
        ),
        Err(MarkError::Duplicate(_)),
    ));
    assert_eq!(project.marks.get(&relation), Some(&MarkKind::Ignored));
}

fn assert_automatic_tangency_is_rejected(project: &mut Project) {
    project
        .construction
        .apply(GeoCommand::AddTangentFromPoint {
            label: label("automatic_tangent"),
            point: label("P"),
            conic: label("circle"),
            index: 1,
        })
        .expect("automatic tangent");
    let automatic_relation = MarkRelation::tangency(label("automatic_tangent"), label("circle"));
    assert!(matches!(
        apply_mark_command(
            project,
            MarkCommand::AddTangency {
                tangent: label("automatic_tangent"),
                conic: label("circle"),
                kind: MarkKind::Ordinary,
            },
        ),
        Err(MarkError::Automatic(_)),
    ));
    assert!(!project.marks.contains_key(&automatic_relation));
}
