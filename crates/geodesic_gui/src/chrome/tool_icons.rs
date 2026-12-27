//! Vector tool icons generated from geodesic project sources.
//!
//! Each icon is a tiny project evaluated once at first use. Its visible
//! geometry is normalized into `[-1, 1]` (y down) and drawn through the same
//! lyon tessellator as the canvas.

use std::sync::LazyLock;

use crate::geodesic_core::{
    AffineConic, AffineView, ConicRenderability, GeometricObject, GeometrySnapshot, Renderability,
};
use crate::geodesic_presentation::Bounds2;
use bevy::color::Alpha;
use bevy::prelude::*;
use bevy_egui::egui;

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
        ActiveTool::EtcCenter,
        include_str!("../../icons/etc_center.geodesic.lisp"),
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
        ActiveTool::Tangent,
        include_str!("../../icons/tangent.geodesic.lisp"),
    ),
    (
        ActiveTool::Polar,
        include_str!("../../icons/polar.geodesic.lisp"),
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
        ActiveTool::PerpendicularFoot,
        include_str!("../../icons/perpendicular_foot.geodesic.lisp"),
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
        ActiveTool::CircleDiameter,
        include_str!("../../icons/circle_diameter.geodesic.lisp"),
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

/// Maps world points into an icon's normalized `[-1, 1]` frame, y down.
struct IconFrame {
    center: Vec2,
    half: f32,
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Icon primitives are normalized into egui's f32 space."
)]
impl IconFrame {
    fn new(left: f64, right: f64, bottom: f64, top: f64) -> Self {
        Self {
            center: Vec2::new(
                f64::midpoint(left, right) as f32,
                f64::midpoint(bottom, top) as f32,
            ),
            half: (((right - left).max(top - bottom)) / 2.0).max(0.5) as f32,
        }
    }

    fn point(&self, point: crate::geodesic_core::RealAffinePoint) -> Vec2 {
        Vec2::new(
            (point.x as f32 - self.center.x) / self.half,
            -(point.y as f32 - self.center.y) / self.half,
        )
    }

    fn radius(&self, radius: f64) -> f32 {
        (radius / f64::from(self.half)) as f32
    }
}

fn icon_from_source(source: &str) -> Result<Vec<IconPrimitive>, String> {
    let project = crate::geodesic_io::load(source).map_err(|error| error.to_string())?;
    let snapshot = project
        .construction
        .evaluate()
        .map_err(|error| error.to_string())?;
    let (left, right, bottom, top) =
        icon_bounds(&project, &snapshot).ok_or("icon has no drawable content")?;
    let frame = IconFrame::new(left, right, bottom, top);
    let mut primitives = Vec::new();
    for (label, object) in snapshot.iter() {
        if project.is_visible(label) {
            primitives.extend(object_primitives(object, &frame));
        }
    }
    Ok(primitives)
}

/// Drawable primitives of one evaluated object.
fn object_primitives(object: &GeometricObject, frame: &IconFrame) -> Vec<IconPrimitive> {
    match object {
        GeometricObject::Point(point) => point_primitives(point, frame),
        GeometricObject::Segment(segment) => vec![IconPrimitive::Line {
            start: frame.point(segment.start),
            end: frame.point(segment.end),
        }],
        GeometricObject::Vector(vector) => vec![IconPrimitive::Arrow {
            start: frame.point(vector.start),
            end: frame.point(vector.end),
        }],
        GeometricObject::Conic(conic) => conic_primitives(conic, frame),
        GeometricObject::CircularArc(arc) => vec![IconPrimitive::Polyline(
            arc_samples(arc.center, arc.start, arc.end)
                .into_iter()
                .map(|point| frame.point(point))
                .collect(),
        )],
        GeometricObject::CircularSector(sector) => sector_primitives(sector, frame),
        GeometricObject::FilledPolygon(polygon) => vec![IconPrimitive::FilledPolygon(
            polygon
                .vertices()
                .iter()
                .map(|vertex| frame.point(*vertex))
                .collect(),
        )],
        GeometricObject::Line(_) | GeometricObject::Ray(_) | GeometricObject::Measurement(_) => {
            Vec::new()
        }
    }
}

