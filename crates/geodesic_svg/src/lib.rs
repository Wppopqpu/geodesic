//! Deterministic SVG rendering from immutable geometry snapshots.
#![forbid(unsafe_code)]
use geodesic_core::{
    ConicRenderability, GeometricObject, GeometrySnapshot, Renderability, STANDARD_PRECISION,
};
use geodesic_io::{LinePattern, ObjectStyle, PointShape, Project, flandre};
use std::fmt::Write;
/// Renders real finite points and real affine lines; non-real objects are omitted.
#[must_use]
pub fn render(snapshot: &GeometrySnapshot) -> String {
    render_with_styles(snapshot, None)
}

/// Renders an evaluated project using its direct object-style overrides.
///
/// # Errors
///
/// Returns evaluation failures from the project's construction.
pub fn render_project(project: &Project) -> Result<String, geodesic_core::EvaluationError> {
    let snapshot = project.construction.evaluate()?;
    Ok(render_with_styles(&snapshot, Some(project)))
}

fn render_with_styles(snapshot: &GeometrySnapshot, project: Option<&Project>) -> String {
    let mut svg =
        String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-10 -10 20 20\">");
    for (label, object) in snapshot.iter() {
        if let GeometricObject::FilledPolygon(polygon) = object {
            let style = style_for(project, label);
            let points = polygon
                .vertices()
                .iter()
                .map(|point| format!("{},{}", point.x, -point.y))
                .collect::<Vec<_>>()
                .join(" ");
            let _ = write!(
                svg,
                "<polygon id=\"{label}\" points=\"{points}\" fill=\"{}\" fill-opacity=\"{}\" fill-rule=\"evenodd\" stroke=\"none\" />",
                style.color,
                style.opacity * 0.25
            );
        }
        if let GeometricObject::Point(point) = object
            && let Renderability::Renderable(point) = point.renderability()
        {
            let style = project
                .map(|project| geodesic_io::effective_style(project, label))
                .unwrap_or_default();
            write_point(&mut svg, label, point.x, -point.y, &style);
        }
        if let GeometricObject::Line(line) = object
            && let Renderability::Renderable(line) = line.renderability()
            && let Some(((x1, y1), (x2, y2))) = clipped_line(line.a, line.b, line.c)
        {
            let style = style_for(project, label);
            let _ = write!(
                svg,
                "<line id=\"{label}\" x1=\"{x1}\" y1=\"{}\" x2=\"{x2}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\"{} />",
                -y1,
                -y2,
                style.color,
                line_width(&style),
                style.opacity,
                dash_attributes(&style)
            );
        }
        if let GeometricObject::Segment(segment) = object {
            write_bounded_line(&mut svg, label, segment.start, segment.end, project);
        }
        if let GeometricObject::Ray(ray) = object
            && let Some(end) = clipped_ray_endpoint(ray.origin, ray.through)
        {
            write_bounded_line(&mut svg, label, ray.origin, end, project);
        }
        if let GeometricObject::Vector(vector) = object {
            write_bounded_line(&mut svg, label, vector.start, vector.end, project);
            write_vector_head(&mut svg, label, vector.start, vector.end, project);
        }
        if let GeometricObject::Conic(conic) = object
            && let ConicRenderability::Renderable(circle) = conic.circle_renderability()
        {
            let style = style_for(project, label);
            let _ = write!(
                svg,
                "<circle id=\"{label}\" cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\"{} />",
                circle.center.x,
                -circle.center.y,
                circle.radius,
                style.color,
                line_width(&style),
                style.opacity,
                dash_attributes(&style)
            );
        }
        if let GeometricObject::CircularArc(arc) = object {
            write_arc(
                &mut svg, label, arc.center, arc.start, arc.end, false, project,
            );
        }
        if let GeometricObject::CircularSector(sector) = object {
            write_arc(
                &mut svg,
                label,
                sector.center,
                sector.start,
                sector.end,
                true,
                project,
            );
        }
    }
    if let Some(project) = project {
        write_captions(&mut svg, project);
    }
    svg.push_str("</svg>");
    svg
}

