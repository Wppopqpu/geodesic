use super::hit::{
    bp_to_pixels, line_width_pixels, point_radius_pixels, point_radius_pixels_from_diameter,
    selection_highlight_radius, selection_highlight_width,
};
use super::view::{clipped_ray, grid_step};
use crate::path_renderer::PathPainter;
use crate::presentation::bevy_color;
use crate::state::{ActiveTool, DragPreview, GuiState};
use bevy::color::Alpha;
use bevy::prelude::*;
use geodesic_core::{GeoCommand, GeometricObject, LocusParameter, ProjectiveLine, ProjectivePoint};
use geodesic_document::{LinePattern, PointShape};

#[allow(
    clippy::cast_possible_truncation,
    reason = "Bevy's color alpha channel uses f32."
)]
pub(super) fn canvas_color(style: &geodesic_document::ObjectStyle) -> Color {
    bevy_color(&style.color).with_alpha(style.opacity.clamp(0.0, 1.0) as f32)
}

pub(super) fn selected_canvas_color(style: &geodesic_document::ObjectStyle) -> Color {
    let color = canvas_color(style);
    color.with_alpha(color.alpha() * 0.2)
}

/// Whether an object draws its highlight halo: a confirmed tool input, a
/// selected object in the move tool, or the object under the cursor.
///
/// Hover is a transient hint and never counts as a selection.
pub(super) fn is_highlighted(state: &GuiState, label: &geodesic_core::Label) -> bool {
    let confirmed = state.tool_inputs.contains(label)
        || (state.active_tool == ActiveTool::Mark
            && state
                .mark_pending
                .as_ref()
                .is_some_and(|pending| &pending.label == label));
    let selected = state.active_tool == ActiveTool::Move && state.is_selected(label);
    confirmed || selected || state.hovered.contains(label)
}

/// Halo layers for an object: one per repeated tool input, otherwise one when
/// it is hovered or selected.
pub(super) fn highlight_rings(state: &GuiState, label: &geodesic_core::Label) -> usize {
    match state.input_ring_count(label) {
        0 => usize::from(is_highlighted(state, label)),
        repeats => repeats,
    }
}

/// Halo color for one ring, lighter as the ring moves outward.
#[allow(
    clippy::cast_precision_loss,
    reason = "Ring counts are tiny compared with f32's exact integer range."
)]
fn ring_color(style: &geodesic_document::ObjectStyle, ring: usize) -> Color {
    let color = selected_canvas_color(style);
    color.with_alpha(color.alpha() / ring as f32)
}

#[allow(
    clippy::cast_precision_loss,
    reason = "Ring counts are tiny compared with f32's exact integer range."
)]
fn ring_offset(ring: usize, extra: f32) -> f32 {
    extra * ring.saturating_sub(1) as f32
}

/// Stroke width of a halo ring around a base stroke.
fn ring_width(base: f32, ring: usize) -> f32 {
    selection_highlight_width(base) + ring_offset(ring, super::SELECTION_STROKE_EXTRA_PIXELS)
}

/// Radius of a halo ring around a base marker radius.
fn ring_radius(base: f32, ring: usize) -> f32 {
    selection_highlight_radius(base) + ring_offset(ring, super::SELECTION_EXTRA_PIXELS)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Finite viewport-local pixel coordinates are converted to Bevy f32 meshes."
)]
pub(super) fn paint_scene(
    painter: &mut PathPainter,
    state: &GuiState,
    size: Vec2,
    origin: Vec2,
    scale: f32,
    palette: crate::presentation::CanvasPalette,
    time: f32,
) {
    if !scale.is_finite() || scale <= 0.0 || !origin.is_finite() || !size.is_finite() {
        return;
    }
    let half = size / 2.0;
    let show_hidden = state.hidden_ghost_opacity() > 0.0;
    if state.project.canvas.grid {
        paint_grid(painter, half, origin, scale, palette);
    }
    if state.project.canvas.axes {
        paint_axes(painter, half, origin, scale, palette);
    }
    let Some(snapshot) = state.preview_snapshot.as_ref() else {
        return;
    };
    if let Some(marquee) = state.marquee {
        paint_marquee(painter, marquee, palette);
    }
    // Painter order is explicit: grid, axes, fills, strokes, then point markers.
    paint_objects(painter, state, snapshot, show_hidden, half, origin, scale);
    if matches!(
        state.active_tool,
        ActiveTool::Point
            | ActiveTool::PointOnLocus
            | ActiveTool::Intersection
            | ActiveTool::PerpendicularFoot,
    ) {
        paint_point_preview(painter, state, half, origin, scale);
    }
    if state.active_tool == ActiveTool::Mark {
        super::marking::paint_overlay(painter, state, snapshot, half, origin, scale, time);
    }
}

