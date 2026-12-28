use std::io::{Cursor, Write as _};

use geodesic_core::{GeometricObject, Label, ProjectivePoint};

use crate::{import_ggb, load, save as save_result};
use geodesic_document::effective_style;

/// Saves a project which is expected to serialize.
fn save(project: &geodesic_document::Project) -> String {
    save_result(project).expect("project serializes")
}

/// Counts evaluated objects that are not construction built-ins.
fn evaluated_object_count(project: &geodesic_document::Project) -> usize {
    let construction = &project.construction;
    construction
        .evaluate()
        .expect("evaluation")
        .iter()
        .filter(|(label, _)| !construction.is_builtin(label))
        .count()
}

#[test]
fn empty_project_form_is_a_validation_error() {
    assert!(load("(geodesic 2 ())").is_err());
}

#[test]
fn point_loading_rejects_duplicates_and_forward_dependencies() {
    assert!(load("(geodesic 9 (point A 0 0) (point A 1 1))").is_err());
    assert!(load("(geodesic 9 (line_through L A B) (point A 0 0) (point B 1 0))").is_err());
}

#[test]
fn large_point_project_preserves_history_and_round_trips() {
    use std::fmt::Write as _;

    let mut source = format!("(geodesic {}", crate::SCHEMA_VERSION);
    for index in 0..1_000 {
        write!(source, " (point P{index:04} {index} 0)").expect("format point");
    }
    source.push(')');
    let mut project = load(&source).expect("load points");
    assert_eq!(project.construction.undo_len(), 1_000);
    let saved = save(&project);
    let reopened = load(&saved).expect("reload points");
    assert_eq!(save(&reopened), saved);
    assert_eq!(reopened.construction.undo_len(), 1_000);
    project.construction.undo().expect("undo last point");
    assert!(
        !project
            .construction
            .contains_label(&Label::parse("P0999").expect("label")),
    );
    project.construction.redo().expect("redo last point");
    assert_eq!(save(&project), saved);
}

#[test]
fn filled_polygon_round_trips_without_creating_edges() {
    let source = "(geodesic 1 (point A 0 0) (point B 4 0) (point C 0 3) (filled_polygon P A B C))";
    let project = load(source).expect("polygon project");
    let saved = save(&project);
    assert!(saved.starts_with(&format!("(geodesic {}", crate::SCHEMA_VERSION)));
    assert!(saved.contains("(filled_polygon P A B C)"));
    assert_eq!(load(&saved).expect("round trip"), project);
    let snapshot = project.construction.evaluate().expect("snapshot");
    assert_eq!(
        snapshot
            .iter()
            .filter(|(label, _)| !project.construction.is_builtin(label))
            .count(),
        4,
    );
    assert!(matches!(
        snapshot.object(&Label::parse("P").expect("label")),
        Some(geodesic_core::GeometricObject::FilledPolygon(_))
    ));
}

#[test]
fn translated_polygon_round_trips_after_its_source() {
    let project = load("(geodesic 2 (point A 0 0) (point B 4 0) (point C 0 3) (filled_polygon Z A B C) (translated_polygon D Z 2 3) (polygon_area area D))").expect("project");
    let saved = save(&project);
    assert!(
        saved.find("filled_polygon Z").expect("source")
            < saved.find("translated_polygon D").expect("image"),
    );
    assert_eq!(load(&saved).expect("round trip"), project);
    assert_eq!(
        project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("area").expect("label")),
        Some(geodesic_core::GeometricObject::Measurement(6.0)),
    );
}

#[test]
fn temporarily_nonreal_polygon_vertex_survives_save_and_reload() {
    let mut project =
        load("(geodesic 2 (point A 0 0) (point B 4 0) (point C 0 3) (filled_polygon P A B C))")
            .expect("project");
    project
        .construction
        .apply(geodesic_core::GeoCommand::MovePoint {
            label: Label::parse("C").expect("label"),
            point: geodesic_core::ProjectivePoint::new(
                geodesic_core::ComplexCoordinate::new(0.0, 1.0),
                3.0.into(),
                1.0.into(),
            )
            .expect("point"),
        })
        .expect("move");
    let saved = save(&project);
    let restored = load(&saved).expect("undefined polygon should remain loadable");
    assert_eq!(
        restored.construction.evaluate().expect("snapshot"),
        project.construction.evaluate().expect("snapshot"),
    );
}

#[test]
fn imports_polygon_only_when_no_additional_outputs_would_be_lost() {
    let xml = r#"<geogebra><construction>
      <element type="point" label="A"><coords x="0" y="0" z="1"/></element>
      <element type="point" label="B"><coords x="4" y="0" z="1"/></element>
      <element type="point" label="C"><coords x="0" y="3" z="1"/></element>
      <element type="polygon" label="P"/><element type="polygon" label="Q"/>
      <command name="Polygon"><input a0="A" a1="B" a2="C"/><output a0="P"/></command>
      <command name="Polygon"><input a0="A" a1="B" a2="C"/><output a0="Q" a1="edge"/></command>
    </construction></geogebra>"#;
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut bytes);
        archive
            .start_file("geogebra.xml", zip::write::SimpleFileOptions::default())
            .expect("entry");
        archive.write_all(xml.as_bytes()).expect("xml");
        archive.finish().expect("archive");
    }
    let (project, report) = import_ggb(bytes.get_ref()).expect("import");
    assert!(matches!(
        project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("P").expect("label")),
        Some(geodesic_core::GeometricObject::FilledPolygon(_))
    ));
    assert!(
        report
            .placeholders
            .iter()
            .any(|item| item.label == "Q" && item.dependencies == ["A", "B", "C"]),
    );
    assert!(
        report
            .placeholders
            .iter()
            .any(|item| item.label == "edge" && item.definition_summary == "Polygon"),
    );
}

#[test]
fn imports_single_output_regular_polygon() {
    let xml = r#"<geogebra><construction><element type="point" label="A"><coords x="0" y="0" z="1"/></element><element type="point" label="B"><coords x="2" y="0" z="1"/></element><element type="polygon" label="P"/><command name="Polygon"><input a0="A" a1="B" a2="4"/><output a0="P"/></command></construction></geogebra>"#;
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut bytes);
        archive
            .start_file("geogebra.xml", zip::write::SimpleFileOptions::default())
            .expect("entry");
        archive.write_all(xml.as_bytes()).expect("xml");
        archive.finish().expect("archive");
    }
    let (project, report) = import_ggb(bytes.get_ref()).expect("import");
    let polygon = project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&Label::parse("P").expect("label"));
    assert!(
        matches!(polygon, Some(geodesic_core::GeometricObject::FilledPolygon(polygon)) if polygon.vertices().len() == 4),
    );
    assert_eq!(report.placeholders.len(), 0);
}

#[test]
fn round_trips_without_executing_scripts() {
    let source = r#"(geodesic 1 (point point_a 0 0) (point point_b 1 1) (line_through diagonal point_a point_b) (script "on_open" "(geo::point late 4 2)"))"#;
    let project = load(source).expect("valid data document");
    assert_eq!(project.scripts.len(), 1);
    assert_eq!(evaluated_object_count(&project), 3);
    assert_eq!(
        load(&save(&project)).expect("saved project is valid"),
        project,
    );
}

#[test]
fn serializes_top_level_forms_on_indented_lines_without_reformatting_script_text() {
    let project =
        load(r#"(geodesic 1 (point point_a 0 0) (script "on_open" "(geo::point late 4 2)"))"#)
            .expect("project");
    assert_eq!(
        save(&project),
        format!(
            "(geodesic {}\n  (point point_a 0 0)\n  (script \"on_open\" \"(geo::point late 4 2)\")\n)",
            crate::SCHEMA_VERSION
        ),
    );
}

#[test]
fn preserves_non_real_projective_coordinates() {
    let project = load("(geodesic 1 (point_complex complex_point 1 2 3 4 1 0))")
        .expect("valid complex point");
    let saved = save(&project);
    assert!(saved.contains("point_complex complex_point 1 2 3 4 1 0"));
    assert_eq!(load(&saved).expect("complex project round trips"), project);
}

#[test]
fn round_trips_bounded_objects_and_affine_constructions() {
    let source = "(geodesic 1 (point point_a 0 0) (point point_b 4 0) (point point_c 2 2) (segment segment_ab point_a point_b) (ray ray_ab point_a point_b) (vector vector_ac point_a point_c) (midpoint midpoint_ab point_a point_b) (perpendicular_bisector perp_ab point_a point_b) (angle_bisector angle_acb point_a point_c point_b))";
    let project = load(source).expect("project");
    assert_eq!(evaluated_object_count(&project), 9);
    let saved = save(&project);
    let restored = load(&saved).expect("round trip");
    assert_eq!(save(&restored), saved, "serialization stays deterministic");
    assert_eq!(
        restored.construction.evaluate().expect("evaluation"),
        project.construction.evaluate().expect("evaluation"),
    );
}

#[test]
fn etc_extraversion_round_trip_and_old_forms() {
    let source = "(geodesic 1 (point A 0 0) (point B 4 0) (point C 0 3) (etc_center I 1 A B C) (etc_center_extraversion Ia 1 A B C a) (etc_center_extraversion Ib 1 A B C b) (etc_center_extraversion Ic 1 A B C c))";
    let project = load(source).expect("project");
    let saved = save(&project);
    for form in [
        "(etc_center I 1 A B C)",
        "(etc_center_extraversion Ia 1 A B C a)",
        "(etc_center_extraversion Ib 1 A B C b)",
        "(etc_center_extraversion Ic 1 A B C c)",
    ] {
        assert!(saved.contains(form), "{saved}");
    }
    let restored = load(&saved).expect("reload");
    assert_eq!(save(&restored), saved);
    assert_eq!(
        restored.construction.evaluate().expect("snapshot"),
        project.construction.evaluate().expect("snapshot"),
    );
    assert!(
        load("(geodesic 1 (point A 0 0) (point B 4 0) (point C 0 3) (etc_center I 1 A B C a))")
            .is_err(),
    );
    assert!(load("(geodesic 1 (point A 0 0) (point B 4 0) (point C 0 3) (etc_center_extraversion I 1 A B C invalid))").is_err());
}

#[test]
fn etc_center_round_trip_preserves_dynamic_and_degenerate_definitions() {
    let source =
        "(geodesic 1 (point Z1 0 0) (point Z2 4 0) (point Z3 2 0) (etc_center A 1 Z1 Z2 Z3))";
    let project = load(source).expect("degenerate project");
    let saved = save(&project);
    assert!(saved.contains("(etc_center A 1 Z1 Z2 Z3)"), "{saved}");
    let mut restored = load(&saved).expect("reload");
    assert_eq!(save(&restored), saved);
    assert!(
        restored
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("A").expect("label"))
            .is_none(),
    );
    restored
        .construction
        .apply(geodesic_core::GeoCommand::MovePoint {
            label: Label::parse("Z3").expect("label"),
            point: geodesic_core::ProjectivePoint::real_affine(0.0, 3.0),
        })
        .expect("recover");
    let snapshot = restored.construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("A").expect("label"))
    else {
        panic!("center")
    };
    let affine = geodesic_core::real_affine_point(point).expect("affine");
    assert!((affine.x - 1.0).abs() < 1e-10 && (affine.y - 1.0).abs() < 1e-10);
}

