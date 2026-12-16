//! Deterministic SVG rendering from immutable geometry snapshots.
#![forbid(unsafe_code)]
use geodesic_core::{
    ConicRenderability, GeometricObject, GeometrySnapshot, Renderability, STANDARD_PRECISION,
};
use geodesic_io::{LinePattern, ObjectStyle, PointShape, Project, flandre};
use std::fmt::Write;

/// Logical pixels per PostScript point at the conventional 96 dpi.
///
/// Styles persist physical lengths in points; both renderers convert them to
/// logical pixels before applying their own pixel scale.
pub const LOGICAL_PIXELS_PER_BP: f32 = 4.0 / 3.0;

/// The viewport an SVG export mirrors.
///
/// The default matches the application's default camera: a 20 by 20
/// world-unit view centered at the origin with 0.02 world units per logical
/// pixel. Lengths that are constant on screen (line widths, point radii,
/// dashes, caption text) are converted through [`Self::world_per_pixel`].
#[derive(Clone, Debug, PartialEq)]
pub struct ViewSpec {
    /// World x of the viewport center.
    pub center_x: f64,
    /// World y of the viewport center.
    pub center_y: f64,
    /// Half the viewport width in world units.
    pub half_width: f64,
    /// Half the viewport height in world units.
    pub half_height: f64,
    /// World units per logical screen pixel.
    pub world_per_pixel: f64,
    /// Canvas chrome to mirror, or `None` for geometry only.
    pub chrome: Option<CanvasChrome>,
}

impl Default for ViewSpec {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_y: 0.0,
            half_width: 10.0,
            half_height: 10.0,
            world_per_pixel: 0.02,
            chrome: None,
        }
    }
}

impl ViewSpec {
    /// Visible world bounds as `(left, right, bottom, top)`.
    fn bounds(&self) -> (f64, f64, f64, f64) {
        (
            self.center_x - self.half_width,
            self.center_x + self.half_width,
            self.center_y - self.half_height,
            self.center_y + self.half_height,
        )
    }

    /// Converts logical screen pixels to world units.
    #[must_use]
    pub fn pixels_to_world(&self, pixels: f64) -> f64 {
        pixels * self.world_per_pixel
    }

    /// Converts PostScript points to world units at the canvas pixel scale.
    #[must_use]
    pub fn points_to_world(&self, points: f64) -> f64 {
        points * f64::from(LOGICAL_PIXELS_PER_BP) * self.world_per_pixel
    }
}

/// On-screen canvas colors mirrored by an SVG export.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasChrome {
    /// Canvas background as `#RRGGBB`.
    pub background: String,
    /// Grid line color as `#RRGGBB`.
    pub grid: String,
    /// Axis line color as `#RRGGBB`.
    pub axes: String,
    /// Color for captions and axis tick labels as `#RRGGBB`.
    pub text_color: String,
}

/// World-unit grid spacing for a canvas scale, targeting about 50 pixels.
#[must_use]
pub fn grid_step(scale: f32) -> f32 {
    nice_step((50.0 * scale).max(f32::MIN_POSITIVE))
}

/// Rounds a minimum spacing up to 1, 2, or 5 times a power of ten.
#[must_use]
pub fn nice_step(minimum: f32) -> f32 {
    let exponent = minimum.log10().floor();
    let magnitude = 10.0_f32.powf(exponent);
    let normalized = minimum / magnitude;
    let multiplier = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    multiplier * magnitude
}

/// A pixel rectangle for axis-label placement, with the origin at the
/// viewport's top-left and y pointing down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelArea {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

/// One axis tick label with its top-left pixel position.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisLabel {
    pub text: String,
    pub x: f64,
    pub y: f64,
}