/// Paints the coordinate grid at the current zoom level.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Finite viewport-local pixel coordinates are converted to Bevy f32 meshes."
)]
fn paint_grid(
    painter: &mut PathPainter,
    half: Vec2,
    origin: Vec2,
    scale: f32,
    palette: crate::presentation::CanvasPalette,
) {
    let step = f64::from(grid_step(scale));
    let spacing = step / f64::from(scale);
    let mut grid = Vec::new();
    for (vertical, extent, center) in [(true, half.x, origin.x), (false, half.y, origin.y)] {
        let start =
            ((f64::from(center) - f64::from(extent) * f64::from(scale)) / step).ceil() * step;
        let start = (start - f64::from(center)) / f64::from(scale);
        let count = (f64::from(extent) * 2.0 / spacing).ceil() as usize + 1;
        for index in 0..count {
            let coordinate = (start + index as f64 * spacing) as f32;
            grid.push(if vertical {
                (
                    Vec2::new(coordinate, -half.y),
                    Vec2::new(coordinate, half.y),
                )
            } else {
                (
                    Vec2::new(-half.x, coordinate),
                    Vec2::new(half.x, coordinate),
                )
            });
        }
    }
    painter.lines(grid, 1.0, palette.grid);
}

/// Paints the coordinate axes when they cross the viewport.
fn paint_axes(
    painter: &mut PathPainter,
    half: Vec2,
    origin: Vec2,
    scale: f32,
    palette: crate::presentation::CanvasPalette,
) {
    let zero = -origin / scale;
    let mut axes = Vec::new();
    if zero.y.abs() <= half.y {
        axes.push((Vec2::new(-half.x, zero.y), Vec2::new(half.x, zero.y)));
    }
    if zero.x.abs() <= half.x {
        axes.push((Vec2::new(zero.x, -half.y), Vec2::new(zero.x, half.y)));
    }
    painter.lines(axes, 1.0, palette.axes);
}

/// Paints the selection rectangle.
fn paint_marquee(
    painter: &mut PathPainter,
    marquee: crate::state::Marquee,
    palette: crate::presentation::CanvasPalette,
) {
    let (minimum, maximum) = marquee.bounds();
    let color = palette.axes.with_alpha(0.6);
    painter.line(minimum, Vec2::new(maximum.x, minimum.y), 1.0, color);
    painter.line(Vec2::new(maximum.x, minimum.y), maximum, 1.0, color);
    painter.line(maximum, Vec2::new(minimum.x, maximum.y), 1.0, color);
    painter.line(Vec2::new(minimum.x, maximum.y), minimum, 1.0, color);
}

/// Paints every evaluated object in the order the painter layers them.
fn paint_objects(
    painter: &mut PathPainter,
    state: &GuiState,
    snapshot: &geodesic_core::GeometrySnapshot,
    show_hidden: bool,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    paint_filled_polygons(painter, state, snapshot, show_hidden, origin, scale);
    paint_strokes(painter, state, snapshot, show_hidden, half, origin, scale);
    paint_points(painter, state, snapshot, show_hidden, half, origin, scale);
}

