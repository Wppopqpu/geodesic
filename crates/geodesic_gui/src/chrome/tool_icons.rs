//! Vector tool icons generated from geodesic project sources.
//!
//! Each icon is a tiny project evaluated once at first use. Its visible
//! geometry is normalized into `[-1, 1]` (y down) and drawn through the same
//! lyon tessellator as the canvas.

use std::sync::LazyLock;

use bevy::color::Alpha;
use bevy::prelude::*;
use bevy_egui::egui;
use geodesic_core::{
    AffineConic, AffineView, ConicRenderability, GeometricObject, GeometrySnapshot, Renderability,
};
use geodesic_presentation::Bounds2;

use crate::path_renderer::PathPainter;
use crate::state::ActiveTool;

/// One normalized drawing primitive.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum IconPrimitive {
    Line { start: Vec2, end: Vec2 },
    FilledPolygon(Vec<Vec2>),
    Polyline(Vec<Vec2>),
    Dot(Vec2),
    Circle { center: Vec2, radius: f32 },
    Arrow { start: Vec2, end: Vec2 },
}

const SOURCES: &[(ActiveTool, &str)] = &[
    (
        ActiveTool::Move,
        include_str!("../../icons/move.geodesic.lisp"),
    ),
    (
        ActiveTool::Point,
        include_str!("../../icons/point.geodesic.lisp"),
    ),
    (
        ActiveTool::PointOnLocus,
        include_str!("../../icons/point_on_locus.geodesic.lisp"),
    ),
    (
        ActiveTool::Line,
        include_str!("../../icons/line.geodesic.lisp"),
    ),
    (
        ActiveTool::Intersection,
        include_str!("../../icons/intersection.geodesic.lisp"),
    ),
    (
        ActiveTool::Segment,
        include_str!("../../icons/segment.geodesic.lisp"),
    ),
    (
        ActiveTool::Ray,
        include_str!("../../icons/ray.geodesic.lisp"),
    ),
    (
        ActiveTool::Vector,
        include_str!("../../icons/vector.geodesic.lisp"),
    ),
    (
        ActiveTool::Parallel,
        include_str!("../../icons/parallel.geodesic.lisp"),
    ),
    (
        ActiveTool::Perpendicular,
        include_str!("../../icons/perpendicular.geodesic.lisp"),
    ),
    (
        ActiveTool::Midpoint,
        include_str!("../../icons/midpoint.geodesic.lisp"),
    ),
    (
        ActiveTool::PerpendicularBisector,
        include_str!("../../icons/perpendicular_bisector.geodesic.lisp"),
    ),
    (
        ActiveTool::AngleBisector,
        include_str!("../../icons/angle_bisector.geodesic.lisp"),
    ),
    (
        ActiveTool::CircleCenterPoint,
        include_str!("../../icons/circle_center_point.geodesic.lisp"),
    ),
    (
        ActiveTool::CircleThreePoints,
        include_str!("../../icons/circle_three_points.geodesic.lisp"),
    ),
    (
        ActiveTool::ConicFivePoints,
        include_str!("../../icons/conic_five_points.geodesic.lisp"),
    ),
    (
        ActiveTool::Ellipse,
        include_str!("../../icons/ellipse.geodesic.lisp"),
    ),
    (
        ActiveTool::Hyperbola,
        include_str!("../../icons/hyperbola.geodesic.lisp"),
    ),
    (
        ActiveTool::Parabola,
        include_str!("../../icons/parabola.geodesic.lisp"),
    ),
    (
        ActiveTool::CircularArc,
        include_str!("../../icons/circular_arc.geodesic.lisp"),
    ),
    (
        ActiveTool::CircularSector,
        include_str!("../../icons/circular_sector.geodesic.lisp"),
    ),
    (
        ActiveTool::Semicircle,
        include_str!("../../icons/semicircle.geodesic.lisp"),
    ),
    (
        ActiveTool::FilledPolygon,
        include_str!("../../icons/filled_polygon.geodesic.lisp"),
    ),
    (
        ActiveTool::RegularPolygon,
        include_str!("../../icons/regular_polygon.geodesic.lisp"),
    ),
    (
        ActiveTool::PolygonArea,
        include_str!("../../icons/polygon_area.geodesic.lisp"),
    ),
    (
        ActiveTool::Mark,
        include_str!("../../icons/mark.geodesic.lisp"),
    ),
    (
        ActiveTool::ReflectLine,
        include_str!("../../icons/reflect_line.geodesic.lisp"),
    ),
    (
        ActiveTool::ReflectPoint,
        include_str!("../../icons/reflect_point.geodesic.lisp"),
    ),
    (
        ActiveTool::Translate,
        include_str!("../../icons/translate.geodesic.lisp"),
    ),
    (
        ActiveTool::Rotate,
        include_str!("../../icons/rotate.geodesic.lisp"),
    ),
    (
        ActiveTool::Dilate,
        include_str!("../../icons/dilate.geodesic.lisp"),
    ),
    (
        ActiveTool::Visibility,
        include_str!("../../icons/visibility.geodesic.lisp"),
    ),
];