/// Formats an axis coordinate with the precision implied by `step`.
#[must_use]
pub fn format_coordinate(value: f32, step: f32) -> String {
    let value = if value.abs() < step * 1e-4 {
        0.0
    } else {
        value
    };
    if value.abs() >= 1e6 || (value != 0.0 && value.abs() < 1e-4) {
        return scientific_coordinate(value);
    }
    let decimals = if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else if step >= 0.01 {
        2
    } else if step >= 0.001 {
        3
    } else if step >= 0.0001 {
        4
    } else if step >= 0.00001 {
        5
    } else {
        6
    };
    let fixed = format!("{value:.decimals$}");
    if decimals == 0 {
        fixed
    } else {
        fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn scientific_coordinate(value: f32) -> String {
    let formatted = format!("{value:.3e}");
    let Some((mantissa, exponent)) = formatted.split_once('e') else {
        return formatted;
    };
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    let exponent = exponent.parse::<i32>().unwrap_or_default();
    format!("{mantissa}e{exponent}")
}

/// Computes the axis tick labels for a view, matching the canvas overlay.
///
/// `area` is the pixel rectangle the labels are kept inside; the SVG export
/// uses the whole viewport and the desktop canvas uses its central panel.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Tick indices are small counters and the view is a canvas-scale f32."
)]
#[must_use]
pub fn axis_labels(view: &ViewSpec, area: LabelArea) -> Vec<AxisLabel> {
    let scale = view.world_per_pixel as f32;
    let window_width = (view.half_width * 2.0 / view.world_per_pixel) as f32;
    let window_height = (view.half_height * 2.0 / view.world_per_pixel) as f32;
    let (left, right, bottom, top) = view.bounds();
    let (left, right, bottom, top) = (left as f32, right as f32, bottom as f32, top as f32);
    let grid = grid_step(scale);
    let step = nice_step((70.0 * scale).max(grid));
    let first_x = (left / step).ceil() * step;
    let first_y = (bottom / step).ceil() * step;
    let x_axis_y = window_height / 2.0 + view.center_y as f32 / scale;
    let y_axis_x = window_width / 2.0 - view.center_x as f32 / scale;
    let margin = 16.0;
    let mut labels = Vec::new();
    let x_label_y = if f64::from(x_axis_y) < area.top {
        area.top + 2.0
    } else if f64::from(x_axis_y) > area.bottom {
        area.bottom - 16.0
    } else {
        f64::from(x_axis_y) + 3.0
    };
    for index in 0..=((right - first_x) / step).floor().max(0.0) as usize {
        let value = first_x + index as f32 * step;
        if value.abs() < grid * 0.5 {
            continue;
        }
        let screen_x = window_width / 2.0 + (value - view.center_x as f32) / scale;
        if !(area.left + margin..=area.right - margin).contains(&f64::from(screen_x)) {
            continue;
        }
        labels.push(AxisLabel {
            text: format_coordinate(value, step),
            x: f64::from(screen_x + 3.0),
            y: x_label_y,
        });
    }
    let y_label_x = if f64::from(y_axis_x) < area.left {
        area.left + 2.0
    } else if f64::from(y_axis_x) > area.right {
        area.right - 50.0
    } else {
        f64::from(y_axis_x) + 3.0
    };
    for index in 0..=((top - first_y) / step).floor().max(0.0) as usize {
        let value = first_y + index as f32 * step;
        if value.abs() < grid * 0.5 {
            continue;
        }
        let screen_y = window_height / 2.0 - (value - view.center_y as f32) / scale;
        if !(area.top + margin..=area.bottom - margin).contains(&f64::from(screen_y)) {
            continue;
        }
        labels.push(AxisLabel {
            text: format_coordinate(value, step),
            x: y_label_x,
            y: f64::from(screen_y - 8.0),
        });
    }
    labels
}

/// Renders real finite points and real affine lines; non-real objects are omitted.
#[must_use]
pub fn render(snapshot: &GeometrySnapshot) -> String {
    render_with_styles(snapshot, None, &ViewSpec::default())
}

/// Renders an evaluated project using its direct object-style overrides.
///
/// # Errors
///
/// Returns evaluation failures from the project's construction.
pub fn render_project(project: &Project) -> Result<String, geodesic_core::EvaluationError> {
    render_project_in_view(project, &ViewSpec::default())
}

/// Renders an evaluated project as seen through `view`.
///
/// # Errors
///
/// Returns evaluation failures from the project's construction.
pub fn render_project_in_view(
    project: &Project,
    view: &ViewSpec,
) -> Result<String, geodesic_core::EvaluationError> {
    let snapshot = project.construction.evaluate()?;
    Ok(render_with_styles(&snapshot, Some(project), view))
}

