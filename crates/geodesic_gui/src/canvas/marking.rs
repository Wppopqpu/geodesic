//! Marking tool: candidate incidences, click marking, and canvas overlay.

use std::collections::{BTreeMap, BTreeSet};

use bevy::color::Alpha;
use bevy::prelude::{Color, Vec2};
use geodesic_core::{
    GeometricObject, GeometrySnapshot, Label, ProjectivePoint, Renderability, marked_line_span,
};
use geodesic_document::{MarkCommand, MarkKey, MarkOrigin, Project, merged_marks};

use crate::path_renderer::PathPainter;
use crate::state::{GuiState, MarkPending};

use super::extent::line_extension;
use super::hit::line_is_hit;
use super::paint::{affine_to_screen, affine_view, canvas_color};
use super::selection::select_canvas_object;

/// One point–trajectory pair the marking tool can show or mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IncidenceCandidate {
    pub(crate) key: MarkKey,
    /// `None` means the numeric incidence exists but has no mark yet.
    pub(crate) origin: Option<MarkOrigin>,
}

/// Every recorded mark plus every numerically incident pair in the snapshot.
pub(crate) fn incidence_candidates(
    project: &Project,
    snapshot: &GeometrySnapshot,
) -> Vec<IncidenceCandidate> {
    let mut candidates: BTreeMap<MarkKey, Option<MarkOrigin>> = merged_marks(project)
        .into_iter()
        .filter(|(key, _)| {
            project.is_visible(&key.track)
                && project.is_visible(&key.point)
                && snapshot.object(&key.track).is_some()
                && snapshot.object(&key.point).is_some()
        })
        .map(|(key, origin)| (key, Some(origin)))
        .collect();
    for (track_label, track) in snapshot.iter() {
        if !project.is_visible(track_label) {
            continue;
        }
        for (point_label, point) in snapshot.iter() {
            if !project.is_visible(point_label) {
                continue;
            }
            let GeometricObject::Point(point) = point else {
                continue;
            };
            if !track.is_incident_with(*point) {
                continue;
            }
            let key = MarkKey {
                track: track_label.clone(),
                point: point_label.clone(),
            };
            candidates.entry(key).or_insert(None);
        }
    }
    candidates
        .into_iter()
        .map(|(key, origin)| IncidenceCandidate { key, origin })
        .collect()
}

/// Handles a left click while the marking tool is active.
///
/// Holding Alt lets a directed straight object stand for its point at
/// infinity, which resolves the role ambiguity when both clicked objects are
/// lines.
pub(crate) fn handle_click(state: &mut GuiState, world: Vec2, scale: f32, alt: bool) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return;
    };
    let candidates = incidence_candidates(&state.project, &snapshot);
    let Some(label) = click_target(state, &snapshot, world, scale) else {
        state.mark_pending = None;
        "mark: no object at the cursor".clone_into(&mut state.message);
        return;
    };
    let object = snapshot.object(&label);
    let is_point = matches!(object, Some(GeometricObject::Point(_)))
        || (alt && object.is_some_and(|object| object.point_value().is_some()));
    let Some(pending) = state.mark_pending.clone() else {
        state.mark_pending = Some(MarkPending {
            label: label.clone(),
            is_point,
        });
        state.message = format!(
            "mark: selected {label}; click a {}",
            if is_point { "trajectory" } else { "point" }
        );
        return;
    };
    if pending.label == label {
        state.mark_pending = None;
        "mark: cleared".clone_into(&mut state.message);
        return;
    }
    let (point, track) = match (pending.is_point, is_point) {
        (true, false) => (pending.label, label),
        (false, true) => (label, pending.label),
        _ => {
            "mark: click one point and one trajectory".clone_into(&mut state.message);
            return;
        }
    };
    let key = MarkKey {
        track: track.clone(),
        point: point.clone(),
    };
    match candidates.iter().find(|candidate| candidate.key == key) {
        Some(IncidenceCandidate {
            origin: Some(origin),
            ..
        }) => {
            state.message = match origin {
                MarkOrigin::Automatic => {
                    format!("mark: {point} on {track} is implied by the construction")
                }
                MarkOrigin::Explicit(_) => {
                    format!("mark: {point} on {track} is already recorded")
                }
            };
            state.mark_pending = None;
            return;
        }
        Some(IncidenceCandidate { origin: None, .. }) => {}
        None => {
            let incident = snapshot
                .object(&track)
                .zip(snapshot.object(&point))
                .is_some_and(|(track, point)| {
                    point
                        .point_value()
                        .is_some_and(|point| track.is_incident_with(point))
                });
            if !incident {
                state.message = format!("mark: {point} is not incident with {track}");
                return;
            }
        }
    }
    state.message = match state.edit_mark(MarkCommand::Add {
        track,
        point,
        kind: state.mark_kind,
    }) {
        Ok(()) => "mark: recorded".to_owned(),
        Err(error) => format!("error: {error}"),
    };
    state.mark_pending = None;
}

