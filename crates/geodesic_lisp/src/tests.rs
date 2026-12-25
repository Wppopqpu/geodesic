use geodesic_core::{Construction, Label};

use crate::{ScriptError, ScriptLimits, dispatch, dispatch_event};

/// Counts evaluated objects that are not construction built-ins.
fn evaluated_object_count(construction: &Construction) -> usize {
    construction
        .evaluate()
        .expect("evaluation")
        .iter()
        .filter(|(label, _)| !construction.is_builtin(label))
        .count()
}

#[test]
fn constructs_filled_polygon_through_steel_dispatch() {
    let mut construction = Construction::new();
    dispatch(
        "(geo::point A 0 0) (geo::point B 4 0) (geo::point C 0 3) (geo::filled_polygon P A B C) (geo::regular_polygon Q A B 4) (geo::polygon_area area P)",
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("polygon script");
    assert!(matches!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("P").expect("label")),
        Some(geodesic_core::GeometricObject::FilledPolygon(_))
    ));
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("area").expect("label")),
        Some(geodesic_core::GeometricObject::Measurement(6.0)),
    );
    assert!(matches!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("Q").expect("label")),
        Some(geodesic_core::GeometricObject::FilledPolygon(_))
    ));
}

#[test]
fn script_translates_a_filled_polygon_through_the_shared_command() {
    let mut construction = Construction::new();
    dispatch("(geo::point A 0 0) (geo::point B 4 0) (geo::point C 0 3) (geo::filled_polygon P A B C) (geo::translated_polygon Q P 2 3) (geo::translate_filled_polygon P 1 2)", &mut construction, ScriptLimits::default()).expect("script");
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("A").expect("label")),
        Some(geodesic_core::GeometricObject::Point(
            geodesic_core::ProjectivePoint::real_affine(1.0, 2.0)
        )),
    );
    let Some(geodesic_core::GeometricObject::FilledPolygon(image)) = construction
        .evaluate()
        .expect("snapshot")
        .object(&Label::parse("Q").expect("label"))
    else {
        panic!("image");
    };
    assert_eq!(
        image.vertices()[0],
        geodesic_core::RealAffinePoint { x: 3.0, y: 5.0 },
    );
}

#[test]
fn constructs_and_moves_point_on_locus_through_steel_dispatch() {
    let mut construction = Construction::new();
    dispatch(
        "(geo::point A 0 0) (geo::point B 0 2) (geo::line_through L A B) (geo::point_on_locus P L 0.5) (geo::move_point_on_locus P 0.75)",
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("point on locus script");
    let snapshot = construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("P").expect("label"))
    else {
        panic!("constrained point");
    };
    let geodesic_core::Renderability::Renderable(point) = point.renderability() else {
        panic!("real affine point");
    };
    // The line is x = 0; `point_at` maps parameter t to (0, t), so 0.75 means (0, 0.75).
    assert!(point.x.abs() < 1e-12 && (point.y - 0.75).abs() < 1e-12);
}

#[test]
fn dispatches_complex_locus_parameters_through_steel() {
    let mut construction = Construction::new();
    dispatch(
        "(geo::point A 0 0) (geo::point B 0 2) (geo::line_through L A B) (geo::point_on_locus_complex P L 0.5 0.25)",
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("complex parameter script");
    let snapshot = construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("P").expect("label"))
    else {
        panic!("constrained point");
    };
    // The line is x = 0; parameter t maps to (0, t, 1).
    assert_eq!(
        point.coordinates()[1],
        geodesic_core::ComplexCoordinate::new(0.5, 0.25),
    );
}

#[test]
fn keeps_prior_commands_when_later_command_fails() {
    let mut construction = Construction::new();
    assert!(
        dispatch(
            "(geo::point point_a 0 0) (unsupported)",
            &mut construction,
            ScriptLimits::default()
        )
        .is_err(),
    );
    assert_eq!(
        construction
            .evaluate()
            .expect("first command persists")
            .iter()
            .filter(|(label, _)| !construction.is_builtin(label))
            .count(),
        1,
    );
}

#[test]
fn dispatches_only_matching_project_event_scripts() {
    let project = geodesic_io::load(r#"(geodesic 1 (script "on_open" "(geo::point point_a 0 0)") (script "on_save" "(geo::point point_b 1 1)"))"#).expect("project");
    let mut construction = Construction::new();
    assert_eq!(
        dispatch_event(
            &project,
            "on_open",
            &mut construction,
            ScriptLimits::default()
        )
        .expect("dispatch"),
        1,
    );
    assert_eq!(evaluated_object_count(&construction), 1);
}

#[test]
fn rejects_source_over_the_explicit_limit() {
    let mut construction = Construction::new();
    let limits = ScriptLimits {
        max_commands: 1,
        max_source_bytes: 3,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        dispatch("(geo::point point_a 0 0)", &mut construction, limits),
        Err(ScriptError::SourceLimit)
    ));
}