/// Paints filled polygons below every stroke.
fn paint_filled_polygons(
    painter: &mut PathPainter,
    state: &GuiState,
    snapshot: &geodesic_core::GeometrySnapshot,
    show_hidden: bool,
    origin: Vec2,
    scale: f32,
) {
    for (label, object) in snapshot.iter() {
        if !show_hidden && !state.project.is_visible(label) {
            continue;
        }
        if let GeometricObject::FilledPolygon(polygon) = object {
            paint_filled_polygon(painter, state, label, polygon, origin, scale);
        }
    }
}

/// Paints straight and curved strokes.
fn paint_strokes(
    painter: &mut PathPainter,
    state: &GuiState,
    snapshot: &geodesic_core::GeometrySnapshot,
    show_hidden: bool,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    for (label, object) in snapshot.iter() {
        if !show_hidden && !state.project.is_visible(label) {
            continue;
        }
        match object {
            GeometricObject::Line(line) => {
                paint_line(painter, state, snapshot, label, *line, half, origin, scale);
            }
            GeometricObject::Segment(segment) => {
                paint_bounded_line(
                    painter,
                    state,
                    label,
                    segment.start,
                    segment.end,
                    origin,
                    scale,
                );
            }
            GeometricObject::Ray(ray) => {
                paint_ray(painter, state, label, *ray, half, origin, scale);
            }
            GeometricObject::Vector(vector) => {
                paint_vector(painter, state, label, *vector, origin, scale);
            }
            GeometricObject::Conic(conic) => {
                paint_conic(painter, state, label, *conic, half, origin, scale);
            }
            GeometricObject::CircularArc(arc) => {
                paint_arc(painter, state, label, *arc, origin, scale);
            }
            GeometricObject::CircularSector(sector) => {
                paint_sector(painter, state, label, *sector, origin, scale);
            }
            GeometricObject::Point(_)
            | GeometricObject::FilledPolygon(_)
            | GeometricObject::Measurement(_) => {}
        }
    }
}

/// Paints point markers above every stroke.
fn paint_points(
    painter: &mut PathPainter,
    state: &GuiState,
    snapshot: &geodesic_core::GeometrySnapshot,
    show_hidden: bool,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    for (label, object) in snapshot.iter() {
        if !show_hidden && !state.project.is_visible(label) {
            continue;
        }
        if let GeometricObject::Point(point) = object {
            paint_point(painter, state, label, *point, half, origin, scale);
        }
    }
}

/// Evaluates the project with any active drag preview applied.
pub(crate) fn preview_snapshot(state: &GuiState) -> Option<geodesic_core::GeometrySnapshot> {
    let Some(preview) = state.preview.as_ref() else {
        return state.project.construction.evaluate().ok();
    };
    let command = match preview {
        DragPreview::Point { label, point } => GeoCommand::MovePoint {
            label: label.clone(),
            point: *point,
        },
        DragPreview::Line { label, line } => GeoCommand::MoveLine {
            label: label.clone(),
            line: *line,
        },
        DragPreview::ConstrainedPoint {
            label, parameter, ..
        } => GeoCommand::MovePointOnLocus {
            label: label.clone(),
            parameter: LocusParameter::real(*parameter),
        },
        DragPreview::Polygon { label, delta } => GeoCommand::TranslateFilledPolygon {
            label: label.clone(),
            dx: f64::from(delta.x),
            dy: f64::from(delta.y),
        },
    };
    state.project.construction.evaluate_preview(command).ok()
}

/// Keeps the shared preview snapshot current for the painter and captions.
///
/// It is written only when it changes, so idle frames leave
/// [`GuiState`] untouched and the canvas can skip rebuilding its mesh.
pub(crate) fn refresh_preview_snapshot(mut state: ResMut<GuiState>) {
    if !state.is_changed() && state.preview_snapshot.is_some() {
        return;
    }
    let snapshot = preview_snapshot(&state);
    if state.preview_snapshot != snapshot {
        state.preview_snapshot = snapshot;
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Viewport-local mesh coordinates use f32."
)]
pub(super) fn affine_to_screen(
    point: geodesic_core::RealAffinePoint,
    origin: Vec2,
    scale: f32,
) -> Vec2 {
    Vec2::new(
        ((point.x - f64::from(origin.x)) / f64::from(scale)) as f32,
        ((point.y - f64::from(origin.y)) / f64::from(scale)) as f32,
    )
}