static ICONS: LazyLock<Vec<(ActiveTool, Vec<IconPrimitive>)>> = LazyLock::new(|| {
    ActiveTool::ALL
        .into_iter()
        .filter_map(|tool| {
            let source = SOURCES.iter().find(|(candidate, _)| *candidate == tool)?.1;
            match icon_from_source(source) {
                Ok(primitives) => Some((tool, primitives)),
                Err(error) => {
                    let name = tool.name();
                    warn!("could not build {name} icon: {error}");
                    None
                }
            }
        })
        .collect()
});

/// Returns the drawable geometry for a tool, or an empty slice on failure.
pub(crate) fn tool_icon(tool: ActiveTool) -> &'static [IconPrimitive] {
    ICONS
        .iter()
        .find(|(candidate, _)| *candidate == tool)
        .map_or(&[], |(_, primitives)| primitives)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Icon primitives are normalized into egui's f32 space."
)]
fn icon_from_source(source: &str) -> Result<Vec<IconPrimitive>, String> {
    let project = geodesic_io::load(source).map_err(|error| error.to_string())?;
    let snapshot = project
        .construction
        .evaluate()
        .map_err(|error| error.to_string())?;
    let (left, right, bottom, top) =
        icon_bounds(&project, &snapshot).ok_or("icon has no drawable content")?;
    let center = Vec2::new(
        f64::midpoint(left, right) as f32,
        f64::midpoint(bottom, top) as f32,
    );
    let half = (((right - left).max(top - bottom)) / 2.0).max(0.5) as f32;
    let normalize = |point: geodesic_core::RealAffinePoint| {
        Vec2::new(
            (point.x as f32 - center.x) / half,
            -(point.y as f32 - center.y) / half,
        )
    };
    let mut primitives = Vec::new();
    for (label, object) in snapshot.iter() {
        if !project.is_visible(label) {
            continue;
        }
        match object {
            GeometricObject::Point(point) => {
                if let Renderability::Renderable(point) = point.renderability() {
                    primitives.push(IconPrimitive::Dot(normalize(point)));
                }
            }
            GeometricObject::Segment(segment) => primitives.push(IconPrimitive::Line {
                start: normalize(segment.start),
                end: normalize(segment.end),
            }),
            GeometricObject::Vector(vector) => primitives.push(IconPrimitive::Arrow {
                start: normalize(vector.start),
                end: normalize(vector.end),
            }),
            GeometricObject::Conic(conic) => {
                let ConicRenderability::Renderable(shape) = conic.renderability() else {
                    continue;
                };
                if let geodesic_core::AffineConic::Circle(circle) = shape {
                    primitives.push(IconPrimitive::Circle {
                        center: normalize(circle.center),
                        radius: (circle.radius / f64::from(half)) as f32,
                    });
                } else {
                    for polyline in shape.polylines(conic_view(shape)) {
                        if polyline.len() == 1 {
                            primitives.push(IconPrimitive::Dot(normalize(polyline[0])));
                        } else {
                            primitives.push(IconPrimitive::Polyline(
                                polyline.into_iter().map(&normalize).collect(),
                            ));
                        }
                    }
                }
            }
            GeometricObject::CircularArc(arc) => primitives.push(IconPrimitive::Polyline(
                arc_samples(arc.center, arc.start, arc.end)
                    .into_iter()
                    .map(&normalize)
                    .collect(),
            )),
            GeometricObject::CircularSector(sector) => {
                let mut points = vec![normalize(sector.center)];
                points.extend(
                    arc_samples(sector.center, sector.start, sector.end)
                        .into_iter()
                        .map(&normalize),
                );
                primitives.push(IconPrimitive::FilledPolygon(points));
            }
            GeometricObject::FilledPolygon(polygon) => {
                primitives.push(IconPrimitive::FilledPolygon(
                    polygon
                        .vertices()
                        .iter()
                        .map(|vertex| normalize(*vertex))
                        .collect(),
                ));
            }
            GeometricObject::Line(_)
            | GeometricObject::Ray(_)
            | GeometricObject::Measurement(_) => {}
        }
    }
    Ok(primitives)
}