#[test]
fn round_trips_triangle_centers_after_their_vertices() {
    let source = "(geodesic 1 (point Z1 0 0) (point Z2 6 0) (point Z3 0 6) (triangle_center A Z1 Z2 Z3 1 2 3) (triangle_center B Z1 Z2 Z3 1 -1 0))";
    let project = load(source).expect("project");
    let saved = save(&project);
    let center = saved.find("(triangle_center A").expect("center form");
    for vertex in ["(point Z1", "(point Z2", "(point Z3"] {
        assert!(
            saved.find(vertex).expect("vertex form") < center,
            "a vertex must precede its center: {saved}",
        );
    }
    assert!(
        saved.contains("(triangle_center A Z1 Z2 Z3 1 2 3)"),
        "{saved}",
    );
    let restored = load(&saved).expect("round trip");
    assert_eq!(save(&restored), saved, "serialization stays deterministic");
    assert_eq!(
        restored.construction.evaluate().expect("evaluation"),
        project.construction.evaluate().expect("evaluation"),
    );
    let Some(geodesic_core::GeometricObject::Point(center)) = restored
        .construction
        .evaluate()
        .expect("evaluation")
        .object(&Label::parse("A").expect("label"))
    else {
        panic!("triangle center");
    };
    assert_eq!(
        center.renderability(),
        geodesic_core::Renderability::Renderable(geodesic_core::RealAffinePoint { x: 2.0, y: 3.0 }),
    );
}

#[test]
fn round_trips_circular_constructions() {
    let project = load("(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2) (circle_center_point c O A) (circle_center_radius d O 3) (circle_three_points e O A B) (circular_arc arc O A B) (circular_sector sector O A B) (semicircle semi A B))").expect("project");
    let saved = save(&project);
    let restored = load(&saved).expect("round trip");
    assert_eq!(save(&restored), saved);
    assert_eq!(
        restored.construction.evaluate().expect("restored"),
        project.construction.evaluate().expect("original"),
    );
}

#[test]
fn tangent_forms_round_trip_and_keep_complex_candidates() {
    let source = format!(
        "(geodesic {} \
          (point O 0 0) (point A 1 0) (point P 2 0) \
          (circle_center_point circle O A) \
          (tangent tangent_1 P circle 1) \
          (tangent tangent_2 P circle 2) \
          (point_complex complex_p 2 1 0 0 1 0) \
          (tangent complex_tangent complex_p circle 1))",
        crate::SCHEMA_VERSION,
    );
    let project = load(&source).expect("tangent project");
    let saved = save(&project);
    assert!(saved.contains("(tangent tangent_1 P circle 1)"), "{saved}");
    assert!(saved.contains("(tangent tangent_2 P circle 2)"), "{saved}");
    assert!(
        saved.contains("(tangent complex_tangent complex_p circle 1)"),
        "{saved}",
    );
    let restored = load(&saved).expect("reload tangent project");
    assert_eq!(save(&restored), saved);
    assert_eq!(
        restored.construction.evaluate().expect("evaluation"),
        project.construction.evaluate().expect("evaluation"),
    );
}

#[test]
fn pole_polar_and_tangent_point_forms_round_trip() {
    let source = format!(
        "(geodesic {} \
          (point O 0 0) (point A 1 0) (point P 2 0) \
          (circle_center_point circle O A) \
          (tangent tangent P circle 1) \
          (pole pole tangent circle) \
          (polar polar pole circle) \
          (tangent_point contact tangent circle))",
        crate::SCHEMA_VERSION,
    );
    let project = load(&source).expect("duality project");
    let saved = save(&project);
    assert!(saved.contains("(pole pole tangent circle)"), "{saved}");
    assert!(saved.contains("(polar polar pole circle)"), "{saved}");
    assert!(
        saved.contains("(tangent_point contact tangent circle)"),
        "{saved}",
    );
    assert_eq!(save(&load(&saved).expect("reload")), saved);
}

#[test]
fn pole_polar_and_tangent_point_forms_require_schema_18() {
    for form in [
        "(pole pole line circle)",
        "(polar polar point circle)",
        "(tangent_point contact tangent circle)",
    ] {
        let source = format!(
            "(geodesic 17 (point O 0 0) (point A 1 0) (point P 2 0) \
             (circle_center_point circle O A) (line tangent 0 1 0) {form})",
        );
        assert!(load(&source).is_err(), "{form}");
    }
}

#[test]
fn polar_conic_forms_round_trip_with_stable_modes() {
    let source = format!(
        "(geodesic {} \
          (point O 0 0) (point R 2 0) (point T 1 0) \
          (circle_center_point reference O R) \
          (circle_center_point target O T) \
          (polar_conic lines reference target polar_lines) \
          (polar_conic poles reference target pole_locus))",
        crate::SCHEMA_VERSION,
    );
    let project = load(&source).expect("polar conic project");
    let saved = save(&project);
    assert!(
        saved.contains("(polar_conic lines reference target polar_lines)"),
        "{saved}",
    );
    assert!(
        saved.contains("(polar_conic poles reference target pole_locus)"),
        "{saved}",
    );
    assert_eq!(save(&load(&saved).expect("reload")), saved);
    assert!(matches!(
        project
            .construction
            .evaluate()
            .expect("evaluation")
            .object(&geodesic_core::Label::parse("lines").expect("label")),
        Some(geodesic_core::GeometricObject::Conic(_))
    ));
}

#[test]
fn polar_conic_forms_require_schema_21_and_valid_modes() {
    let old = "(geodesic 20 (point O 0 0) (point R 2 0) (point T 1 0) \
        (circle_center_point reference O R) (circle_center_point target O T) \
        (polar_conic lines reference target polar_lines))";
    assert!(load(old).is_err());
    let invalid = format!(
        "(geodesic {} (point O 0 0) (point R 2 0) (point T 1 0) \
        (circle_center_point reference O R) (circle_center_point target O T) \
        (polar_conic lines reference target invalid))",
        crate::SCHEMA_VERSION,
    );
    assert!(load(&invalid).is_err());
}

#[test]
fn common_tangent_forms_validate_schema_and_indices() {
    let source = format!(
        "(geodesic {} (point O1 0 0) (point O2 4 0) \
          (point A1 1 0) (point A2 5 0) \
          (circle_center_point first O1 A1) \
          (circle_center_point second O2 A2) \
          (common_tangent common  first second 4))",
        crate::SCHEMA_VERSION,
    );
    let project = load(&source).expect("common tangent project");
    assert!(matches!(
        project
            .construction
            .evaluate()
            .expect("evaluation")
            .object(&Label::parse("common").expect("label")),
        Some(geodesic_core::GeometricObject::Line(_))
    ));
    assert!(
        load(&source.replace(
            "(common_tangent common  first second 4)",
            "(common_tangent common first second 5)"
        ))
        .is_err(),
    );
    assert!(load("(geodesic 15 (point O 0 0) (point A 1 0) (point P 2 0) (circle_center_point c O A) (tangent t P c 1))").is_err());
    assert!(
        load(&source.replace(
            "(common_tangent common  first second 4)",
            "(common_tangent common first second 4 extra)"
        ))
        .is_err(),
    );
}

#[test]
fn remaining_tangent_forms_round_trip_with_exclusions() {
    let source = format!(
        "(geodesic {} \
          (point O 0 0) (point A 1 0) (point P 2 0) \
          (circle_center_point circle O A) \
          (line marked 0.5 0.8660254037844386 -1) \
          (tangent_remaining remaining P circle 1 marked))",
        crate::SCHEMA_VERSION,
    );
    let project = load(&source).expect("remaining tangent project");
    assert!(matches!(
        project
            .construction
            .evaluate()
            .expect("evaluation")
            .object(&Label::parse("remaining").expect("label")),
        Some(geodesic_core::GeometricObject::Line(_))
    ));
    let saved = save(&project);
    assert!(saved.contains("(tangent_remaining remaining P circle 1 marked)"));
    assert!(load(&saved).is_ok());
    assert!(
        load(&source.replace(
            &format!("(geodesic {}", crate::SCHEMA_VERSION),
            "(geodesic 21"
        ))
        .is_err(),
    );

    let common_source = format!(
        "(geodesic {} \
          (point O1 -3 0) (point A1 -2 0) \
          (point O2 3 0) (point A2 4 0) \
          (circle_center_point first O1 A1) \
          (circle_center_point second O2 A2) \
          (line marked 0 1 -1) \
          (common_tangent_remaining remaining first second 1 marked))",
        crate::SCHEMA_VERSION,
    );
    let common = load(&common_source).expect("remaining common tangent project");
    assert!(matches!(
        common
            .construction
            .evaluate()
            .expect("evaluation")
            .object(&Label::parse("remaining").expect("label")),
        Some(geodesic_core::GeometricObject::Line(_))
    ));
    let saved = save(&common);
    assert!(saved.contains("(common_tangent_remaining remaining first second 1 marked)"));
    assert!(load(&saved).is_ok());
}

fn common_tangent_source(version: u32, second_x: f64) -> String {
    format!(
        "(geodesic {version} \
          (point O1 0 0) (point O2 {second_x} 0) \
          (point A1 1 0) (point A2 {second_radius} 0) \
          (circle_center_point first O1 A1) \
          (circle_center_point second O2 A2) \
          (common_tangent common_1 first second 1) \
          (common_tangent common_2 first second 2) \
          (common_tangent common_3 first second 3) \
          (common_tangent common_4 first second 4))",
        second_radius = second_x + 1.0,
    )
}

fn common_tangent_lines(
    project: &geodesic_document::Project,
) -> Vec<geodesic_core::ProjectiveLine> {
    let snapshot = project.construction.evaluate().expect("evaluation");
    (1..=4)
        .map(|index| {
            let label = Label::parse(format!("common_{index}")).expect("label");
            let Some(geodesic_core::GeometricObject::Line(line)) = snapshot.object(&label) else {
                panic!("common tangent {index}");
            };
            line
        })
        .collect()
}

fn equivalent_lines(
    first: geodesic_core::ProjectiveLine,
    second: geodesic_core::ProjectiveLine,
) -> bool {
    let [first_a, first_b, first_c] = first.coefficients();
    let [second_a, second_b, second_c] = second.coefficients();
    geodesic_core::ProjectivePoint::new(first_a, first_b, first_c)
        .expect("line point")
        .is_equivalent_to(
            geodesic_core::ProjectivePoint::new(second_a, second_b, second_c).expect("line point"),
        )
}

#[test]
fn common_tangent_branch_state_round_trips_without_swapping_slots() {
    let project = load(&common_tangent_source(crate::SCHEMA_VERSION, 4.0)).expect("project");
    let before = common_tangent_lines(&project);
    let saved = save(&project);
    assert!(
        saved.contains("(common_tangent_state first second"),
        "{saved}",
    );
    assert_eq!(saved.matches("(slot ").count(), 4, "{saved}");
    let restored = load(&saved).expect("reload");
    let after = common_tangent_lines(&restored);
    assert!(
        before
            .into_iter()
            .zip(after)
            .all(|(first, second)| equivalent_lines(first, second)),
        "common tangent slots changed after reload",
    );
    assert_eq!(save(&restored), saved);
}

#[test]
fn point_on_remaining_tangent_survives_preview_history_and_reload() {
    use geodesic_core::GeoCommand;

    let source = format!(
        "(geodesic {} \
         (point a -2.726 -1.151) (point b -0.111 -1.197) \
         (circle_diameter circle a b) \
         (tangent_at_point tangent b circle) \
         (point_on_locus contact tangent -1.3429591735134554) \
         (tangent_remaining remaining contact circle 1 tangent) \
         (point_on_locus attached remaining 4.426408753850497))",
        crate::SCHEMA_VERSION,
    );
    let mut project = load(&source).expect("project");
    let attached = Label::parse("attached").expect("label");
    let position = |project: &geodesic_document::Project| {
        let snapshot = project.construction.evaluate().expect("snapshot");
        let Some(GeometricObject::Point(point)) = snapshot.object(&attached) else {
            panic!("attached point");
        };
        point
    };
    let before = position(&project);
    let command = GeoCommand::MovePoint {
        label: Label::parse("b").expect("label"),
        point: ProjectivePoint::real_affine(-1.1, 0.9),
    };
    let preview = project
        .construction
        .preview_construction(command.clone(), None)
        .expect("preview");
    project
        .construction
        .apply_with_preview(command, &preview)
        .expect("commit");
    let after = position(&project);
    let restored = load(&save(&project)).expect("reload");
    assert!(after.is_equivalent_to(position(&restored)));
    project.construction.undo().expect("undo");
    assert!(before.is_equivalent_to(position(&project)));
    project.construction.redo().expect("redo");
    assert!(after.is_equivalent_to(position(&project)));
}