#[allow(
    clippy::too_many_lines,
    reason = "One painter order keeps fills, strokes, markers, and captions explicit."
)]
fn render_with_styles(
    snapshot: &GeometrySnapshot,
    project: Option<&Project>,
    view: &ViewSpec,
) -> String {
    let (left, right, bottom, top) = view.bounds();
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\">",
        left,
        -top,
        right - left,
        top - bottom
    );
    if let Some(chrome) = &view.chrome {
        let _ = write!(
            svg,
            "<rect x=\"{left}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" />",
            -top,
            right - left,
            top - bottom,
            chrome.background
        );
        write_grid_and_axes(&mut svg, view);
        write_axis_labels(&mut svg, view);
    }
    // Painter order matches the canvas: polygon fills, then strokes, then points.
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
    }
    for (label, object) in snapshot.iter() {
        match object {
            GeometricObject::Line(line) => {
                write_line(&mut svg, label, *line, project, view);
            }
            GeometricObject::Segment(segment) => {
                write_bounded_line(&mut svg, label, segment.start, segment.end, project, view);
            }
            GeometricObject::Ray(ray) => {
                if let Some(end) = clipped_ray_endpoint(ray.origin, ray.through, view) {
                    write_bounded_line(&mut svg, label, ray.origin, end, project, view);
                }
            }
            GeometricObject::Vector(vector) => {
                write_bounded_line(&mut svg, label, vector.start, vector.end, project, view);
                write_vector_head(&mut svg, label, vector.start, vector.end, project, view);
            }
            GeometricObject::Conic(conic) => {
                write_conic(&mut svg, label, conic, project, view);
            }
            GeometricObject::CircularArc(arc) => {
                write_arc(
                    &mut svg, label, arc.center, arc.start, arc.end, false, project, view,
                );
            }
            GeometricObject::CircularSector(sector) => {
                write_arc(
                    &mut svg,
                    label,
                    sector.center,
                    sector.start,
                    sector.end,
                    true,
                    project,
                    view,
                );
            }
            GeometricObject::Point(_)
            | GeometricObject::FilledPolygon(_)
            | GeometricObject::Measurement(_) => {}
        }
    }
    for (label, object) in snapshot.iter() {
        if let GeometricObject::Point(point) = object
            && let Renderability::Renderable(point) = point.renderability()
        {
            let style = style_for(project, label);
            write_point(&mut svg, label, point.x, -point.y, &style, view);
        }
    }
    if let Some(project) = project {
        write_captions(&mut svg, project, view);
    }
    svg.push_str("</svg>");
    svg
}

/// Draws the background grid and axes at the on-screen spacing.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Grid indices are small integers and the pixel scale is a canvas f32."
)]
fn write_grid_and_axes(svg: &mut String, view: &ViewSpec) {
    let Some(chrome) = &view.chrome else {
        return;
    };
    let (left, right, bottom, top) = view.bounds();
    let step = f64::from(grid_step(view.world_per_pixel as f32));
    let stroke = view.pixels_to_world(1.0);
    if step > 0.0 {
        for index in (left / step).ceil() as i64..=(right / step).floor() as i64 {
            let x = index as f64 * step;
            let _ = write!(
                svg,
                "<line x1=\"{x}\" y1=\"{}\" x2=\"{x}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{stroke}\" />",
                -top, -bottom, chrome.grid
            );
        }
        for index in (bottom / step).ceil() as i64..=(top / step).floor() as i64 {
            let y = index as f64 * step;
            let _ = write!(
                svg,
                "<line x1=\"{left}\" y1=\"{}\" x2=\"{right}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{stroke}\" />",
                -y, -y, chrome.grid
            );
        }
    }
    if bottom <= 0.0 && top >= 0.0 {
        let _ = write!(
            svg,
            "<line x1=\"{left}\" y1=\"0\" x2=\"{right}\" y2=\"0\" stroke=\"{}\" stroke-width=\"{stroke}\" />",
            chrome.axes
        );
    }
    if left <= 0.0 && right >= 0.0 {
        let _ = write!(
            svg,
            "<line x1=\"0\" y1=\"{}\" x2=\"0\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{stroke}\" />",
            -top, -bottom, chrome.axes
        );
    }
}

/// Draws axis tick labels at the canvas positions.
fn write_axis_labels(svg: &mut String, view: &ViewSpec) {
    let Some(chrome) = &view.chrome else {
        return;
    };
    let Ok(font) = latex_rust::MathFont::from_bytes(geodesic_io::TEX_GYRE_DEJAVU_MATH) else {
        return;
    };
    let area = LabelArea {
        left: 0.0,
        right: view.half_width * 2.0 / view.world_per_pixel,
        top: 0.0,
        bottom: view.half_height * 2.0 / view.world_per_pixel,
    };
    let color = parse_hex(&chrome.text_color);
    for label in axis_labels(view, area) {
        write_math_at(
            svg,
            None,
            &label.text,
            label.x,
            label.y,
            11,
            color,
            &font,
            view.world_per_pixel,
        );
    }
}