/// The world-coordinate window covered by a viewport.
pub(super) fn affine_view(origin: Vec2, half: Vec2, scale: f32) -> geodesic_core::AffineView {
    geodesic_core::AffineView {
        center: geodesic_core::RealAffinePoint {
            x: f64::from(origin.x),
            y: f64::from(origin.y),
        },
        half_width: f64::from(half.x) * f64::from(scale),
        half_height: f64::from(half.y) * f64::from(scale),
    }
}

pub(super) fn paint_filled_polygon(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    polygon: &geodesic_core::FilledPolygon,
    origin: Vec2,
    scale: f32,
) {
    let style = state.display_style(label);
    let color = canvas_color(&style);
    let vertices: Vec<_> = polygon
        .vertices()
        .iter()
        .map(|point| affine_to_screen(*point, origin, scale))
        .collect();
    let width = line_width_pixels(style.line_width);
    for ring in (1..=highlight_rings(state, label)).rev() {
        painter.polygon_outline(&vertices, ring_width(width, ring), ring_color(&style, ring));
    }
    painter.polygon(&vertices, color.with_alpha(color.alpha() * 0.25));
}

pub(super) fn paint_bounded_line(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    origin: Vec2,
    scale: f32,
) {
    let start = affine_to_screen(start, origin, scale);
    let end = affine_to_screen(end, origin, scale);
    let style = state.display_style(label);
    let width = line_width_pixels(style.line_width);
    for ring in (1..=highlight_rings(state, label)).rev() {
        painter.line(
            start,
            end,
            ring_width(width, ring),
            ring_color(&style, ring),
        );
    }
    paint_styled_line(
        painter,
        start,
        end,
        width,
        canvas_color(&style),
        style.line_pattern,
    );
}

pub(super) fn paint_styled_line(
    painter: &mut PathPainter,
    start: Vec2,
    end: Vec2,
    width: f32,
    color: Color,
    pattern: LinePattern,
) {
    paint_styled_stroke(painter, &[start, end], width, color, pattern);
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "The segment count is clamped before conversion to an index."
)]
pub(super) fn arc_points(center: Vec2, radius: f32, start_angle: f32, sweep: f32) -> Vec<Vec2> {
    let tau = std::f32::consts::TAU;
    let clamped_sweep = sweep.clamp(0.0, tau);
    let segments = ((clamped_sweep * radius / 0.1).sqrt() * 2.0)
        .ceil()
        .clamp(8.0, 512.0) as usize;
    (0..=segments)
        .map(|index| {
            let angle = start_angle + clamped_sweep * index as f32 / segments as f32;
            center + Vec2::new(angle.cos(), angle.sin()) * radius
        })
        .collect()
}

pub(super) fn flattened_arc_points(center: Vec2, start: Vec2, end: Vec2) -> Vec<Vec2> {
    let radius = start.distance(center);
    let start_angle = (start.y - center.y).atan2(start.x - center.x);
    let tau = std::f32::consts::TAU;
    let mut sweep = (end.y - center.y).atan2(end.x - center.x) - start_angle;
    while sweep <= 0.0 {
        sweep += tau;
    }
    arc_points(center, radius, start_angle, sweep)
}

pub(super) fn flattened_circle_points(center: Vec2, radius: f32) -> Vec<Vec2> {
    arc_points(center, radius, 0.0, std::f32::consts::TAU)
}