#[test]
fn repeated_common_tangent_slots_round_trip_with_multiplicity() {
    let project = load(&common_tangent_source(crate::SCHEMA_VERSION, 2.0)).expect("project");
    let saved = save(&project);
    assert_eq!(saved.matches("(slot ").count(), 4, "{saved}");
    let restored = load(&saved).expect("reload");
    assert_eq!(save(&restored), saved);
    let lines = common_tangent_lines(&restored);
    assert!(
        lines
            .windows(2)
            .any(|pair| equivalent_lines(pair[0], pair[1])),
    );
}

#[test]
fn swapped_common_tangent_input_has_canonical_state_pair() {
    let source = common_tangent_source(crate::SCHEMA_VERSION, 4.0).replace(
        "(common_tangent common_1 first second 1)",
        "(common_tangent common_1 second first 1)",
    );
    let project = load(&source).expect("project");
    let saved = save(&project);
    assert!(
        saved.contains("(common_tangent_state first second"),
        "{saved}",
    );
    assert!(
        !saved.contains("(common_tangent_state second first"),
        "{saved}",
    );
    assert_eq!(save(&load(&saved).expect("reload")), saved);
}

#[test]
fn common_tangent_state_normalizes_projective_anchors_before_save() {
    let mut project = load(&common_tangent_source(crate::SCHEMA_VERSION, 4.0)).expect("project");
    let Some((first, second, anchors)) = project.construction.common_tangent_branch_states().next()
    else {
        panic!("common tangent state");
    };
    let first = first.clone();
    let second = second.clone();
    let anchors = anchors
        .iter()
        .map(|anchor| {
            anchor.map(|point| {
                let [x, y, z] = point.coordinates();
                geodesic_core::ProjectivePoint::new(x * 7.0, y * 7.0, z * 7.0)
                    .expect("scaled anchor")
            })
        })
        .collect();
    project
        .construction
        .restore_common_tangent_branches(&first, &second, anchors)
        .expect("restore scaled state");
    let saved = save(&project);
    let reopened = load(&saved).expect("reload");
    assert_eq!(save(&reopened), saved);
    assert!(saved.contains("(point 0 0 1 0 -1 0)"), "{saved}");
    assert!(!saved.contains("(point 0 0 7 0 -7 0)"), "{saved}");
}

#[test]
fn common_tangent_state_survives_preview_undo_and_redo_save() {
    use geodesic_core::{GeoCommand, ProjectivePoint};

    let mut project = load(&common_tangent_source(crate::SCHEMA_VERSION, 4.0)).expect("project");
    let move_command = GeoCommand::MovePoint {
        label: Label::parse("O2").expect("label"),
        point: ProjectivePoint::real_affine(4.1, 0.0),
    };
    let preview = project
        .construction
        .preview_construction(move_command.clone(), None)
        .expect("preview");
    project
        .construction
        .apply_with_preview(move_command, &preview)
        .expect("commit preview");
    let committed = save(&project);
    assert!(
        committed.contains("(common_tangent_state first second"),
        "{committed}",
    );
    load(&committed).expect("reload committed");

    project.construction.undo().expect("undo");
    let undone = save(&project);
    assert!(
        undone.contains("(common_tangent_state first second"),
        "{undone}",
    );
    load(&undone).expect("reload undone");

    project.construction.redo().expect("redo");
    let redone = save(&project);
    assert!(
        redone.contains("(common_tangent_state first second"),
        "{redone}",
    );
    assert_eq!(save(&load(&redone).expect("reload redone")), redone);
}

#[test]
fn common_tangent_branches_survive_real_complex_real_preview_and_reload() {
    use geodesic_core::{GeoCommand, ProjectivePoint};

    let mut project = load(&fixed_common_tangent_source()).expect("project");
    let initial = common_tangent_lines(&project);
    let move_inside = GeoCommand::MovePoint {
        label: Label::parse("O2").expect("label"),
        point: ProjectivePoint::real_affine(1.5, 0.0),
    };
    let preview = project
        .construction
        .preview_construction(move_inside.clone(), None)
        .expect("complex preview");
    assert_complex_common_tangent_preview(&preview);
    project
        .construction
        .apply_with_preview(move_inside, &preview)
        .expect("commit complex preview");
    project
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("O2").expect("label"),
            point: ProjectivePoint::real_affine(4.0, 0.0),
        })
        .expect("restore separated circles");
    let restored = common_tangent_lines(&project);
    assert!(
        initial
            .iter()
            .zip(&restored)
            .all(|(before, after)| equivalent_lines(*before, *after)),
        "branches changed after the real/complex/real preview chain",
    );

    let saved = save(&project);
    let reopened = load(&saved).expect("reload");
    let reopened_lines = common_tangent_lines(&reopened);
    assert!(
        restored
            .iter()
            .zip(reopened_lines)
            .all(|(before, after)| equivalent_lines(*before, after)),
        "branch anchors changed after reload",
    );
}

fn fixed_common_tangent_source() -> String {
    format!(
        "(geodesic {} \
          (point O1 0 0) (point O2 4 0) \
          (circle_center_radius first O1 1) \
          (circle_center_radius second O2 1) \
          (common_tangent common_1 first second 1) \
          (common_tangent common_2 first second 2) \
          (common_tangent common_3 first second 3) \
          (common_tangent common_4 first second 4))",
        crate::SCHEMA_VERSION,
    )
}

fn assert_complex_common_tangent_preview(construction: &geodesic_core::Construction) {
    use geodesic_core::Renderability;

    let snapshot = construction.evaluate().expect("complex preview snapshot");
    for index in 3..=4 {
        let Some(geodesic_core::GeometricObject::Line(line)) =
            snapshot.object(&Label::parse(format!("common_{index}")).expect("label"))
        else {
            panic!("complex common tangent {index}");
        };
        assert_eq!(line.renderability(), Renderability::NonReal);
    }
}

#[test]
fn malformed_common_tangent_states_are_rejected() {
    let definitions = common_tangent_source(crate::SCHEMA_VERSION, 4.0);
    let definitions = definitions
        .split("(common_tangent common_1")
        .next()
        .expect("definitions");
    for state in [
        "(common_tangent_state first second (slot none none none) (slot none none none) (slot none none none))",
        "(common_tangent_state first second (slot (point 0 0 0 0 0 0) renderable outer) (slot none none none) (slot none none none) (slot none none none))",
        "(common_tangent_state first second (slot none renderable outer) (slot none none none) (slot none none none) (slot none none none))",
        "(common_tangent_state first second (slot none none none) (slot none none none) (slot none none none) (slot none invalid outer))",
        "(common_tangent_state second first (slot none none none) (slot none none none) (slot none none none) (slot none none none))",
        "(common_tangent_state first missing (slot none none none) (slot none none none) (slot none none none) (slot none none none))",
    ] {
        let source = format!("{definitions}{state})");
        assert!(load(&source).is_err(), "{source}");
    }
}

#[test]
fn schema_16_common_tangents_migrate_with_initialized_branch_state() {
    let project = load(&common_tangent_source(16, 4.0)).expect("legacy project");
    let saved = save(&project);
    assert!(
        saved.starts_with(&format!("(geodesic {}", crate::SCHEMA_VERSION)),
        "{saved}",
    );
    assert!(
        saved.contains("(common_tangent_state first second"),
        "{saved}",
    );
    assert_eq!(save(&load(&saved).expect("reload")), saved);
}

#[test]
fn schema_17_common_tangent_groups_are_read_but_not_saved() {
    let mut source = common_tangent_source(17, 4.0);
    source.pop();
    source.push_str(
        " (common_tangent_state first second \
         (slot none renderable outer) \
         (slot none not_renderable inner) \
         (slot none not_renderable unclassified) \
         (slot none none none)))",
    );

    let project = load(&source).expect("legacy grouped state");
    let saved = save(&project);
    assert!(
        saved.contains("(common_tangent_state first second"),
        "{saved}",
    );
    assert_eq!(saved.matches("(slot ").count(), 4, "{saved}");
    assert!(!saved.contains("renderable"), "{saved}");
    assert!(!saved.contains("outer"), "{saved}");
}

#[test]
fn round_trips_diameter_circles_and_perpendicular_feet() {
    let source = "(geodesic 12 (point A 0 0) (point B 4 0) (point P 1 3) (line_through AB A B) (circle_diameter c A B) (perpendicular_foot F P AB))";
    let project = load(source).expect("project");
    assert_eq!(evaluated_object_count(&project), 6);
    let saved = save(&project);
    assert!(saved.contains("(circle_diameter c A B)"), "{saved}");
    assert!(saved.contains("(perpendicular_foot F P AB)"), "{saved}");
    let restored = load(&saved).expect("round trip");
    assert_eq!(save(&restored), saved, "serialization stays deterministic");
    assert_eq!(
        restored.construction.evaluate().expect("evaluation"),
        project.construction.evaluate().expect("evaluation"),
    );
    let Some(geodesic_core::GeometricObject::Point(foot)) = restored
        .construction
        .evaluate()
        .expect("evaluation")
        .object(&Label::parse("F").expect("label"))
    else {
        panic!("perpendicular foot");
    };
    assert!(foot.is_equivalent_to(geodesic_core::ProjectivePoint::real_affine(1.0, 0.0)));
}

#[test]
fn round_trips_both_line_angle_bisector_outputs_once() {
    let source = "(geodesic 1 (line horizontal 0 1 0) (line vertical 1 0 0) (line_angle_bisectors bisector_sum bisector_difference horizontal vertical))";
    let project = load(source).expect("project");
    assert_eq!(evaluated_object_count(&project), 4);
    let saved = save(&project);
    assert_eq!(saved.matches("line_angle_bisectors").count(), 1);
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn round_trips_intersection_branches_and_defaults_legacy_forms_to_the_first() {
    let project = load(
        "(geodesic 1 (point O 0 0) (circle_center_radius c O 2) (line l 0 1 0) (intersection first l c) (intersection second l c 2))",
    )
    .expect("project");
    let saved = save(&project);
    assert!(saved.contains("(intersection first l c 1)"), "{saved}");
    assert!(saved.contains("(intersection second l c 2)"), "{saved}");
    let restored = load(&saved).expect("round trip");
    assert_eq!(
        restored.construction.definitions().collect::<Vec<_>>(),
        project.construction.definitions().collect::<Vec<_>>(),
    );
}

#[test]
fn legacy_intersection_identity_survives_motion_save_and_reload() {
    use geodesic_core::{GeoCommand, ProjectivePoint};
    let angle = 14.0_f64.to_radians();
    let source = format!(
        "(geodesic 13 (point A 0 0) (point B {} {}) (circle_center_radius c A 2) (circle_center_radius d B 2) (intersection X c d 1))",
        2.0 * angle.cos(),
        2.0 * angle.sin(),
    );
    let mut project = load(&source).expect("legacy project");
    let x = Label::parse("X").expect("label");
    let point = |project: &geodesic_document::Project| {
        let Some(GeometricObject::Point(point)) = project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&x)
        else {
            panic!("expected intersection");
        };
        point
    };
    let before = point(&project);
    let angle = 16.0_f64.to_radians();
    project
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(2.0 * angle.cos(), 2.0 * angle.sin()),
        })
        .expect("move");
    let moved = point(&project);
    let saved = save(&project);
    assert!(saved.contains("(intersection_state c d"), "{saved}");
    let restored = load(&saved).expect("reload");
    assert!(point(&restored).is_equivalent_to(moved));
    project.construction.undo().expect("undo");
    assert!(point(&project).is_equivalent_to(before));
    project.construction.redo().expect("redo");
    assert!(point(&project).is_equivalent_to(moved));
}