/// Embeds each LaTeX caption as vector paths at its object's anchor.
///
/// Captions that cannot be laid out are skipped rather than failing the whole
/// export.
fn write_captions(svg: &mut String, project: &Project) {
    if project.captions.is_empty() {
        return;
    }
    let Ok(font) = latex_rust::MathFont::from_bytes(geodesic_io::TEX_GYRE_DEJAVU_MATH) else {
        return;
    };
    let Ok(snapshot) = project.construction.evaluate() else {
        return;
    };
    for (label, caption) in &project.captions {
        let Some(anchor) = snapshot
            .object(label)
            .and_then(|object| caption_anchor(&object))
        else {
            continue;
        };
        let options = latex_rust::SvgOptions {
            font_size_pt: latex_rust::Dim::from_i64(12),
            color: caption_color(project, label),
            display: false,
        };
        let Ok(document) = latex_rust::latex_to_svg(caption, &font, &options) else {
            continue;
        };
        let Some(body) = svg_group_body(&document) else {
            continue;
        };
        let _ = write!(
            svg,
            "<g id=\"caption-{label}\" transform=\"translate({} {}) scale({})\">{body}</g>",
            anchor.0,
            -anchor.1,
            1.0 / flandre::BP_PER_SVG_UNIT
        );
    }
}

/// Extracts the drawable body from a self-contained math SVG document.
fn svg_group_body(document: &str) -> Option<&str> {
    let group = document.find("<g ")?;
    let start = group + document[group..].find('>')? + 1;
    let end = document.rfind("</g>")?;
    (end > start).then(|| &document[start..end])
}

fn caption_color(project: &Project, label: &geodesic_core::Label) -> latex_rust::Color {
    let hex = geodesic_io::effective_style(project, label).color;
    let component =
        |range: std::ops::Range<usize>| u8::from_str_radix(&hex[range], 16).unwrap_or_default();
    latex_rust::Color::rgb(component(1..3), component(3..5), component(5..7))
}

/// A real affine anchor for an object's caption, or `None` when it has none.
#[allow(
    clippy::cast_precision_loss,
    reason = "Vertex counts are tiny compared with f64's exact integer range."
)]
fn caption_anchor(object: &GeometricObject) -> Option<(f64, f64)> {
    match object {
        GeometricObject::Point(point) => {
            let Renderability::Renderable(point) = point.renderability() else {
                return None;
            };
            Some((point.x, point.y))
        }
        GeometricObject::Line(line) => {
            let Renderability::Renderable(line) = line.renderability() else {
                return None;
            };
            let denominator = line.a.mul_add(line.a, line.b * line.b);
            (denominator > STANDARD_PRECISION).then(|| {
                (
                    -line.a * line.c / denominator,
                    -line.b * line.c / denominator,
                )
            })
        }
        GeometricObject::Segment(segment) => Some(midpoint(segment.start, segment.end)),
        GeometricObject::Ray(ray) => Some((ray.origin.x, ray.origin.y)),
        GeometricObject::Vector(vector) => Some(midpoint(vector.start, vector.end)),
        GeometricObject::Conic(conic) => {
            let ConicRenderability::Renderable(circle) = conic.circle_renderability() else {
                return None;
            };
            Some((circle.center.x + circle.radius, circle.center.y))
        }
        GeometricObject::CircularArc(arc) => Some((arc.center.x, arc.center.y)),
        GeometricObject::CircularSector(sector) => Some((sector.center.x, sector.center.y)),
        GeometricObject::FilledPolygon(polygon) => {
            let vertices = polygon.vertices();
            if vertices.is_empty() {
                return None;
            }
            let count = vertices.len() as f64;
            Some((
                vertices.iter().map(|vertex| vertex.x).sum::<f64>() / count,
                vertices.iter().map(|vertex| vertex.y).sum::<f64>() / count,
            ))
        }
        GeometricObject::Measurement(_) => None,
    }
}

