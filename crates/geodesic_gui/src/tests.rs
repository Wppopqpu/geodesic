#[cfg(test)]
mod tests {
    use crate::geodesic_core::{
        Construction, GeoCommand, GeometricObject, Label, ProjectiveLine, ProjectivePoint,
    };
    use crate::geodesic_document::Project;
    use crate::state::SelectionRadius;
    use crate::{
        GuiState, command_completions, command_hint, execute_command, execute_project_command,
        hex_color, history_next, history_previous, replace_completion, rgb,
    };
    use bevy::prelude::Vec2;
    use bevy_egui::egui;

    /// Accepted texts of the current completion candidates.
    fn completion_inserts(completions: crate::command::CompletionState) -> Vec<String> {
        completions
            .items
            .into_iter()
            .map(|item| item.insert)
            .collect()
    }

    /// Counts evaluated objects that are not supplied by the construction.
    fn evaluated_object_count(construction: &Construction) -> usize {
        construction
            .evaluate()
            .expect("evaluation")
            .iter()
            .filter(|(label, _)| !construction.is_builtin(label))
            .count()
    }

    #[test]
    fn ex_commands_share_core_history() {
        let mut construction = Construction::new();
        execute_command(&mut construction, ":point point_a 0 0").expect("point a");
        execute_command(&mut construction, ":point point_b 1 1").expect("point b");
        execute_command(&mut construction, ":line diagonal point_a point_b").expect("line");
        assert_eq!(evaluated_object_count(&construction), 3);
        execute_command(&mut construction, ":undo").expect("undo");
        assert_eq!(evaluated_object_count(&construction), 2);
        execute_command(&mut construction, ":redo").expect("redo");
        assert_eq!(evaluated_object_count(&construction), 3);
        execute_command(&mut construction, ":move point_a 2 3").expect("move");
    }

    #[test]
    fn ex_translates_polygon_as_one_undoable_command() {
        let mut construction = Construction::new();
        for command in [
            ":point A 0 0",
            ":point B 4 0",
            ":point C 0 3",
            ":filled_polygon P A B C",
        ] {
            execute_command(&mut construction, command).expect(command);
        }
        execute_command(&mut construction, ":translate_filled_polygon P 2 3").expect("translate");
        let point = crate::geodesic_core::Label::parse("A").expect("label");
        assert_eq!(
            construction.evaluate().expect("snapshot").object(&point),
            Some(GeometricObject::Point(ProjectivePoint::real_affine(
                2.0, 3.0
            ))),
        );
        execute_command(&mut construction, ":undo").expect("undo");
        assert_eq!(
            construction.evaluate().expect("snapshot").object(&point),
            Some(GeometricObject::Point(ProjectivePoint::real_affine(
                0.0, 0.0
            ))),
        );
    }

    #[test]
    fn circular_commands_undo_and_redo_independently() {
        let mut construction = Construction::new();
        for command in [
            ":point O 0 0",
            ":point A 2 0",
            ":point B 0 2",
            ":circle_center_point circle O A",
            ":circular_arc arc O A B",
            ":circular_sector sector O A B",
            ":semicircle semi A B",
        ] {
            execute_command(&mut construction, command).expect(command);
        }
        for label in ["semi", "sector", "arc", "circle"] {
            execute_command(&mut construction, ":undo").expect("undo");
            let label = crate::geodesic_core::Label::parse(label).expect("label");
            assert!(
                construction
                    .evaluate()
                    .expect("evaluation")
                    .object(&label)
                    .is_none(),
                "{label} should be removed by undo",
            );
        }
        for label in ["circle", "arc", "sector", "semi"] {
            execute_command(&mut construction, ":redo").expect("redo");
            let label = crate::geodesic_core::Label::parse(label).expect("label");
            assert!(
                construction
                    .evaluate()
                    .expect("evaluation")
                    .object(&label)
                    .is_some(),
            );
        }
    }

    #[test]
    fn ex_move_translates_a_free_line_without_changing_its_direction() {
        let mut construction = Construction::new();
        construction
            .apply(GeoCommand::AddLine {
                label: crate::geodesic_core::Label::parse("vertical").expect("label"),
                line: ProjectiveLine::new(1.0.into(), 0.0.into(), (-1.0).into()).expect("line"),
            })
            .expect("add line");

        execute_command(&mut construction, ":move vertical 3 2").expect("move line");
        let Some(crate::geodesic_core::GeometricObject::Line(line)) = construction
            .evaluate()
            .expect("evaluation")
            .object(&crate::geodesic_core::Label::parse("vertical").expect("label"))
        else {
            panic!("line");
        };
        assert!(line.is_incident_with(ProjectivePoint::real_affine(3.0, 2.0)));
        assert!(line.is_incident_with(ProjectivePoint::real_affine(3.0, -2.0)));
    }

    /// Every command-bar name, in registration order.
    const ALL_COMMAND_NAMES: &[&str] = &[
        "export",
        "point",
        "line",
        "segment",
        "ray",
        "vector",
        "filled_polygon",
        "regular_polygon",
        "polygon_area",
        "translate_filled_polygon",
        "translated_polygon",
        "reflect_line",
        "reflect_point",
        "translate",
        "rotate",
        "rotate_pairs",
        "dilate",
        "circle_center_point",
        "circle_diameter",
        "circle_center_radius",
        "circle_three_points",
        "conic_five_points",
        "ellipse",
        "hyperbola",
        "parabola",
        "center",
        "pole",
        "polar",
        "polar_conic",
        "tangent_point",
        "tangent_at_point",
        "tangent",
        "common_tangent",
        "circular_arc",
        "circular_sector",
        "semicircle",
        "midpoint",
        "etc_center",
        "triangle_center",
        "perpendicular_bisector",
        "perpendicular",
        "perpendicular_foot",
        "parallel",
        "intersection",
        "intersection_remaining",
        "angle_bisector",
        "line_angle_bisectors",
        "point_on_locus",
        "move_point_on_locus",
        "move",
        "caption",
        "mark",
        "unmark",
        "hide",
        "show",
        "remove",
        "undo",
        "redo",
    ];