#[test]
fn distant_circle_branches_and_exclusions_survive_save_and_reload() {
    use geodesic_core::{GeoCommand, ProjectivePoint};
    let mut project = load(
        "(geodesic 14 (point A 1000000000 0) (point B 1000000002 0) \
         (circle_center_radius c A 2) (circle_center_radius d B 2) \
         (intersection E c d 1) (intersection F c d 2) \
         (intersection_remaining R c d 1 E builtin::I builtin::J))",
    )
    .expect("project");
    project
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(1e9 + 2.0, 0.1),
        })
        .expect("move");
    let restored = load(&save(&project)).expect("reload");
    for name in ["E", "F", "R"] {
        let point = |project: &geodesic_document::Project| {
            let Some(GeometricObject::Point(point)) = project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&Label::parse(name).expect("label"))
            else {
                panic!("missing {name}");
            };
            point
        };
        assert!(point(&project).is_equivalent_to(point(&restored)), "{name}");
    }
}

fn assert_circular_root(
    snapshot: &geodesic_core::GeometrySnapshot,
    roots: &[(u32, geodesic_core::ProjectivePoint)],
    name: &str,
    x: f64,
) {
    use geodesic_core::GeometricObject;
    let Some(GeometricObject::Point(point)) = snapshot.object(&Label::parse(name).expect("label"))
    else {
        panic!("missing builtin");
    };
    let count = roots
        .iter()
        .filter(|(_, root)| root.is_equivalent_to(point))
        .count();
    assert_eq!(count, 1, "{x} {name}: {roots:?}");
    let [point_x, point_y, _] = point.coordinates();
    let residual = roots
        .iter()
        .filter_map(|(_, root)| {
            let [root_x, root_y, root_z] = root.coordinates();
            (root_z.norm() == 0.0).then(|| {
                (root_x * point_y - root_y * point_x).norm() / root_x.norm().max(root_y.norm())
            })
        })
        .fold(f64::INFINITY, f64::min);
    eprintln!("point_3.x={x}: {name} minimum projective residual={residual:e}");
    assert!(
        residual <= geodesic_core::STANDARD_PRECISION,
        "{x} {name}: {residual:e}",
    );
    for track in ["circle_1", "circle_three_points_1"] {
        assert!(
            snapshot
                .object(&Label::parse(track).expect("label"))
                .expect("circle")
                .is_incident_with(point),
            "{x} {name}: {track}",
        );
    }
}

fn reported_excircle_source(x: f64) -> String {
    format!(
            "(geodesic 14
              (point point_1 -1.064091682434082 6.204301834106445)
              (point point_2 -1.7527343034744263 3.6624999046325684)
              (point point_3 {x} 3.5057578086853027)
              (etc_center_extraversion point_4 1 point_1 point_2 point_3 a)
              (circle_three_points circle_three_points_1 point_1 point_2 point_3)
              (line_through line_1 point_2 point_3)
              (perpendicular_foot perpendicular_foot_1 point_4 line_1)
              (circle_center_point circle_1 point_4 perpendicular_foot_1)
              (intersection_remaining intersection_1 circle_1 circle_three_points_1 1 builtin::I builtin::J)
              (line_through line_2 point_1 intersection_1)
              (line_through line_3 intersection_1 point_4))",
    )
}

#[test]
fn reported_excircle_document_keeps_both_circular_exclusions_across_nearby_positions() {
    for x in [
        1.141_337_990_760_803_2,
        1.141_438_007_354_736_3,
        1.141_538_023_948_669_4,
    ] {
        let project = load(&reported_excircle_source(x)).expect("user project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        for name in ["intersection_1", "line_2", "line_3"] {
            assert!(
                snapshot
                    .object(&Label::parse(name).expect("label"))
                    .is_some(),
                "{x} {name}: {:?}",
                snapshot.undefined().collect::<Vec<_>>(),
            );
        }
        let first = Label::parse("circle_1").expect("label");
        let second = Label::parse("circle_three_points_1").expect("label");
        let roots = project
            .construction
            .remaining_intersection_candidates(&first, &second, &[])
            .expect("all occurrences");
        assert_eq!(roots.len(), 4, "{x}: {roots:?}");
        eprintln!("point_3.x={x}: intersection occurrences={roots:?}");
        for name in ["builtin::I", "builtin::J"] {
            assert_circular_root(&snapshot, &roots, name, x);
        }
        let remaining = project
            .construction
            .remaining_intersection_candidates(
                &first,
                &second,
                &[
                    Label::parse("builtin::I").expect("I"),
                    Label::parse("builtin::J").expect("J"),
                ],
            )
            .expect("excluded circular points");
        assert_eq!(remaining.len(), 2, "{x}: {remaining:?}");
    }
}

#[test]
fn million_unit_line_circle_exclusions_survive_save_and_reload() {
    use geodesic_core::GeometricObject;
    let project = load(
        "(geodesic 14 (point O 1000000 0) (circle_center_radius c O 2) (line l 0 1 0) \
         (intersection X l c 1) (intersection Y l c 2) \
         (intersection_remaining RX l c 1 X) (intersection_remaining RY l c 1 Y))",
    )
    .expect("project");
    let restored = load(&save(&project)).expect("reload");
    for project in [&project, &restored] {
        let snapshot = project.construction.evaluate().expect("snapshot");
        let point = |name| {
            let Some(GeometricObject::Point(point)) =
                snapshot.object(&Label::parse(name).expect("label"))
            else {
                panic!("missing {name}");
            };
            point
        };
        let (x, y) = (point("X"), point("Y"));
        assert!(!x.is_equivalent_to(y));
        assert!(point("RX").is_equivalent_to(y));
        assert!(point("RY").is_equivalent_to(x));
    }
}

#[test]
fn ill_conditioned_circle_ellipse_stays_explicitly_undefined_after_reload() {
    use geodesic_core::{EvaluationError, ProjectiveError};
    let project = load(
        "(geodesic 14 (point O 0 0) (point A 1000000000 0) \
         (point F1 -1 0) (point F2 1 0) (point P 0 2) (point E 1000000000 2) \
         (circle_center_radius c A 2) (ellipse e0 F1 F2 P) \
         (transformed e e0 (translate O A)) \
         (intersection X c e 1) (intersection Y e c 1) \
         (intersection_remaining R c e 1 E))",
    )
    .expect("project");
    let restored = load(&save(&project)).expect("reload");
    for project in [&project, &restored] {
        let snapshot = project.construction.evaluate().expect("snapshot");
        for name in ["X", "Y", "R"] {
            assert!(
                snapshot.undefined().any(|(label, error)| {
                    label == &Label::parse(name).expect("label")
                        && matches!(
                            error,
                            EvaluationError::Projective {
                                source: ProjectiveError::UnreliableConicIntersection,
                                ..
                            }
                        )
                }),
                "{name}: {:?}",
                snapshot.undefined().collect::<Vec<_>>(),
            );
        }
    }
}

#[test]
fn legacy_intersection_keeps_old_initial_order_before_migration() {
    use geodesic_core::{GeometricObject, ProjectivePoint};
    let forms = "(point O 0 0) (circle_center_radius c O 2) (line l 0 -1 0) (intersection X l c 1)";
    let legacy = load(&format!("(geodesic 13 {forms})")).expect("legacy");
    let native = load(&format!("(geodesic 14 {forms})")).expect("native");
    let point = |project: &geodesic_document::Project| {
        let Some(GeometricObject::Point(point)) = project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("X").expect("label"))
        else {
            panic!("missing intersection");
        };
        point
    };
    assert!(point(&legacy).is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)));
    assert!(point(&native).is_equivalent_to(ProjectivePoint::real_affine(-2.0, 0.0)));
    let restored = load(&save(&legacy)).expect("migrated reload");
    assert!(point(&restored).is_equivalent_to(point(&legacy)));
}

#[test]
fn v14_opposite_pair_states_keep_both_ordinary_branch_mappings() {
    use geodesic_core::{GeometricObject, ProjectivePoint};
    let project = load(
        "(geodesic 14 (point O 0 0) (circle_center_radius c O 2) (line l 0 1 0) \
         (intersection X l c 1) (intersection Y c l 1) \
         (intersection_state l c (point 2 0 0 0 1 0) (point -2 0 0 0 1 0)) \
         (intersection_state c l (point -2 0 0 0 1 0) (point 2 0 0 0 1 0)))",
    )
    .expect("v14 state");
    let restored = load(&save(&project)).expect("v15 reload");
    for project in [&project, &restored] {
        let snapshot = project.construction.evaluate().expect("snapshot");
        for (name, expected) in [("X", 2.0), ("Y", -2.0)] {
            let Some(GeometricObject::Point(point)) =
                snapshot.object(&Label::parse(name).expect("label"))
            else {
                panic!(
                    "missing {name}: {:?}",
                    snapshot.undefined().collect::<Vec<_>>(),
                );
            };
            assert!(
                point.is_equivalent_to(ProjectivePoint::real_affine(expected, 0.0)),
                "{name}: {point:?}",
            );
        }
    }
}

type SparseLegacyCase = (&'static str, &'static str, &'static str, &'static str, f64);

const SPARSE_LEGACY_CASES: [SparseLegacyCase; 5] = [
    (
        "2",
        "1",
        "none (point 2 0 0 0 1 0)",
        "(point -2 0 0 0 1 0) none",
        -2.0,
    ),
    (
        "1",
        "2",
        "(point 2 0 0 0 1 0) none",
        "none (point -2 0 0 0 1 0)",
        -2.0,
    ),
    (
        "2",
        "1",
        "none (point 2 0 0 0 1 0)",
        "(point 2 0 0 0 1 0) none",
        2.0,
    ),
    (
        "2",
        "1",
        "none (point 1.5 0 0 0 1 0)",
        "(point -1.5 0 0 0 1 0) none",
        -2.0,
    ),
    (
        "2",
        "1",
        "none (point 1.5 0 0 0 1 0)",
        "(point 2.2 0 0 0 1 0) none",
        2.0,
    ),
];

fn assert_migration_points(
    project: &geodesic_document::Project,
    expected: &[(&str, geodesic_core::ProjectivePoint)],
    context: &str,
) {
    let snapshot = project.construction.evaluate().expect("snapshot");
    for (name, expected) in expected {
        let Some(geodesic_core::GeometricObject::Point(point)) =
            snapshot.object(&Label::parse(*name).expect("label"))
        else {
            panic!(
                "{context}: {name} undefined: {:?}",
                snapshot.undefined().collect::<Vec<_>>(),
            );
        };
        assert!(
            point.is_equivalent_to(*expected),
            "{context}: {name} expected {expected:?}, got {point:?}",
        );
    }
}

#[test]
fn v14_sparse_opposite_anchors_match_geometric_roots_in_either_order() {
    for case in SPARSE_LEGACY_CASES {
        assert_sparse_legacy_case(case);
    }
}

fn assert_sparse_legacy_case((x_branch, y_branch, forward, reverse, y_expected): SparseLegacyCase) {
    use geodesic_core::ProjectivePoint;
    let forward = format!("(intersection_state c l {forward})");
    let reverse = format!("(intersection_state l c {reverse})");
    for states in [
        format!("{forward} {reverse}"),
        format!("{reverse} {forward}"),
    ] {
        let source = format!(
            "(geodesic 14 (point O 0 0) (circle_center_radius c O 2) (line l 0 1 0) \
             (intersection X c l {x_branch}) (intersection Y l c {y_branch}) \
             (intersection_remaining R c l 1 X) (intersection_remaining S l c 1 Y) {states})",
        );
        let project = load(&source).expect("v14");
        let reopened = load(&save(&project)).expect("v15 reload");
        for project in [&project, &reopened] {
            let expected = [
                ("X", 2.0),
                ("Y", y_expected),
                ("R", -2.0),
                ("S", -y_expected),
            ]
            .map(|(name, x)| (name, ProjectivePoint::real_affine(x, 0.0)));
            assert_migration_points(project, &expected, &states);
        }
    }
}