fn write_conic(
    svg: &mut String,
    label: &geodesic_core::Label,
    conic: &geodesic_core::ComplexProjectiveConic,
    project: Option<&Project>,
    view: &ViewSpec,
) {
    let ConicRenderability::Renderable(circle) = conic.circle_renderability() else {
        return;
    };
    let style = style_for(project, label);
    let _ = write!(
        svg,
        "<circle id=\"{label}\" cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\"{} />",
        circle.center.x,
        -circle.center.y,
        circle.radius,
        style.color,
        line_width(&style, view),
        style.opacity,
        dash_attributes(&style, view)
    );
}

fn write_line(
    svg: &mut String,
    label: &geodesic_core::Label,
    line: geodesic_core::ProjectiveLine,
    project: Option<&Project>,
    view: &ViewSpec,
) {
    let Renderability::Renderable(line) = line.renderability() else {
        return;
    };
    let Some(((x1, y1), (x2, y2))) = clipped_line(line.a, line.b, line.c, view) else {
        return;
    };
    let style = style_for(project, label);
    let _ = write!(
        svg,
        "<line id=\"{label}\" x1=\"{x1}\" y1=\"{}\" x2=\"{x2}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\"{} />",
        -y1,
        -y2,
        style.color,
        line_width(&style, view),
        style.opacity,
        dash_attributes(&style, view)
    );
}

/// Embeds each LaTeX caption as vector paths at its object's anchor.
///
/// Captions that cannot be laid out are skipped rather than failing the whole
/// export.
fn write_captions(svg: &mut String, project: &Project, view: &ViewSpec) {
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
            .and_then(|object| caption_anchor(&object, view))
        else {
            continue;
        };
        let color = caption_color(project, label, view);
        let id = format!("caption-{label}");
        write_math_at(
            svg,
            Some(&id),
            caption,
            anchor.0,
            -(anchor.1 + view.pixels_to_world(12.0)),
            13,
            color,
            &font,
            view.world_per_pixel,
        );
    }
}

/// Embeds typeset math at a pixel position, scaled to world units.
#[allow(
    clippy::too_many_arguments,
    reason = "The caller names the formula, its position, color, face, and scale."
)]
fn write_math_at(
    svg: &mut String,
    id: Option<&str>,
    latex: &str,
    x: f64,
    y: f64,
    font_size_pt: i64,
    color: latex_rust::Color,
    font: &latex_rust::MathFont,
    world_per_pixel: f64,
) {
    let options = latex_rust::SvgOptions {
        font_size_pt: latex_rust::Dim::from_i64(font_size_pt),
        color,
        display: false,
    };
    let Ok(document) = latex_rust::latex_to_svg(latex, font, &options) else {
        return;
    };
    let Some(body) = svg_group_body(&document) else {
        return;
    };
    let id = id.map_or_else(String::new, |id| format!(" id=\"{id}\""));
    let _ = write!(
        svg,
        "<g{id} transform=\"translate({x} {y}) scale({world_per_pixel})\">{body}</g>"
    );
}

/// Extracts the drawable body from a self-contained math SVG document.
fn svg_group_body(document: &str) -> Option<&str> {
    let group = document.find("<g ")?;
    let start = group + document[group..].find('>')? + 1;
    let end = document.rfind("</g>")?;
    (end > start).then(|| &document[start..end])
}

fn caption_color(
    project: &Project,
    label: &geodesic_core::Label,
    view: &ViewSpec,
) -> latex_rust::Color {
    let hex = view.chrome.as_ref().map_or_else(
        || geodesic_io::effective_style(project, label).color,
        |chrome| chrome.text_color.clone(),
    );
    parse_hex(&hex)
}

fn parse_hex(hex: &str) -> latex_rust::Color {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    let component =
        |start: usize| u8::from_str_radix(&digits[start..start + 2], 16).unwrap_or_default();
    latex_rust::Color::rgb(component(0), component(2), component(4))
}