    #[test]
    fn completes_command_names_from_the_current_token() {
        let project = Project::default();
        assert_eq!(
            completion_inserts(command_completions(&project, ":p")),
            vec![
                "point",
                "polygon_area",
                "parabola",
                "pole",
                "polar",
                "polar_conic",
                "perpendicular_bisector",
                "perpendicular",
                "perpendicular_foot",
                "parallel",
                "point_on_locus"
            ],
        );
    }

    #[test]
    fn completes_command_names_sharing_a_prefix() {
        let project = Project::default();
        assert_eq!(
            completion_inserts(command_completions(&project, ":un")),
            vec!["unmark", "undo"],
        );
    }

    #[test]
    fn completes_every_command_from_an_empty_prefix() {
        let project = Project::default();
        let expected: Vec<String> = ALL_COMMAND_NAMES.iter().map(ToString::to_string).collect();
        assert_eq!(
            completion_inserts(command_completions(&project, ":")),
            expected,
        );
    }

    #[test]
    fn command_completion_documents_the_tool() {
        let project = Project::default();
        let completions = command_completions(&project, ":line");
        let item = completions
            .items
            .iter()
            .find(|item| item.label == "line")
            .expect("line item");
        assert!(
            item.documentation.contains("Draw an infinite line"),
            "{}",
            item.documentation,
        );
        assert!(
            item.documentation.contains("Arguments:"),
            "{}",
            item.documentation,
        );
    }

    #[test]
    fn creates_and_moves_point_on_locus_from_command_bar() {
        let mut construction = Construction::new();
        execute_command(&mut construction, ":point point_a 0 0").expect("point a");
        execute_command(&mut construction, ":point point_b 2 0").expect("point b");
        execute_command(&mut construction, ":line my_line point_a point_b").expect("line");
        execute_command(&mut construction, ":point_on_locus on_line my_line 0.5")
            .expect("point on object");
        execute_command(&mut construction, ":move_point_on_locus on_line 0.75")
            .expect("move point on object");
        let label = Label::parse("on_line").expect("label");
        let snapshot = construction.evaluate().expect("snapshot");
        assert!(
            matches!(snapshot.object(&label), Some(GeometricObject::Point(_))),
            "constrained point should evaluate",
        );
    }

    #[test]
    fn completes_labels_only_for_label_arguments() {
        let mut project = Project::default();
        execute_command(&mut project.construction, ":point point_a 0 0").expect("point a");
        execute_command(&mut project.construction, ":point point_b 1 1").expect("point b");

        assert_eq!(
            completion_inserts(command_completions(&project, ":line diagonal point_")),
            vec!["point_a", "point_b"],
        );
        let new_labels = completion_inserts(command_completions(&project, ":point "));
        assert!(new_labels.contains(&"point_1".to_owned()), "{new_labels:?}");
        assert!(
            new_labels
                .iter()
                .all(|label| label != "point_a" && label != "point_b"),
            "existing labels are not new labels: {new_labels:?}",
        );
        assert_eq!(
            completion_inserts(command_completions(&project, ":move point_")),
            vec!["point_a", "point_b"],
        );
    }

    #[test]
    fn lists_every_matching_label_instead_of_a_fixed_cap() {
        let mut project = Project::default();
        for index in 0..10 {
            execute_command(
                &mut project.construction,
                &format!(":point point_{index:02} 0 0"),
            )
            .expect("point");
        }

        let completions = completion_inserts(command_completions(&project, ":move point_"));
        assert_eq!(completions.len(), 10);
        assert_eq!(completions.first().map(String::as_str), Some("point_00"));
        assert_eq!(completions.last().map(String::as_str), Some("point_09"));
    }

    #[test]
    fn center_completion_offers_only_conics() {
        let mut project = Project::default();
        execute_command(&mut project.construction, ":point O 0 0").expect("point");
        execute_command(&mut project.construction, ":point A 1 0").expect("point");
        execute_command(&mut project.construction, ":circle_center_radius c O 2").expect("circle");
        execute_command(&mut project.construction, ":line l O A").expect("line");

        assert_eq!(
            completion_inserts(command_completions(&project, ":center x ")),
            vec!["c"],
        );
    }

    #[test]
    fn move_completion_offers_only_free_objects() {
        let mut project = Project::default();
        execute_command(&mut project.construction, ":point A 0 0").expect("point");
        execute_command(&mut project.construction, ":point B 2 0").expect("point");
        execute_command(&mut project.construction, ":midpoint M A B").expect("midpoint");
        project
            .construction
            .apply(GeoCommand::AddLine {
                label: Label::parse("l").expect("label"),
                line: ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
            })
            .expect("free line");

        let completions = completion_inserts(command_completions(&project, ":move "));
        assert!(completions.contains(&"A".to_owned()), "{completions:?}");
        assert!(completions.contains(&"l".to_owned()), "{completions:?}");
        assert!(!completions.contains(&"M".to_owned()), "{completions:?}");
    }

    #[test]
    fn completion_replaces_only_the_current_token() {
        assert_eq!(
            replace_completion(":line diagonal point_", "point_a"),
            ":line diagonal point_a",
        );
        assert_eq!(replace_completion(":po", "point"), ":point");
        assert_eq!(
            replace_completion(":point point_a  ", "point_b"),
            ":point point_a  point_b",
        );
    }