#[test]
fn v14_sparse_opposite_anchors_survive_an_undefined_pair_and_reopen() {
    use geodesic_core::{GeoCommand, ProjectivePoint};
    let upper = "(point 1 0 1.7320508075688772 0 1 0)";
    let lower = "(point 1 0 -1.7320508075688772 0 1 0)";
    let forward = format!("(intersection_state c d none {upper} none none)");
    let reverse = format!("(intersection_state d c {lower} none none none)");
    for states in [
        format!("{forward} {reverse}"),
        format!("{reverse} {forward}"),
    ] {
        let source = format!(
            "(geodesic 14 (point A 0 0) (point B 0 0) \
             (circle_center_radius c A 2) (circle_center_radius d B 2) \
             (intersection X c d 2) (intersection Y d c 1) \
             (intersection_remaining R c d 1 builtin::I builtin::J X) {states})",
        );
        let project = load(&source).expect("v14");
        let reopened = load(&save(&project)).expect("v15 reload");
        for mut project in [project, reopened] {
            project
                .construction
                .apply(GeoCommand::MovePoint {
                    label: Label::parse("B").expect("label"),
                    point: ProjectivePoint::real_affine(2.0, 0.0),
                })
                .expect("separate");
            let expected = [
                ("X", 3.0_f64.sqrt()),
                ("Y", -3.0_f64.sqrt()),
                ("R", -3.0_f64.sqrt()),
            ]
            .map(|(name, y)| (name, ProjectivePoint::real_affine(1.0, y)));
            assert_migration_points(&project, &expected, &states);
        }
    }
}

#[test]
fn v14_existing_ordinary_anchors_do_not_change_remaining_initial_sort() {
    use geodesic_core::{GeometricObject, ProjectivePoint};
    let project = load(
        "(geodesic 14 (point O 0 0) (circle_center_radius c O 2) (line l 0 -1 0) \
         (intersection X l c 1) (intersection_remaining R l c 1) \
         (intersection_state l c (point 2 0 0 0 1 0) (point -2 0 0 0 1 0)))",
    )
    .expect("v14");
    let restored = load(&save(&project)).expect("v15");
    for project in [&project, &restored] {
        let snapshot = project.construction.evaluate().expect("snapshot");
        for (name, expected) in [("X", 2.0), ("R", -2.0)] {
            let Some(GeometricObject::Point(point)) =
                snapshot.object(&Label::parse(name).expect("label"))
            else {
                panic!("missing {name}");
            };
            assert!(
                point.is_equivalent_to(ProjectivePoint::real_affine(expected, 0.0)),
                "{name}: {point:?}",
            );
        }
    }
}

#[test]
fn remaining_branches_keep_identity_through_motion_save_and_reload() {
    use geodesic_core::{GeoCommand, ProjectivePoint};
    let angle = 14.0_f64.to_radians();
    let mut project = load(&format!(
        "(geodesic 14 (point A 0 0) (point B {} {}) \
         (circle_center_radius c A 2) (circle_center_radius d B 2) \
         (intersection_remaining X c d 1 builtin::I builtin::J) \
         (intersection_remaining Y d c 2 builtin::I builtin::J))",
        2.0 * angle.cos(),
        2.0 * angle.sin(),
    ))
    .expect("project");
    let before = [
        remaining_test_point(&project, "X"),
        remaining_test_point(&project, "Y"),
    ];
    let angle = 16.0_f64.to_radians();
    project
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(2.0 * angle.cos(), 2.0 * angle.sin()),
        })
        .expect("move");
    for (index, name) in ["X", "Y"].into_iter().enumerate() {
        let [x, y, z] = remaining_test_point(&project, name).coordinates();
        let [old_x, old_y, old_z] = before[index].coordinates();
        assert!(
            ((x / z - old_x / old_z).norm()).hypot((y / z - old_y / old_z).norm()) < 0.1,
            "{name}",
        );
    }
    let saved = save(&project);
    assert!(!saved.contains("(intersection_views"), "{saved}");
    let restored = load(&saved).expect("reload");
    for name in ["X", "Y"] {
        let before = remaining_test_point(&project, name);
        let after = remaining_test_point(&restored, name);
        assert!(
            before.is_equivalent_to(after),
            "{name}: before={before:?} after={after:?} saved={}",
            save(&project),
        );
    }
}

fn remaining_test_point(project: &geodesic_document::Project, name: &str) -> ProjectivePoint {
    let snapshot = project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&Label::parse(name).expect("label"))
    else {
        panic!(
            "missing {name}: {:?}",
            snapshot.undefined().collect::<Vec<_>>(),
        );
    };
    point
}

#[test]
fn legacy_intersection_views_migrate_into_branch_numbers_without_resaving_views() {
    let source = "(geodesic 15 \
        (point O 0 0) (circle_center_radius c O 2) (line l 0 1 0) \
        (intersection X c l 1) (intersection Y l c 1) \
        (intersection_remaining R c l 1) \
        (intersection_state c l (point 2 0 0 0 1 0) (point -2 0 0 0 1 0)) \
        (intersection_views c l (forward 2 1) (reverse 2 1) (remaining 2 1)))";
    let legacy = load(source).expect("legacy views");
    let original = legacy.clone();
    let legacy_snapshot = legacy.construction.evaluate().expect("legacy snapshot");
    let saved = save(&legacy);
    assert_eq!(
        legacy, original,
        "saving must not mutate the original project",
    );
    assert!(!saved.contains("(intersection_views"), "{saved}");
    let reopened = load(&saved).expect("reopened migrated views");
    let reopened_snapshot = reopened.construction.evaluate().expect("reopened snapshot");
    for name in ["X", "Y", "R"] {
        assert_eq!(
            legacy_snapshot.object(&Label::parse(name).expect("label")),
            reopened_snapshot.object(&Label::parse(name).expect("label")),
            "{name} changed during view migration: {saved}",
        );
    }
}

#[test]
fn remaining_shared_roots_continue_the_same_path_after_reopening() {
    use geodesic_core::{GeoCommand, GeometricObject, ProjectivePoint};
    let mut project = load(
        "(geodesic 14 (point A 0 0) (point B 2 0) \
         (circle_center_radius c A 2) (circle_center_radius d B 2) \
         (intersection_remaining R c d 1 builtin::I builtin::J) \
         (intersection_remaining S d c 2 builtin::I builtin::J))",
    )
    .expect("project");
    let step = |project: &mut geodesic_document::Project, degrees: f64| {
        let angle = degrees.to_radians();
        project
            .construction
            .apply(GeoCommand::MovePoint {
                label: Label::parse("B").expect("label"),
                point: ProjectivePoint::real_affine(2.0 * angle.cos(), 2.0 * angle.sin()),
            })
            .expect("move");
    };
    for degrees in [5.0, 10.0, 15.0, 20.0] {
        step(&mut project, degrees);
    }
    let mut reopened = load(&save(&project)).expect("reopen");
    for degrees in (25..=200).step_by(5) {
        step(&mut project, f64::from(degrees));
        step(&mut reopened, f64::from(degrees));
        let original = project.construction.evaluate().expect("original");
        let restored = reopened.construction.evaluate().expect("restored");
        for name in ["R", "S"] {
            let label = Label::parse(name).expect("label");
            let (Some(GeometricObject::Point(first)), Some(GeometricObject::Point(second))) =
                (original.object(&label), restored.object(&label))
            else {
                panic!("{degrees} {name} undefined");
            };
            assert!(
                first.is_equivalent_to(second),
                "{degrees} {name}: {first:?} / {second:?}",
            );
        }
    }
}

#[test]
fn tangent_save_keeps_shared_anchors_for_ordinary_and_remaining_branches() {
    use geodesic_core::{GeoCommand, GeometricObject, ProjectivePoint};
    let mut project = load(
        "(geodesic 14 (point A 0 0) (point B 3.9 0) \
         (circle_center_radius c A 2) (circle_center_radius d B 2) \
         (intersection X c d 1) (intersection Y d c 2) \
         (intersection_remaining R c d 1 builtin::I builtin::J) \
         (intersection_remaining S d c 2 builtin::I builtin::J))",
    )
    .expect("project");
    let point = |project: &geodesic_document::Project, name: &str| {
        let Some(GeometricObject::Point(point)) = project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse(name).expect("label"))
        else {
            panic!("missing {name}");
        };
        point
    };
    let names = ["X", "Y", "R", "S"];
    let before = names.map(|name| point(&project, name));
    project
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(4.0, 0.0),
        })
        .expect("tangent");
    let mut restored = load(&save(&project)).expect("reload tangent");
    restored
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(3.9, 0.0),
        })
        .expect("separate");
    for (name, expected) in names.into_iter().zip(before) {
        let actual = point(&restored, name);
        assert!(
            actual.is_equivalent_to(expected),
            "{name}: {expected:?} -> {actual:?}",
        );
    }
}

#[test]
fn point_tangent_slots_round_trip_and_continue_after_motion() {
    use geodesic_core::{GeoCommand, GeometricObject, ProjectivePoint};
    let source = "(geodesic 19 \
        (point O 0 0) (point A 1 0) (point P 2 0) \
        (circle_center_point c O A) \
        (tangent t1 P c 1) (tangent t2 P c 2))";
    let mut project = load(source).expect("project");
    let saved = save(&project);
    assert!(saved.contains("(point_tangent_state P c"));
    let mut restored = load(&saved).expect("reload");
    let move_point = |project: &mut geodesic_document::Project| {
        project
            .construction
            .apply(GeoCommand::MovePoint {
                label: Label::parse("P").expect("point"),
                point: ProjectivePoint::real_affine(2.1, 0.0),
            })
            .expect("move point");
    };
    move_point(&mut project);
    move_point(&mut restored);
    for name in ["t1", "t2"] {
        let label = Label::parse(name).expect("tangent");
        let Some(GeometricObject::Line(expected)) = project
            .construction
            .evaluate()
            .expect("project snapshot")
            .object(&label)
        else {
            panic!("{name} missing from project");
        };
        let Some(GeometricObject::Line(actual)) = restored
            .construction
            .evaluate()
            .expect("restored snapshot")
            .object(&label)
        else {
            panic!("{name} missing from restored project");
        };
        assert!(
            expected.is_equivalent_to(actual),
            "{name} changed after reload",
        );
    }
}

#[test]
fn tangent_at_point_round_trips_as_a_distinct_definition() {
    use geodesic_core::{GeometricObject, Label, ProjectivePoint};
    let source = "(geodesic 20 \
        (point O 0 0) (point A 1 0) (point P 0 1) \
        (circle_center_point c O A) \
        (tangent_at_point t P c))";
    let project = load(source).expect("project");
    let saved = save(&project);
    assert!(saved.starts_with(&format!("(geodesic {}", crate::SCHEMA_VERSION)));
    assert!(saved.contains("(tangent_at_point t P c)"));
    let reopened = load(&saved).expect("reload");
    assert_eq!(save(&reopened), saved);
    let Some(GeometricObject::Line(line)) = reopened
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&Label::parse("t").expect("label"))
    else {
        panic!("missing tangent");
    };
    assert!(line.is_incident_with(ProjectivePoint::real_affine(0.0, 1.0)));
    assert!(matches!(
        reopened
            .construction
            .definition(&Label::parse("t").expect("label")),
        Some(geodesic_core::ObjectDefinition::TangentAtPoint { .. })
    ));
}