pub(super) fn paint_styled_stroke(
    painter: &mut PathPainter,
    points: &[Vec2],
    width: f32,
    color: Color,
    pattern: LinePattern,
) {
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    // Stroke widths scale inside the painter; pattern lengths are scaled here.
    let draw_scale = painter.draw_scale();
    match pattern {
        LinePattern::Solid => {
            let mut from = first;
            for &to in rest {
                painter.line(from, to, width, color);
                from = to;
            }
        }
        LinePattern::Dashed => paint_dashed_stroke(
            painter,
            first,
            rest,
            width,
            color,
            bp_to_pixels(geodesic_document::flandre::DASHED_BP.0) * draw_scale,
            bp_to_pixels(geodesic_document::flandre::DASHED_BP.1) * draw_scale,
        ),
        LinePattern::Dotted => paint_dotted_stroke(painter, first, rest, width, color),
    }
}

/// Draws Asymptote's `dotted` pattern: round dots one pen width across.
pub(super) fn paint_dotted_stroke(
    painter: &mut PathPainter,
    first: Vec2,
    rest: &[Vec2],
    width: f32,
    color: Color,
) {
    let gap = bp_to_pixels(geodesic_document::flandre::DOTTED_BP.1) * painter.draw_scale();
    if gap <= f32::EPSILON {
        return;
    }
    let radius = width / 2.0;
    painter.disk(first, radius, color);
    let mut previous = first;
    let mut remaining = gap;
    for &segment_end in rest {
        let segment = segment_end - previous;
        let length = segment.length();
        if length <= f32::EPSILON {
            continue;
        }
        let unit = segment / length;
        let mut position = 0.0;
        while position + remaining <= length {
            position += remaining;
            painter.disk(previous + unit * position, radius, color);
            remaining = gap;
        }
        remaining -= length - position;
        previous = segment_end;
    }
}

/// Dash/gap progress across the segments of one stroke.
struct DashState {
    draw: bool,
    remaining: f32,
    dash: f32,
    gap: f32,
}

impl DashState {
    fn new(dash: f32, gap: f32) -> Self {
        Self {
            draw: true,
            remaining: dash,
            dash,
            gap,
        }
    }

    /// Flips between drawing a dash and skipping a gap.
    fn flip(&mut self) {
        self.draw = !self.draw;
        self.remaining = if self.draw { self.dash } else { self.gap };
    }
}

pub(super) fn paint_dashed_stroke(
    painter: &mut PathPainter,
    first: Vec2,
    rest: &[Vec2],
    width: f32,
    color: Color,
    dash: f32,
    gap: f32,
) {
    let mut state = DashState::new(dash, gap);
    let mut segment_start = first;
    for &segment_end in rest {
        paint_dashed_segment(
            painter,
            segment_start,
            segment_end,
            width,
            color,
            &mut state,
        );
        segment_start = segment_end;
    }
}

/// Draws one segment, continuing the dash pattern from the previous segment.
fn paint_dashed_segment(
    painter: &mut PathPainter,
    segment_start: Vec2,
    segment_end: Vec2,
    width: f32,
    color: Color,
    state: &mut DashState,
) {
    let segment = segment_end - segment_start;
    let length = segment.length();
    if length <= f32::EPSILON {
        return;
    }
    let unit = segment / length;
    let mut drawn_from = segment_start;
    let mut position = 0.0;
    while position < length {
        let left = length - position;
        if state.remaining <= left {
            let drawn_to = drawn_from + unit * state.remaining;
            if state.draw {
                painter.line(drawn_from, drawn_to, width, color);
            }
            position += state.remaining;
            drawn_from = drawn_to;
            state.flip();
        } else {
            if state.draw {
                painter.line(drawn_from, segment_end, width, color);
            }
            state.remaining -= left;
            position = length;
        }
    }
}

pub(super) fn paint_ray(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    ray: geodesic_core::AffineRay,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    let start = affine_to_screen(ray.origin, origin, scale);
    let through = affine_to_screen(ray.through, origin, scale);
    let Some(end) = clipped_ray(start, through, half) else {
        return;
    };
    paint_bounded_line(
        painter,
        state,
        label,
        ray.origin,
        geodesic_core::RealAffinePoint {
            x: f64::from(end.x.mul_add(scale, origin.x)),
            y: f64::from(end.y.mul_add(scale, origin.y)),
        },
        origin,
        scale,
    );
}