    #[test]
    fn quoted_caption_completion_and_resolution_keep_labels_in_the_project() {
        let mut state = GuiState::default();
        execute_project_command(&mut state, ":point A 0 0").expect("point");
        execute_project_command(&mut state, ":point B 2 0").expect("point");
        execute_project_command(&mut state, r#":caption A "J""#).expect("caption");

        let completions = command_completions(&state.project, r#":segment s ""#);
        assert!(
            completions
                .items
                .iter()
                .any(|item| item.insert == r#""J""# && item.label == "A"),
            "{:?}",
            completions.items,
        );

        execute_project_command(&mut state, r#":segment s "J" B"#).expect("caption reference");
        let saved = crate::geodesic_io::save(&state.project).expect("project serializes");
        assert!(saved.contains("(segment s A B)"), "{saved}");
        assert!(!saved.contains(r#"(segment s "J""#), "{saved}");
    }

    #[test]
    fn ambiguous_caption_reference_is_rejected() {
        let mut state = GuiState::default();
        execute_project_command(&mut state, ":point A 0 0").expect("point");
        execute_project_command(&mut state, ":point B 2 0").expect("point");
        execute_project_command(&mut state, r#":caption A "J""#).expect("caption");
        execute_project_command(&mut state, r#":caption B "J""#).expect("caption");
        let error =
            execute_project_command(&mut state, r#":segment s "J" A"#).expect_err("ambiguous");
        assert!(error.contains("ambiguous"), "{error}");
    }

    #[test]
    fn quoted_caption_in_a_text_argument_stays_text() {
        let mut state = GuiState::default();
        execute_project_command(&mut state, ":point A 0 0").expect("point");
        execute_project_command(&mut state, r#":caption A "J""#).expect("caption");
        execute_project_command(&mut state, r#":caption A "J""#).expect("caption again");
        let label = Label::parse("A").expect("label");
        assert_eq!(
            state.project.captions.get(&label).map(String::as_str),
            Some("J"),
        );
    }

    #[test]
    fn command_hints_describe_the_expected_arguments() {
        assert_eq!(
            command_hint(":"),
            "commands: :export | :point | :line | :segment | :ray | :vector | :filled_polygon | :regular_polygon | :polygon_area | :translate_filled_polygon | :translated_polygon | :reflect_line | :reflect_point | :translate | :rotate | :rotate_pairs | :dilate | :circle_center_point | :circle_diameter | :circle_center_radius | :circle_three_points | :conic_five_points | :ellipse | :hyperbola | :parabola | :center | :pole | :polar | :polar_conic | :tangent_point | :tangent_at_point | :tangent | :common_tangent | :circular_arc | :circular_sector | :semicircle | :midpoint | :etc_center | :triangle_center | :perpendicular_bisector | :perpendicular | :perpendicular_foot | :parallel | :intersection | :intersection_remaining | :angle_bisector | :line_angle_bisectors | :point_on_locus | :move_point_on_locus | :move | :caption | :mark | :unmark | :hide | :show | :remove | :undo | :redo",
        );
        assert_eq!(
            command_hint(":line diagonal"),
            "usage: :line label point_a point_b",
        );
        assert_eq!(
            command_hint(":unknown"),
            "unknown command; use a geometry command or :move, :undo, :redo",
        );
    }

    #[test]
    fn ex_commands_create_bounded_objects_and_affine_constructions() {
        let mut construction = Construction::new();
        for command in [
            ":point point_a 0 0",
            ":point point_b 4 0",
            ":point point_c 2 2",
        ] {
            execute_command(&mut construction, command).expect("point");
        }
        for command in [
            ":segment segment_ab point_a point_b",
            ":ray ray_ab point_a point_b",
            ":vector vector_ac point_a point_c",
            ":midpoint midpoint_ab point_a point_b",
            ":perpendicular_bisector perp_ab point_a point_b",
            ":angle_bisector angle_acb point_a point_c point_b",
        ] {
            execute_command(&mut construction, command).expect("construction");
        }
        assert_eq!(evaluated_object_count(&construction), 9);
    }

    #[test]
    fn ex_etc_center_validates_and_creates() {
        let mut construction = Construction::new();
        for command in [":point A 0 0", ":point B 4 0", ":point C 0 3"] {
            execute_command(&mut construction, command).expect("point");
        }
        assert!(execute_command(&mut construction, ":etc_center I 0 A B C").is_err());
        assert!(execute_command(&mut construction, ":etc_center I nope A B C").is_err());
        execute_command(&mut construction, ":etc_center I 1 A B C").expect("center");
        execute_command(&mut construction, ":etc_center Ia 1 A B C a").expect("excenter");
        assert!(execute_command(&mut construction, ":etc_center Bad 1 A B C invalid").is_err());
        assert!(
            construction
                .evaluate()
                .expect("snapshot")
                .object(&Label::parse("I").expect("label"))
                .is_some(),
        );
    }

    #[test]
    fn etc_center_command_is_completed() {
        let project = crate::geodesic_document::Project::default();
        assert!(
            completion_inserts(command_completions(&project, ":etc_"))
                .contains(&"etc_center".to_owned()),
        );
        assert_eq!(
            command_hint(":etc_center"),
            "usage: :etc_center label id first second third [central|a|b|c]",
        );
    }

    #[test]
    fn ex_commands_create_triangle_centers() {
        let mut construction = Construction::new();
        for command in [":point A 0 0", ":point B 6 0", ":point C 0 6"] {
            execute_command(&mut construction, command).expect("point");
        }
        execute_command(&mut construction, ":triangle_center centroid A B C 1 2 3")
            .expect("triangle center");
        let snapshot = construction.evaluate().expect("snapshot");
        let Some(GeometricObject::Point(point)) =
            snapshot.object(&Label::parse("centroid").expect("label"))
        else {
            panic!("triangle center");
        };
        assert_eq!(
            point.renderability(),
            crate::geodesic_core::Renderability::Renderable(
                crate::geodesic_core::RealAffinePoint { x: 2.0, y: 3.0 }
            ),
        );
    }

    #[test]
    fn ex_commands_create_circular_objects() {
        let mut construction = Construction::new();
        for command in [":point center 0 0", ":point start 3 0", ":point end 0 3"] {
            execute_command(&mut construction, command).expect("point");
        }
        for command in [
            ":circle_center_point circle center start",
            ":circle_diameter diameter center end",
            ":circle_center_radius radius_circle center 3",
            ":circle_three_points three_point_circle center start end",
            ":circular_arc arc center start end",
            ":circular_sector sector center start end",
            ":semicircle semicircle center end",
        ] {
            execute_command(&mut construction, command).expect("circular object");
        }

        let evaluation = construction.evaluate().expect("evaluation");
        assert_eq!(
            evaluation
                .iter()
                .filter(|(label, _)| !construction.is_builtin(label))
                .count(),
            10,
        );
        assert!(matches!(
            evaluation.object(&crate::geodesic_core::Label::parse("circle").expect("label")),
            Some(GeometricObject::Conic(_))
        ));
        assert!(matches!(
            evaluation.object(&crate::geodesic_core::Label::parse("arc").expect("label")),
            Some(GeometricObject::CircularArc(_))
        ));
        assert!(matches!(
            evaluation.object(&crate::geodesic_core::Label::parse("sector").expect("label")),
            Some(GeometricObject::CircularSector(_))
        ));
    }

    #[test]
    fn command_history_moves_older_and_newer_without_losing_entries() {
        let history = vec![":point point_a 0 0".to_owned(), ":undo".to_owned()];
        let mut command = String::new();
        let mut cursor = None;
        history_previous(&mut command, &mut cursor, &history);
        assert_eq!(command, ":undo");
        history_previous(&mut command, &mut cursor, &history);
        assert_eq!(command, ":point point_a 0 0");
        history_next(&mut command, &mut cursor, &history);
        assert_eq!(command, ":undo");
        history_next(&mut command, &mut cursor, &history);
        assert_eq!(command, "");
        assert_eq!(cursor, None);
    }

    #[test]
    fn command_bar_is_hidden_by_default() {
        assert!(!GuiState::default().command_bar_visible);
        assert!(!GuiState::default().command_bar_focus_requested);
    }

    #[test]
    fn submitting_command_does_not_depend_on_text_focus() {
        let mut state = GuiState {
            command_bar_visible: true,
            command: ":point point_a 0 0".to_owned(),
            ..GuiState::default()
        };
        crate::submit_command(&mut state);
        assert!(!state.command_bar_visible);
        assert_eq!(evaluated_object_count(&state.project.construction), 1);
    }

    #[test]
    fn zoom_rejects_nonpositive_factors() {
        assert_eq!(crate::next_zoom_scale(1.0, 0.0), None);
    }

    #[test]
    fn zoom_accepts_large_finite_scales_but_rejects_invalid_results() {
        assert_eq!(crate::next_zoom_scale(1_000.0, 2.0), Some(2_000.0));
        assert_eq!(crate::next_zoom_scale(1.0, 0.0), None);
        assert_eq!(crate::next_zoom_scale(f32::INFINITY, 2.0), None);
    }

    #[test]
    fn point_radius_is_constant_in_screen_pixels_across_zoom_levels() {
        let diameter = crate::geodesic_document::flandre::DEFAULT_POINT_DIAMETER_BP;
        let zoomed_out = crate::point_radius_world(diameter, 0.01);
        let zoomed_in = crate::point_radius_world(diameter, 0.04);

        // 7bp diameter at 4/3 logical pixels per point is a 14/3 pixel radius.
        assert!((zoomed_out / 0.01 - 14.0 / 3.0).abs() < 1e-5);
        assert!((zoomed_in / 0.04 - 14.0 / 3.0).abs() < 1e-5);
    }

    #[test]
    fn point_sizes_match_flandre_defaults_and_editor_range() {
        for (actual, expected) in [
            (
                crate::point_radius_pixels_from_diameter(
                    crate::geodesic_document::flandre::DEFAULT_POINT_DIAMETER_BP,
                ),
                14.0 / 3.0,
            ),
            (crate::point_radius_pixels_from_diameter(1.5), 1.0),
            (crate::point_radius_pixels_from_diameter(13.5), 9.0),
        ] {
            assert!((actual - expected).abs() < 1e-5);
        }
    }

    #[test]
    fn point_hit_target_has_a_zoom_independent_minimum_radius() {
        let point = bevy::prelude::Vec2::ZERO;
        let diameter = crate::geodesic_document::flandre::ORDINARY_POINT_DIAMETER_BP;
        for scale in [0.01, 0.04] {
            assert!(crate::point_is_hit(
                point,
                bevy::prelude::Vec2::new(15.0 * scale, 0.0),
                diameter,
                scale,
                SelectionRadius::DESKTOP,
            ));
            assert!(!crate::point_is_hit(
                point,
                bevy::prelude::Vec2::new(15.1 * scale, 0.0),
                diameter,
                scale,
                SelectionRadius::DESKTOP,
            ));
            assert!(
                (crate::point_selection_radius_world(diameter, scale, SelectionRadius::DESKTOP)
                    / scale
                    - 15.0)
                    .abs()
                    < 1e-5,
            );
        }
    }

    #[test]
    fn line_hit_target_is_constant_in_screen_pixels() {
        let line = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line");
        for scale in [0.01, 0.04] {
            assert!(crate::line_is_hit(
                line,
                bevy::prelude::Vec2::new(0.0, 3.0 * scale),
                scale,
                SelectionRadius::DESKTOP,
            ));
            assert!(!crate::line_is_hit(
                line,
                bevy::prelude::Vec2::new(0.0, 3.1 * scale),
                scale,
                SelectionRadius::DESKTOP,
            ));
        }
    }

    #[test]
    fn formats_editor_colors_as_persistable_hex() {
        assert_eq!(rgb("#1565c0"), [21, 101, 192]);
        assert_eq!(
            hex_color(bevy_egui::egui::Color32::from_rgb(255, 0, 16)),
            "#ff0010",
        );
    }

    #[test]
    fn clips_real_line_to_initial_canvas_extent() {
        let (start, end) =
            crate::clipped_line(0.0, 1.0, 0.0, -10.0, 10.0, -10.0, 10.0).expect("horizontal line");
        assert_eq!(start, bevy::prelude::Vec2::new(-10.0, 0.0));
        assert_eq!(end, bevy::prelude::Vec2::new(10.0, 0.0));
    }

    #[test]
    fn selects_125_grid_steps_from_camera_scale() {
        for (scale, expected) in [(0.02, 1.0), (0.2, 10.0), (0.002, 0.1)] {
            assert!((crate::grid_step(scale) - expected).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn formats_tick_values_for_the_visible_grid_scale() {
        assert_eq!(crate::format_coordinate(12.0, 1.0), "12");
        assert_eq!(crate::format_coordinate(0.5, 0.5), "0.5");
        assert_eq!(crate::format_coordinate(0.25, 0.05), "0.25");
        assert_eq!(crate::format_coordinate(-0.000_001, 0.1), "0");
    }

    #[test]
    fn uses_compact_scientific_notation_for_extreme_ticks() {
        assert_eq!(crate::format_coordinate(1_000_000.0, 1.0), "1e6");
        assert_eq!(crate::format_coordinate(2.5e7, 1.0), "2.5e7");
        assert_eq!(crate::format_coordinate(0.00001, 0.00001), "1e-5");
    }

    #[test]
    fn clamps_label_rect_inside_each_canvas_edge() {
        let bounds = egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(90.0, 80.0));
        let size = egui::vec2(20.0, 10.0);
        for position in [
            egui::pos2(0.0, 30.0),
            egui::pos2(100.0, 30.0),
            egui::pos2(30.0, 0.0),
            egui::pos2(30.0, 100.0),
        ] {
            let clamped = crate::clamp_label_position(position, size, bounds);
            let label_rect = egui::Rect::from_min_size(clamped, size);
            assert!(bounds.contains(label_rect.min));
            assert!(bounds.contains(label_rect.max));
        }
    }

    #[test]
    fn canvas_input_excludes_sidebars_and_command_bar() {
        let state = GuiState {
            algebra_width: 220.0,
            style_width: 220.0,
            command_bar_visible: true,
            bottom_ui_height: 100.0,
            ..GuiState::default()
        };
        let window = bevy::window::Window::default();
        let desktop = crate::state::UiPlatform { touch: false };
        let touch = crate::state::UiPlatform { touch: true };
        let contains = |x: f32, y: f32, platform| {
            crate::canvas_contains(bevy::prelude::Vec2::new(x, y), &window, &state, platform)
        };
        assert!(!contains(100.0, 200.0, desktop), "inside the algebra panel");
        assert!(!contains(500.0, 20.0, desktop), "inside the toolbar");
        assert!(
            !contains(500.0, window.height() - 20.0, desktop),
            "command bar",
        );
        assert!(!contains(221.0, 200.0, desktop), "panel gutter");
        assert!(contains(225.0, 200.0, desktop), "open canvas");
        // The tab strip and toolbar stack above the canvas, so a point just
        // below the desktop toolbar is still chrome.
        assert!(!contains(500.0, 70.0, desktop));
        assert!(contains(500.0, 100.0, desktop));
        // The touch toolbar and tab strip are taller still: two 36-point
        // toolbar rows plus a 36-point tab row.
        assert!(!contains(500.0, 70.0, touch));
        assert!(!contains(500.0, 120.0, touch));
        assert!(contains(500.0, 135.0, touch));
    }

    #[test]
    fn context_menu_closes_when_input_moves_outside_or_scrolls() {
        let menu_rect = egui::Rect::from_min_size(egui::pos2(20.0, 30.0), egui::vec2(80.0, 60.0));

        assert!(!crate::chrome::context_menu_lost_focus(
            menu_rect,
            Some(egui::pos2(40.0, 50.0)),
            false,
        ));
        assert!(crate::chrome::context_menu_lost_focus(
            menu_rect,
            Some(egui::pos2(10.0, 50.0)),
            false,
        ));
        assert!(crate::chrome::context_menu_lost_focus(
            menu_rect, None, true
        ));
    }

    #[test]
    fn context_menu_keeps_the_selected_hit_and_lists_other_hits() {
        let point_a = crate::geodesic_core::Label::parse("point_a").expect("label");
        let point_b = crate::geodesic_core::Label::parse("point_b").expect("label");
        let line = crate::geodesic_core::Label::parse("line").expect("label");
        let candidates = vec![point_a.clone(), point_b.clone(), line.clone()];

        assert_eq!(
            crate::canvas::context_menu_target(Some(&line), &candidates),
            Some(line.clone()),
        );
        assert_eq!(
            crate::canvas::context_menu_target(None, &candidates),
            Some(point_a.clone()),
        );
        assert_eq!(
            crate::canvas::context_menu_alternatives(&candidates, &line),
            vec![point_a, point_b],
        );
    }

    #[test]
    fn secondary_drag_is_not_a_context_menu_click() {
        let origin = bevy::prelude::Vec2::new(20.0, 30.0);
        assert!(crate::canvas::context_menu_is_click(
            origin,
            bevy::prelude::Vec2::new(24.0, 30.0),
        ));
        assert!(!crate::canvas::context_menu_is_click(
            origin,
            bevy::prelude::Vec2::new(24.1, 30.0),
        ));
    }

    #[test]
    fn lisp_draft_only_replaces_the_formal_project_after_valid_debounce() {
        let mut state = GuiState::default();
        state.lisp_draft.source = "(geodesic 1 (point point_a 1 2))".to_owned();
        state.edit_lisp_draft(10.0);

        state.reconcile_lisp_draft(10.2);
        assert!(matches!(
            state.lisp_draft.state,
            crate::state::LispDraftState::Pending { .. }
        ));
        assert_eq!(state.project.construction.definitions().count(), 0);

        state.reconcile_lisp_draft(10.3);
        assert!(state.project_is_editable());
        assert_eq!(state.project.construction.definitions().count(), 1);
        assert!(state.lisp_draft.source.contains("point_a"));
    }

    #[test]
    fn invalid_lisp_draft_preserves_the_formal_project_and_can_be_discarded() {
        let mut state = GuiState::default();
        state.lisp_draft.source = "(geodesic 1 (point point_a nope 2))".to_owned();
        state.edit_lisp_draft(0.0);
        state.reconcile_lisp_draft(1.0);

        assert!(!state.project_is_editable());
        assert_eq!(state.project.construction.definitions().count(), 0);
        assert!(matches!(
            state.lisp_draft.state,
            crate::state::LispDraftState::Invalid(_)
        ));

        state.discard_lisp_draft();
        assert!(state.project_is_editable());
        assert_eq!(
            state.lisp_draft.source,
            format!("(geodesic {})", crate::geodesic_io::SCHEMA_VERSION),
        );
    }

    #[test]
    fn dragging_preview_re_evaluates_dependent_objects_before_commit() {
        let mut state = GuiState::default();
        for (name, x, y) in [("point_a", 0.0, 0.0), ("point_b", 1.0, 0.0)] {
            state
                .project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: crate::geodesic_core::Label::parse(name).expect("label"),
                    point: ProjectivePoint::real_affine(x, y),
                })
                .expect("point");
        }
        state
            .project
            .construction
            .apply(GeoCommand::AddLineThrough {
                label: crate::geodesic_core::Label::parse("moving_line").expect("label"),
                first: crate::geodesic_core::Label::parse("point_a").expect("label"),
                second: crate::geodesic_core::Label::parse("point_b").expect("label"),
            })
            .expect("line");
        state.pointer_mut().preview = Some(crate::state::DragPreview::Point {
            label: crate::geodesic_core::Label::parse("point_b").expect("label"),
            point: ProjectivePoint::real_affine(0.0, 1.0),
        });
        let formal_construction = state.project.construction.clone();

        let snapshot = crate::canvas::preview_snapshot(&state).expect("preview snapshot");
        let Some(GeometricObject::Line(line)) =
            snapshot.object(&crate::geodesic_core::Label::parse("moving_line").expect("label"))
        else {
            panic!("line");
        };
        assert!(line.is_incident_with(ProjectivePoint::real_affine(0.0, 4.0)));
        assert!(!line.is_incident_with(ProjectivePoint::real_affine(4.0, 0.0)));
        assert_eq!(
            state.project.construction, formal_construction,
            "preview is not committed",
        );
    }

    #[test]
    fn style_history_coalesces_one_drag_into_one_undo_unit() {
        let mut state = GuiState::default();
        for name in ["first", "second"] {
            state.record_style_edit(true);
            state.project.object_styles.insert(
                Label::parse(name).expect("label"),
                crate::geodesic_document::StyleBinding::Concrete(
                    crate::geodesic_document::ObjectStyle::default(),
                ),
            );
        }
        state.finish_style_edit();

        assert!(state.undo_last());
        assert!(
            state.project.object_styles.is_empty(),
            "one drag is one undo unit",
        );
        assert!(!state.undo_last());
        assert!(state.redo_last());
        assert_eq!(state.project.object_styles.len(), 2);
    }

    #[test]
    fn style_history_keeps_discrete_edits_separate() {
        let mut state = GuiState::default();
        let label = Label::parse("point").expect("label");
        state.record_style_edit(false);
        state.project.object_styles.insert(
            label.clone(),
            crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle::default(),
            ),
        );
        state.record_style_edit(false);
        state.project.object_styles.insert(
            label.clone(),
            crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle {
                    opacity: 0.5,
                    ..crate::geodesic_document::ObjectStyle::default()
                },
            ),
        );

        assert!(state.undo_last());
        assert_eq!(
            state.project.object_styles.get(&label),
            Some(&crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle::default()
            )),
        );
        assert!(state.undo_last());
        assert!(state.project.object_styles.is_empty());
    }

    #[test]
    fn undo_history_interleaves_construction_and_style_actions() {
        let mut state = GuiState::default();
        let first = Label::parse("first").expect("label");
        let second = Label::parse("second").expect("label");
        state
            .project
            .construction
            .apply(GeoCommand::AddPoint {
                label: first.clone(),
                point: ProjectivePoint::real_affine(0.0, 0.0),
            })
            .expect("point");
        state.record_style_edit(false);
        state.project.object_styles.insert(
            first,
            crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle::default(),
            ),
        );
        state
            .project
            .construction
            .apply(GeoCommand::AddPoint {
                label: second.clone(),
                point: ProjectivePoint::real_affine(1.0, 0.0),
            })
            .expect("point");

        assert!(state.undo_last());
        assert!(
            state
                .project
                .construction
                .definitions()
                .all(|(label, _)| label != &second),
        );
        assert!(state.undo_last());
        assert!(state.project.object_styles.is_empty());
        assert!(state.undo_last());
        assert_eq!(state.project.construction.definitions().count(), 0);
        assert!(!state.undo_last());

        assert!(state.redo_last());
        assert!(state.redo_last());
        assert!(state.redo_last());
        assert_eq!(state.project.object_styles.len(), 1);
        assert_eq!(state.project.construction.definitions().count(), 2);
    }

    #[test]
    fn selection_toggles_and_keeps_a_primary_object() {
        let mut state = GuiState::default();
        let first = Label::parse("first").expect("label");
        let second = Label::parse("second").expect("label");
        state.select_only(first.clone());
        state.toggle_selected(second.clone());
        assert!(state.is_selected(&first) && state.is_selected(&second));
        assert_eq!(state.selection(), vec![second.clone(), first.clone()]);
        state.toggle_selected(first);
        assert_eq!(state.selected, Some(second.clone()));
        state.toggle_selected(second);
        assert!(state.selected.is_none());
        assert_eq!(state.selection(), Vec::<Label>::new());
    }

    #[test]
    fn ex_caption_sets_and_clears_a_project_caption() {
        let mut state = GuiState::default();
        execute_project_command(&mut state, ":point A 0 0").expect("point");
        execute_project_command(&mut state, r#":caption A "\alpha + \beta""#).expect("caption");
        let label = Label::parse("A").expect("label");
        assert_eq!(
            state.project.captions.get(&label),
            Some(&r"\alpha + \beta".to_owned()),
        );
        execute_project_command(&mut state, ":caption A").expect("clear");
        assert!(state.project.captions.is_empty());
    }

    #[test]
    fn ex_remove_cleans_dependents_metadata_and_undoes_as_one_unit() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 6 (point A 0 0) (point B 1 0) (line_through AB A B))",
            )
            .expect("project"),
        );
        let a = Label::parse("A").expect("label");
        let ab = Label::parse("AB").expect("label");
        state.project.object_styles.insert(
            ab.clone(),
            crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle::default(),
            ),
        );
        state.project.captions.insert(ab.clone(), "line".to_owned());
        state.project.hidden.insert(ab.clone());
        state.project.marks.insert(
            crate::geodesic_document::MarkRelation::incidence(ab.clone(), a.clone()),
            crate::geodesic_document::MarkKind::Ignored,
        );

        execute_project_command(&mut state, ":remove A").expect("remove");

        assert!(!state.project.construction.contains_label(&a));
        assert!(!state.project.construction.contains_label(&ab));
        assert!(state.project.object_styles.is_empty());
        assert!(state.project.captions.is_empty());
        assert!(state.project.hidden.is_empty());
        assert!(state.project.marks.is_empty());

        assert!(state.undo_last(), "remove is one undo unit");
        assert!(state.project.construction.contains_label(&a));
        assert!(state.project.construction.contains_label(&ab));
        assert!(state.project.object_styles.contains_key(&ab));
        assert_eq!(state.project.captions.get(&ab), Some(&"line".to_owned()));
        assert!(state.project.hidden.contains(&ab));
        assert_eq!(state.project.marks.len(), 1);
    }

    #[test]
    fn ex_remove_reports_domain_and_arity_errors() {
        let mut state = GuiState::default();
        execute_project_command(&mut state, ":point A 0 0").expect("point");
        for (source, expected) in [
            (":remove", "usage: :remove label"),
            (":remove A extra", "usage: :remove label"),
            (":remove missing", "object label `missing` does not exist"),
            (
                ":remove builtin::I",
                "object label `builtin::I` is reserved for a built-in object",
            ),
        ] {
            let error = execute_project_command(&mut state, source).expect_err(source);
            assert_eq!(error, expected, "{source}");
        }
    }

    #[test]
    fn every_tool_has_a_gui_command() {
        for tool in crate::state::ActiveTool::ALL {
            let commands = crate::command::commands_for_tool(tool);
            assert!(!commands.is_empty(), "{}", tool.name());
            for name in commands {
                assert!(
                    crate::command::has_command(name),
                    "{} -> {name}",
                    tool.name(),
                );
            }
        }
    }

    #[test]
    fn ex_mark_commands_edit_marks_and_record_history() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load("(geodesic 6 (point P 1 1) (line l 0 1 0))").expect("project"),
        );
        execute_project_command(&mut state, ":mark l P ignored").expect("mark");
        assert_eq!(state.project.marks.len(), 1);
        execute_project_command(&mut state, ":unmark l P").expect("unmark");
        assert!(state.project.marks.is_empty());
        assert!(state.undo_last(), "mark edits join the shared history");
        assert_eq!(state.project.marks.len(), 1);
    }

    #[test]
    fn ex_intersection_remaining_replaces_default_exclusions() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 6 (point O 0 0) (circle_center_radius c O 2) (line l 1 0 0) (intersection x1 l c 1))",
            )
            .expect("project"),
        );
        execute_project_command(&mut state, ":intersection_remaining x2 l c")
            .expect("all remaining");
        execute_project_command(&mut state, ":intersection_remaining x3 l c 1 x2")
            .expect("explicit exclusions replace marks");
        let snapshot = state.project.construction.evaluate().expect("snapshot");
        let point = |name: &str| match snapshot.object(&Label::parse(name).expect("label")) {
            Some(GeometricObject::Point(point)) => point,
            other => panic!("expected point {name}, got {other:?}"),
        };
        assert!(!point("x2").is_equivalent_to(point("x1")));
        assert!(point("x3").is_equivalent_to(point("x1")));
    }

    #[test]
    fn ex_commands_cover_intersection_parallel_and_perpendicular() {
        let mut construction = Construction::new();
        for command in [
            ":point A 0 0",
            ":point B 1 0",
            ":line l1 A B",
            ":point C 0 -1",
            ":point D 0 1",
            ":line l2 C D",
            ":intersection X l1 l2",
            ":parallel par C l1",
            ":perpendicular perp D l1",
            ":perpendicular_foot foot D l1",
        ] {
            execute_command(&mut construction, command)
                .unwrap_or_else(|error| panic!("{command}: {error}"));
        }
        let snapshot = construction.evaluate().expect("snapshot");
        for label in ["X", "par", "perp", "foot"] {
            assert!(
                snapshot
                    .object(&Label::parse(label).expect("label"))
                    .is_some(),
                "{label}",
            );
        }
    }

    #[test]
    fn ex_intersection_accepts_a_branch() {
        let mut construction = Construction::new();
        for command in [
            ":point O 0 0",
            ":circle_center_radius c O 2",
            ":point A 0 0",
            ":point B 0 1",
            ":line l A B",
            ":intersection X l c 2",
        ] {
            execute_command(&mut construction, command)
                .unwrap_or_else(|error| panic!("{command}: {error}"));
        }
        let snapshot = construction.evaluate().expect("snapshot");
        let Some(GeometricObject::Point(point)) =
            snapshot.object(&Label::parse("X").expect("label"))
        else {
            panic!("expected an intersection point");
        };
        let crate::geodesic_core::Renderability::Renderable(point) = point.renderability() else {
            panic!("expected a renderable point");
        };
        assert!(point.x.abs() < 1e-9);
        assert!(
            (point.y - 2.0).abs() < 1e-9,
            "branch 2 is the second solution along the line, got {point:?}",
        );
    }

    #[test]
    fn shift_range_selection_spans_the_anchor() {
        let mut state = GuiState::default();
        let labels: Vec<Label> = ["a", "b", "c", "d"]
            .iter()
            .map(|name| Label::parse(*name).expect("label"))
            .collect();
        state.select_only(labels[0].clone());
        state.select_range(&labels, &labels[2]);
        assert_eq!(state.selected, Some(labels[2].clone()));
        assert!(state.is_selected(&labels[0]));
        assert!(state.is_selected(&labels[1]));
        assert!(state.is_selected(&labels[2]));
        assert!(!state.is_selected(&labels[3]));
        state.select_range(&labels, &labels[1]);
        assert_eq!(state.selection().len(), 2);
    }

    #[test]
    fn selecting_many_keeps_the_first_as_primary() {
        let mut state = GuiState::default();
        let first = Label::parse("first").expect("label");
        let second = Label::parse("second").expect("label");
        state.select_many([first.clone(), second.clone()]);
        assert_eq!(state.selected, Some(first.clone()));
        assert!(state.is_selected(&first) && state.is_selected(&second));
        assert_eq!(state.selection_anchor, Some(first));
    }

    #[test]
    fn mark_edits_join_the_shared_history() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load("(geodesic 5 (point P 1 1) (line l 0 1 0))").expect("project"),
        );
        state
            .edit_mark(crate::geodesic_document::MarkCommand::Add {
                track: Label::parse("l").expect("label"),
                point: Label::parse("P").expect("label"),
                kind: crate::geodesic_document::MarkKind::Ordinary,
            })
            .expect("mark");
        assert_eq!(state.project.marks.len(), 1);
        assert!(state.undo_last());
        assert!(state.project.marks.is_empty());
        assert!(state.redo_last());
        assert_eq!(state.project.marks.len(), 1);
    }

    #[test]
    fn visibility_edits_join_the_shared_history() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load("(geodesic 6 (point P 1 1))").expect("project"),
        );
        let label = Label::parse("P").expect("label");
        state.toggle_visibility(&label);
        assert!(!state.project.is_visible(&label));
        assert!(state.undo_last());
        assert!(state.project.is_visible(&label));
        assert!(state.redo_last());
        assert!(!state.project.is_visible(&label));
    }

    #[test]
    fn hidden_objects_ghost_fainter_outside_the_visibility_tool() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load("(geodesic 6 (point P 1 1) (hide P))").expect("project"),
        );
        let label = Label::parse("P").expect("label");
        let base = crate::geodesic_document::effective_style(&state.project, &label).opacity;
        state.pointer_mut().cursor_world = Some(Vec2::ZERO);
        let normal = state.display_style(&label).opacity;
        assert!(
            (normal - base * f64::from(crate::state::HIDDEN_OBJECT_OPACITY)).abs() < f64::EPSILON,
        );
        state.active_tool = crate::state::ActiveTool::Visibility;
        let ghosted = state.display_style(&label).opacity;
        assert!(
            (ghosted - base * f64::from(crate::state::HIDDEN_OBJECT_TOOL_OPACITY)).abs()
                < f64::EPSILON,
        );
        assert!(
            ghosted > normal,
            "the show/hide tool must strengthen the ghost",
        );
    }

    #[test]
    fn ex_commands_create_conics_and_centers() {
        let mut construction = Construction::new();
        for command in [
            ":point F1 -1 0",
            ":point F2 1 0",
            ":point P 0 2",
            ":ellipse E F1 F2 P",
            ":center C E",
        ] {
            execute_command(&mut construction, command)
                .unwrap_or_else(|error| panic!("{command}: {error}"));
        }
        let snapshot = construction.evaluate().expect("snapshot");
        assert!(matches!(
            snapshot.object(&Label::parse("E").expect("label")),
            Some(GeometricObject::Conic(_))
        ));
        assert!(matches!(
            snapshot.object(&Label::parse("C").expect("label")),
            Some(GeometricObject::Point(_))
        ));
    }

    #[test]
    fn ex_polar_command_dispatches_all_three_polar_shapes() {
        let mut construction = Construction::new();
        for command in [
            ":point O 0 0",
            ":point A 2 0",
            ":point B 1 0",
            ":point P 3 0",
            ":point Q 3 1",
            ":circle_center_point R O A",
            ":circle_center_point T O B",
            ":polar polar_line P R",
            ":polar_conic lines R T polar_lines",
            ":polar_conic poles R T pole_locus",
            ":line tangent P Q",
            ":pole pole tangent R",
        ] {
            execute_command(&mut construction, command)
                .unwrap_or_else(|error| panic!("{command}: {error}"));
        }
        let snapshot = construction.evaluate().expect("snapshot");
        assert!(matches!(
            snapshot.object(&Label::parse("lines").expect("label")),
            Some(GeometricObject::Conic(_))
        ));
        assert!(matches!(
            snapshot.object(&Label::parse("poles").expect("label")),
            Some(GeometricObject::Conic(_))
        ));
        assert!(matches!(
            snapshot.object(&Label::parse("pole").expect("label")),
            Some(GeometricObject::Point(_))
        ));
    }

    #[test]
    fn ex_regular_polygon_defines_vertex_points() {
        let mut construction = Construction::new();
        for command in [":point A 0 0", ":point B 2 0", ":regular_polygon P A B 4"] {
            execute_command(&mut construction, command)
                .unwrap_or_else(|error| panic!("{command}: {error}"));
        }
        let snapshot = construction.evaluate().expect("snapshot");
        let Some(GeometricObject::FilledPolygon(polygon)) =
            snapshot.object(&Label::parse("P").expect("label"))
        else {
            panic!("polygon");
        };
        for (name, index) in [("vertex_1", 2), ("vertex_2", 3)] {
            let label = Label::parse(name).expect("label");
            let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
                panic!("{name}");
            };
            let vertex = polygon.vertices()[index];
            assert!(point.is_equivalent_to(ProjectivePoint::real_affine(vertex.x, vertex.y)));
        }
    }
}