/// Prefers the ordinary hit target, then falls back to the full supporting
/// line so incidences outside the trimmed extent remain reachable.
fn click_target(
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    world: Vec2,
    scale: f32,
) -> Option<Label> {
    select_canvas_object(&state.project, world, scale).or_else(|| {
        snapshot.iter().find_map(|(label, object)| match object {
            GeometricObject::Line(line)
                if state.project.is_visible(label) && line_is_hit(*line, world, scale) =>
            {
                Some(label.clone())
            }
            _ => None,
        })
    })
}

/// Draws a pulsing color hint around points and trajectories that still have
/// an unmarked incidence.
pub(crate) fn paint_overlay(
    painter: &mut PathPainter,
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    half: Vec2,
    origin: Vec2,
    scale: f32,
    time: f32,
) {
    let pulse = pulse_at(time);
    let candidates = incidence_candidates(&state.project, snapshot);
    let mut tracks: BTreeMap<Label, TrackHint> = BTreeMap::new();
    let mut unmarked_points: BTreeSet<Label> = BTreeSet::new();
    for candidate in &candidates {
        let Some(point) = snapshot
            .object(&candidate.key.point)
            .and_then(|object| object.point_value())
        else {
            continue;
        };
        let track = tracks.entry(candidate.key.track.clone()).or_default();
        track.points.push(point);
        if candidate.origin.is_none() {
            track.unmarked = true;
            unmarked_points.insert(candidate.key.point.clone());
        }
    }
    for label in unmarked_points {
        let Some(point) = snapshot
            .object(&label)
            .and_then(|object| object.point_value())
        else {
            continue;
        };
        let Renderability::Renderable(point) = point.renderability() else {
            continue;
        };
        let color = jittered_color(canvas_color(&state.display_style(&label)), pulse);
        hint_disk(painter, affine_to_screen(point, origin, scale), 4.0, color);
    }
    for (label, hint) in tracks {
        if !hint.unmarked {
            continue;
        }
        let Some(object) = snapshot.object(&label) else {
            continue;
        };
        let color = jittered_color(canvas_color(&state.display_style(&label)), pulse);
        hint_track(painter, object, &hint.points, half, origin, scale, color);
    }
}

