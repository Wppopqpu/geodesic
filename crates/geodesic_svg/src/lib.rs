//! Deterministic SVG rendering from immutable geometry snapshots.
#![forbid(unsafe_code)]
use geodesic_core::{
    ConicRenderability, GeometricObject, GeometrySnapshot, ProjectiveLine, Renderability,
    STANDARD_PRECISION, marked_line_span,
};
use geodesic_document::{LinePattern, ObjectStyle, PointShape, Project, flandre, merged_marks};
use geodesic_presentation::{LOGICAL_PIXELS_PER_BP, LabelArea, ViewSpec, axis_labels, grid_step};
use std::fmt::Write;

/// Renders real finite points and real affine lines; non-real objects are omitted.
#[must_use]
pub fn render(snapshot: &GeometrySnapshot) -> String {
    render_with_styles(snapshot, None, &ViewSpec::default())
}

/// Fixed empty margin in logical pixels around exported SVG views.
pub const EXPORT_MARGIN_PIXELS: f64 = 16.0;

/// Renders an evaluated project using its direct object-style overrides.
///
/// # Errors
///
/// Returns evaluation failures from the project's construction.
pub fn render_project(project: &Project) -> Result<String, geodesic_core::EvaluationError> {
    render_project_for_export(project, &ViewSpec::default())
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

/// Expands a base view to include every drawable object and caption text,
/// then adds the fixed export margin.
///
/// The pixel scale is preserved: expanding the viewport never magnifies
/// objects. Circles and circular arcs are excluded from the content extent.
#[must_use]
pub fn export_view(project: &Project, snapshot: &GeometrySnapshot, base: &ViewSpec) -> ViewSpec {
    let mut view = base.clone();
    if let Some((left, right, bottom, top)) = content_bounds(project, snapshot, base) {
        view.center_x = f64::midpoint(left, right);
        view.center_y = f64::midpoint(bottom, top);
        view.half_width = ((right - left) / 2.0).max(view.world_per_pixel);
        view.half_height = ((top - bottom) / 2.0).max(view.world_per_pixel);
    }
    view.padded(EXPORT_MARGIN_PIXELS)
}

/// Renders a project into the shared export viewport derived from `base`.
///
/// # Errors
///
/// Returns evaluation failures from the project's construction.
pub fn render_project_for_export(
    project: &Project,
    base: &ViewSpec,
) -> Result<String, geodesic_core::EvaluationError> {
    let snapshot = project.construction.evaluate()?;
    let view = export_view(project, &snapshot, base);
    Ok(render_with_styles(&snapshot, Some(project), &view))
}

/// World bounds of visible drawable objects and caption text.
///
/// Points, segments, vectors, and polygons are included; unbounded lines and
/// rays, circles and circular arcs, measurements, and hidden objects are not.
fn content_bounds(
    project: &Project,
    snapshot: &GeometrySnapshot,
    base: &ViewSpec,
) -> Option<(f64, f64, f64, f64)> {
    let mut geometry = geodesic_presentation::Bounds2::default();
    for (label, object) in snapshot.iter() {
        if !project.is_visible(label) {
            continue;
        }
        match object {
            GeometricObject::Point(point) => {
                if let Renderability::Renderable(point) = point.renderability() {
                    geometry.include(point.x, point.y);
                }
            }
            GeometricObject::Segment(segment) => {
                geometry.include(segment.start.x, segment.start.y);
                geometry.include(segment.end.x, segment.end.y);
            }
            GeometricObject::Vector(vector) => {
                geometry.include(vector.start.x, vector.start.y);
                geometry.include(vector.end.x, vector.end.y);
            }
            GeometricObject::FilledPolygon(polygon) => {
                for vertex in polygon.vertices() {
                    geometry.include(vertex.x, vertex.y);
                }
            }
            GeometricObject::Line(_)
            | GeometricObject::Ray(_)
            | GeometricObject::Conic(_)
            | GeometricObject::CircularArc(_)
            | GeometricObject::CircularSector(_)
            | GeometricObject::Measurement(_) => {}
        }
    }
    let geometry = geometry.tuple();
    if project.captions.is_empty() {
        return geometry;
    }
    let Ok(font) = latex_rust::MathFont::from_bytes(geodesic_presentation::TEX_GYRE_DEJAVU_MATH)
    else {
        return geometry;
    };
    let mut view = base.clone();
    let mut extent = geometry;
    // Caption anchors of unmarked lines depend on the viewport, so refit until
    // the union stops moving.
    for _ in 0..2 {
        let mut pass = geodesic_presentation::Bounds2::default();
        if let Some(geometry) = geometry {
            pass.include_box(geometry);
        }
        for placed in placed_captions(project, snapshot, &view, &font) {
            pass.include_box((placed.ink.0, placed.ink.2, -placed.ink.3, -placed.ink.1));
        }
        let Some(next) = pass.tuple() else {
            break;
        };
        if extent == Some(next) {
            break;
        }
        extent = Some(next);
        view.center_x = f64::midpoint(next.0, next.1);
        view.center_y = f64::midpoint(next.2, next.3);
        view.half_width = ((next.1 - next.0) / 2.0).max(view.world_per_pixel);
        view.half_height = ((next.3 - next.2) / 2.0).max(view.world_per_pixel);
    }
    extent
}

/// Ink metrics of one typeset caption in PostScript points.
struct CaptionMetrics {
    width: f64,
    height: f64,
    /// Ink top relative to the text layout origin, positive downward.
    top: f64,
}

/// One caption after automatic direction placement.
struct PlacedCaption {
    label: geodesic_core::Label,
    caption: String,
    /// Text layout origin in SVG coordinates (y down, world units).
    origin: (f64, f64),
    /// Ink box `(min_x, min_y, max_x, max_y)` in SVG coordinates.
    ink: (f64, f64, f64, f64),
}

fn caption_metrics(caption: &str, font: &latex_rust::MathFont) -> Option<CaptionMetrics> {
    let options = latex_rust::SvgOptions {
        font_size_pt: latex_rust::Dim::from_i64(geodesic_presentation::CAPTION_FONT_SIZE_PT),
        color: latex_rust::Color::rgb(0, 0, 0),
        display: false,
    };
    let tree = latex_rust::layout_with_em_size_pt(
        &latex_rust::parse(caption).ok()?,
        font,
        latex_rust::MathStyle::Text,
        &options.font_size_pt,
    )
    .ok()?;
    let image = latex_rust::render_svg_with_metrics(&tree, font, &options).ok()?;
    let em = dim_to_f64(&options.font_size_pt)?;
    Some(CaptionMetrics {
        width: dim_to_f64(&image.width_pt)?,
        height: dim_to_f64(&image.height_pt)?,
        top: dim_to_f64(&tree.height)? * em - dim_to_f64(&image.baseline_pt)?,
    })
}

/// Places every visible caption with the shared MRV algorithm.
///
/// Coordinates are SVG-style: y down, world units. [`caption_anchor`] returns
/// a y-up world anchor, so it is negated here.
fn placed_captions(
    project: &Project,
    snapshot: &GeometrySnapshot,
    view: &ViewSpec,
    font: &latex_rust::MathFont,
) -> Vec<PlacedCaption> {
    let world_per_pixel = view.world_per_pixel;
    let obstacles: Vec<(f64, f64)> = snapshot
        .iter()
        .filter_map(|(label, object)| {
            if !project.is_visible(label) {
                return None;
            }
            let GeometricObject::Point(point) = object else {
                return None;
            };
            let Renderability::Renderable(point) = point.renderability() else {
                return None;
            };
            Some((point.x, -point.y))
        })
        .collect();
    let mut entries = Vec::new();
    for (label, caption) in &project.captions {
        if !project.is_visible(label) {
            continue;
        }
        let Some(object) = snapshot.object(label) else {
            continue;
        };
        let Some(anchor) = caption_anchor(&object, view) else {
            continue;
        };
        let Some(metrics) = caption_metrics(caption, font) else {
            continue;
        };
        entries.push((
            label.clone(),
            caption.clone(),
            (anchor.0, -anchor.1),
            metrics,
        ));
    }
    let candidates: Vec<geodesic_presentation::LabelCandidate> = entries
        .iter()
        .map(
            |(_, _, anchor, metrics)| geodesic_presentation::LabelCandidate {
                anchor: *anchor,
                size: (
                    metrics.width * world_per_pixel,
                    metrics.height * world_per_pixel,
                ),
            },
        )
        .collect();
    let gap = 4.0 * world_per_pixel;
    let directions = geodesic_presentation::place_labels(&candidates, &obstacles, gap);
    entries
        .into_iter()
        .zip(directions)
        .map(|((label, caption, anchor, metrics), direction)| {
            let size = (
                metrics.width * world_per_pixel,
                metrics.height * world_per_pixel,
            );
            let (x, y) = direction.corner(size, gap);
            let ink_min = (anchor.0 + x, anchor.1 + y);
            PlacedCaption {
                label,
                caption,
                origin: (ink_min.0, ink_min.1 - metrics.top * world_per_pixel),
                ink: (ink_min.0, ink_min.1, ink_min.0 + size.0, ink_min.1 + size.1),
            }
        })
        .collect()
}

/// Converts a TeX dimension to an ordinary number through its decimal form.
fn dim_to_f64(dimension: &latex_rust::Dim) -> Option<f64> {
    dimension.to_dec_string().parse().ok()
}

/// Whether a document hides an object from the export.
fn is_hidden(project: Option<&Project>, label: &geodesic_core::Label) -> bool {
    project.is_some_and(|project| !project.is_visible(label))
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
        if is_hidden(project, label) {
            continue;
        }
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
        if is_hidden(project, label) {
            continue;
        }
        match object {
            GeometricObject::Line(line) => {
                write_line(&mut svg, snapshot, label, *line, project, view);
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
        if is_hidden(project, label) {
            continue;
        }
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
    let Ok(font) = latex_rust::MathFont::from_bytes(geodesic_presentation::TEX_GYRE_DEJAVU_MATH)
    else {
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
    snapshot: &GeometrySnapshot,
    label: &geodesic_core::Label,
    line: ProjectiveLine,
    project: Option<&Project>,
    view: &ViewSpec,
) {
    let Some(((x1, y1), (x2, y2))) = rendered_line(snapshot, label, line, project, view) else {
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

/// Computes the drawn extent of an infinite line.
///
/// A line without marks spans the viewport. Once any mark exists, only
/// extent-participating marks determine the span, which is extended by a fixed
/// printed length; a line whose marks are all ignored or hidden is omitted.
fn rendered_line(
    snapshot: &GeometrySnapshot,
    label: &geodesic_core::Label,
    line: ProjectiveLine,
    project: Option<&Project>,
    view: &ViewSpec,
) -> Option<((f64, f64), (f64, f64))> {
    let Renderability::Renderable(affine) = line.renderability() else {
        return None;
    };
    let Some(project) = project else {
        return clipped_line(affine.a, affine.b, affine.c, view);
    };
    let mut has_mark = false;
    let mut marked_points = Vec::new();
    for (key, origin) in merged_marks(project) {
        if &key.track != label || !project.is_visible(&key.point) {
            continue;
        }
        has_mark = true;
        if !origin.participates_in_extent() {
            continue;
        }
        if let Some(GeometricObject::Point(point)) = snapshot.object(&key.point) {
            marked_points.push(point);
        }
    }
    if !has_mark {
        // A project line is drawn only through its marks; the canvas reveals
        // the hidden extent on approach, but an export has no cursor.
        return None;
    }
    let extension = view.points_to_world(3.0 * flandre::ORDINARY_POINT_DIAMETER_BP);
    let (start, end) = marked_line_span(line, marked_points, extension)?;
    geodesic_presentation::clip_segment((start.x, start.y), (end.x, end.y), view.bounds())
}

/// Embeds each LaTeX caption as vector paths at its automatically chosen
/// direction.
///
/// Captions that cannot be laid out are skipped rather than failing the whole
/// export.
fn write_captions(svg: &mut String, project: &Project, view: &ViewSpec) {
    if project.captions.is_empty() {
        return;
    }
    let Ok(font) = latex_rust::MathFont::from_bytes(geodesic_presentation::TEX_GYRE_DEJAVU_MATH)
    else {
        return;
    };
    let Ok(snapshot) = project.construction.evaluate() else {
        return;
    };
    for placed in placed_captions(project, &snapshot, view, &font) {
        let color = caption_color(project, &placed.label, view);
        let id = format!("caption-{}", placed.label);
        write_math_at(
            svg,
            Some(&id),
            &placed.caption,
            placed.origin.0,
            placed.origin.1,
            geodesic_presentation::CAPTION_FONT_SIZE_PT,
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
        || geodesic_document::effective_style(project, label).color,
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
        geodesic_document::effective_style(project, label)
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
        let project = geodesic_document::Project::default();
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

    fn line_attributes(svg: &str, id: &str) -> (f64, f64, f64, f64) {
        let element = svg
            .split(&format!("id=\"{id}\""))
            .nth(1)
            .expect("line element");
        let attribute = |name: &str| -> f64 {
            element
                .split(&format!("{name}=\""))
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .and_then(|value| value.parse().ok())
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
            * f64::from(super::LOGICAL_PIXELS_PER_BP)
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
        let project = geodesic_io::load("(geodesic 5 (point P 2 0) (line l 0 1 0) (mark l P))")
            .expect("project");
        let svg = super::render_project(&project).expect("svg");
        let (x1, _, x2, _) = line_attributes(&svg, "l");
        let extension = line_extension();
        assert!((f64::min(x1, x2) - (2.0 - extension)).abs() < 1e-9, "{svg}");
        assert!((f64::max(x1, x2) - (2.0 + extension)).abs() < 1e-9, "{svg}");
    }

    #[test]
    fn ignored_only_marks_hide_the_line() {
        let project =
            geodesic_io::load("(geodesic 5 (point P 2 0) (line l 0 1 0) (mark l P ignored))")
                .expect("project");
        let svg = super::render_project(&project).expect("svg");
        assert!(!svg.contains("id=\"l\""), "{svg}");
    }

    #[test]
    fn unmarked_line_is_omitted_from_a_project() {
        let project = geodesic_io::load("(geodesic 5 (line l 0 1 0))").expect("project");
        let svg = super::render_project(&project).expect("svg");
        assert!(!svg.contains("id=\"l\""), "{svg}");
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
            "(geodesic 6 (point A 0 0) (point B 1 0) (circle_center_point c A B) (line l 0 1 0) (caption B \"ghost\") (hide l) (hide B) (hide c))",
        )
        .expect("project");
        let svg = super::render_project(&project).expect("svg");
        assert!(!svg.contains("id=\"l\""), "{svg}");
        assert!(!svg.contains("id=\"B\""), "{svg}");
        assert!(!svg.contains("id=\"c\""), "{svg}");
        assert!(!svg.contains("caption-B"), "{svg}");
        assert!(svg.contains("id=\"A\""), "{svg}");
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
            view.half_width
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
            geodesic_io::load("(geodesic 6 (point A 0 0) (caption A \"x\"))").expect("project");
        let captioned_snapshot = captioned.construction.evaluate().expect("snapshot");
        let with_text = super::export_view(&captioned, &captioned_snapshot, &base);
        assert!(
            with_text.half_height > without_text.half_height,
            "{} vs {}",
            with_text.half_height,
            without_text.half_height
        );
    }
}
