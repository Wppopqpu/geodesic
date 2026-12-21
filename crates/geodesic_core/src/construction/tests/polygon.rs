use super::*;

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
