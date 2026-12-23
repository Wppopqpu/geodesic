//! Caption metrics, automatic placement, and vector embedding.

use std::fmt::Write as _;

use geodesic_core::{ConicRenderability, GeometricObject, GeometrySnapshot, Renderability};
use geodesic_document::Project;
use geodesic_presentation::ViewSpec;

use super::{clipped_line, clipped_ray_endpoint, parse_hex};

/// Ink metrics of one typeset caption in PostScript points.
struct CaptionMetrics {
    width: f64,
    height: f64,
    /// Ink top relative to the text layout origin, positive downward.
    top: f64,
}

/// One caption after automatic direction placement.
pub(super) struct PlacedCaption {
    label: geodesic_core::Label,
    caption: String,
    /// Text layout origin in SVG coordinates (y down, world units).
    origin: (f64, f64),
    /// Ink box `(min_x, min_y, max_x, max_y)` in SVG coordinates.
    pub(super) ink: (f64, f64, f64, f64),
}

/// A visible caption laid out at its automatically chosen direction.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionPlacement {
    /// Object the caption belongs to.
    pub label: geodesic_core::Label,
    /// LaTeX source of the caption.
    pub caption: String,
    /// Text layout origin in SVG coordinates (y down, world units).
    pub origin: (f64, f64),
}

/// Lays out every visible caption with the same MRV placement as the SVG
/// writer and the canvas.
#[must_use]
pub fn caption_placements(
    project: &Project,
    snapshot: &GeometrySnapshot,
    view: &ViewSpec,
) -> Vec<CaptionPlacement> {
    let Ok(font) = latex_rust::MathFont::from_bytes(geodesic_presentation::TEX_GYRE_DEJAVU_MATH)
    else {
        return Vec::new();
    };
    placed_captions(project, snapshot, view, &font)
        .into_iter()
        .map(|placed| CaptionPlacement {
            label: placed.label,
            caption: placed.caption,
            origin: placed.origin,
        })
        .collect()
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

/// One visible caption with its anchor and ink metrics before placement.
struct CaptionEntry {
    label: geodesic_core::Label,
    caption: String,
    /// Anchor in SVG coordinates (y down, world units).
    anchor: (f64, f64),
    metrics: CaptionMetrics,
}

/// Places every visible caption with the shared MRV algorithm.
///
/// Coordinates are SVG-style: y down, world units. [`caption_anchor`] returns
/// a y-up world anchor, so it is negated here.
pub(super) fn placed_captions(
    project: &Project,
    snapshot: &GeometrySnapshot,
    view: &ViewSpec,
    font: &latex_rust::MathFont,
) -> Vec<PlacedCaption> {
    let world_per_pixel = view.world_per_pixel;
    let obstacles = point_obstacles(project, snapshot);
    let entries = caption_entries(project, snapshot, view, font);
    let candidates = label_candidates(&entries, world_per_pixel);
    let gap = 4.0 * world_per_pixel;
    let directions = geodesic_presentation::place_labels(&candidates, &obstacles, gap);
    entries
        .into_iter()
        .zip(directions)
        .map(|(entry, direction)| place_caption(entry, direction, world_per_pixel, gap))
        .collect()
}

/// Visible point objects, which captions try not to overlap.
fn point_obstacles(project: &Project, snapshot: &GeometrySnapshot) -> Vec<(f64, f64)> {
    snapshot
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
        .collect()
}

/// Every visible caption that has an anchor and typeset metrics.
fn caption_entries(
    project: &Project,
    snapshot: &GeometrySnapshot,
    view: &ViewSpec,
    font: &latex_rust::MathFont,
) -> Vec<CaptionEntry> {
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
        entries.push(CaptionEntry {
            label: label.clone(),
            caption: caption.clone(),
            anchor: (anchor.0, -anchor.1),
            metrics,
        });
    }
    entries
}

fn label_candidates(
    entries: &[CaptionEntry],
    world_per_pixel: f64,
) -> Vec<geodesic_presentation::LabelCandidate> {
    entries
        .iter()
        .map(|entry| geodesic_presentation::LabelCandidate {
            anchor: entry.anchor,
            size: entry_size(&entry.metrics, world_per_pixel),
        })
        .collect()
}

fn entry_size(metrics: &CaptionMetrics, world_per_pixel: f64) -> (f64, f64) {
    (
        metrics.width * world_per_pixel,
        metrics.height * world_per_pixel,
    )
}