#[test]
fn coincident_circles_preserve_undefined_branch_anchors_through_reopen() {
    use geodesic_core::{GeoCommand, GeometricObject, ProjectivePoint};
    let mut project = load(
        "(geodesic 14 (point A 0 0) (point B 2 0) \
         (circle_center_radius c A 2) (circle_center_radius d B 2) \
         (intersection X c d 1) \
         (intersection_remaining R c d 1 builtin::I builtin::J))",
    )
    .expect("project");
    let read = |project: &geodesic_document::Project, name: &str| {
        let Some(GeometricObject::Point(point)) = project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse(name).expect("label"))
        else {
            panic!("missing {name}");
        };
        point
    };
    let before = [read(&project, "X"), read(&project, "R")];
    project
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(0.0, 0.0),
        })
        .expect("coincide");
    let snapshot = project.construction.evaluate().expect("snapshot");
    for name in ["X", "R"] {
        assert!(
            snapshot
                .object(&Label::parse(name).expect("label"))
                .is_none(),
        );
    }
    let mut reopened = load(&save(&project)).expect("reopen");
    reopened
        .construction
        .apply(GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(2.0, 0.0),
        })
        .expect("separate");
    for (name, expected) in ["X", "R"].into_iter().zip(before) {
        assert!(read(&reopened, name).is_equivalent_to(expected), "{name}");
    }
}

#[test]
fn legacy_remaining_intersection_uses_new_finite_before_infinite_order() {
    let project = load(
        "(geodesic 13
          (point A -6 -2) (point B 0 -1) (point C 2 0) (point E 0 1) (point D -6 2)
          (point F 2 -2) (point G -1.2 2)
          (conic_five_points c A B C E D) (conic_five_points d F B C E G)
          (intersection_remaining X c d 2 E))",
    )
    .expect("legacy conics");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("X").expect("label"))
    else {
        panic!("missing remaining intersection");
    };
    assert!(point.is_equivalent_to(geodesic_core::ProjectivePoint::real_affine(2.0, 0.0)));
    let restored = load(&save(&project)).expect("reload");
    let Some(geodesic_core::GeometricObject::Point(restored)) = restored
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&Label::parse("X").expect("label"))
    else {
        panic!("missing restored remaining intersection");
    };
    assert!(restored.is_equivalent_to(point));
}

#[test]
fn path_dependent_intersection_identity_survives_save_and_reload() {
    use geodesic_core::{GeoCommand, GeometricObject, ProjectivePoint};
    let mut project = load(
        "(geodesic 13 (point O 0 0) (point B 1 0) (circle_center_radius c O 2) (line_through l O B) (intersection X l c 1))",
    ).expect("project");
    let label = Label::parse("X").expect("label");
    let before = project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
        .expect("point");
    let preview = half_turn_preview(&project.construction);
    project
        .construction
        .apply_with_preview(
            GeoCommand::MovePoint {
                label: Label::parse("B").expect("label"),
                point: ProjectivePoint::real_affine(-1.0, 0.0),
            },
            &preview,
        )
        .expect("commit");
    let expected = project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
        .expect("point");
    assert_ne!(before, expected);
    let restored = load(&save(&project)).expect("reload");
    let actual = restored
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
        .expect("point");
    let (GeometricObject::Point(actual), GeometricObject::Point(expected)) = (actual, expected)
    else {
        panic!("intersection points");
    };
    assert!(actual.is_equivalent_to(expected));
}

fn half_turn_preview(construction: &geodesic_core::Construction) -> geodesic_core::Construction {
    use geodesic_core::{GeoCommand, ProjectivePoint};

    let mut preview = None;
    for step in 1..=36 {
        let angle = f64::from(step) * std::f64::consts::PI / 36.0;
        preview = Some(
            construction
                .preview_construction(
                    GeoCommand::MovePoint {
                        label: Label::parse("B").expect("label"),
                        point: ProjectivePoint::real_affine(angle.cos(), angle.sin()),
                    },
                    preview.as_ref(),
                )
                .expect("preview"),
        );
    }
    preview.expect("preview")
}

#[test]
fn malformed_intersection_state_is_rejected() {
    let definitions =
        "(point O 0 0) (circle_center_radius c O 2) (line l 0 1 0) (intersection X l c 1)";
    for state in [
        "(intersection_state l c none)",
        "(intersection_state l c (point 0 0 0 0 0 0) none)",
        "(intersection_state l c none none) (intersection_state l c none none)",
        "(intersection_state c l none none)",
    ] {
        let source = format!("(geodesic 14 {definitions} {state})");
        assert!(load(&source).is_err(), "{source}");
    }
    let source = format!("(geodesic 13 {definitions} (intersection_state l c none none))");
    assert!(load(&source).is_err(), "{source}");
}

#[test]
fn malformed_intersection_views_are_rejected() {
    let definitions =
        "(point O 0 0) (circle_center_radius c O 2) (line l 0 1 0) (intersection X l c 1)";
    let state = "(intersection_state c l none none)";
    for views in [
        "",
        "(intersection_views c l (forward 1 1) (reverse none) (remaining none))",
        "(intersection_views c l (forward 1 3) (reverse none) (remaining none))",
        "(intersection_views c l (forward 0 2) (reverse none) (remaining none))",
        "(intersection_views c l (forward 1) (reverse none) (remaining none))",
        "(intersection_views c l (forward none) (reverse none) (remaining none)) \
         (intersection_views c l (forward none) (reverse none) (remaining none))",
        "(intersection_views l c (forward none) (reverse none) (remaining none))",
        "(intersection_views c l (wrong none) (reverse none) (remaining none))",
    ] {
        let source = format!("(geodesic 15 {definitions} {state} {views})");
        assert!(load(&source).is_err(), "{source}");
    }
    let source = format!(
        "(geodesic 14 {definitions} (intersection_views c l (forward none) (reverse none) (remaining none)))",
    );
    assert!(load(&source).is_err(), "{source}");
}

#[test]
fn legacy_tangent_remaining_intersection_uses_multiplicity_on_load() {
    let project = load(
        "(geodesic 13 (point O 0 0) (point E 0 2) (circle_center_radius c O 2) (line l 0 1 -2) (intersection_remaining X l c 1 E))",
    ).expect("legacy project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("X").expect("label"))
    else {
        panic!("expected the remaining tangent root");
    };
    assert!(point.is_equivalent_to(geodesic_core::ProjectivePoint::real_affine(0.0, 2.0)));
    let restored = load(&save(&project)).expect("reload");
    assert_eq!(
        restored
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("X").expect("label")),
        snapshot.object(&Label::parse("X").expect("label")),
    );
}

#[test]
fn legacy_tangent_ordinary_branches_are_both_the_touching_point() {
    let project = load(
        "(geodesic 13 (point O 0 0) (circle_center_radius c O 2) (line l 0 1 -2) (intersection X l c 1) (intersection Y l c 2))",
    ).expect("legacy project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    for name in ["X", "Y"] {
        let Some(geodesic_core::GeometricObject::Point(point)) =
            snapshot.object(&Label::parse(name).expect("label"))
        else {
            panic!("missing tangent branch {name}");
        };
        assert!(point.is_equivalent_to(geodesic_core::ProjectivePoint::real_affine(0.0, 2.0)));
    }
}

#[test]
fn legacy_tangent_circle_third_branch_uses_the_new_multiplicity_order() {
    let project = load(
        "(geodesic 13 (point A 0 0) (point B 2 0) (circle_center_radius c A 1) (circle_center_radius d B 1) (intersection X c d 3))",
    ).expect("legacy project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("X").expect("label"))
    else {
        panic!("missing circular point");
    };
    let expected = snapshot
        .object(&Label::parse(geodesic_core::CIRCULAR_POINT_I).expect("label"))
        .expect("built-in circular point");
    let geodesic_core::GeometricObject::Point(expected) = expected else {
        panic!("missing built-in point");
    };
    assert!(
        point.is_equivalent_to(expected),
        "expected new third branch: {point:?}",
    );
}

#[test]
fn round_trips_points_constrained_to_loci() {
    let source = "(geodesic 1 (point a 0 0) (point b 2 0) (segment segment a b) (point_on_locus constrained segment 0.25))";
    let project = load(source).expect("project");
    let saved = save(&project);
    assert!(saved.contains("point_on_locus constrained segment 0.25"));
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn round_trips_complex_locus_parameters() {
    let source = "(geodesic 1 (point a 0 0) (point b 0 2) (line_through line a b) (point_on_locus_complex constrained line 0.5 0.25))";
    let project = load(source).expect("project");
    let saved = save(&project);
    assert!(
        saved.contains("point_on_locus_complex constrained line 0.5 0.25"),
        "unexpected serialization: {saved}",
    );
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn round_trips_latex_captions() {
    let source = r#"(geodesic 4 (point a 0 0) (caption a "\\alpha + \\beta"))"#;
    let project = load(source).expect("project");
    let caption = project
        .captions
        .get(&Label::parse("a").expect("label"))
        .expect("caption");
    assert_eq!(caption, r"\alpha + \beta");
    let saved = save(&project);
    assert!(
        saved.contains(r#"(caption a "\\alpha + \\beta")"#),
        "unexpected serialization: {saved}",
    );
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn versions_before_captions_still_load() {
    let project = load("(geodesic 3 (point a 0 0))").expect("version 3 project");
    assert!(project.captions.is_empty());
}

#[test]
fn canvas_settings_round_trip_only_when_non_default() {
    let default = load("(geodesic 11 (point A 0 0))").expect("default canvas");
    assert!(!default.canvas.grid);
    assert!(!default.canvas.axes);
    assert!(!save(&default).contains("(canvas"));

    let project = load("(geodesic 11 (point A 0 0) (canvas grid on axes on))").expect("canvas");
    assert!(project.canvas.grid);
    assert!(project.canvas.axes);
    let saved = save(&project);
    assert!(
        saved.contains("(canvas grid on axes on)"),
        "unexpected serialization: {saved}",
    );
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn versions_before_canvas_settings_default_to_hidden() {
    let project = load("(geodesic 10 (point A 0 0))").expect("version 10 project");
    assert_eq!(project.canvas, geodesic_document::CanvasSettings::default());
    assert!(!project.canvas.grid);
    assert!(!project.canvas.axes);
}

#[test]
fn canvas_settings_reject_unknown_names_and_values() {
    assert!(load("(geodesic 11 (canvas grid maybe))").is_err());
    assert!(load("(geodesic 11 (canvas ruler on))").is_err());
}

#[test]
fn imports_supported_objects_and_reports_unsupported_ones() {
    let xml = r#"<geogebra><construction><element type="point" label="point_a"><coords x="1" y="2" z="1"/></element><element type="circle" label="circle_a" definition="Circle"/><script/></construction></geogebra>"#;
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut bytes);
        archive
            .start_file("geogebra.xml", zip::write::SimpleFileOptions::default())
            .expect("entry");
        archive.write_all(xml.as_bytes()).expect("xml");
        archive.finish().expect("archive");
    }
    let (project, report) = import_ggb(bytes.get_ref()).expect("import");
    assert_eq!(evaluated_object_count(&project), 1);
    assert_eq!(report.converted, 1);
    assert_eq!(report.placeholders[0].source_type, "circle");
    assert!(report.ignored_ggb_script);
}

#[test]
fn reports_known_dependencies_for_unsupported_commands() {
    let xml = r#"<geogebra><construction>
      <element type="point" label="A"><coords x="0" y="0" z="1"/></element>
      <element type="numeric" label="r"/>
      <command name="Circle"><input a0="A" a1="r"/><output a0="c"/></command>
      <element type="conic" label="c"/>
    </construction></geogebra>"#;
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut bytes);
        archive
            .start_file("geogebra.xml", zip::write::SimpleFileOptions::default())
            .expect("entry");
        archive.write_all(xml.as_bytes()).expect("xml");
        archive.finish().expect("archive");
    }
    let (_, report) = import_ggb(bytes.get_ref()).expect("import");
    let circle = report
        .placeholders
        .iter()
        .find(|item| item.label == "c")
        .expect("circle placeholder");
    assert_eq!(circle.definition_summary, "Circle");
    assert_eq!(circle.dependencies, ["A", "r"]);
}

#[test]
fn imports_circle_commands_and_preserves_unsupported_radius_references() {
    let xml = r#"<geogebra><construction>
        <element type="point" label="A"><coords x="0" y="0" z="1"/></element>
        <element type="point" label="B"><coords x="2" y="0" z="1"/></element>
        <element type="point" label="C"><coords x="0" y="2" z="1"/></element>
        <command name="Circle"><input a0="A" a1="B"/><output a0="c"/></command><element type="conic" label="c"/>
        <command name="Circle"><input a0="A" a1="3"/><output a0="d"/></command><element type="conic" label="d"/>
        <command name="Circle"><input a0="A" a1="B" a2="C"/><output a0="e"/></command><element type="conic" label="e"/>
        <command name="Circle"><input a0="A" a1="unknown"/><output a0="f"/></command><element type="conic" label="f"/>
    </construction></geogebra>"#;
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut bytes);
        archive
            .start_file("geogebra.xml", zip::write::SimpleFileOptions::default())
            .expect("entry");
        archive.write_all(xml.as_bytes()).expect("xml");
        archive.finish().expect("archive");
    }
    let (project, report) = import_ggb(bytes.get_ref()).expect("import");
    assert_eq!(report.converted, 6);
    assert_eq!(report.placeholders.len(), 1);
    assert_eq!(report.placeholders[0].label, "f");
    let snapshot = project.construction.evaluate().expect("evaluation");
    for label in ["c", "d", "e"] {
        assert!(
            matches!(
                snapshot.object(&Label::parse(label).expect("label")),
                Some(geodesic_core::GeometricObject::Conic(_))
            ),
            "{label}",
        );
    }
}