/// Samples a counterclockwise world arc, endpoints included.
#[allow(
    clippy::cast_precision_loss,
    reason = "The fixed sample count is tiny compared with f64's exact integer range."
)]
fn arc_samples(
    center: geodesic_core::RealAffinePoint,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
) -> Vec<geodesic_core::RealAffinePoint> {
    const SEGMENTS: usize = 24;
    let radius = center.distance_to(start);
    if radius <= geodesic_core::STANDARD_PRECISION {
        return vec![center];
    }
    let start_angle = (start.y - center.y).atan2(start.x - center.x);
    let mut sweep = (end.y - center.y).atan2(end.x - center.x) - start_angle;
    while sweep <= 0.0 {
        sweep += std::f64::consts::TAU;
    }
    (0..=SEGMENTS)
        .map(|index| {
            let angle = start_angle + sweep * index as f64 / SEGMENTS as f64;
            geodesic_core::RealAffinePoint {
                x: center.x + radius * angle.cos(),
                y: center.y + radius * angle.sin(),
            }
        })
        .collect()
}

fn icon_bounds(
    project: &geodesic_document::Project,
    snapshot: &GeometrySnapshot,
) -> Option<(f64, f64, f64, f64)> {
    let mut bounds = Bounds2::default();
    for (label, object) in snapshot.iter() {
        if !project.is_visible(label) {
            continue;
        }
        match object {
            GeometricObject::Point(point) => {
                if let Renderability::Renderable(point) = point.renderability() {
                    bounds.include(point.x, point.y);
                }
            }
            GeometricObject::Segment(segment) => {
                bounds.include(segment.start.x, segment.start.y);
                bounds.include(segment.end.x, segment.end.y);
            }
            GeometricObject::Vector(vector) => {
                bounds.include(vector.start.x, vector.start.y);
                bounds.include(vector.end.x, vector.end.y);
            }
            GeometricObject::Conic(conic) => {
                let ConicRenderability::Renderable(shape) = conic.renderability() else {
                    continue;
                };
                if let geodesic_core::AffineConic::Circle(circle) = shape {
                    bounds.include(
                        circle.center.x - circle.radius,
                        circle.center.y - circle.radius,
                    );
                    bounds.include(
                        circle.center.x + circle.radius,
                        circle.center.y + circle.radius,
                    );
                } else {
                    for point in shape.sample_points(conic_view(shape)) {
                        bounds.include(point.x, point.y);
                    }
                }
            }
            GeometricObject::CircularArc(arc) => bounds.include_arc(
                (arc.center.x, arc.center.y),
                (arc.start.x, arc.start.y),
                (arc.end.x, arc.end.y),
            ),
            GeometricObject::CircularSector(sector) => {
                bounds.include(sector.center.x, sector.center.y);
                bounds.include_arc(
                    (sector.center.x, sector.center.y),
                    (sector.start.x, sector.start.y),
                    (sector.end.x, sector.end.y),
                );
            }
            GeometricObject::FilledPolygon(polygon) => {
                for vertex in polygon.vertices() {
                    bounds.include(vertex.x, vertex.y);
                }
            }
            GeometricObject::Line(_)
            | GeometricObject::Ray(_)
            | GeometricObject::Measurement(_) => {}
        }
    }
    bounds.tuple()
}