fn point_primitives(
    point: &crate::geodesic_core::ProjectivePoint,
    frame: &IconFrame,
) -> Vec<IconPrimitive> {
    let Renderability::Renderable(point) = point.renderability() else {
        return Vec::new();
    };
    vec![IconPrimitive::Dot(frame.point(point))]
}

fn conic_primitives(
    conic: &crate::geodesic_core::ComplexProjectiveConic,
    frame: &IconFrame,
) -> Vec<IconPrimitive> {
    let ConicRenderability::Renderable(shape) = conic.renderability() else {
        return Vec::new();
    };
    if let AffineConic::Circle(circle) = shape {
        return vec![IconPrimitive::Circle {
            center: frame.point(circle.center),
            radius: frame.radius(circle.radius),
        }];
    }
    shape
        .polylines(conic_view(shape))
        .into_iter()
        .map(|polyline| {
            if polyline.len() == 1 {
                IconPrimitive::Dot(frame.point(polyline[0]))
            } else {
                IconPrimitive::Polyline(
                    polyline
                        .into_iter()
                        .map(|point| frame.point(point))
                        .collect(),
                )
            }
        })
        .collect()
}

fn sector_primitives(
    sector: &crate::geodesic_core::AffineCircularSector,
    frame: &IconFrame,
) -> Vec<IconPrimitive> {
    let mut points = vec![frame.point(sector.center)];
    points.extend(
        arc_samples(sector.center, sector.start, sector.end)
            .into_iter()
            .map(|point| frame.point(point)),
    );
    vec![IconPrimitive::FilledPolygon(points)]
}

/// Samples a counterclockwise world arc, endpoints included.
#[allow(
    clippy::cast_precision_loss,
    reason = "The fixed sample count is tiny compared with f64's exact integer range."
)]
fn arc_samples(
    center: crate::geodesic_core::RealAffinePoint,
    start: crate::geodesic_core::RealAffinePoint,
    end: crate::geodesic_core::RealAffinePoint,
) -> Vec<crate::geodesic_core::RealAffinePoint> {
    const SEGMENTS: usize = 24;
    let radius = center.distance_to(start);
    if radius <= crate::geodesic_core::STANDARD_PRECISION {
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
            crate::geodesic_core::RealAffinePoint {
                x: center.x + radius * angle.cos(),
                y: center.y + radius * angle.sin(),
            }
        })
        .collect()
}

fn icon_bounds(
    project: &crate::geodesic_document::Project,
    snapshot: &GeometrySnapshot,
) -> Option<(f64, f64, f64, f64)> {
    let mut bounds = Bounds2::default();
    for (label, object) in snapshot.iter() {
        if project.is_visible(label) {
            include_object_bounds(&mut bounds, object);
        }
    }
    bounds.tuple()
}

/// Extends `bounds` by every drawable point of one object.
fn include_object_bounds(bounds: &mut Bounds2, object: &GeometricObject) {
    match object {
        GeometricObject::Point(point) => include_point_bounds(bounds, point),
        GeometricObject::Segment(segment) => {
            bounds.include(segment.start.x, segment.start.y);
            bounds.include(segment.end.x, segment.end.y);
        }
        GeometricObject::Vector(vector) => {
            bounds.include(vector.start.x, vector.start.y);
            bounds.include(vector.end.x, vector.end.y);
        }
        GeometricObject::Conic(conic) => include_conic_bounds(bounds, conic),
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
        GeometricObject::Line(_) | GeometricObject::Ray(_) | GeometricObject::Measurement(_) => {}
    }
}