fn midpoint(
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
) -> (f64, f64) {
    (start.x.midpoint(end.x), start.y.midpoint(end.y))
}

fn write_arc(
    svg: &mut String,
    label: &geodesic_core::Label,
    center: geodesic_core::RealAffinePoint,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    filled: bool,
    project: Option<&Project>,
) {
    let radius = center.distance_to(start);
    if radius <= STANDARD_PRECISION {
        return;
    }
    let start_angle = (start.y - center.y).atan2(start.x - center.x);
    let mut sweep = (end.y - center.y).atan2(end.x - center.x) - start_angle;
    while sweep <= 0.0 {
        sweep += std::f64::consts::TAU;
    }
    let large_arc = u8::from(sweep > std::f64::consts::PI);
    let style = style_for(project, label);
    let fill = if filled { style.color.as_str() } else { "none" };
    let fill_opacity = if filled { style.opacity * 0.25 } else { 0.0 };
    let _ = write!(
        svg,
        "<path id=\"{label}\" d=\"M {} {} A {} {} 0 {} 0 {} {}{}\" fill=\"{fill}\" fill-opacity=\"{fill_opacity}\" stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\"{} />",
        start.x,
        -start.y,
        radius,
        radius,
        large_arc,
        end.x,
        -end.y,
        if filled {
            format!(" L {} {} Z", center.x, -center.y)
        } else {
            String::new()
        },
        style.color,
        line_width(&style),
        style.opacity,
        dash_attributes(&style)
    );
}

fn style_for(project: Option<&Project>, label: &geodesic_core::Label) -> ObjectStyle {
    project.map_or_else(ObjectStyle::default, |project| {
        geodesic_io::effective_style(project, label)
    })
}

fn point_radius(style: &ObjectStyle) -> f64 {
    style.point_diameter / (2.0 * flandre::BP_PER_SVG_UNIT)
}

fn line_width(style: &ObjectStyle) -> f64 {
    style.line_width / flandre::BP_PER_SVG_UNIT
}

fn write_bounded_line(
    svg: &mut String,
    label: &geodesic_core::Label,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    project: Option<&Project>,
) {
    let style = style_for(project, label);
    let _ = write!(
        svg,
        "<line id=\"{label}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\"{} />",
        start.x,
        -start.y,
        end.x,
        -end.y,
        style.color,
        line_width(&style),
        style.opacity,
        dash_attributes(&style)
    );
}

fn dash_attributes(style: &ObjectStyle) -> String {
    let units = |points: f64| points / flandre::BP_PER_SVG_UNIT;
    match style.line_pattern {
        LinePattern::Solid => String::new(),
        LinePattern::Dashed => format!(
            " stroke-dasharray=\"{} {}\"",
            units(flandre::DASHED_BP.0),
            units(flandre::DASHED_BP.1)
        ),
        LinePattern::Dotted => format!(
            " stroke-dasharray=\"0 {}\" stroke-linecap=\"round\"",
            units(flandre::DOTTED_BP.1)
        ),
    }
}

fn write_point(
    svg: &mut String,
    label: &geodesic_core::Label,
    x: f64,
    y: f64,
    style: &ObjectStyle,
) {
    let radius = point_radius(style);
    match style.point_shape {
        PointShape::Circle => {
            let _ = write!(
                svg,
                "<circle id=\"{label}\" cx=\"{x}\" cy=\"{y}\" r=\"{radius}\" fill=\"{}\" fill-opacity=\"{}\"/>",
                style.color, style.opacity
            );
        }
        PointShape::Square => {
            let side = radius * 2.0;
            let _ = write!(
                svg,
                "<rect id=\"{label}\" x=\"{}\" y=\"{}\" width=\"{side}\" height=\"{side}\" fill=\"{}\" fill-opacity=\"{}\"/>",
                x - radius,
                y - radius,
                style.color,
                style.opacity
            );
        }
        PointShape::Diamond | PointShape::Triangle => {
            let points = if matches!(style.point_shape, PointShape::Diamond) {
                format!(
                    "{x},{} {},{y} {x},{} {},{y}",
                    y - radius,
                    x + radius,
                    y + radius,
                    x - radius
                )
            } else {
                format!(
                    "{x},{} {},{} {},{}",
                    y - radius,
                    x + radius,
                    y + radius,
                    x - radius,
                    y + radius
                )
            };
            let _ = write!(
                svg,
                "<polygon id=\"{label}\" points=\"{points}\" fill=\"{}\" fill-opacity=\"{}\"/>",
                style.color, style.opacity
            );
        }
    }
}

