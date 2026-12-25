//! Deterministic SVG rendering from immutable geometry snapshots.
#![forbid(unsafe_code)]
use geodesic_core::{
    AffineConic, AffineView, ConicRenderability, GeometricObject, GeometrySnapshot, ProjectiveLine,
    Renderability, STANDARD_PRECISION, marked_line_span,
};
use geodesic_document::{LinePattern, ObjectStyle, PointShape, Project, flandre, merged_marks};
use geodesic_presentation::{LOGICAL_PIXELS_PER_BP, LabelArea, ViewSpec, axis_labels, grid_step};
use std::fmt::Write;

mod caption;
#[cfg(feature = "png")]
mod raster;

pub use caption::{CaptionPlacement, caption_placements};
#[cfg(feature = "png")]
pub use raster::{
    PngError, render_png, render_png_with_fonts, render_project_png, render_project_png_with_fonts,
};

#[cfg(test)]
mod tests;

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
/// Framing happens at the normal 1x scale ([`geodesic_presentation::NORMAL_WORLD_PER_PIXEL`]),
/// so the canvas zoom carried by `base` never changes exported proportions,
/// strokes, margins, or the pixel size of the result. Only the center and
/// chrome of `base` are kept. Circles and circular arcs are excluded from the
/// content extent.
#[must_use]
pub fn export_view(project: &Project, snapshot: &GeometrySnapshot, base: &ViewSpec) -> ViewSpec {
    let mut view = base.clone();
    view.world_per_pixel = geodesic_presentation::NORMAL_WORLD_PER_PIXEL;
    if let Some((left, right, bottom, top)) = content_bounds(project, snapshot, &view) {
        view.center_x = f64::midpoint(left, right);
        view.center_y = f64::midpoint(bottom, top);
        view.half_width = ((right - left) / 2.0).max(view.world_per_pixel);
        view.half_height = ((top - bottom) / 2.0).max(view.world_per_pixel);
    } else {
        let default = ViewSpec::default();
        view.half_width = default.half_width;
        view.half_height = default.half_height;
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
/// Points, segments, vectors, polygons, circles, and ellipses are included;
/// unbounded conics, lines and rays, circular arcs, measurements, and hidden
/// objects are not.
fn content_bounds(
    project: &Project,
    snapshot: &GeometrySnapshot,
    base: &ViewSpec,
) -> Option<(f64, f64, f64, f64)> {
    let geometry = geometry_bounds(project, snapshot);
    if project.captions.is_empty() {
        return geometry;
    }
    let Ok(font) = latex_rust::MathFont::from_bytes(geodesic_presentation::TEX_GYRE_DEJAVU_MATH)
    else {
        return geometry;
    };
    caption_bounds(project, snapshot, base, geometry, &font)
}

/// World bounds of visible drawable objects, without caption text.
fn geometry_bounds(project: &Project, snapshot: &GeometrySnapshot) -> Option<(f64, f64, f64, f64)> {
    let mut bounds = geodesic_presentation::Bounds2::default();
    for (label, object) in snapshot.iter() {
        if project.is_visible(label) {
            include_object(&mut bounds, object);
        }
    }
    bounds.tuple()
}

/// Adds one drawable object to `bounds`; unbounded and hidden shapes add nothing.
fn include_object(bounds: &mut geodesic_presentation::Bounds2, object: &GeometricObject) {
    match object {
        GeometricObject::Point(point) => {
            if let Renderability::Renderable(point) = point.renderability() {
                bounds.include(point.x, point.y);
            }
        }
        GeometricObject::Segment(segment) => include_endpoints(bounds, segment.start, segment.end),
        GeometricObject::Vector(vector) => include_endpoints(bounds, vector.start, vector.end),
        GeometricObject::FilledPolygon(polygon) => {
            for vertex in polygon.vertices() {
                bounds.include(vertex.x, vertex.y);
            }
        }
        GeometricObject::Conic(conic) => include_conic(bounds, conic),
        GeometricObject::Line(_)
        | GeometricObject::Ray(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::Measurement(_) => {}
    }
}

fn include_endpoints(
    bounds: &mut geodesic_presentation::Bounds2,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
) {
    bounds.include(start.x, start.y);
    bounds.include(end.x, end.y);
}

/// Adds a conic's real affine extent when it is a bounded curve or a point.
fn include_conic(
    bounds: &mut geodesic_presentation::Bounds2,
    conic: &geodesic_core::ComplexProjectiveConic,
) {
    let ConicRenderability::Renderable(shape) = conic.renderability() else {
        return;
    };
    match shape {
        AffineConic::Circle(circle) => {
            bounds.include(
                circle.center.x - circle.radius,
                circle.center.y - circle.radius,
            );
            bounds.include(
                circle.center.x + circle.radius,
                circle.center.y + circle.radius,
            );
        }
        AffineConic::Ellipse(ellipse) => {
            let (sin, cos) = ellipse.rotation.sin_cos();
            let half_x = (ellipse.semi_major * cos).hypot(ellipse.semi_minor * sin);
            let half_y = (ellipse.semi_major * sin).hypot(ellipse.semi_minor * cos);
            bounds.include(ellipse.center.x - half_x, ellipse.center.y - half_y);
            bounds.include(ellipse.center.x + half_x, ellipse.center.y + half_y);
        }
        AffineConic::Hyperbola(_)
        | AffineConic::Parabola(_)
        | AffineConic::LinePair(_)
        | AffineConic::DoubleLine(_) => {}
        AffineConic::Point(point) => bounds.include(point.x, point.y),
    }
}

/// Bounds of the drawable objects unioned with every caption ink box.
///
/// Caption anchors of unmarked lines depend on the viewport, so the union is
/// refit until it stops moving.
fn caption_bounds(
    project: &Project,
    snapshot: &GeometrySnapshot,
    base: &ViewSpec,
    geometry: Option<(f64, f64, f64, f64)>,
    font: &latex_rust::MathFont,
) -> Option<(f64, f64, f64, f64)> {
    let mut view = base.clone();
    let mut extent = geometry;
    for _ in 0..2 {
        let Some(next) = caption_fit(project, snapshot, &view, geometry, font) else {
            break;
        };
        if extent == Some(next) {
            break;
        }
        extent = Some(next);
        fit_view(&mut view, next);
    }
    extent
}

/// One placement pass over the captions of the current viewport.
fn caption_fit(
    project: &Project,
    snapshot: &GeometrySnapshot,
    view: &ViewSpec,
    geometry: Option<(f64, f64, f64, f64)>,
    font: &latex_rust::MathFont,
) -> Option<(f64, f64, f64, f64)> {
    let mut pass = geodesic_presentation::Bounds2::default();
    if let Some(geometry) = geometry {
        pass.include_box(geometry);
    }
    for placed in caption::placed_captions(project, snapshot, view, font) {
        pass.include_box((placed.ink.0, placed.ink.2, -placed.ink.3, -placed.ink.1));
    }
    pass.tuple()
}

/// Centers `view` on `extent` and sizes it to cover the extent at least once.
fn fit_view(view: &mut ViewSpec, (left, right, bottom, top): (f64, f64, f64, f64)) {
    view.center_x = f64::midpoint(left, right);
    view.center_y = f64::midpoint(bottom, top);
    view.half_width = ((right - left) / 2.0).max(view.world_per_pixel);
    view.half_height = ((top - bottom) / 2.0).max(view.world_per_pixel);
}

/// Whether a document hides an object from the export.
fn is_hidden(project: Option<&Project>, label: &geodesic_core::Label) -> bool {
    project.is_some_and(|project| !project.is_visible(label))
}

fn render_with_styles(
    snapshot: &GeometrySnapshot,
    project: Option<&Project>,
    view: &ViewSpec,
) -> String {
    let mut svg = svg_header(view);
    if view.chrome.is_some() {
        write_chrome(&mut svg, view);
    }
    // Painter order matches the canvas: polygon fills, then strokes, then points.
    write_polygon_fills(&mut svg, snapshot, project);
    write_object_strokes(&mut svg, snapshot, project, view);
    write_points(&mut svg, snapshot, project, view);
    if let Some(project) = project {
        caption::write_captions(&mut svg, project, view);
    }
    svg.push_str("</svg>");
    svg
}

fn svg_header(view: &ViewSpec) -> String {
    let (left, right, bottom, top) = view.bounds();
    let width_px = (right - left) / view.world_per_pixel;
    let height_px = (top - bottom) / view.world_per_pixel;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width_px}" height="{height_px}" viewBox="{} {} {} {}">"#,
        left,
        -top,
        right - left,
        top - bottom,
    )
}

/// Draws the optional background, grid, and axes chrome.
fn write_chrome(svg: &mut String, view: &ViewSpec) {
    let Some(chrome) = &view.chrome else {
        return;
    };
    let (left, right, bottom, top) = view.bounds();
    let _ = write!(
        svg,
        r#"<rect x="{left}" y="{}" width="{}" height="{}" fill="{}" />"#,
        -top,
        right - left,
        top - bottom,
        chrome.background,
    );
    write_grid_and_axes(svg, view);
    write_axis_labels(svg, view);
}

fn write_polygon_fills(svg: &mut String, snapshot: &GeometrySnapshot, project: Option<&Project>) {
    for (label, object) in snapshot.iter() {
        if is_hidden(project, label) {
            continue;
        }
        if let GeometricObject::FilledPolygon(polygon) = object {
            write_polygon_fill(svg, label, polygon, &style_for(project, label));
        }
    }
}

fn write_polygon_fill(
    svg: &mut String,
    label: &geodesic_core::Label,
    polygon: &geodesic_core::FilledPolygon,
    style: &ObjectStyle,
) {
    let points = polygon
        .vertices()
        .iter()
        .map(|point| format!("{},{}", point.x, -point.y))
        .collect::<Vec<_>>()
        .join(" ");
    let _ = write!(
        svg,
        r#"<polygon id="{label}" points="{points}" fill="{}" fill-opacity="{}" fill-rule="evenodd" stroke="none" />"#,
        style.color,
        style.opacity * 0.25,
    );
}

fn write_object_strokes(
    svg: &mut String,
    snapshot: &GeometrySnapshot,
    project: Option<&Project>,
    view: &ViewSpec,
) {
    for (label, object) in snapshot.iter() {
        if !is_hidden(project, label) {
            write_object_stroke(svg, snapshot, label, object, project, view);
        }
    }
}

fn write_object_stroke(
    svg: &mut String,
    snapshot: &GeometrySnapshot,
    label: &geodesic_core::Label,
    object: &GeometricObject,
    project: Option<&Project>,
    view: &ViewSpec,
) {
    match object {
        GeometricObject::Line(line) => {
            write_line(svg, snapshot, label, *line, project, view);
        }
        GeometricObject::Segment(segment) => {
            write_bounded_line(svg, label, segment.start, segment.end, project, view);
        }
        GeometricObject::Ray(ray) => {
            if let Some(end) = clipped_ray_endpoint(ray.origin, ray.through, view) {
                write_bounded_line(svg, label, ray.origin, end, project, view);
            }
        }
        GeometricObject::Vector(vector) => {
            write_bounded_line(svg, label, vector.start, vector.end, project, view);
            write_vector_head(svg, label, vector.start, vector.end, project, view);
        }
        GeometricObject::Conic(conic) => {
            write_conic(svg, label, conic, project, view);
        }
        GeometricObject::CircularArc(arc) => {
            write_arc(
                svg, label, arc.center, arc.start, arc.end, false, project, view,
            );
        }
        GeometricObject::CircularSector(sector) => {
            write_arc(
                svg,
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

fn write_points(
    svg: &mut String,
    snapshot: &GeometrySnapshot,
    project: Option<&Project>,
    view: &ViewSpec,
) {
    for (label, object) in snapshot.iter() {
        if is_hidden(project, label) {
            continue;
        }
        if let GeometricObject::Point(point) = object
            && let Renderability::Renderable(point) = point.renderability()
        {
            let style = style_for(project, label);
            write_point(svg, label, point.x, -point.y, &style, view);
        }
    }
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
    if chrome.show_grid && step > 0.0 {
        for index in (left / step).ceil() as i64..=(right / step).floor() as i64 {
            let x = index as f64 * step;
            let _ = write!(
                svg,
                r#"<line x1="{x}" y1="{}" x2="{x}" y2="{}" stroke="{}" stroke-width="{stroke}" />"#,
                -top, -bottom, chrome.grid,
            );
        }
        for index in (bottom / step).ceil() as i64..=(top / step).floor() as i64 {
            let y = index as f64 * step;
            let _ = write!(
                svg,
                r#"<line x1="{left}" y1="{}" x2="{right}" y2="{}" stroke="{}" stroke-width="{stroke}" />"#,
                -y, -y, chrome.grid,
            );
        }
    }
    if !chrome.show_axes {
        return;
    }
    if bottom <= 0.0 && top >= 0.0 {
        let _ = write!(
            svg,
            r#"<line x1="{left}" y1="0" x2="{right}" y2="0" stroke="{}" stroke-width="{stroke}" />"#,
            chrome.axes,
        );
    }
    if left <= 0.0 && right >= 0.0 {
        let _ = write!(
            svg,
            r#"<line x1="0" y1="{}" x2="0" y2="{}" stroke="{}" stroke-width="{stroke}" />"#,
            -top, -bottom, chrome.axes,
        );
    }
}

/// Draws axis tick labels at the canvas positions.
fn write_axis_labels(svg: &mut String, view: &ViewSpec) {
    let Some(chrome) = &view.chrome else {
        return;
    };
    if !chrome.show_axes {
        return;
    }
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
    let (left, _, _, top) = view.bounds();
    for label in axis_labels(view, area) {
        // `axis_labels` returns logical pixels for the GUI overlay. SVG
        // positions are world units with a y-down viewBox, so convert from
        // the viewport's pixel origin before applying the text scale.
        let x = left + label.x * view.world_per_pixel;
        let y = -top + label.y * view.world_per_pixel;
        caption::write_math_at(
            svg,
            None,
            &label.text,
            x,
            y,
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
    let ConicRenderability::Renderable(shape) = conic.renderability() else {
        return;
    };
    let style = style_for(project, label);
    if let AffineConic::Circle(circle) = shape {
        write_conic_circle(svg, label, circle, &style, view);
        return;
    }
    let (path, dots) = conic_path(shape, view);
    if path.is_empty() {
        write_conic_dots(svg, label, &dots, &style);
    } else {
        write_conic_path(svg, label, &path, &style, view);
    }
}

fn write_conic_circle(
    svg: &mut String,
    label: &geodesic_core::Label,
    circle: geodesic_core::AffineCircle,
    style: &ObjectStyle,
    view: &ViewSpec,
) {
    let _ = write!(
        svg,
        r#"<circle id="{label}" cx="{}" cy="{}" r="{}" fill="none" stroke="{}" stroke-width="{}" stroke-opacity="{}"{} />"#,
        circle.center.x,
        -circle.center.y,
        circle.radius,
        style.color,
        line_width(style, view),
        style.opacity,
        dash_attributes(style, view),
    );
}

/// Samples a non-circular conic into one SVG path and the lone points that
/// could not form a polyline.
fn conic_path(
    shape: AffineConic,
    view: &ViewSpec,
) -> (String, Vec<geodesic_core::RealAffinePoint>) {
    let closed = matches!(shape, AffineConic::Ellipse(_));
    let mut path = String::new();
    let mut dots = Vec::new();
    for polyline in shape.polylines(affine_view(view)) {
        append_polyline(&mut path, &mut dots, &polyline, closed);
    }
    (path, dots)
}

fn append_polyline(
    path: &mut String,
    dots: &mut Vec<geodesic_core::RealAffinePoint>,
    polyline: &[geodesic_core::RealAffinePoint],
    closed: bool,
) {
    if polyline.len() == 1 {
        dots.push(polyline[0]);
        return;
    }
    let Some(first) = polyline.first() else {
        return;
    };
    let _ = write!(path, "M {} {}", first.x, -first.y);
    for point in &polyline[1..] {
        let _ = write!(path, " L {} {}", point.x, -point.y);
    }
    if closed {
        path.push('Z');
    }
}

fn write_conic_dots(
    svg: &mut String,
    label: &geodesic_core::Label,
    dots: &[geodesic_core::RealAffinePoint],
    style: &ObjectStyle,
) {
    for dot in dots {
        let _ = write!(
            svg,
            r#"<circle id="{label}" cx="{}" cy="{}" r="1.5" fill="{}" fill-opacity="{}" />"#,
            dot.x, -dot.y, style.color, style.opacity,
        );
    }
}

fn write_conic_path(
    svg: &mut String,
    label: &geodesic_core::Label,
    path: &str,
    style: &ObjectStyle,
    view: &ViewSpec,
) {
    let _ = write!(
        svg,
        r#"<path id="{label}" d="{path}" fill="none" stroke="{}" stroke-width="{}" stroke-opacity="{}"{} />"#,
        style.color,
        line_width(style, view),
        style.opacity,
        dash_attributes(style, view),
    );
}

/// The conic sampling window of a view.
pub(crate) fn affine_view(view: &ViewSpec) -> AffineView {
    AffineView {
        center: geodesic_core::RealAffinePoint {
            x: view.center_x,
            y: view.center_y,
        },
        half_width: view.half_width,
        half_height: view.half_height,
    }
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
        r#"<line id="{label}" x1="{x1}" y1="{}" x2="{x2}" y2="{}" stroke="{}" stroke-width="{}" stroke-opacity="{}"{} />"#,
        -y1,
        -y2,
        style.color,
        line_width(&style, view),
        style.opacity,
        dash_attributes(&style, view),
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
    for (relation, origin) in merged_marks(project) {
        let Some(contribution) = (match relation {
            geodesic_document::MarkRelation::Incidence(key) => {
                line_incidence_point(snapshot, project, label, &key, origin)
            }
            geodesic_document::MarkRelation::Tangency { tangent, conic } => {
                line_tangency_point(snapshot, project, label, &tangent, &conic, origin)
            }
        }) else {
            continue;
        };
        has_mark = true;
        if let Some(point) = contribution.point {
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

struct LineMarkContribution {
    point: Option<geodesic_core::ProjectivePoint>,
}

fn line_incidence_point(
    snapshot: &GeometrySnapshot,
    project: &Project,
    label: &geodesic_core::Label,
    key: &geodesic_document::MarkKey,
    origin: geodesic_document::MarkOrigin,
) -> Option<LineMarkContribution> {
    if &key.track != label || !project.is_visible(&key.point) {
        return None;
    }
    let point = origin
        .participates_in_extent()
        .then(|| snapshot.object(&key.point))
        .flatten()
        .and_then(|object| match object {
            GeometricObject::Point(point) => Some(point),
            _ => None,
        });
    Some(LineMarkContribution { point })
}

fn line_tangency_point(
    snapshot: &GeometrySnapshot,
    project: &Project,
    label: &geodesic_core::Label,
    tangent: &geodesic_core::Label,
    conic: &geodesic_core::Label,
    origin: geodesic_document::MarkOrigin,
) -> Option<LineMarkContribution> {
    if tangent != label || !project.is_visible(conic) {
        return None;
    }
    let point = if origin.participates_in_extent() {
        match (snapshot.object(tangent), snapshot.object(conic)) {
            (Some(GeometricObject::Line(line)), Some(GeometricObject::Conic(conic))) => {
                conic.tangent_point(line).ok()
            }
            _ => None,
        }
    } else {
        None
    };
    Some(LineMarkContribution { point })
}

fn parse_hex(hex: &str) -> latex_rust::Color {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    let component =
        |start: usize| u8::from_str_radix(&digits[start..start + 2], 16).unwrap_or_default();
    latex_rust::Color::rgb(component(0), component(2), component(4))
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
        r#"<path id="{label}" d="M {} {} A {} {} 0 {} 0 {} {}{}" fill="{fill}" fill-opacity="{fill_opacity}" stroke="{}" stroke-width="{}" stroke-opacity="{}"{} />"#,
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
        dash_attributes(&style, view),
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
        r#"<line id="{label}" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}" stroke-opacity="{}"{} />"#,
        start.x,
        -start.y,
        end.x,
        -end.y,
        style.color,
        line_width(&style, view),
        style.opacity,
        dash_attributes(&style, view),
    );
}

fn dash_attributes(style: &ObjectStyle, view: &ViewSpec) -> String {
    match style.line_pattern {
        LinePattern::Solid => String::new(),
        LinePattern::Dashed => format!(
            r#" stroke-dasharray="{} {}""#,
            view.points_to_world(flandre::DASHED_BP.0),
            view.points_to_world(flandre::DASHED_BP.1),
        ),
        LinePattern::Dotted => format!(
            r#" stroke-dasharray="0 {}" stroke-linecap="round""#,
            view.points_to_world(flandre::DOTTED_BP.1),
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
                r#"<circle id="{label}" cx="{x}" cy="{y}" r="{radius}" fill="{}" fill-opacity="{}"/>"#,
                style.color, style.opacity,
            );
        }
        PointShape::Square => {
            let side = radius * 2.0;
            let _ = write!(
                svg,
                r#"<rect id="{label}" x="{}" y="{}" width="{side}" height="{side}" fill="{}" fill-opacity="{}"/>"#,
                x - radius,
                y - radius,
                style.color,
                style.opacity,
            );
        }
        PointShape::Diamond | PointShape::Triangle => {
            let points = if matches!(style.point_shape, PointShape::Diamond) {
                format!(
                    "{x},{} {},{y} {x},{} {},{y}",
                    y - radius,
                    x + radius,
                    y + radius,
                    x - radius,
                )
            } else {
                format!(
                    "{x},{} {},{} {},{}",
                    y - radius,
                    x + radius,
                    y + radius,
                    x - radius,
                    y + radius,
                )
            };
            let _ = write!(
                svg,
                r#"<polygon id="{label}" points="{points}" fill="{}" fill-opacity="{}"/>"#,
                style.color, style.opacity,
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
        r#"<polygon id="{label}_head" points="{},{} {},{} {},{}" fill="{}" fill-opacity="{}"/>"#,
        end.x,
        -end.y,
        base_x + offset_x,
        -(base_y + offset_y),
        base_x - offset_x,
        -(base_y - offset_y),
        style.color,
        style.opacity,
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
