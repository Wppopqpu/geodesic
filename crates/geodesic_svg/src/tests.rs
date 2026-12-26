use super::{export_view, render, render_project_for_export, render_project_in_view};
use geodesic_core::{Construction, GeoCommand, Label, ProjectiveLine, ProjectivePoint};
use geodesic_presentation::ViewSpec;
#[test]
fn renders_real_geometry_and_hides_non_real_points() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: Label::parse("point_a").expect("valid"),
            point: ProjectivePoint::real_affine(1.0, 2.0),
        })
        .expect("command");
    construction
        .apply(GeoCommand::AddPoint {
            label: Label::parse("complex_point").expect("valid"),
            point: ProjectivePoint::new(
                num_complex::Complex64::new(1.0, 1.0),
                0.0.into(),
                1.0.into(),
            )
            .expect("valid"),
        })
        .expect("command");
    construction
        .apply(GeoCommand::AddLine {
            label: Label::parse("axis").expect("valid"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("valid"),
        })
        .expect("command");
    let svg = render(&construction.evaluate().expect("evaluation"));
    assert!(svg.contains(r#"id="point_a""#));
    assert!(svg.contains(r#"id="axis""#));
    assert!(!svg.contains("complex_point"));
}

#[test]
fn line_visibility_uses_normalized_core_classification() {
    use geodesic_core::ComplexCoordinate as C;
    let mut construction = Construction::new();
    for (name, values) in [
        (
            "phase_real",
            [C::new(0.0, 1e-200), C::new(0.0, 2e-200), C::new(0.0, 0.0)],
        ),
        ("complex_line", [1.0.into(), C::new(0.0, 1.0), 0.0.into()]),
        (
            "uncertain_line",
            [1.0.into(), C::new(0.5, 1e-7), 0.0.into()],
        ),
        ("infinite_line", [0.0.into(), 0.0.into(), 1.0.into()]),
    ] {
        let [a, b, c] = values;
        construction
            .apply(GeoCommand::AddLine {
                label: Label::parse(name).expect("label"),
                line: ProjectiveLine::new(a, b, c).expect("line"),
            })
            .expect("command");
    }
    let snapshot = construction.evaluate().expect("snapshot");
    assert_eq!(
        snapshot
            .iter()
            .filter(|(label, _)| !construction.is_builtin(label))
            .count(),
        4,
        "hidden objects remain in the model",
    );
    let svg = render(&snapshot);
    assert!(svg.contains(r#"id="phase_real""#));
    for hidden in ["complex_line", "uncertain_line", "infinite_line"] {
        assert!(!svg.contains(hidden));
    }
}

fn rendered_tangency_line(suffix: &str) -> Option<((f64, f64), (f64, f64))> {
    let project = geodesic_io::load(&format!(
        "(geodesic 16 \
         (point O 0 0) (point A 1 0) \
         (circle_center_point circle O A) \
         (line tangent 0 1 -1) {suffix})",
    ))
    .expect("project");
    let label = Label::parse("tangent").expect("label");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let Some(geodesic_core::GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected tangent line");
    };
    super::rendered_line(
        &snapshot,
        &label,
        line,
        Some(&project),
        &ViewSpec::default(),
    )
}

#[test]
fn svg_line_extent_uses_visible_tangency_marks_without_contact_points() {
    let Some(((x1, y1), (x2, y2))) = rendered_tangency_line("(mark_tangency tangent circle)")
    else {
        panic!("tangency mark must provide an implicit contact point");
    };
    assert_eq!(y1, y2);
    assert!((y1 - 1.0).abs() < 1e-9);
    assert!(x1 < 0.0 && x2 > 0.0);

    assert!(
        rendered_tangency_line("").is_none(),
        "geometric tangency without a mark must not trim or render the line",
    );

    assert!(
        rendered_tangency_line("(hide circle) (mark_tangency tangent circle)").is_none(),
        "a hidden conic must not make its tangency mark constrain the line",
    );
}

#[test]
fn renders_circular_paths_and_omits_complex_circles() {
    let project = geodesic_io::load("(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2) (point_complex C 1 1 0 0 1 0) (circle_center_point circle O A) (circle_center_point hidden O C) (circular_arc small O A B) (circular_arc large O B A) (circular_sector sector O A B))").expect("project");
    let svg = super::render_project(&project).expect("svg");
    assert!(svg.contains(r#"<circle id="circle" cx="0" cy="-0" r="2""#));
    assert!(!svg.contains(r#"id="hidden""#));
    assert!(svg.contains(r#"id="small" d="M 2 -0 A 2 2 0 0 0 0 -2" fill="none""#));
    assert!(svg.contains(r#"id="large" d="M 0 -2 A 2 2 0 1 0 2 -0" fill="none""#));
    assert!(svg.contains(r#"id="sector" d="M 2 -0 A 2 2 0 0 0 0 -2 L 0 -0 Z""#));
}

#[test]
fn renders_bounded_lines_and_a_vector_head() {
    let project = geodesic_io::load(
        "(geodesic 1 (point point_a 0 0) (point point_b 2 0) (segment segment_ab point_a point_b) (ray ray_ab point_a point_b) (vector vector_ab point_a point_b))",
    )
    .expect("project");
    let svg = super::render_project(&project).expect("svg");
    for id in ["segment_ab", "ray_ab", "vector_ab", "vector_ab_head"] {
        assert!(svg.contains(&format!(r#"id="{id}""#)), "missing {id}");
    }
}

#[test]
fn applies_persisted_direct_style_to_svg() {
    let project = geodesic_io::load(
        r##"(geodesic 3 (point point_a 0 0) (style point_a "#ff0000" 4 2 0.5))"##,
    )
    .expect("project");
    let svg = super::render_project(&project).expect("render");
    let view = ViewSpec::default();
    let radius = (4.0 * f64::from(geodesic_presentation::LOGICAL_PIXELS_PER_BP) / 2.0)
        .clamp(1.0, 9.0)
        * view.world_per_pixel;
    assert!(
        svg.contains(&format!(
            r##"r="{radius}" fill="#ff0000" fill-opacity="0.5""##
        )),
        "missing point style: {svg}",
    );
}

#[test]
fn applies_style_preset_when_no_direct_override_exists() {
    let project = geodesic_io::load(r##"(geodesic 3 (point point_a 0 0) (style_preset emphasis "#00ff00" 6 3 1) (style_use point_a emphasis))"##).expect("project");
    let svg = super::render_project(&project).expect("render");
    let view = ViewSpec::default();
    let radius = (6.0 * f64::from(geodesic_presentation::LOGICAL_PIXELS_PER_BP) / 2.0)
        .clamp(1.0, 9.0)
        * view.world_per_pixel;
    assert!(svg.contains(&format!(r##"r="{radius}" fill="#00ff00""##)));
}

#[test]
fn view_box_tracks_the_view() {
    let project = geodesic_document::Project::default();
    let view = ViewSpec {
        center_x: 1.0,
        center_y: 2.0,
        half_width: 3.0,
        half_height: 4.0,
        ..ViewSpec::default()
    };
    let svg = render_project_in_view(&project, &view).expect("svg");
    assert!(svg.contains(r#"viewBox="-2 -6 6 8""#), "{svg}");
}

#[test]
fn strokes_scale_with_the_view() {
    let project = geodesic_io::load("(geodesic 1 (point A 0 0) (point B 1 0) (segment s A B))")
        .expect("project");
    let near = render_project_in_view(&project, &ViewSpec::default()).expect("near");
    let far = render_project_in_view(
        &project,
        &ViewSpec {
            world_per_pixel: 0.04,
            ..ViewSpec::default()
        },
    )
    .expect("far");
    let width = |svg: &str| {
        svg.split(r#"id="s""#)
            .nth(1)
            .and_then(|rest| rest.split(r#"stroke-width=""#).nth(1))
            .and_then(|rest| rest.split('"').next())
            .map(str::parse::<f64>)
            .and_then(Result::ok)
            .expect("stroke width")
    };
    assert!((width(&far) - 2.0 * width(&near)).abs() < 1e-9);
}

#[test]
fn chrome_is_only_drawn_when_requested() {
    let project = geodesic_document::Project::default();
    let plain = render_project_in_view(&project, &ViewSpec::default()).expect("plain");
    assert!(!plain.contains("<rect"));
    let themed = render_project_in_view(
        &project,
        &ViewSpec {
            chrome: Some(geodesic_presentation::CanvasChrome {
                background: "#f7f7fa".to_owned(),
                grid: "#e0e0e6".to_owned(),
                axes: "#595966".to_owned(),
                text_color: "#55555f".to_owned(),
                show_grid: true,
                show_axes: true,
            }),
            ..ViewSpec::default()
        },
    )
    .expect("themed");
    assert!(themed.contains(r##"fill="#f7f7fa""##));
    assert!(themed.contains(r##"stroke="#e0e0e6""##));
    assert!(themed.contains(r##"stroke="#595966""##));
    assert!(themed.contains("<g transform="), "axis labels are typeset");
}

#[test]
fn axis_labels_convert_shared_pixel_positions_to_svg_world_positions() {
    let view = ViewSpec {
        center_x: 1.0,
        center_y: -2.0,
        half_width: 10.0,
        half_height: 10.0,
        world_per_pixel: 0.02,
        chrome: Some(geodesic_presentation::CanvasChrome {
            background: "#ffffff".to_owned(),
            grid: "#dddddd".to_owned(),
            axes: "#333333".to_owned(),
            text_color: "#111111".to_owned(),
            show_grid: false,
            show_axes: true,
        }),
    };
    let area = geodesic_presentation::LabelArea {
        left: 0.0,
        right: view.half_width * 2.0 / view.world_per_pixel,
        top: 0.0,
        bottom: view.half_height * 2.0 / view.world_per_pixel,
    };
    let labels = geodesic_presentation::axis_labels(&view, area);
    let label = labels.first().expect("x-axis label");
    let (left, _, _, top) = view.bounds();
    let expected_x = left + label.x * view.world_per_pixel;
    let expected_y = -top + label.y * view.world_per_pixel;
    let mut svg = String::new();
    super::write_axis_labels(&mut svg, &view);
    assert!(
        svg.contains(&format!(
            "translate({expected_x} {expected_y}) scale({})",
            view.world_per_pixel
        )),
        "axis label stayed in pixels instead of SVG world units: {svg}",
    );
}

#[test]
fn hidden_grid_and_axes_are_not_drawn() {
    let project = geodesic_document::Project::default();
    let chrome = |show_grid, show_axes| geodesic_presentation::CanvasChrome {
        background: "#f7f7fa".to_owned(),
        grid: "#e0e0e6".to_owned(),
        axes: "#595966".to_owned(),
        text_color: "#55555f".to_owned(),
        show_grid,
        show_axes,
    };
    let render = |show_grid, show_axes| {
        render_project_in_view(
            &project,
            &ViewSpec {
                chrome: Some(chrome(show_grid, show_axes)),
                ..ViewSpec::default()
            },
        )
        .expect("svg")
    };
    let both = render(true, true);
    assert!(both.contains(r##"stroke="#e0e0e6""##));
    assert!(both.contains(r##"stroke="#595966""##));
    let no_grid = render(false, true);
    assert!(!no_grid.contains(r##"stroke="#e0e0e6""##));
    assert!(no_grid.contains(r##"stroke="#595966""##));
    let no_axes = render(true, false);
    assert!(no_axes.contains(r##"stroke="#e0e0e6""##));
    assert!(!no_axes.contains(r##"stroke="#595966""##));
    assert!(!no_axes.contains("<g transform="), "no axis labels");
}

#[test]
fn renders_latex_captions_as_vector_paths() {
    let project =
        geodesic_io::load(r#"(geodesic 4 (point A 1 2) (caption A "x^2"))"#).expect("project");
    let svg = super::render_project(&project).expect("render");
    assert!(svg.contains(r#"<g id="caption-A""#), "{svg}");
    assert!(svg.contains("<path"), "{svg}");
    assert!(
        svg.to_lowercase().contains("a52d55"),
        "captions use flandre's mathrose: {svg}",
    );
}

#[test]
fn skips_captions_that_cannot_be_typeset() {
    let project =
        geodesic_io::load(r#"(geodesic 4 (point A 1 2) (caption A "\\frac{"))"#).expect("project");
    let svg = super::render_project(&project).expect("render");
    assert!(!svg.contains("caption-A"), "{svg}");
    assert!(svg.ends_with("</svg>"));
}

fn line_attributes(svg: &str, id: &str) -> (f64, f64, f64, f64) {
    let element = svg
        .split(&format!(r#"id="{id}""#))
        .nth(1)
        .expect("line element");
    let attribute = |name: &str| -> f64 {
        element
            .split(&format!(r#"{name}=""#))
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .map(str::parse)
            .and_then(Result::ok)
            .unwrap_or_else(|| panic!("missing {name} in {element}"))
    };
    (
        attribute("x1"),
        attribute("y1"),
        attribute("x2"),
        attribute("y2"),
    )
}

fn line_extension() -> f64 {
    3.0 * geodesic_document::flandre::ORDINARY_POINT_DIAMETER_BP
        * f64::from(geodesic_presentation::LOGICAL_PIXELS_PER_BP)
        * 0.02
}

#[test]
fn automatic_marks_trim_a_line_to_its_defining_points() {
    let project =
        geodesic_io::load("(geodesic 5 (point A 0 0) (point B 4 0) (line_through AB A B))")
            .expect("project");
    let svg = super::render_project_in_view(&project, &ViewSpec::default()).expect("svg");
    let (x1, _, x2, _) = line_attributes(&svg, "AB");
    let extension = line_extension();
    assert!((f64::min(x1, x2) + extension).abs() < 1e-9, "{svg}");
    assert!((f64::max(x1, x2) - (4.0 + extension)).abs() < 1e-9, "{svg}");
}

#[test]
fn one_visible_mark_centers_the_line() {
    let project =
        geodesic_io::load("(geodesic 5 (point P 2 0) (line l 0 1 0) (mark l P))").expect("project");
    let svg = super::render_project(&project).expect("svg");
    let (x1, _, x2, _) = line_attributes(&svg, "l");
    let extension = line_extension();
    assert!((f64::min(x1, x2) - (2.0 - extension)).abs() < 1e-9, "{svg}");
    assert!((f64::max(x1, x2) - (2.0 + extension)).abs() < 1e-9, "{svg}");
}

#[test]
fn ignored_only_marks_hide_the_line() {
    let project = geodesic_io::load("(geodesic 5 (point P 2 0) (line l 0 1 0) (mark l P ignored))")
        .expect("project");
    let svg = super::render_project(&project).expect("svg");
    assert!(!svg.contains(r#"id="l""#), "{svg}");
}

#[test]
fn unmarked_line_is_omitted_from_a_project() {
    let project = geodesic_io::load("(geodesic 5 (line l 0 1 0))").expect("project");
    let svg = super::render_project(&project).expect("svg");
    assert!(!svg.contains(r#"id="l""#), "{svg}");
}

#[test]
fn unmarked_line_still_spans_a_bare_snapshot() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddLine {
            label: Label::parse("l").expect("label"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
        })
        .expect("line");
    let svg = render(&construction.evaluate().expect("snapshot"));
    let (x1, _, x2, _) = line_attributes(&svg, "l");
    assert!((f64::min(x1, x2) + 10.0).abs() < 1e-9, "{svg}");
    assert!((f64::max(x1, x2) - 10.0).abs() < 1e-9, "{svg}");
}

#[test]
fn hidden_points_do_not_trim_lines() {
    let project = geodesic_io::load(
        "(geodesic 6 (point A 0 0) (point B 4 0) (line_through AB A B) (hide B))",
    )
    .expect("project");
    let svg = super::render_project(&project).expect("svg");
    let (x1, _, x2, _) = line_attributes(&svg, "AB");
    let extension = line_extension();
    assert!((f64::min(x1, x2) + extension).abs() < 1e-9, "{svg}");
    assert!((f64::max(x1, x2) - extension).abs() < 1e-9, "{svg}");
}

#[test]
fn hidden_objects_are_not_drawn() {
    let project = geodesic_io::load(
        r#"(geodesic 6 (point A 0 0) (point B 1 0) (circle_center_point c A B) (line l 0 1 0) (caption B "ghost") (hide l) (hide B) (hide c))"#,
    )
    .expect("project");
    let svg = super::render_project(&project).expect("svg");
    assert!(!svg.contains(r#"id="l""#), "{svg}");
    assert!(!svg.contains(r#"id="B""#), "{svg}");
    assert!(!svg.contains(r#"id="c""#), "{svg}");
    assert!(!svg.contains("caption-B"), "{svg}");
    assert!(svg.contains(r#"id="A""#), "{svg}");
}

#[test]
fn export_view_expands_to_content_outside_the_base() {
    let project =
        geodesic_io::load("(geodesic 6 (point A -20 0) (point B 20 0))").expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let view = super::export_view(&project, &snapshot, &ViewSpec::default());
    assert!(view.center_x.abs() < 1e-9, "{}", view.center_x);
    assert!(
        (view.half_width - 20.32).abs() < 1e-9,
        "{}",
        view.half_width,
    );
}

#[test]
fn export_view_tightly_frames_content_with_a_fixed_margin() {
    let project = geodesic_io::load("(geodesic 6 (point A 0 0))").expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let view = super::export_view(&project, &snapshot, &ViewSpec::default());
    assert!(view.center_x.abs() < 1e-9, "{}", view.center_x);
    assert!((view.half_width - 0.34).abs() < 1e-9, "{}", view.half_width);
}

#[test]
fn export_view_normalizes_pixel_scale() {
    let project = geodesic_io::load("(geodesic 6 (point A -3 1) (point B 4 -2))").expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let normal = export_view(&project, &snapshot, &ViewSpec::default());
    let zoomed = export_view(
        &project,
        &snapshot,
        &ViewSpec {
            center_x: 2.0,
            center_y: -1.0,
            half_width: 1.0,
            half_height: 0.5,
            world_per_pixel: 0.4,
            chrome: None,
        },
    );
    assert_eq!(normal, zoomed);
    assert_eq!(
        normal.world_per_pixel,
        geodesic_presentation::NORMAL_WORLD_PER_PIXEL,
    );

    let empty = geodesic_document::Project::default();
    let empty_snapshot = empty.construction.evaluate().expect("snapshot");
    let default_empty = export_view(&empty, &empty_snapshot, &ViewSpec::default());
    let zoomed_empty = export_view(
        &empty,
        &empty_snapshot,
        &ViewSpec {
            half_width: 1.0,
            half_height: 1.0,
            world_per_pixel: 0.5,
            ..ViewSpec::default()
        },
    );
    assert_eq!(default_empty, zoomed_empty);
}

#[test]
fn svg_root_size_matches_normal_scale() {
    let project = geodesic_io::load("(geodesic 6 (point A 0 0) (point B 4 3))").expect("project");
    let svg = super::render_project(&project).expect("svg");
    let root = svg.split('>').next().expect("root element");
    let value = |name: &str| -> String {
        root.split(&format!(r#"{name}=""#))
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_else(|| panic!("missing {name} in {root}"))
            .to_owned()
    };
    let width: f64 = value("width").parse().expect("width");
    let height: f64 = value("height").parse().expect("height");
    let view_box: Vec<f64> = value("viewBox")
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .expect("viewBox component");
    let normal = geodesic_presentation::NORMAL_WORLD_PER_PIXEL;
    assert!((width - view_box[2] / normal).abs() < 1e-9, "{root}");
    assert!((height - view_box[3] / normal).abs() < 1e-9, "{root}");
}

#[test]
fn strokes_and_margins_use_normal_scale() {
    let project = geodesic_io::load("(geodesic 6 (point A 0 0) (point B 4 0) (segment s A B))")
        .expect("project");
    let near = render_project_for_export(&project, &ViewSpec::default()).expect("near");
    let far = render_project_for_export(
        &project,
        &ViewSpec {
            half_width: 5.0,
            half_height: 5.0,
            world_per_pixel: 0.5,
            ..ViewSpec::default()
        },
    )
    .expect("far");
    assert_eq!(near, far);
    let snapshot = project.construction.evaluate().expect("snapshot");
    let view = export_view(&project, &snapshot, &ViewSpec::default());
    // Two points four units apart plus the fixed 16-pixel margin; a flat
    // extent keeps one pixel of half height before the margin.
    assert!(
        (view.half_width - (2.0 + 16.0 * 0.02)).abs() < 1e-9,
        "{view:?}",
    );
    assert!(
        (view.half_height - (0.02 + 16.0 * 0.02)).abs() < 1e-9,
        "{view:?}",
    );
}

#[test]
fn export_view_includes_caption_text() {
    let base = ViewSpec {
        half_width: 0.05,
        half_height: 0.05,
        ..ViewSpec::default()
    };
    let plain = geodesic_io::load("(geodesic 6 (point A 0 0))").expect("project");
    let plain_snapshot = plain.construction.evaluate().expect("snapshot");
    let without_text = super::export_view(&plain, &plain_snapshot, &base);
    let captioned =
        geodesic_io::load(r#"(geodesic 6 (point A 0 0) (caption A "x"))"#).expect("project");
    let captioned_snapshot = captioned.construction.evaluate().expect("snapshot");
    let with_text = super::export_view(&captioned, &captioned_snapshot, &base);
    assert!(
        with_text.half_height > without_text.half_height,
        "{} vs {}",
        with_text.half_height,
        without_text.half_height,
    );
}

#[test]
fn renders_general_conics_as_paths() {
    let project = geodesic_io::load(
        "(geodesic 8 (point F1 -2 0) (point F2 2 0) (point P 0 3) (ellipse E F1 F2 P))",
    )
    .expect("project");
    let view = ViewSpec {
        half_width: 8.0,
        half_height: 8.0,
        ..ViewSpec::default()
    };
    let svg = render_project_in_view(&project, &view).expect("render");
    assert!(svg.contains(r#"id="E""#), "{svg}");
    assert!(svg.contains("<path"), "{svg}");
}

#[cfg(feature = "png")]
mod png_export {
    use crate::{
        PngError, render_png, render_png_with_fonts, render_project_in_view, render_project_png,
    };
    use geodesic_presentation::ViewSpec;

    /// Checks the PNG signature and reads the IHDR dimensions.
    fn png_size(png: &[u8]) -> (u32, u32) {
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "PNG signature");
        let width = u32::from_be_bytes(png[16..20].try_into().expect("width"));
        let height = u32::from_be_bytes(png[20..24].try_into().expect("height"));
        (width, height)
    }

    fn fixture_project() -> geodesic_document::Project {
        geodesic_io::load("(geodesic 6 (point A 0 0) (point B 4 3))").expect("project")
    }

    #[test]
    fn renders_png_with_scaled_dimensions() {
        let svg = render_project_in_view(&fixture_project(), &ViewSpec::default()).expect("svg");
        // The default view is 20 world units at 0.02 world per pixel, so the
        // SVG is 1000 by 1000 logical pixels and scale 2 doubles both edges.
        assert_eq!(png_size(&render_png(&svg, 2.0).expect("png")), (2000, 2000));
        assert_eq!(png_size(&render_png(&svg, 0.5).expect("png")), (500, 500));
    }

    #[test]
    fn render_project_png_uses_the_requested_view() {
        let view = ViewSpec {
            half_width: 5.0,
            half_height: 5.0,
            ..ViewSpec::default()
        };
        let png = render_project_png(&fixture_project(), &view, 1.0).expect("png");
        assert_eq!(png_size(&png), (500, 500));
    }

    #[test]
    fn malformed_svg_is_an_error() {
        let error = render_png("<svg", 1.0).expect_err("malformed SVG");
        assert!(matches!(error, PngError::Parse(_)), "{error:?}");
    }

    #[test]
    fn invalid_scale_is_an_error() {
        let svg = render_project_in_view(&fixture_project(), &ViewSpec::default()).expect("svg");
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let error = render_png(&svg, scale).expect_err("invalid scale");
            assert!(matches!(error, PngError::InvalidScale { .. }), "{error:?}");
        }
    }

    #[test]
    fn oversized_png_is_rejected_before_rasterization() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="23905" height="23905"></svg>"#;
        let error = render_png(svg, 2.0).expect_err("oversized PNG");
        assert!(
            matches!(
                error,
                PngError::PixelLimit {
                    width: 47810,
                    height: 47810
                }
            ),
            "{error:?}",
        );
    }

    #[test]
    fn pixel_limit_checks_both_dimensions_without_overflow() {
        let svg =
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100000"></svg>"#;
        let error = render_png(svg, 1.0).expect_err("oversized PNG");
        assert!(
            matches!(
                error,
                PngError::PixelLimit {
                    width: 100_000,
                    height: 100_000
                }
            ),
            "{error:?}",
        );
    }

    #[test]
    fn supplied_fonts_render_text() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><text x="2" y="18" font-size="16">A</text></svg>"#;
        let plain = resvg::tiny_skia::Pixmap::decode_png(&render_png(svg, 1.0).expect("png"))
            .expect("decode");
        assert!(plain.pixels().iter().all(|pixel| pixel.alpha() == 0));
        let with_font = resvg::tiny_skia::Pixmap::decode_png(
            &render_png_with_fonts(svg, 1.0, &[geodesic_presentation::TEX_GYRE_DEJAVU_MATH])
                .expect("png with fonts"),
        )
        .expect("decode");
        assert!(with_font.pixels().iter().any(|pixel| pixel.alpha() > 0));
    }
}