fn include_point_bounds(bounds: &mut Bounds2, point: &crate::geodesic_core::ProjectivePoint) {
    if let Renderability::Renderable(point) = point.renderability() {
        bounds.include(point.x, point.y);
    }
}

fn include_conic_bounds(
    bounds: &mut Bounds2,
    conic: &crate::geodesic_core::ComplexProjectiveConic,
) {
    let ConicRenderability::Renderable(shape) = conic.renderability() else {
        return;
    };
    if let AffineConic::Circle(circle) = shape {
        bounds.include(
            circle.center.x - circle.radius,
            circle.center.y - circle.radius,
        );
        bounds.include(
            circle.center.x + circle.radius,
            circle.center.y + circle.radius,
        );
        return;
    }
    for point in shape.sample_points(conic_view(shape)) {
        bounds.include(point.x, point.y);
    }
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
                center: crate::geodesic_core::RealAffinePoint { x: 0.0, y: 0.0 },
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

/// Maps normalized icon coordinates into one painted rectangle.
struct IconPaintFrame {
    center: egui::Pos2,
    radius: f32,
    width: f32,
    color: Color,
    fill: Color,
}

impl IconPaintFrame {
    fn new(rect: egui::Rect, color: egui::Color32) -> Self {
        let radius = rect.width().min(rect.height()) / 2.0;
        let color = to_bevy_color(color);
        Self {
            center: rect.center(),
            radius,
            width: (radius * 0.14).max(1.0),
            fill: color.with_alpha(color.alpha() * 0.25),
            color,
        }
    }

    fn at(&self, value: Vec2) -> Vec2 {
        Vec2::new(
            self.center.x + value.x * self.radius,
            self.center.y + value.y * self.radius,
        )
    }

    fn points(&self, points: &[Vec2]) -> Vec<Vec2> {
        points.iter().map(|point| self.at(*point)).collect()
    }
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
        let frame = IconPaintFrame::new(rect, color);
        for primitive in tool_icon(tool) {
            self.draw_primitive(primitive, &frame);
        }
        painter.add(egui::Shape::mesh(self.path.egui_mesh()));
    }

    fn draw_primitive(&mut self, primitive: &IconPrimitive, frame: &IconPaintFrame) {
        match primitive {
            IconPrimitive::Line { start, end } => {
                self.path
                    .line(frame.at(*start), frame.at(*end), frame.width, frame.color);
            }
            IconPrimitive::Polyline(points) => {
                let points = frame.points(points);
                self.path.lines(
                    points.windows(2).map(|pair| (pair[0], pair[1])),
                    frame.width,
                    frame.color,
                );
            }
            IconPrimitive::FilledPolygon(points) => {
                let points = frame.points(points);
                self.path.polygon(&points, frame.fill);
                self.path.polygon_outline(&points, frame.width, frame.color);
            }
            IconPrimitive::Dot(point) => {
                self.path
                    .disk(frame.at(*point), frame.width * 1.15, frame.color);
            }
            IconPrimitive::Circle { center, radius } => {
                self.path.circle(
                    frame.at(*center),
                    radius * frame.radius,
                    frame.width,
                    frame.color,
                );
            }
            IconPrimitive::Arrow { start, end } => {
                self.draw_arrow(frame.at(*start), frame.at(*end), frame);
            }
        }
    }

    fn draw_arrow(&mut self, start: Vec2, end: Vec2, frame: &IconPaintFrame) {
        self.path.line(start, end, frame.width, frame.color);
        let direction = (end - start).normalize_or_zero();
        let normal = Vec2::new(-direction.y, direction.x);
        let head = end - direction * (frame.width * 3.5);
        self.path.lines(
            [
                (end, head + normal * (frame.width * 2.0)),
                (end, head - normal * (frame.width * 2.0)),
            ],
            frame.width,
            frame.color,
        );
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
    use super::{IconPainter, IconPrimitive, SOURCES, tool_icon};
    use crate::state::ActiveTool;
    use bevy_egui::egui;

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

    #[test]
    fn diameter_circle_icon_shows_endpoints_and_diameter() {
        let primitives = tool_icon(ActiveTool::CircleDiameter);
        let (center, radius) = primitives
            .iter()
            .find_map(|primitive| match primitive {
                IconPrimitive::Circle { center, radius } => Some((*center, *radius)),
                _ => None,
            })
            .expect("diameter icon must contain a circle");
        let (start, end) = primitives
            .iter()
            .find_map(|primitive| match primitive {
                IconPrimitive::Line { start, end } => Some((*start, *end)),
                _ => None,
            })
            .expect("diameter icon must contain the diameter segment");
        let dots: Vec<_> = primitives
            .iter()
            .filter_map(|primitive| match primitive {
                IconPrimitive::Dot(point) => Some(*point),
                _ => None,
            })
            .collect();
        assert_eq!(dots.len(), 2, "diameter endpoints must both be visible");
        for endpoint in [start, end] {
            assert!(dots.iter().any(|dot| dot.distance(endpoint) < 1e-5));
            assert!((endpoint.distance(center) - radius).abs() < 1e-5);
        }
        assert!(((start + end) * 0.5).distance(center) < 1e-5);
    }

    #[test]
    fn diameter_circle_icon_paints_at_desktop_and_touch_sizes() {
        for size in [20.0, 32.0] {
            let context = egui::Context::default();
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                let rect =
                    egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::Vec2::splat(size));
                IconPainter::default().draw(
                    ui.painter(),
                    rect,
                    ActiveTool::CircleDiameter,
                    egui::Color32::BLACK,
                );
            });
            assert!(
                output.shapes.iter().any(|shape| matches!(
                    &shape.shape,
                    egui::Shape::Mesh(mesh)
                        if !mesh.vertices.is_empty() && !mesh.indices.is_empty()
                )),
                "diameter icon must paint a nonempty mesh at {size} points",
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn circular_icons_contain_their_curves_and_sector_fill() {
        let arc = tool_icon(ActiveTool::CircularArc);
        let sector = tool_icon(ActiveTool::CircularSector);
        let semicircle = tool_icon(ActiveTool::Semicircle);
        let curve = |primitives: &[IconPrimitive]| {
            primitives.iter().find_map(|primitive| match primitive {
                IconPrimitive::Polyline(points) if points.len() > 2 => Some(points.clone()),
                _ => None,
            })
        };
        let arc_points = curve(arc).expect("arc icon must contain a curve");
        let semicircle_points = curve(semicircle).expect("semicircle icon must contain a curve");
        assert!(sector.iter().any(|primitive| matches!(
            primitive,
            IconPrimitive::FilledPolygon(points) if points.len() > 3
        )));
        // World-space counterclockwise arcs become clockwise in the y-down icon frame.
        assert!(arc_points.first().expect("start").x > arc_points.last().expect("end").x);
        assert!(arc_points.first().expect("start").y > arc_points.last().expect("end").y);
        assert!(semicircle_points.iter().any(|point| point.y > 0.0));
    }

    #[test]
    fn tangent_icon_is_independent_and_shows_two_tangent_segments() {
        let tangent_source = SOURCES
            .iter()
            .find(|(tool, _)| *tool == ActiveTool::Tangent)
            .expect("tangent icon source")
            .1;
        let intersection_source = SOURCES
            .iter()
            .find(|(tool, _)| *tool == ActiveTool::Intersection)
            .expect("intersection icon source")
            .1;
        assert_ne!(tangent_source, intersection_source);

        let primitives = tool_icon(ActiveTool::Tangent);
        assert!(
            primitives
                .iter()
                .any(|primitive| matches!(primitive, IconPrimitive::Circle { .. })),
        );
        assert_eq!(
            primitives
                .iter()
                .filter(|primitive| matches!(primitive, IconPrimitive::Line { .. }))
                .count(),
            2,
            "tangent icon must show both tangent segments",
        );
    }
}