fn place_caption(
    entry: CaptionEntry,
    direction: geodesic_presentation::LabelDirection,
    world_per_pixel: f64,
    gap: f64,
) -> PlacedCaption {
    let size = entry_size(&entry.metrics, world_per_pixel);
    let (x, y) = direction.corner(size, gap);
    let ink_min = (entry.anchor.0 + x, entry.anchor.1 + y);
    PlacedCaption {
        label: entry.label,
        caption: entry.caption,
        origin: (ink_min.0, ink_min.1 - entry.metrics.top * world_per_pixel),
        ink: (ink_min.0, ink_min.1, ink_min.0 + size.0, ink_min.1 + size.1),
    }
}

/// Converts a TeX dimension to an ordinary number through its decimal form.
fn dim_to_f64(dimension: &latex_rust::Dim) -> Option<f64> {
    dimension.to_dec_string().parse().ok()
}

/// Embeds each LaTeX caption as vector paths at its automatically chosen
/// direction.
///
/// Captions that cannot be laid out are skipped rather than failing the whole
/// export.
pub(super) fn write_captions(svg: &mut String, project: &Project, view: &ViewSpec) {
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
        let color = caption_color();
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
pub(super) fn write_math_at(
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
    let Some(body) = svg_group(&document) else {
        return;
    };
    let id = id.map_or_else(String::new, |id| format!(r#" id="{id}""#));
    let _ = write!(
        svg,
        r#"<g{id} transform="translate({x} {y}) scale({world_per_pixel})">{body}</g>"#,
    );
}

/// Extracts the self-contained math group, keeping its fill attribute, from a
/// math SVG document.
fn svg_group(document: &str) -> Option<&str> {
    let group = document.find("<g ")?;
    let end = document.rfind("</g>")? + "</g>".len();
    (end > group).then(|| &document[group..end])
}

/// Caption ink: flandre's `mathrose`, the color its style gives math text.
fn caption_color() -> latex_rust::Color {
    parse_hex(geodesic_document::flandre::MATHROSE)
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
        let ConicRenderability::Renderable(shape) = conic.renderability() else {
            return None;
        };
        let anchor = shape
            .sample_points(crate::affine_view(view))
            .into_iter()
            .max_by(|left, right| left.x.total_cmp(&right.x))?;
        return Some((anchor.x, anchor.y));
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

fn sample_points(object: &GeometricObject, view: &ViewSpec) -> Option<Vec<(f64, f64)>> {
    match object {
        GeometricObject::Point(point) => point_samples(point),
        GeometricObject::Line(line) => line_samples(line, view),
        GeometricObject::Segment(segment) => {
            Some(vec![coordinates(segment.start), coordinates(segment.end)])
        }
        GeometricObject::Ray(ray) => ray_samples(ray, view),
        GeometricObject::Vector(vector) => {
            Some(vec![coordinates(vector.start), coordinates(vector.end)])
        }
        GeometricObject::Conic(_) | GeometricObject::Measurement(_) => None,
        GeometricObject::CircularArc(arc) => Some(arc_samples(arc.center, arc.start, arc.end)),
        GeometricObject::CircularSector(sector) => {
            Some(arc_samples(sector.center, sector.start, sector.end))
        }
        GeometricObject::FilledPolygon(polygon) => Some(vertex_samples(polygon)),
    }
}

fn coordinates(point: geodesic_core::RealAffinePoint) -> (f64, f64) {
    (point.x, point.y)
}

fn point_samples(point: &geodesic_core::ProjectivePoint) -> Option<Vec<(f64, f64)>> {
    let Renderability::Renderable(point) = point.renderability() else {
        return None;
    };
    Some(vec![coordinates(point)])
}

fn line_samples(line: &geodesic_core::ProjectiveLine, view: &ViewSpec) -> Option<Vec<(f64, f64)>> {
    let Renderability::Renderable(line) = line.renderability() else {
        return None;
    };
    let ((x1, y1), (x2, y2)) = clipped_line(line.a, line.b, line.c, view)?;
    Some(vec![(x1, y1), (x2, y2)])
}

fn ray_samples(ray: &geodesic_core::AffineRay, view: &ViewSpec) -> Option<Vec<(f64, f64)>> {
    let end = clipped_ray_endpoint(ray.origin, ray.through, view)?;
    Some(vec![coordinates(ray.origin), coordinates(end)])
}

fn arc_samples(
    center: geodesic_core::RealAffinePoint,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
) -> Vec<(f64, f64)> {
    vec![coordinates(center), coordinates(start), coordinates(end)]
}

fn vertex_samples(polygon: &geodesic_core::FilledPolygon) -> Vec<(f64, f64)> {
    polygon
        .vertices()
        .iter()
        .map(|vertex| (vertex.x, vertex.y))
        .collect()
}