fn write_vector_head(
    svg: &mut String,
    label: &geodesic_core::Label,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    project: Option<&Project>,
) {
    let length = start.distance_to(end);
    if length <= STANDARD_PRECISION {
        return;
    }
    let style = style_for(project, label);
    let head = (line_width(&style) * 6.0).min(length / 2.0);
    let dx = (end.x - start.x) / length;
    let dy = (end.y - start.y) / length;
    let base_x = end.x - dx * head;
    let base_y = end.y - dy * head;
    let offset_x = -dy * head / 2.0;
    let offset_y = dx * head / 2.0;
    let _ = write!(
        svg,
        "<polygon id=\"{label}_head\" points=\"{},{} {},{} {},{}\" fill=\"{}\" fill-opacity=\"{}\"/>",
        end.x,
        -end.y,
        base_x + offset_x,
        -(base_y + offset_y),
        base_x - offset_x,
        -(base_y - offset_y),
        style.color,
        style.opacity
    );
}

fn clipped_ray_endpoint(
    origin: geodesic_core::RealAffinePoint,
    through: geodesic_core::RealAffinePoint,
) -> Option<geodesic_core::RealAffinePoint> {
    let dx = through.x - origin.x;
    let dy = through.y - origin.y;
    let mut parameters = Vec::with_capacity(4);
    if dx.abs() >= STANDARD_PRECISION {
        parameters.extend([-10.0, 10.0].into_iter().filter_map(|x| {
            let parameter = (x - origin.x) / dx;
            let y = origin.y + parameter * dy;
            (parameter >= 0.0 && (-10.0..=10.0).contains(&y)).then_some(parameter)
        }));
    }
    if dy.abs() >= STANDARD_PRECISION {
        parameters.extend([-10.0, 10.0].into_iter().filter_map(|y| {
            let parameter = (y - origin.y) / dy;
            let x = origin.x + parameter * dx;
            (parameter >= 0.0 && (-10.0..=10.0).contains(&x)).then_some(parameter)
        }));
    }
    parameters
        .into_iter()
        .reduce(f64::max)
        .map(|parameter| geodesic_core::RealAffinePoint {
            x: origin.x + parameter * dx,
            y: origin.y + parameter * dy,
        })
}

fn clipped_line(a: f64, b: f64, c: f64) -> Option<((f64, f64), (f64, f64))> {
    let mut points = Vec::with_capacity(4);
    if b.abs() >= STANDARD_PRECISION {
        for x in [-10.0, 10.0] {
            let y = -(a * x + c) / b;
            if (-10.0..=10.0).contains(&y) {
                points.push((x, y));
            }
        }
    }
    if a.abs() >= STANDARD_PRECISION {
        for y in [-10.0, 10.0] {
            let x = -(b * y + c) / a;
            if (-10.0..=10.0).contains(&x)
                && !points.iter().any(|point| {
                    (point.0 - x).abs() < STANDARD_PRECISION
                        && (point.1 - y).abs() < STANDARD_PRECISION
                })
            {
                points.push((x, y));
            }
        }
    }
    points.first().copied().zip(points.get(1).copied())
}