/// Incidences collected for one trajectory.
#[derive(Default)]
struct TrackHint {
    points: Vec<ProjectivePoint>,
    unmarked: bool,
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "The canvas is drawn in Bevy's f32 pixel coordinates."
)]
fn hint_track(
    painter: &mut PathPainter,
    object: GeometricObject,
    points: &[ProjectivePoint],
    half: Vec2,
    origin: Vec2,
    scale: f32,
    color: Color,
) {
    let at = |point: geodesic_core::RealAffinePoint| affine_to_screen(point, origin, scale);
    match object {
        GeometricObject::Line(line) => {
            let Some((start, end)) =
                marked_line_span(line, points.iter().copied(), line_extension(scale))
            else {
                return;
            };
            hint_line(painter, at(start), at(end), color);
        }
        GeometricObject::Segment(segment) => {
            hint_line(painter, at(segment.start), at(segment.end), color);
        }
        GeometricObject::Vector(vector) => {
            hint_line(painter, at(vector.start), at(vector.end), color);
        }
        GeometricObject::Ray(ray) => {
            let start = at(ray.origin);
            let through = at(ray.through);
            if let Some(end) = super::view::clipped_ray(start, through, half) {
                hint_line(painter, start, end, color);
            }
        }
        GeometricObject::Conic(conic) => {
            let geodesic_core::ConicRenderability::Renderable(shape) = conic.renderability() else {
                return;
            };
            if let geodesic_core::AffineConic::Circle(circle) = shape {
                hint_circle(
                    painter,
                    at(circle.center),
                    (circle.radius / f64::from(scale)) as f32,
                    color,
                );
                return;
            }
            for polyline in shape.polylines(affine_view(origin, half, scale)) {
                let points: Vec<Vec2> = polyline.into_iter().map(at).collect();
                for pair in points.windows(2) {
                    painter.line(pair[0], pair[1], 1.5, color);
                }
            }
        }
        GeometricObject::CircularArc(arc) => {
            hint_arc(painter, at(arc.center), at(arc.start), at(arc.end), color);
        }
        GeometricObject::CircularSector(sector) => {
            hint_sector(
                painter,
                at(sector.center),
                at(sector.start),
                at(sector.end),
                color,
            );
        }
        GeometricObject::FilledPolygon(polygon) => {
            let vertices: Vec<Vec2> = polygon
                .vertices()
                .iter()
                .map(|vertex| at(*vertex))
                .collect();
            hint_polygon(painter, &vertices, color);
        }
        GeometricObject::Point(_) | GeometricObject::Measurement(_) => {}
    }
}

/// A slow oscillation in `[0, 1]`.
fn pulse_at(time: f32) -> f32 {
    (time * 3.0).sin() * 0.5 + 0.5
}

/// Shifts hue, saturation, lightness, and alpha around the base color.
pub(super) fn jittered_color(color: Color, pulse: f32) -> Color {
    let hsla = bevy::color::Hsla::from(color);
    Color::hsla(
        (hsla.hue + 24.0 * (pulse - 0.5)).rem_euclid(360.0),
        (hsla.saturation + 0.2 * (pulse - 0.5)).clamp(0.0, 1.0),
        (hsla.lightness + 0.3 * (pulse - 0.5)).clamp(0.0, 1.0),
        hsla.alpha * (0.6 + 0.4 * pulse),
    )
}

fn hint_line(painter: &mut PathPainter, start: Vec2, end: Vec2, color: Color) {
    painter.line(start, end, 1.5, color);
}

fn hint_disk(painter: &mut PathPainter, center: Vec2, radius: f32, color: Color) {
    painter.circle(center, radius, 1.5, color);
}

fn hint_circle(painter: &mut PathPainter, center: Vec2, radius: f32, color: Color) {
    painter.circle(center, radius, 1.5, color);
}

fn hint_arc(painter: &mut PathPainter, center: Vec2, start: Vec2, end: Vec2, color: Color) {
    painter.arc(center, start, end, 1.5, color);
}

fn hint_sector(painter: &mut PathPainter, center: Vec2, start: Vec2, end: Vec2, color: Color) {
    painter.sector(center, start, end, color.with_alpha(color.alpha() * 0.12));
    painter.arc(center, start, end, 1.5, color);
    painter.line(center, start, 1.5, color);
    painter.line(center, end, 1.5, color);
}

fn hint_polygon(painter: &mut PathPainter, vertices: &[Vec2], color: Color) {
    if vertices.len() >= 2 {
        painter.polygon_outline(vertices, 1.5, color);
    }
}