/// A sampling window sized to a conic's own parameters for small icons.
fn conic_view(shape: AffineConic) -> AffineView {
    match shape {
        AffineConic::Circle(circle) => AffineView {
            center: circle.center,
            half_width: circle.radius * 1.2,
            half_height: circle.radius * 1.2,
        },
        AffineConic::Ellipse(ellipse) => {
            let radius = ellipse.semi_major.max(ellipse.semi_minor) * 1.2;
            AffineView {
                center: ellipse.center,
                half_width: radius,
                half_height: radius,
            }
        }
        AffineConic::Hyperbola(hyperbola) => {
            let radius = (hyperbola.semi_transverse + hyperbola.semi_conjugate) * 3.0;
            AffineView {
                center: hyperbola.center,
                half_width: radius,
                half_height: radius,
            }
        }
        AffineConic::Parabola(parabola) => {
            let radius = parabola.focal_length * 16.0;
            AffineView {
                center: parabola.vertex,
                half_width: radius,
                half_height: radius,
            }
        }
        AffineConic::LinePair(_) | AffineConic::DoubleLine(_) | AffineConic::Point(_) => {
            AffineView {
                center: geodesic_core::RealAffinePoint { x: 0.0, y: 0.0 },
                half_width: 2.0,
                half_height: 2.0,
            }
        }
    }
}

/// Reusable path painter for drawing tool icons into egui.
#[derive(Default)]
pub(crate) struct IconPainter {
    path: PathPainter,
}

impl IconPainter {
    /// Draws one tool icon inside `rect`.
    pub(crate) fn draw(
        &mut self,
        painter: &egui::Painter,
        rect: egui::Rect,
        tool: ActiveTool,
        color: egui::Color32,
    ) {
        self.path.clear();
        self.path.set_pixel_scale(1.0);
        let center = rect.center();
        let radius = rect.width().min(rect.height()) / 2.0;
        let at = |value: Vec2| Vec2::new(center.x + value.x * radius, center.y + value.y * radius);
        let width = (radius * 0.14).max(1.0);
        let color = to_bevy_color(color);
        let fill = color.with_alpha(color.alpha() * 0.25);
        for primitive in tool_icon(tool) {
            match primitive {
                IconPrimitive::Line { start, end } => {
                    self.path.line(at(*start), at(*end), width, color);
                }
                IconPrimitive::Polyline(points) => {
                    let points: Vec<Vec2> = points.iter().map(|point| at(*point)).collect();
                    self.path.lines(
                        points.windows(2).map(|pair| (pair[0], pair[1])),
                        width,
                        color,
                    );
                }
                IconPrimitive::FilledPolygon(points) => {
                    let points: Vec<Vec2> = points.iter().map(|point| at(*point)).collect();
                    self.path.polygon(&points, fill);
                    self.path.polygon_outline(&points, width, color);
                }
                IconPrimitive::Dot(point) => {
                    self.path.disk(at(*point), width * 1.15, color);
                }
                IconPrimitive::Circle {
                    center: circle,
                    radius: circle_radius,
                } => self
                    .path
                    .circle(at(*circle), circle_radius * radius, width, color),
                IconPrimitive::Arrow { start, end } => {
                    let start = at(*start);
                    let end = at(*end);
                    self.path.line(start, end, width, color);
                    let direction = (end - start).normalize_or_zero();
                    let normal = Vec2::new(-direction.y, direction.x);
                    let head = end - direction * (width * 3.5);
                    self.path.lines(
                        [
                            (end, head + normal * (width * 2.0)),
                            (end, head - normal * (width * 2.0)),
                        ],
                        width,
                        color,
                    );
                }
            }
        }
        painter.add(egui::Shape::mesh(self.path.egui_mesh()));
    }
}

fn to_bevy_color(color: egui::Color32) -> Color {
    Color::srgba(
        f32::from(color.r()) / 255.0,
        f32::from(color.g()) / 255.0,
        f32::from(color.b()) / 255.0,
        f32::from(color.a()) / 255.0,
    )
}

#[cfg(test)]
mod tests {
    use super::{SOURCES, tool_icon};
    use crate::state::ActiveTool;

    #[test]
    fn every_tool_has_one_source_and_drawable_geometry() {
        for tool in ActiveTool::ALL {
            assert_eq!(
                SOURCES
                    .iter()
                    .filter(|(candidate, _)| *candidate == tool)
                    .count(),
                1,
                "{} needs exactly one icon source",
                tool.name(),
            );
            assert!(
                !tool_icon(tool).is_empty(),
                "{} produced no primitives",
                tool.name(),
            );
        }
    }
}