#[test]
fn imports_circular_commands_from_geogebra_aliases() {
    let xml = r#"<geogebra><construction>
        <element type="point" label="A"><coords x="0" y="0" z="1"/></element>
        <element type="point" label="B"><coords x="2" y="0" z="1"/></element>
        <element type="point" label="C"><coords x="0" y="2" z="1"/></element>
        <command name="CircleArc"><input a0="A" a1="B" a2="C"/><output a0="arc"/></command><element type="arc" label="arc"/>
        <command name="CircularSector"><input a0="A" a1="B" a2="C"/><output a0="sector"/></command><element type="sector" label="sector"/>
        <command name="Semicircle"><input a0="A" a1="B"/><output a0="semi"/></command><element type="arc" label="semi"/>
        <command name="CircularArc"><input a0="A" a1="B"/><output a0="bad"/></command><element type="arc" label="bad"/>
    </construction></geogebra>"#;
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut bytes);
        archive
            .start_file("geogebra.xml", zip::write::SimpleFileOptions::default())
            .expect("entry");
        archive.write_all(xml.as_bytes()).expect("xml");
        archive.finish().expect("archive");
    }
    let (project, report) = import_ggb(bytes.get_ref()).expect("import");
    assert_eq!(report.converted, 6);
    assert_eq!(report.placeholders.len(), 1);
    assert_eq!(report.placeholders[0].label, "bad");
    assert_eq!(report.placeholders[0].dependencies, ["A", "B"]);
    let snapshot = project.construction.evaluate().expect("evaluation");
    assert!(matches!(
        snapshot.object(&Label::parse("arc").expect("label")),
        Some(geodesic_core::GeometricObject::CircularArc(_))
    ));
    assert!(matches!(
        snapshot.object(&Label::parse("sector").expect("label")),
        Some(geodesic_core::GeometricObject::CircularSector(_))
    ));
    assert!(matches!(
        snapshot.object(&Label::parse("semi").expect("label")),
        Some(geodesic_core::GeometricObject::CircularArc(_))
    ));
}

#[test]
fn imports_bounded_constructions_from_geogebra_commands() {
    let xml = r#"<geogebra><construction><element type="point" label="A"><coords x="0" y="0" z="1"/></element><element type="point" label="B"><coords x="2" y="0" z="1"/></element><element type="segment" label="s"/><command name="Segment"><input a0="A" a1="B"/><output a0="s"/></command></construction></geogebra>"#;
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut bytes);
        archive
            .start_file("geogebra.xml", zip::write::SimpleFileOptions::default())
            .expect("entry");
        archive.write_all(xml.as_bytes()).expect("xml");
        archive.finish().expect("archive");
    }
    let (project, report) = import_ggb(bytes.get_ref()).expect("import");
    assert_eq!(report.converted, 3);
    assert_eq!(report.placeholders.len(), 0);
    assert!(matches!(
        project
            .construction
            .evaluate()
            .expect("evaluation")
            .object(&Label::parse("s").expect("label")),
        Some(geodesic_core::GeometricObject::Segment(_))
    ));
}