pub(super) fn paint_vector(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    vector: geodesic_core::AffineVector,
    origin: Vec2,
    scale: f32,
) {
    paint_bounded_line(
        painter,
        state,
        label,
        vector.start,
        vector.end,
        origin,
        scale,
    );
    let start = affine_to_screen(vector.start, origin, scale);
    let end = affine_to_screen(vector.end, origin, scale);
    let direction = end - start;
    let Some(unit) = direction.try_normalize() else {
        return;
    };
    let style = state.display_style(label);
    let head = ((12.0 + line_width_pixels(style.line_width) * 2.0) * painter.draw_scale())
        .min(direction.length() / 2.0);
    let base = end - unit * head;
    let offset = unit.perp() * (head / 2.0);
    painter.triangle(end, base + offset, base - offset, canvas_color(&style));
}

pub(super) fn paint_conic(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    conic: geodesic_core::ComplexProjectiveConic,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    let geodesic_core::ConicRenderability::Renderable(shape) = conic.renderability() else {
        return;
    };
    let style = state.display_style(label);
    if let geodesic_core::AffineConic::Circle(circle) = shape {
        paint_conic_circle(painter, state, label, &style, circle, origin, scale);
        return;
    }
    for polyline in shape.polylines(affine_view(origin, half, scale)) {
        let points: Vec<Vec2> = polyline
            .into_iter()
            .map(|point| affine_to_screen(point, origin, scale))
            .collect();
        paint_conic_polyline(painter, state, label, &style, &points);
    }
}

/// Paints one sampled conic branch: a dot for a single point, a stroke otherwise.
fn paint_conic_polyline(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    style: &geodesic_document::ObjectStyle,
    points: &[Vec2],
) {
    let width = line_width_pixels(style.line_width);
    let Some((&first, _)) = points.split_first() else {
        return;
    };
    if points.len() == 1 {
        painter.circle(first, width, width, canvas_color(style));
        return;
    }
    for ring in (1..=highlight_rings(state, label)).rev() {
        paint_styled_stroke(
            painter,
            points,
            ring_width(width, ring),
            ring_color(style, ring),
            style.line_pattern,
        );
    }
    paint_styled_stroke(
        painter,
        points,
        width,
        canvas_color(style),
        style.line_pattern,
    );
}

/// Paints a circular conic, whose locus is a plain circle.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas rendering uses Bevy f32 mesh coordinates."
)]
fn paint_conic_circle(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    style: &geodesic_document::ObjectStyle,
    circle: geodesic_core::AffineCircle,
    origin: Vec2,
    scale: f32,
) {
    let center = affine_to_screen(circle.center, origin, scale);
    let radius = circle.radius as f32 / scale;
    if !radius.is_finite() {
        return;
    }
    let width = line_width_pixels(style.line_width);
    for ring in (1..=highlight_rings(state, label)).rev() {
        painter.circle(
            center,
            radius,
            ring_width(width, ring),
            ring_color(style, ring),
        );
    }
    match style.line_pattern {
        LinePattern::Solid => painter.circle(
            center,
            radius,
            line_width_pixels(style.line_width),
            canvas_color(style),
        ),
        LinePattern::Dashed | LinePattern::Dotted => paint_styled_stroke(
            painter,
            &flattened_circle_points(center, radius),
            line_width_pixels(style.line_width),
            canvas_color(style),
            style.line_pattern,
        ),
    }
}