/// A real affine anchor for an object's caption, or `None` when it has none.
///
/// This mirrors the canvas anchor: the mean of the object's visible sample
/// points, except that a conic is anchored at its rightmost point.
#[allow(
    clippy::cast_precision_loss,
    reason = "Sample counts are tiny compared with f64's exact integer range."
)]
fn caption_anchor(object: &GeometricObject, view: &ViewSpec) -> Option<(f64, f64)> {
    if let GeometricObject::Conic(conic) = object {
        let ConicRenderability::Renderable(circle) = conic.circle_renderability() else {
            return None;
        };
        return Some((circle.center.x + circle.radius, circle.center.y));
    }
    let samples = sample_points(object, view)?;
    if samples.is_empty() {
        return None;
    }
    let count = samples.len() as f64;
    Some((
        samples.iter().map(|point| point.0).sum::<f64>() / count,
        samples.iter().map(|point| point.1).sum::<f64>() / count,
    ))
}

#[allow(
    clippy::match_same_arms,
    reason = "Arc and sector carry different types but sample the same three points."
)]
fn sample_points(object: &GeometricObject, view: &ViewSpec) -> Option<Vec<(f64, f64)>> {
    let point = |point: geodesic_core::RealAffinePoint| (point.x, point.y);
    let arc_samples = |center: geodesic_core::RealAffinePoint,
                       start: geodesic_core::RealAffinePoint,
                       end: geodesic_core::RealAffinePoint| {
        Some(vec![point(center), point(start), point(end)])
    };
    match object {
        GeometricObject::Point(point_object) => {
            let Renderability::Renderable(point_object) = point_object.renderability() else {
                return None;
            };
            Some(vec![point(point_object)])
        }
        GeometricObject::Line(line) => {
            let Renderability::Renderable(line) = line.renderability() else {
                return None;
            };
            let ((x1, y1), (x2, y2)) = clipped_line(line.a, line.b, line.c, view)?;
            Some(vec![(x1, y1), (x2, y2)])
        }
        GeometricObject::Segment(segment) => Some(vec![point(segment.start), point(segment.end)]),
        GeometricObject::Ray(ray) => {
            let end = clipped_ray_endpoint(ray.origin, ray.through, view)?;
            Some(vec![point(ray.origin), point(end)])
        }
        GeometricObject::Vector(vector) => Some(vec![point(vector.start), point(vector.end)]),
        GeometricObject::Conic(_) => None,
        GeometricObject::CircularArc(arc) => arc_samples(arc.center, arc.start, arc.end),
        GeometricObject::CircularSector(sector) => {
            arc_samples(sector.center, sector.start, sector.end)
        }
        GeometricObject::FilledPolygon(polygon) => Some(
            polygon
                .vertices()
                .iter()
                .map(|vertex| (vertex.x, vertex.y))
                .collect(),
        ),
        GeometricObject::Measurement(_) => None,
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "One geometric path with its style source and view context."
)]
fn write_arc(
    svg: &mut String,
    label: &geodesic_core::Label,
    center: geodesic_core::RealAffinePoint,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    filled: bool,
    project: Option<&Project>,
    view: &ViewSpec,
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
        line_width(&style, view),
        style.opacity,
        dash_attributes(&style, view)
    );
}

fn style_for(project: Option<&Project>, label: &geodesic_core::Label) -> ObjectStyle {
    project.map_or_else(ObjectStyle::default, |project| {
        geodesic_io::effective_style(project, label)
    })
}

fn point_radius(style: &ObjectStyle, view: &ViewSpec) -> f64 {
    let pixels = (f64::from(LOGICAL_PIXELS_PER_BP) * style.point_diameter / 2.0).clamp(1.0, 9.0);
    view.pixels_to_world(pixels)
}

fn line_width(style: &ObjectStyle, view: &ViewSpec) -> f64 {
    view.points_to_world(style.line_width)
}

fn write_bounded_line(
    svg: &mut String,
    label: &geodesic_core::Label,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    project: Option<&Project>,
    view: &ViewSpec,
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
        line_width(&style, view),
        style.opacity,
        dash_attributes(&style, view)
    );
}

fn dash_attributes(style: &ObjectStyle, view: &ViewSpec) -> String {
    match style.line_pattern {
        LinePattern::Solid => String::new(),
        LinePattern::Dashed => format!(
            " stroke-dasharray=\"{} {}\"",
            view.points_to_world(flandre::DASHED_BP.0),
            view.points_to_world(flandre::DASHED_BP.1)
        ),
        LinePattern::Dotted => format!(
            " stroke-dasharray=\"0 {}\" stroke-linecap=\"round\"",
            view.points_to_world(flandre::DOTTED_BP.1)
        ),
    }
}