#[test]
fn translates_point_line_primitives_into_one_construction() {
    let mut construction = Construction::new();
    let source = "(geo::point point_a 0 0) (geo::point point_b 1 1) (geo::line_through diagonal point_a point_b) (geo::perpendicular_foot foot point_a diagonal)";
    assert_eq!(
        dispatch(source, &mut construction, ScriptLimits::default()).expect("dispatch"),
        4,
    );
    assert_eq!(evaluated_object_count(&construction), 4);
}

#[test]
fn dispatches_indexed_intersection_primitives() {
    let mut construction = Construction::new();
    let source = "(geo::point o 0 0) (geo::circle_center_radius c o 2) \
        (geo::point a 0 0) (geo::point b 0 1) (geo::line_through l a b) \
        (geo::intersection first l c 1) (geo::intersection second l c 2)";
    assert_eq!(
        dispatch(source, &mut construction, ScriptLimits::default())
            .expect("intersection commands"),
        7,
    );
    let snapshot = construction.evaluate().expect("evaluation");
    for name in ["first", "second"] {
        assert!(matches!(
            snapshot.object(&Label::parse(name).expect("label")),
            Some(geodesic_core::GeometricObject::Point(_))
        ));
    }
}

#[test]
fn dispatches_point_and_common_tangent_primitives_with_indices() {
    let mut construction = Construction::new();
    let source = "(geo::point O1 0 0) (geo::point O2 4 0) \
        (geo::point A1 1 0) (geo::point A2 5 0) \
        (geo::circle_center_point first O1 A1) \
        (geo::circle_center_point second O2 A2) \
        (geo::point P 2 0) (geo::tangent t P first 1) \
        (geo::common_tangent common first second 4)";
    assert_eq!(
        dispatch(source, &mut construction, ScriptLimits::default()).expect("tangent commands"),
        9,
    );
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(matches!(
        snapshot.object(&Label::parse("t").expect("label")),
        Some(geodesic_core::GeometricObject::Line(_))
    ));
    assert!(matches!(
        snapshot.object(&Label::parse("common").expect("label")),
        Some(geodesic_core::GeometricObject::Line(_))
    ));
    assert!(
        dispatch(
            "(geo::tangent bad P first 3)",
            &mut construction,
            ScriptLimits::default(),
        )
        .is_err(),
    );
}