#[test]
fn persists_validated_direct_and_named_styles() {
    let project = load(r##"(geodesic 1 (point point_a 0 0) (style point_a "#ff0000" 0.3 0.5) (style_preset emphasis "#00ff00" 0.2 1))"##).expect("project");
    assert_eq!(
        effective_style(&project, &Label::parse("point_a").expect("label")).color,
        "#ff0000",
    );
    assert_eq!(load(&save(&project)).expect("round trip"), project);
}

#[test]
fn resolves_presets_and_prefers_direct_overrides() {
    let project = load(r##"(geodesic 1 (point point_a 0 0) (style_preset emphasis "#00ff00" 0.2 1) (style_use point_a emphasis) (style point_a "#ff0000" 0.3 0.5))"##).expect("project");
    assert_eq!(
        effective_style(&project, &Label::parse("point_a").expect("label")).color,
        "#ff0000",
    );
    assert_eq!(load(&save(&project)).expect("round trip"), project);
}

#[test]
fn resolves_complete_fallbacks_from_the_category_default() {
    let project = load(r##"(geodesic 1 (point point_a 0 0) (style_preset warm "#ff0000" 0.3 0.5) (style_preset_use emphasis warm) (style_category point emphasis))"##).expect("project");
    let label = Label::parse("point_a").expect("label");
    let style = effective_style(&project, &label);
    assert_eq!(style.color, "#ff0000");
    // Legacy sizes migrate to points in PostScript points.
    assert_eq!(style.point_diameter, 15.0);
    assert_eq!(style.line_width, 3.75);
    assert_eq!(style.opacity, 0.5);
    assert_eq!(load(&save(&project)).expect("round trip"), project);
}

#[test]
fn persists_independent_point_and_line_lengths() {
    let project = load(
        r##"(geodesic 3 (point point_a 0 0) (style point_a "#5A235F" 3.5 1.05 0.9 circle solid))"##,
    )
    .expect("project");
    let style = effective_style(&project, &Label::parse("point_a").expect("label"));
    assert_eq!(style.point_diameter, 3.5);
    assert_eq!(style.line_width, 1.05);
    assert_eq!(style.opacity, 0.9);
    let saved = save(&project);
    assert!(
        saved.contains(r##"(style point_a "#5A235F" 3.5 1.05 0.9 circle solid)"##),
        "{saved}",
    );
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn default_styles_follow_flandre_pens() {
    let project = load("(geodesic 3 (point p 0 0) (line l 1 0 0) (circle_center_radius c p 2))")
        .expect("project");
    let point = effective_style(&project, &Label::parse("p").expect("label"));
    assert_eq!(point.color, geodesic_document::flandre::PLUM);
    assert_eq!(
        point.point_diameter,
        geodesic_document::flandre::DEFAULT_POINT_DIAMETER_BP,
    );
    assert_eq!(point.opacity, geodesic_document::flandre::OPACITY);
    let line = effective_style(&project, &Label::parse("l").expect("label"));
    assert_eq!(line.color, geodesic_document::flandre::PLUM);
    assert_eq!(
        line.line_width,
        geodesic_document::flandre::DEFAULT_LINE_WIDTH_BP,
    );
    let conic = effective_style(&project, &Label::parse("c").expect("label"));
    assert_eq!(conic.color, geodesic_document::flandre::ROSE);
    assert_eq!(
        conic.line_width,
        geodesic_document::flandre::DEFAULT_HIGHLIGHT_LINE_WIDTH_BP,
    );
}

#[test]
fn renames_and_deletes_style_presets_with_references() {
    let mut project = load(
        "(geodesic 3 (point a 0 0) \
         (style_preset base \"#ff0000\" 7 2.1 0.9 circle solid) \
         (style_preset_use shared base) \
         (style_use a base) \
         (style_preset_use alias shared) \
         (style_category point base))",
    )
    .expect("project");
    let base = Label::parse("base").expect("label");
    let renamed = Label::parse("renamed").expect("label");
    assert!(geodesic_document::rename_style_preset(
        &mut project,
        &base,
        &renamed
    ));
    assert!(!project.style_presets.contains_key(&base));
    assert_eq!(
        project
            .object_styles
            .get(&Label::parse("a").expect("label")),
        Some(&geodesic_document::StyleBinding::Fallback(renamed.clone())),
    );
    assert_eq!(
        project
            .category_presets
            .get(&geodesic_document::StyleCategory::Point)
            .cloned(),
        Some(renamed.clone()),
    );
    assert!(!geodesic_document::rename_style_preset(
        &mut project,
        &renamed,
        &Label::parse("shared").expect("label")
    ));

    geodesic_document::delete_style_preset(&mut project, &renamed);
    assert!(project.style_presets.is_empty());
    assert!(project.object_styles.is_empty());
    assert!(project.category_presets.is_empty());
    assert_eq!(
        load(&save(&project)).expect("references were cleaned up"),
        project,
    );
}

#[test]
fn resolved_style_preset_follows_fallback_chains() {
    let project = load(
        "(geodesic 3 (point a 0 0) \
         (style_preset base \"#ff0000\" 7 2.1 0.9 circle solid) \
         (style_preset_use shared base) \
         (style_use a shared))",
    )
    .expect("project");
    assert_eq!(
        geodesic_document::resolved_style_preset(&project, &Label::parse("a").expect("label")),
        Some(Label::parse("base").expect("label")),
    );
}

#[test]
fn resolved_style_preset_falls_back_to_the_category_default() {
    let project = load(
        "(geodesic 3 (line l 1 0 0) \
         (style_preset main \"#5A235F\" 7 2.1 0.9 circle solid) \
         (style_preset_use alias main) \
         (style_category line alias))",
    )
    .expect("project");
    assert_eq!(
        geodesic_document::resolved_style_preset(&project, &Label::parse("l").expect("label")),
        Some(Label::parse("main").expect("label")),
    );
}

#[test]
fn resolved_style_preset_is_none_for_direct_styles() {
    let project =
        load(r##"(geodesic 3 (point a 0 0) (style a "#ff0000" 7 2.1 0.9 circle solid))"##)
            .expect("project");
    assert_eq!(
        geodesic_document::resolved_style_preset(&project, &Label::parse("a").expect("label")),
        None,
    );
}

#[test]
fn persists_complete_point_and_line_appearance() {
    let project = load(
        r##"(geodesic 1 (point point_a 0 0) (style point_a "#ff0000" 0.3 0.5 diamond dashed))"##,
    )
    .expect("project");
    let style = effective_style(&project, &Label::parse("point_a").expect("label"));
    assert_eq!(style.point_shape, geodesic_document::PointShape::Diamond);
    assert_eq!(style.line_pattern, geodesic_document::LinePattern::Dashed);
    assert_eq!(load(&save(&project)).expect("round trip"), project);
}

#[test]
fn rejects_missing_and_cyclic_style_fallbacks() {
    for source in [
        "(geodesic 1 (point point_a 0 0) (style_use point_a missing))",
        "(geodesic 1 (style_preset_use first second) (style_preset_use second first))",
    ] {
        let error = load(source).expect_err("invalid fallback graph");
        assert!(error.to_string().contains("style"));
    }
}

#[test]
fn round_trips_explicit_marks_without_persisting_automatic_ones() {
    let source = "(geodesic 5 (point A 0 0) (point B 4 0) (point C 2 2) (line_through AB A B) (mark AB C ignored))";
    let project = load(source).expect("project");
    let saved = save(&project);
    assert!(saved.contains("(mark AB C ignored)"), "{saved}");
    assert!(
        !saved.contains("(mark AB A)") && !saved.contains("(mark AB B)"),
        "automatic marks must not be persisted: {saved}",
    );
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn tangency_marks_round_trip_with_tangent_definitions() {
    let source = "(geodesic 16 (point O 0 0) (point P 2 0) (circle_center_radius circle O 1) (tangent tangent P circle 1) (mark_tangency tangent circle ignored))";
    let project = load(source).expect("tangency project");
    let relation = geodesic_document::MarkRelation::tangency(
        Label::parse("tangent").expect("label"),
        Label::parse("circle").expect("label"),
    );
    assert_eq!(
        project.marks.get(&relation),
        Some(&geodesic_document::MarkKind::Ignored),
    );
    assert!(
        geodesic_document::automatic_tangency_marks(&project.construction).contains(&relation),
        "the tangent definition must regenerate its automatic relation",
    );
    let saved = save(&project);
    assert!(
        saved.contains("(mark_tangency tangent circle ignored)"),
        "{saved}",
    );
    assert_eq!(save(&load(&saved).expect("reload tangency")), saved);
}

#[test]
fn tangency_mark_forms_are_schema_16_only_and_reject_duplicates() {
    assert!(
        load("(geodesic 15 (point O 0 0) (point P 2 0) (circle_center_radius circle O 1) (tangent tangent P circle 1) (mark_tangency tangent circle))")
            .is_err(),
        "older schema versions must not silently accept tangency relations",
    );
    let error = load(
        "(geodesic 16 (point A 0 0) (line l 0 1 0) (line c 1 0 0) (mark_tangency l c) (mark_tangency l c ignored))",
    )
    .expect_err("duplicate tangency mark");
    assert!(
        error.to_string().contains("duplicate tangency mark"),
        "{error}",
    );
}

#[test]
fn rejects_marks_for_unknown_objects() {
    let error = load("(geodesic 5 (point A 0 0) (mark missing A))")
        .expect_err("dangling mark must be rejected");
    assert!(error.to_string().contains("does not exist"), "{error}");
}

#[test]
fn rejects_duplicate_mark_forms() {
    let error = load("(geodesic 5 (point A 0 0) (line l 0 1 0) (mark l A) (mark l A ignored))")
        .expect_err("duplicate mark must be rejected");
    assert!(error.to_string().contains("duplicate mark"), "{error}");
}

#[test]
fn saving_drops_marks_whose_objects_were_removed() {
    let mut project =
        load("(geodesic 5 (point A 0 0) (line l 0 1 0) (mark l A))").expect("project");
    project
        .construction
        .apply(geodesic_core::GeoCommand::Remove {
            label: Label::parse("A").expect("label"),
        })
        .expect("remove");
    let saved = save(&project);
    assert!(!saved.contains("(mark l A)"), "{saved}");
}

#[test]
fn round_trips_hidden_objects() {
    let source = "(geodesic 6 (point A 0 0) (point B 1 0) (line_through l A B) (hide B))";
    let project = load(source).expect("project");
    assert!(!project.is_visible(&Label::parse("B").expect("label")));
    let saved = save(&project);
    assert!(saved.contains("(hide B)"), "{saved}");
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn rejects_hidden_unknown_objects() {
    let error = load("(geodesic 6 (point A 0 0) (hide missing))")
        .expect_err("dangling hide must be rejected");
    assert!(error.to_string().contains("does not exist"), "{error}");
}

#[test]
fn builtins_are_not_persisted() {
    let saved = save(&geodesic_document::Project::default());
    let restored = load(&saved).expect("round trip");
    assert_eq!(restored.construction.definitions().count(), 0);
    assert!(
        restored
            .construction
            .is_builtin(&Label::parse(geodesic_core::CIRCULAR_POINT_I).expect("label")),
    );
}

#[test]
fn builtin_intersection_round_trips_through_save() {
    let project = load("(geodesic 14 (point O 0 0) (circle_center_radius c O 2) (intersection X c builtin::infinity_line 1))")
        .expect("project with an ordinary intersection");
    let before = project.construction.evaluate().expect("snapshot");
    let saved = save_result(&project).expect("save intersection with a builtin line");
    let restored = load(&saved).expect("reload");
    let after = restored.construction.evaluate().expect("snapshot");
    assert!(before.object(&Label::parse("X").expect("label")).is_some());
    assert_eq!(
        after.object(&Label::parse("X").expect("label")),
        before.object(&Label::parse("X").expect("label")),
    );
    assert_eq!(save_result(&restored).expect("save again"), saved);
}

#[test]
fn builtin_intersection_remaining_round_trips_through_save() {
    let project = load("(geodesic 14 (point O 0 0) (circle_center_radius c O 2) (intersection_remaining X c builtin::infinity_line 1 builtin::I))")
        .expect("project with a remaining intersection");
    let before = project.construction.evaluate().expect("snapshot");
    let saved = save_result(&project).expect("save remaining intersection with builtins");
    let restored = load(&saved).expect("reload");
    let after = restored.construction.evaluate().expect("snapshot");
    assert!(before.object(&Label::parse("X").expect("label")).is_some());
    assert_eq!(
        after.object(&Label::parse("X").expect("label")),
        before.object(&Label::parse("X").expect("label")),
    );
    assert_eq!(save_result(&restored).expect("save again"), saved);
}

#[test]
fn remaining_two_circle_intersections_with_builtin_exclusions_round_trip() {
    let project = load("(geodesic 14 (point A 0 0) (point B 2 0) (circle_center_radius c A 2) (circle_center_radius d B 2) (intersection_remaining X c d 1 builtin::I builtin::J) (intersection_remaining Y c d 2 builtin::I builtin::J))")
        .expect("project");
    let before = project.construction.evaluate().expect("snapshot");
    let saved = save_result(&project).expect("save intersections");
    assert!(saved.contains("(intersection_remaining X c d 1 builtin::I builtin::J)"));
    let restored = load(&saved).expect("reload");
    let after = restored.construction.evaluate().expect("snapshot");
    for name in ["X", "Y"] {
        let label = Label::parse(name).expect("label");
        assert!(before.object(&label).is_some(), "missing {name}");
        assert_eq!(after.object(&label), before.object(&label));
    }
    assert_eq!(save_result(&restored).expect("save again"), saved);
}

#[test]
fn round_trips_remaining_intersections_with_explicit_exclusions() {
    let source = "(geodesic 6 (point A -1 0) (point B 1 0) (point O 0 0) (circle_center_radius c O 2) (line_through l A B) (intersection x1 l c 1) (intersection_remaining x2 l c 1 x1))";
    let project = load(source).expect("project");
    let saved = save(&project);
    assert!(
        saved.contains("(intersection_remaining x2 l c 1 x1)"),
        "{saved}",
    );
    assert_eq!(load(&saved).expect("round trip"), project);
}

#[test]
fn round_trips_marks_on_builtin_labels() {
    let mut project = geodesic_document::Project::default();
    let key = geodesic_document::MarkRelation::incidence(
        Label::parse(geodesic_core::LINE_AT_INFINITY).expect("label"),
        Label::parse(geodesic_core::CIRCULAR_POINT_I).expect("label"),
    );
    project
        .marks
        .insert(key.clone(), geodesic_document::MarkKind::Ordinary);
    let saved = save(&project);
    assert!(
        saved.contains("(mark builtin::infinity_line builtin::I)"),
        "{saved}",
    );
    let restored = load(&saved).expect("round trip");
    assert_eq!(
        restored.marks.get(&key),
        Some(&geodesic_document::MarkKind::Ordinary),
    );
}

#[test]
fn round_trips_general_conic_constructions() {
    let source = "(geodesic 8 (point A 0 0) (point B 2 0) (point C 0 2) (point D -1 1) (point E -2 0) (conic_five_points c5 A B C D E) (point F1 -1 0) (point F2 1 0) (point P 0 2) (ellipse ell F1 F2 P) (hyperbola hyp F1 F2 P) (line axis 0 1 0) (parabola par P axis) (center center_of_ell ell))";
    let project = load(source).expect("project");
    let saved = save(&project);
    let restored = load(&saved).expect("round trip");
    assert_eq!(
        restored.construction.definitions().collect::<Vec<_>>(),
        project.construction.definitions().collect::<Vec<_>>(),
    );
    assert!(saved.contains("(conic_five_points"), "{saved}");
    assert!(saved.contains("(ellipse ell"), "{saved}");
    assert!(saved.contains("(hyperbola hyp"), "{saved}");
    assert!(saved.contains("(parabola par"), "{saved}");
    assert!(saved.contains("(center center_of_ell ell)"), "{saved}");
    let snapshot = restored.construction.evaluate().expect("snapshot");
    assert!(matches!(
        snapshot.object(&Label::parse("center_of_ell").expect("label")),
        Some(geodesic_core::GeometricObject::Point(_))
    ));
}

#[test]
fn round_trips_regular_polygon_vertices() {
    let source = "(geodesic 9 (point A 0 0) (point B 2 0) (regular_polygon P A B 4) (regular_polygon_vertex C P 3) (regular_polygon_vertex D P 4))";
    let project = load(source).expect("project");
    let saved = save(&project);
    assert!(saved.contains("(regular_polygon_vertex C P 3)"), "{saved}");
    let restored = load(&saved).expect("round trip");
    assert_eq!(
        restored.construction.definitions().collect::<Vec<_>>(),
        project.construction.definitions().collect::<Vec<_>>(),
    );
    let snapshot = restored.construction.evaluate().expect("snapshot");
    for name in ["C", "D"] {
        assert!(matches!(
            snapshot.object(&Label::parse(name).expect("label")),
            Some(geodesic_core::GeometricObject::Point(_))
        ));
    }
}

#[test]
fn saves_definitions_in_dependency_order_before_their_dependents() {
    let project =
        load("(geodesic 12 (point Z 0 0) (point B 1 0) (segment A Z B))").expect("project");
    assert_eq!(
        save(&project),
        format!(
            "(geodesic {}\n  (point B 1 0)\n  (point Z 0 0)\n  (segment A Z B)\n)",
            crate::SCHEMA_VERSION,
        ),
    );
}

#[test]
fn saves_transform_centers_before_their_dependents() {
    for kind in ["rotate", "dilate"] {
        let source = format!(
            "(geodesic {} (point Z 0 0) (point B 1 0) (point C 0 1) \
             (point A 1 1) (transformed M A ({kind} Z B C)))",
            crate::SCHEMA_VERSION,
        );
        let project = load(&source).expect("project");
        let saved = save(&project);
        let center = saved.find("(point Z ").expect("center");
        let image = saved.find("(transformed M ").expect("image");
        assert!(center < image, "{kind}: {saved}");
        load(&saved).expect("saved project must reload");
    }
}

#[test]
fn round_trips_transformed_objects() {
    let source = "(geodesic 10 (point A 0 0) (point B 1 0) (point C 0 1) \
        (line_through axis A B) (circle_center_point c A B) \
        (transformed R1 c (reflect_line axis)) \
        (transformed R2 c (reflect_point A)) \
        (transformed R3 c (translate A B)) \
        (transformed R4 c (rotate A B C)) \
        (transformed R6 c (dilate A B C)) \
        (transformed R7 c (rotate_pairs A B C A)))";
    let project = load(source).expect("project");
    let saved = save(&project);
    for form in [
        "(reflect_line axis)",
        "(reflect_point A)",
        "(translate A B)",
        "(rotate A B C)",
        "(dilate A B C)",
        "(rotate_pairs A B C A)",
    ] {
        assert!(saved.contains(form), "missing {form}: {saved}");
    }
    let restored = load(&saved).expect("round trip");
    assert_eq!(
        restored.construction.definitions().collect::<Vec<_>>(),
        project.construction.definitions().collect::<Vec<_>>(),
    );
}