fn write_point(
    svg: &mut String,
    label: &geodesic_core::Label,
    x: f64,
    y: f64,
    style: &ObjectStyle,
    view: &ViewSpec,
) {
    let radius = point_radius(style, view);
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
    view: &ViewSpec,
) {
    let length = start.distance_to(end);
    if length <= STANDARD_PRECISION {
        return;
    }
    let style = style_for(project, label);
    // Same screen-space head as the canvas: a fixed 12 px plus twice the
    // stroke width, clamped to half the vector.
    let width_pixels = f64::from(LOGICAL_PIXELS_PER_BP) * style.line_width;
    let head =
        (12.0 + 2.0 * width_pixels).min(length / view.world_per_pixel / 2.0) * view.world_per_pixel;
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
    view: &ViewSpec,
) -> Option<geodesic_core::RealAffinePoint> {
    let (left, right, bottom, top) = view.bounds();
    let dx = through.x - origin.x;
    let dy = through.y - origin.y;
    let mut parameters = Vec::with_capacity(4);
    if dx.abs() >= STANDARD_PRECISION {
        parameters.extend([left, right].into_iter().filter_map(|x| {
            let parameter = (x - origin.x) / dx;
            let y = origin.y + parameter * dy;
            (parameter >= 0.0 && (bottom..=top).contains(&y)).then_some(parameter)
        }));
    }
    if dy.abs() >= STANDARD_PRECISION {
        parameters.extend([bottom, top].into_iter().filter_map(|y| {
            let parameter = (y - origin.y) / dy;
            let x = origin.x + parameter * dx;
            (parameter >= 0.0 && (left..=right).contains(&x)).then_some(parameter)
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

fn clipped_line(a: f64, b: f64, c: f64, view: &ViewSpec) -> Option<((f64, f64), (f64, f64))> {
    let (left, right, bottom, top) = view.bounds();
    let mut points = Vec::with_capacity(4);
    if b.abs() >= STANDARD_PRECISION {
        for x in [left, right] {
            let y = -(a * x + c) / b;
            if (bottom..=top).contains(&y) {
                points.push((x, y));
            }
        }
    }
    if a.abs() >= STANDARD_PRECISION {
        for y in [bottom, top] {
            let x = -(b * y + c) / a;
            if (left..=right).contains(&x)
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
    use super::{ViewSpec, render, render_project_in_view};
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
        let view = ViewSpec::default();
        let radius = (4.0 * f64::from(super::LOGICAL_PIXELS_PER_BP) / 2.0).clamp(1.0, 9.0)
            * view.world_per_pixel;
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
        let view = ViewSpec::default();
        let radius = (6.0 * f64::from(super::LOGICAL_PIXELS_PER_BP) / 2.0).clamp(1.0, 9.0)
            * view.world_per_pixel;
        assert!(svg.contains(&format!("r=\"{radius}\" fill=\"#00ff00\"")));
    }

    #[test]
    fn view_box_tracks_the_view() {
        let project = geodesic_io::Project::default();
        let view = ViewSpec {
            center_x: 1.0,
            center_y: 2.0,
            half_width: 3.0,
            half_height: 4.0,
            ..ViewSpec::default()
        };
        let svg = render_project_in_view(&project, &view).expect("svg");
        assert!(svg.contains("viewBox=\"-2 -6 6 8\""), "{svg}");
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
            svg.split("id=\"s\"")
                .nth(1)
                .and_then(|rest| rest.split("stroke-width=\"").nth(1))
                .and_then(|rest| rest.split('"').next())
                .and_then(|value| value.parse::<f64>().ok())
                .expect("stroke width")
        };
        assert!((width(&far) - 2.0 * width(&near)).abs() < 1e-9);
    }

    #[test]
    fn chrome_is_only_drawn_when_requested() {
        let project = geodesic_io::Project::default();
        let plain = render_project_in_view(&project, &ViewSpec::default()).expect("plain");
        assert!(!plain.contains("<rect"));
        let themed = render_project_in_view(
            &project,
            &ViewSpec {
                chrome: Some(super::CanvasChrome {
                    background: "#f7f7fa".to_owned(),
                    grid: "#e0e0e6".to_owned(),
                    axes: "#595966".to_owned(),
                    text_color: "#55555f".to_owned(),
                }),
                ..ViewSpec::default()
            },
        )
        .expect("themed");
        assert!(themed.contains("fill=\"#f7f7fa\""));
        assert!(themed.contains("stroke=\"#e0e0e6\""));
        assert!(themed.contains("stroke=\"#595966\""));
        assert!(themed.contains("<g transform="), "axis labels are typeset");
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