#[test]
fn dispatches_pole_polar_and_tangent_point_primitives() {
    let mut construction = Construction::new();
    dispatch(
        "(geo::point O 0 0) (geo::point A 1 0) (geo::point P 2 0) \
         (geo::circle_center_point c O A) (geo::tangent t P c 1) \
         (geo::pole pole t c) (geo::polar polar pole c) \
         (geo::tangent_point contact t c)",
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("duality commands");
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(matches!(
        snapshot.object(&Label::parse("pole").expect("label")),
        Some(geodesic_core::GeometricObject::Point(_))
    ));
    assert!(matches!(
        snapshot.object(&Label::parse("polar").expect("label")),
        Some(geodesic_core::GeometricObject::Line(_))
    ));
    assert!(matches!(
        snapshot.object(&Label::parse("contact").expect("label")),
        Some(geodesic_core::GeometricObject::Point(_))
    ));
}

#[test]
fn moving_a_constrained_circle_center_keeps_its_intersection_branch() {
    use geodesic_core::{GeometricObject, Renderability};
    let mut construction = Construction::new();
    let first = 14.0_f64.to_radians();
    let source = format!(
        "(geo::point O 0 0) (geo::circle_center_radius path O 2) \
         (geo::point_on_locus B path {first}) \
         (geo::circle_center_radius c O 2) (geo::circle_center_radius d B 2) \
         (geo::intersection X c d 1)",
    );
    dispatch(&source, &mut construction, ScriptLimits::default()).expect("construction");
    let side = |construction: &Construction| {
        let snapshot = construction.evaluate().expect("snapshot");
        let coordinates = |name| {
            let Some(GeometricObject::Point(point)) =
                snapshot.object(&Label::parse(name).expect("label"))
            else {
                panic!("missing point {name}");
            };
            let Renderability::Renderable(point) = point.renderability() else {
                panic!("point {name} is not real");
            };
            point
        };
        let center = coordinates("B");
        let crossing = coordinates("X");
        center.x * crossing.y - center.y * crossing.x
    };
    let before = side(&construction);
    let second = 16.0_f64.to_radians();
    dispatch(
        &format!("(geo::move_point_on_locus B {second})"),
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("move");
    assert!(before * side(&construction) > 0.0);
}

#[test]
fn rejects_unbalanced_and_deep_script_sources() {
    let mut construction = Construction::new();
    assert!(matches!(
        dispatch(
            "(geo::point point_a 0 0",
            &mut construction,
            ScriptLimits::default()
        ),
        Err(ScriptError::UnbalancedSource)
    ));
    let limits = ScriptLimits {
        max_nesting_depth: 1,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        dispatch("((geo::point point_a 0 0))", &mut construction, limits),
        Err(ScriptError::NestingLimit)
    ));
}

#[test]
fn retains_complex_points_outside_the_canvas_chart() {
    let mut construction = Construction::new();
    dispatch(
        "(geo::point_complex complex_point 1 1 0 0 1 0)",
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("dispatch");
    let point = construction
        .evaluate()
        .expect("evaluation")
        .object(&Label::parse("complex_point").expect("label"))
        .expect("point");
    assert!(
        matches!(point, geodesic_core::GeometricObject::Point(point) if matches!(point.renderability(), geodesic_core::Renderability::NonReal)),
    );
}

#[test]
fn dispatches_all_circular_construction_primitives() {
    let mut construction = Construction::new();
    let source = "(geo::point o 0 0) (geo::point a 2 0) (geo::point b 0 2) \
        (geo::point c -2 0) (geo::circle_center_point circle o a) \
        (geo::circle_diameter diameter o a) \
        (geo::circle_center_radius radius_circle o 2) \
        (geo::circle_three_points three a b c) \
        (geo::circular_arc arc o a b) (geo::circular_sector sector o a b) \
        (geo::semicircle semi a c)";
    assert_eq!(
        dispatch(source, &mut construction, ScriptLimits::default()).expect("circular commands"),
        11,
    );
    let snapshot = construction.evaluate().expect("evaluation");
    for (name, expected) in [
        ("circle", "conic"),
        ("diameter", "conic"),
        ("radius_circle", "conic"),
        ("three", "conic"),
        ("arc", "arc"),
        ("sector", "sector"),
        ("semi", "arc"),
    ] {
        let object = snapshot.object(&Label::parse(name).expect("label"));
        assert!(
            matches!(
                (&object, expected),
                (Some(geodesic_core::GeometricObject::Conic(_)), "conic")
                    | (Some(geodesic_core::GeometricObject::CircularArc(_)), "arc")
                    | (
                        Some(geodesic_core::GeometricObject::CircularSector(_)),
                        "sector"
                    )
            ),
            "unexpected result for {name}: {object:?}",
        );
    }
}

#[test]
fn dispatches_transform_primitives() {
    let mut construction = Construction::new();
    let source = "(geo::point o 0 0) (geo::point a 1 0) (geo::point b 0 1) (geo::point p 1 1) \
        (geo::line_through axis o a) \
        (geo::reflect_line r1 p axis) (geo::reflect_point r2 p o) (geo::translate r3 p o a) \
        (geo::rotate r4 p o a b) (geo::dilate r6 p o a b) \
        (geo::rotate_pairs r7 p a b o a)";
    assert_eq!(
        dispatch(source, &mut construction, ScriptLimits::default()).expect("transform commands"),
        11,
    );
    let snapshot = construction.evaluate().expect("evaluation");
    for name in ["r1", "r2", "r3", "r4", "r6", "r7"] {
        assert!(
            matches!(
                snapshot.object(&Label::parse(name).expect("label")),
                Some(geodesic_core::GeometricObject::Point(_))
            ),
            "{name}",
        );
    }
}

#[test]
fn constructs_etc_center_through_steel_dispatch() {
    let mut construction = Construction::new();
    dispatch(
        "(geo::point A 0 0) (geo::point B 4 0) (geo::point C 0 3) (geo::etc_center I 1 A B C) (geo::etc_center_extraversion Ia 1 A B C a)",
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("ETC script");
    let snapshot = construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("I").expect("label"))
    else {
        panic!("center")
    };
    let point = geodesic_core::real_affine_point(point).expect("affine");
    assert!((point.x - 1.0).abs() < 1e-10 && (point.y - 1.0).abs() < 1e-10);
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("Ia").expect("label"))
    else {
        panic!("excenter")
    };
    let point = geodesic_core::real_affine_point(point).expect("affine");
    assert!((point.x - 6.0).abs() < 1e-10 && (point.y - 6.0).abs() < 1e-10);
}

#[test]
fn constructs_triangle_centers_through_steel_dispatch() {
    let mut construction = Construction::new();
    dispatch(
        "(geo::point A 0 0) (geo::point B 6 0) (geo::point C 0 6) (geo::triangle_center centroid A B C 1 2 3)",
        &mut construction,
        ScriptLimits::default(),
    )
    .expect("triangle center script");
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("centroid").expect("label"))
    else {
        panic!("triangle center");
    };
    assert_eq!(
        point.renderability(),
        geodesic_core::Renderability::Renderable(geodesic_core::RealAffinePoint { x: 2.0, y: 3.0 }),
    );
}