#[cfg(test)]
mod tests {
    use super::render;
    use geodesic_core::{Construction, GeoCommand, Label, ProjectiveLine, ProjectivePoint};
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
        assert!(svg.contains("id=\"point_a\""));
        assert!(svg.contains("id=\"axis\""));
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
            snapshot.iter().count(),
            4,
            "hidden objects remain in the model"
        );
        let svg = render(&snapshot);
        assert!(svg.contains("id=\"phase_real\""));
        for hidden in ["complex_line", "uncertain_line", "infinite_line"] {
            assert!(!svg.contains(hidden));
        }
    }

    #[test]
    fn renders_circular_paths_and_omits_complex_circles() {
        let project = geodesic_io::load("(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2) (point_complex C 1 1 0 0 1 0) (circle_center_point circle O A) (circle_center_point hidden O C) (circular_arc small O A B) (circular_arc large O B A) (circular_sector sector O A B))").expect("project");
        let svg = super::render_project(&project).expect("svg");
        assert!(svg.contains("<circle id=\"circle\" cx=\"0\" cy=\"-0\" r=\"2\""));
        assert!(!svg.contains("id=\"hidden\""));
        assert!(svg.contains("id=\"small\" d=\"M 2 -0 A 2 2 0 0 0 0 -2\" fill=\"none\""));
        assert!(svg.contains("id=\"large\" d=\"M 0 -2 A 2 2 0 1 0 2 -0\" fill=\"none\""));
        assert!(svg.contains("id=\"sector\" d=\"M 2 -0 A 2 2 0 0 0 0 -2 L 0 -0 Z\""));
    }

    #[test]
    fn renders_bounded_lines_and_a_vector_head() {
        let project = geodesic_io::load(
            "(geodesic 1 (point point_a 0 0) (point point_b 2 0) (segment segment_ab point_a point_b) (ray ray_ab point_a point_b) (vector vector_ab point_a point_b))",
        )
        .expect("project");
        let svg = super::render_project(&project).expect("svg");
        for id in ["segment_ab", "ray_ab", "vector_ab", "vector_ab_head"] {
            assert!(svg.contains(&format!("id=\"{id}\"")), "missing {id}");
        }
    }

    #[test]
    fn applies_persisted_direct_style_to_svg() {
        let project = geodesic_io::load(
            "(geodesic 3 (point point_a 0 0) (style point_a \"#ff0000\" 4 2 0.5))",
        )
        .expect("project");
        let svg = super::render_project(&project).expect("render");
        let radius = 4.0 / (2.0 * geodesic_io::flandre::BP_PER_SVG_UNIT);
        assert!(
            svg.contains(&format!(
                "r=\"{radius}\" fill=\"#ff0000\" fill-opacity=\"0.5\""
            )),
            "missing point style: {svg}"
        );
    }

    #[test]
    fn applies_style_preset_when_no_direct_override_exists() {
        let project = geodesic_io::load("(geodesic 3 (point point_a 0 0) (style_preset emphasis \"#00ff00\" 6 3 1) (style_use point_a emphasis))").expect("project");
        let svg = super::render_project(&project).expect("render");
        let radius = 6.0 / (2.0 * geodesic_io::flandre::BP_PER_SVG_UNIT);
        assert!(svg.contains(&format!("r=\"{radius}\" fill=\"#00ff00\"")));
    }

    #[test]
    fn renders_latex_captions_as_vector_paths() {
        let project =
            geodesic_io::load("(geodesic 4 (point A 1 2) (caption A \"x^2\"))").expect("project");
        let svg = super::render_project(&project).expect("render");
        assert!(svg.contains("<g id=\"caption-A\""), "{svg}");
        assert!(svg.contains("<path"), "{svg}");
    }

    #[test]
    fn skips_captions_that_cannot_be_typeset() {
        let project = geodesic_io::load("(geodesic 4 (point A 1 2) (caption A \"\\\\frac{\"))")
            .expect("project");
        let svg = super::render_project(&project).expect("render");
        assert!(!svg.contains("caption-A"), "{svg}");
        assert!(svg.ends_with("</svg>"));
    }
}
