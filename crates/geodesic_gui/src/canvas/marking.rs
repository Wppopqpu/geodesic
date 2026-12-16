//! Marking tool: candidate incidences, click marking, and canvas overlay.

use std::collections::BTreeMap;

use bevy::color::Alpha;
use bevy::prelude::Vec2;
use geodesic_core::{
    GeometricObject, GeometrySnapshot, Label, ProjectivePoint, Renderability, marked_line_span,
};
use geodesic_document::{MarkCommand, MarkKey, MarkOrigin, Project, flandre, merged_marks};

use crate::path_renderer::PathPainter;
use crate::presentation::bevy_color;
use crate::state::GuiState;

use super::extent::line_extension;
use super::hit::line_is_hit;
use super::paint::affine_to_screen;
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
pub(crate) fn handle_click(state: &mut GuiState, world: Vec2, scale: f32) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return;
    };
    let candidates = incidence_candidates(&state.project, &snapshot);
    let Some(label) = click_target(state, &snapshot, world, scale) else {
        state.mark_pending = None;
        "mark: no object at the cursor".clone_into(&mut state.message);
        return;
    };
    let is_point = matches!(snapshot.object(&label), Some(GeometricObject::Point(_)));
    let Some(pending) = state.mark_pending.clone() else {
        state.mark_pending = Some(label.clone());
        state.message = format!(
            "mark: selected {label}; click a {}",
            if is_point { "trajectory" } else { "point" }
        );
        return;
    };
    if pending == label {
        state.mark_pending = None;
        "mark: cleared".clone_into(&mut state.message);
        return;
    }
    let pending_is_point = matches!(snapshot.object(&pending), Some(GeometricObject::Point(_)));
    let (point, track) = match (pending_is_point, is_point) {
        (true, false) => (pending, label),
        (false, true) => (label, pending),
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
            state.message = format!("mark: {point} is not incident with {track}");
            return;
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

/// Draws candidate markers and light spans over every incidence.
pub(crate) fn paint_overlay(
    painter: &mut PathPainter,
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    origin: Vec2,
    scale: f32,
) {
    let candidates = incidence_candidates(&state.project, snapshot);
    let accent = bevy_color(flandre::EMPHASIS);
    let mut points_by_track: BTreeMap<Label, Vec<ProjectivePoint>> = BTreeMap::new();
    for candidate in &candidates {
        if let Some(GeometricObject::Point(point)) = snapshot.object(&candidate.key.point) {
            points_by_track
                .entry(candidate.key.track.clone())
                .or_default()
                .push(point);
        }
    }
    for (track, points) in points_by_track {
        let Some(GeometricObject::Line(line)) = snapshot.object(&track) else {
            continue;
        };
        let Some((start, end)) = marked_line_span(line, points, line_extension(scale)) else {
            continue;
        };
        painter.line(
            affine_to_screen(start, origin, scale),
            affine_to_screen(end, origin, scale),
            1.0,
            accent.with_alpha(0.25),
        );
    }
    let mut by_point: BTreeMap<Label, Option<MarkOrigin>> = BTreeMap::new();
    for candidate in candidates {
        let entry = by_point.entry(candidate.key.point).or_insert(None);
        if entry.is_none() {
            *entry = candidate.origin;
        }
    }
    for (label, mark) in by_point {
        let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
            continue;
        };
        let Renderability::Renderable(point) = point.renderability() else {
            continue;
        };
        let position = affine_to_screen(point, origin, scale);
        match mark {
            Some(MarkOrigin::Automatic) => painter.disk(position, 3.5, accent),
            Some(MarkOrigin::Explicit(_)) => painter.circle(position, 4.0, 1.5, accent),
            None => painter.circle(position, 5.5, 1.0, accent.with_alpha(0.7)),
        }
    }
}