pub(super) fn paint_arc(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    arc: geodesic_core::AffineCircularArc,
    origin: Vec2,
    scale: f32,
) {
    let style = state.display_style(label);
    let center = affine_to_screen(arc.center, origin, scale);
    let start = affine_to_screen(arc.start, origin, scale);
    let end = affine_to_screen(arc.end, origin, scale);
    let width = line_width_pixels(style.line_width);
    for ring in (1..=highlight_rings(state, label)).rev() {
        painter.arc(
            center,
            start,
            end,
            ring_width(width, ring),
            ring_color(&style, ring),
        );
    }
    match style.line_pattern {
        LinePattern::Solid => painter.arc(
            center,
            start,
            end,
            line_width_pixels(style.line_width),
            canvas_color(&style),
        ),
        LinePattern::Dashed | LinePattern::Dotted => paint_styled_stroke(
            painter,
            &flattened_arc_points(center, start, end),
            line_width_pixels(style.line_width),
            canvas_color(&style),
            style.line_pattern,
        ),
    }
}

pub(super) fn paint_sector(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    sector: geodesic_core::AffineCircularSector,
    origin: Vec2,
    scale: f32,
) {
    let style = state.display_style(label);
    let center = affine_to_screen(sector.center, origin, scale);
    let start = affine_to_screen(sector.start, origin, scale);
    let end = affine_to_screen(sector.end, origin, scale);
    let color = canvas_color(&style);
    paint_sector_rings(painter, state, label, &style, center, start, end);
    painter.sector(center, start, end, color.with_alpha(color.alpha() * 0.25));
    paint_sector_outline(painter, &style, center, start, end, color);
}

/// Paints the highlight rings around a sector's arc and radii.
fn paint_sector_rings(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    style: &geodesic_document::ObjectStyle,
    center: Vec2,
    start: Vec2,
    end: Vec2,
) {
    let width = line_width_pixels(style.line_width);
    for ring in (1..=highlight_rings(state, label)).rev() {
        let highlight = ring_width(width, ring);
        let highlight_color = ring_color(style, ring);
        painter.arc(center, start, end, highlight, highlight_color);
        painter.line(center, start, highlight, highlight_color);
        painter.line(center, end, highlight, highlight_color);
    }
}

/// Paints a sector's arc and radii with its line pattern.
fn paint_sector_outline(
    painter: &mut PathPainter,
    style: &geodesic_document::ObjectStyle,
    center: Vec2,
    start: Vec2,
    end: Vec2,
    color: Color,
) {
    let width = line_width_pixels(style.line_width);
    match style.line_pattern {
        LinePattern::Solid => {
            painter.arc(center, start, end, width, color);
            painter.line(center, start, width, color);
            painter.line(center, end, width, color);
        }
        LinePattern::Dashed | LinePattern::Dotted => {
            paint_styled_stroke(
                painter,
                &flattened_arc_points(center, start, end),
                width,
                color,
                style.line_pattern,
            );
            paint_styled_line(painter, center, start, width, color, style.line_pattern);
            paint_styled_line(painter, center, end, width, color, style.line_pattern);
        }
    }
}

/// Draws the actual point a cursor tool would define at 50% opacity.
fn paint_point_preview(
    painter: &mut PathPainter,
    state: &GuiState,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    let Some(world) = state.cursor_world else {
        return;
    };
    let points = super::tools::tool_point_preview(state, world, scale);
    if points.is_empty() {
        return;
    }
    let style =
        geodesic_document::ObjectStyle::default_for(geodesic_document::StyleCategory::Point);
    let color = canvas_color(&style);
    let color = color.with_alpha(color.alpha() * 0.5);
    let radius = point_radius_pixels_from_diameter(style.point_diameter);
    for point in points {
        let geodesic_core::Renderability::Renderable(point) = point.renderability() else {
            continue;
        };
        let center = affine_to_screen(point, origin, scale);
        if !center.is_finite() || (center.abs() - half).max_element() > radius + 1.0 {
            continue;
        }
        painter.disk(center, radius, color);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas rendering uses Bevy f32 mesh coordinates."
)]
pub(super) fn paint_point(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    point: ProjectivePoint,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    let geodesic_core::Renderability::Renderable(point) = point.renderability() else {
        return;
    };
    let center = Vec2::new(
        ((point.x - f64::from(origin.x)) / f64::from(scale)) as f32,
        ((point.y - f64::from(origin.y)) / f64::from(scale)) as f32,
    );
    let radius = point_radius_pixels(&state.project, label);
    let highlight = selection_highlight_radius(radius);
    if !center.is_finite() || (center.abs() - half).max_element() > highlight + 1.0 {
        return;
    }
    let style = state.display_style(label);
    let color = canvas_color(&style);
    let rings = highlight_rings(state, label);
    for ring in (1..=rings).rev() {
        painter.disk(center, ring_radius(radius, ring), ring_color(&style, ring));
    }
    if rings > 0 {
        painter.circle(center, highlight, 2.0, color);
    }
    paint_point_marker(painter, center, radius, color, style.point_shape);
}

