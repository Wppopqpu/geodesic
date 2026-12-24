use std::io::{Cursor, Write as _};

use geodesic_core::Label;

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
    let key = geodesic_document::MarkKey {
        track: Label::parse(geodesic_core::LINE_AT_INFINITY).expect("label"),
        point: Label::parse(geodesic_core::CIRCULAR_POINT_I).expect("label"),
    };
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