/// Paints a point's marker in the shape its style asks for.
fn paint_point_marker(
    painter: &mut PathPainter,
    center: Vec2,
    radius: f32,
    color: Color,
    shape: PointShape,
) {
    // `disk` applies the draw scale itself; polygon markers are sized here.
    let marker = radius * painter.draw_scale();
    match shape {
        PointShape::Circle => {
            painter.disk(center, radius, color);
        }
        PointShape::Square => painter.polygon(
            &[
                center + Vec2::new(-marker, -marker),
                center + Vec2::new(marker, -marker),
                center + Vec2::new(marker, marker),
                center + Vec2::new(-marker, marker),
            ],
            color,
        ),
        PointShape::Diamond => painter.polygon(
            &[
                center + Vec2::new(0.0, -marker),
                center + Vec2::new(marker, 0.0),
                center + Vec2::new(0.0, marker),
                center + Vec2::new(-marker, 0.0),
            ],
            color,
        ),
        PointShape::Triangle => painter.triangle(
            center + Vec2::new(0.0, -marker),
            center + Vec2::new(marker, marker),
            center + Vec2::new(-marker, marker),
            color,
        ),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
    reason = "Transform in f64 before producing viewport-local f32 coefficients, and one painter call needs the view and snapshot context."
)]
pub(super) fn paint_line(
    painter: &mut PathPainter,
    state: &GuiState,
    snapshot: &geodesic_core::GeometrySnapshot,
    label: &geodesic_core::Label,
    line: ProjectiveLine,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    let visible =
        super::extent::rendered_line(&state.project, snapshot, label, line, half, origin, scale);
    let style = state.display_style(label);
    let width = line_width_pixels(style.line_width);
    if let Some((start, end)) = visible {
        for ring in (1..=highlight_rings(state, label)).rev() {
            painter.line(
                start,
                end,
                ring_width(width, ring),
                ring_color(&style, ring),
            );
        }
        paint_styled_line(
            painter,
            start,
            end,
            width,
            canvas_color(&style),
            style.line_pattern,
        );
    }
    let segments = super::extent::hidden_line_segments(
        &state.project,
        snapshot,
        label,
        line,
        half,
        origin,
        scale,
    );
    let proximity = state.cursor_world.map(|cursor_world| {
        super::extent::reveal_factor(Some(cursor_world), origin, scale, &segments)
    });
    let hidden = !state.project.is_visible(label);
    let alpha = if hidden {
        let base = state.base_style(label);
        base.opacity as f32
            * super::extent::hidden_reveal_opacity(state.hidden_ghost_opacity(), proximity)
    } else {
        // The trimmed-away continuation keeps a minimum reveal so the extent of
        // a line stays discoverable, and brightens as the pointer approaches.
        // The Move tool only reveals it while the pointer is on the canvas.
        if state.active_tool == ActiveTool::Move && state.cursor_world.is_none() {
            return;
        }
        style.opacity as f32 * super::extent::reveal_opacity(proximity.unwrap_or(0.0))
    };
    let color = canvas_color(&style).with_alpha(alpha);
    for (start, end) in segments {
        paint_styled_line(painter, start, end, width, color, style.line_pattern);
    }
}
