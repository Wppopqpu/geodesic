//! Marking tool: candidate incidences, click marking, and canvas overlay.

use std::collections::{BTreeMap, BTreeSet};

use crate::geodesic_core::{
    GeometricObject, GeometrySnapshot, Label, ProjectivePoint, Renderability, marked_line_span,
};
use crate::geodesic_document::{
    MarkCommand, MarkKey, MarkOrigin, MarkRelation, Project, merged_marks,
};
use bevy::color::Alpha;
use bevy::prelude::{Color, Vec2};

use crate::path_renderer::PathPainter;
use crate::state::{GuiState, MarkPending};

use super::extent::line_extension;
use super::hit::line_is_hit;
use super::paint::{affine_to_screen, affine_view};
use super::selection::canvas_candidates;

/// One point-trajectory pair the marking tool can show or mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IncidenceCandidate {
    pub(crate) key: MarkKey,
    /// `None` means the numeric incidence exists but has no mark yet.
    pub(crate) origin: Option<MarkOrigin>,
}

/// One line/conic pair the marking tool can show or mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TangencyCandidate {
    pub(crate) tangent: Label,
    pub(crate) conic: Label,
    /// `None` means the numeric tangency exists but has no mark yet.
    pub(crate) origin: Option<MarkOrigin>,
}

/// Whether a label evaluates to a filled polygon.
///
/// Polygons are excluded from the Mark tool in either role, while other
/// canvas features keep their polygon incidence and hit testing.
fn is_polygon(snapshot: &GeometrySnapshot, label: &Label) -> bool {
    matches!(
        snapshot.object(label),
        Some(GeometricObject::FilledPolygon(_)),
    )
}

/// Every recorded mark plus every numerically incident pair in the snapshot.
///
/// Pairs involving a polygon are excluded, including explicit marks kept in
/// the document from before polygons were removed from the tool.
pub(crate) fn incidence_candidates(
    project: &Project,
    snapshot: &GeometrySnapshot,
) -> Vec<IncidenceCandidate> {
    let mut candidates = explicit_incidence_candidates(project, snapshot);
    for (track_label, track) in snapshot.iter() {
        if !usable_mark_label(project, snapshot, track_label) {
            continue;
        }
        for (point_label, point) in snapshot.iter() {
            if !usable_mark_label(project, snapshot, point_label) {
                continue;
            }
            let GeometricObject::Point(point) = point else {
                continue;
            };
            if !track.is_incident_with(*point) {
                continue;
            }
            candidates
                .entry(MarkKey {
                    track: track_label.clone(),
                    point: point_label.clone(),
                })
                .or_insert(None);
        }
    }
    candidates
        .into_iter()
        .map(|(key, origin)| IncidenceCandidate { key, origin })
        .collect()
}

/// Every recorded mark plus every numerically tangent visible line/conic pair.
pub(crate) fn tangency_candidates(
    project: &Project,
    snapshot: &GeometrySnapshot,
) -> Vec<TangencyCandidate> {
    let mut candidates = explicit_tangency_candidates(project, snapshot);
    for (tangent_label, tangent) in snapshot.iter() {
        if !matches!(tangent, GeometricObject::Line(_))
            || !usable_mark_label(project, snapshot, tangent_label)
        {
            continue;
        }
        for (conic_label, conic) in snapshot.iter() {
            if !matches!(conic, GeometricObject::Conic(_))
                || !usable_mark_label(project, snapshot, conic_label)
                || !is_tangent(snapshot, tangent_label, conic_label)
            {
                continue;
            }
            candidates
                .entry((tangent_label.clone(), conic_label.clone()))
                .or_insert(None);
        }
    }
    candidates
        .into_iter()
        .map(|((tangent, conic), origin)| TangencyCandidate {
            tangent,
            conic,
            origin,
        })
        .collect()
}

fn explicit_incidence_candidates(
    project: &Project,
    snapshot: &GeometrySnapshot,
) -> BTreeMap<MarkKey, Option<MarkOrigin>> {
    merged_marks(project)
        .into_iter()
        .filter_map(|(relation, origin)| {
            let MarkRelation::Incidence(key) = relation else {
                return None;
            };
            if usable_mark_label(project, snapshot, &key.track)
                && usable_mark_label(project, snapshot, &key.point)
            {
                Some((key, Some(origin)))
            } else {
                None
            }
        })
        .collect()
}

fn explicit_tangency_candidates(
    project: &Project,
    snapshot: &GeometrySnapshot,
) -> BTreeMap<(Label, Label), Option<MarkOrigin>> {
    merged_marks(project)
        .into_iter()
        .filter_map(|(relation, origin)| {
            let MarkRelation::Tangency { tangent, conic } = relation else {
                return None;
            };
            if !usable_mark_label(project, snapshot, &tangent)
                || !usable_mark_label(project, snapshot, &conic)
                || !matches!(snapshot.object(&tangent), Some(GeometricObject::Line(_)))
                || !matches!(snapshot.object(&conic), Some(GeometricObject::Conic(_)))
            {
                return None;
            }
            Some(((tangent, conic), Some(origin)))
        })
        .collect()
}

fn usable_mark_label(project: &Project, snapshot: &GeometrySnapshot, label: &Label) -> bool {
    !is_polygon(snapshot, label) && project.is_visible(label) && snapshot.object(label).is_some()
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
        state.set_info(state.text("error-mark-no-object"));
        return;
    };
    let is_point = is_point_target(&snapshot, &label, alt);
    let Some(pending) = state.mark_pending.clone() else {
        begin_mark(state, label, is_point);
        return;
    };
    if pending.label == label {
        state.mark_pending = None;
        state.set_info(state.text("mark-cleared"));
        return;
    }
    if !pending.is_point
        && !is_point
        && let Some((tangent, conic)) = line_conic_pair(&snapshot, &pending.label, &label)
    {
        if !is_tangent(&snapshot, &tangent, &conic) {
            state.set_error(state.text("error-mark-not-tangent"));
            return;
        }
        let relation = MarkRelation::tangency(tangent, conic);
        if let Some(origin) = merged_marks(&state.project).get(&relation).copied() {
            state.set_info(tangency_origin_message(state, origin, &relation));
            state.mark_pending = None;
            return;
        }
        record_tangency(state, relation);
        return;
    }
    finish_mark(state, &snapshot, &candidates, pending, label, is_point);
}

fn finish_mark(
    state: &mut GuiState,
    snapshot: &GeometrySnapshot,
    candidates: &[IncidenceCandidate],
    pending: MarkPending,
    label: Label,
    is_point: bool,
) {
    let Some(pair) = pending_pair(state, pending, label, is_point) else {
        return;
    };
    let existing = candidates.iter().find(|candidate| candidate.key == pair);
    if let Some(origin) = existing.and_then(|candidate| candidate.origin) {
        state.set_info(origin_message(state, origin, &pair));
        state.mark_pending = None;
        return;
    }
    if existing.is_none() && !is_incident(snapshot, &pair) {
        state.set_error(state.text_args(
            "error-mark-not-incident",
            &[
                ("point", pair.point.to_string()),
                ("track", pair.track.to_string()),
            ],
        ));
        return;
    }
    record_mark(state, pair);
}

/// Whether the clicked object can serve as the point side of a mark.
fn is_point_target(snapshot: &GeometrySnapshot, label: &Label, alt: bool) -> bool {
    let object = snapshot.object(label);
    matches!(object, Some(GeometricObject::Point(_)))
        || (alt && object.map(|object| object.point_value()).is_some())
}

/// Stores the first half of a mark and prompts for the other half.
fn begin_mark(state: &mut GuiState, label: Label, is_point: bool) {
    state.set_info(state.text_args(
        "mark-select",
        &[
            ("label", label.to_string()),
            (
                "kind",
                state.text(if is_point {
                    "mark-select-trajectory"
                } else {
                    "mark-select-point"
                }),
            ),
        ],
    ));
    state.mark_pending = Some(MarkPending { label, is_point });
}

/// Resolves the pending half and the clicked half into one point/trajectory
/// pair, or reports that the two clicks cannot be paired.
fn pending_pair(
    state: &mut GuiState,
    pending: MarkPending,
    label: Label,
    is_point: bool,
) -> Option<MarkKey> {
    match (pending.is_point, is_point) {
        (true, false) => Some(MarkKey {
            track: label,
            point: pending.label,
        }),
        (false, true) => Some(MarkKey {
            track: pending.label,
            point: label,
        }),
        _ => {
            state.set_info(state.text("mark-select-one-each"));
            None
        }
    }
}

/// The message shown when the clicked pair is already known.
fn origin_message(state: &GuiState, origin: MarkOrigin, pair: &MarkKey) -> String {
    let point = &pair.point;
    let track = &pair.track;
    match origin {
        MarkOrigin::Automatic => state.text_args(
            "mark-implied",
            &[("point", point.to_string()), ("track", track.to_string())],
        ),
        MarkOrigin::Explicit(_) => state.text_args(
            "mark-recorded-pair",
            &[("point", point.to_string()), ("track", track.to_string())],
        ),
    }
}

/// Returns a line/conic pair in the canonical tangency relation order.
fn line_conic_pair(
    snapshot: &GeometrySnapshot,
    first: &Label,
    second: &Label,
) -> Option<(Label, Label)> {
    match (snapshot.object(first), snapshot.object(second)) {
        (Some(GeometricObject::Line(_)), Some(GeometricObject::Conic(_))) => {
            Some((first.clone(), second.clone()))
        }
        (Some(GeometricObject::Conic(_)), Some(GeometricObject::Line(_))) => {
            Some((second.clone(), first.clone()))
        }
        _ => None,
    }
}

/// Whether the current line/conic pair has a real verified contact.
fn is_tangent(snapshot: &GeometrySnapshot, tangent: &Label, conic: &Label) -> bool {
    let (Some(GeometricObject::Line(line)), Some(GeometricObject::Conic(conic))) =
        (snapshot.object(tangent), snapshot.object(conic))
    else {
        return false;
    };
    conic.tangent_point(line).is_ok()
}

fn tangency_origin_message(
    state: &GuiState,
    origin: MarkOrigin,
    relation: &MarkRelation,
) -> String {
    let MarkRelation::Tangency { tangent, conic } = relation else {
        return state.text("mark-recorded");
    };
    match origin {
        MarkOrigin::Automatic => state.text_args(
            "mark-tangent-implied",
            &[
                ("tangent", tangent.to_string()),
                ("conic", conic.to_string()),
            ],
        ),
        MarkOrigin::Explicit(_) => state.text_args(
            "mark-tangent-recorded",
            &[
                ("tangent", tangent.to_string()),
                ("conic", conic.to_string()),
            ],
        ),
    }
}

/// Whether the point numerically lies on the trajectory.
fn is_incident(snapshot: &GeometrySnapshot, pair: &MarkKey) -> bool {
    snapshot
        .object(&pair.track)
        .zip(snapshot.object(&pair.point))
        .is_some_and(|(track, point)| {
            point
                .point_value()
                .is_some_and(|point| track.is_incident_with(point))
        })
}

/// Records a new mark and reports the result.
fn record_mark(state: &mut GuiState, pair: MarkKey) {
    let kind = state.mark_kind;
    match state.edit_mark(MarkCommand::Add {
        track: pair.track,
        point: pair.point,
        kind,
    }) {
        Ok(()) => state.set_info(state.text("mark-recorded")),
        Err(error) => state.set_error(state.error_detail(&error)),
    }
    state.mark_pending = None;
}

/// Records a verified user-authored tangent relation.
fn record_tangency(state: &mut GuiState, relation: MarkRelation) {
    let MarkRelation::Tangency { tangent, conic } = relation else {
        return;
    };
    let kind = state.mark_kind;
    match state.edit_mark(MarkCommand::AddTangency {
        tangent,
        conic,
        kind,
    }) {
        Ok(()) => state.set_info(state.text("mark-recorded")),
        Err(error) => state.set_error(state.error_detail(&error)),
    }
    state.mark_pending = None;
}

/// Prefers the ordinary hit target, then falls back to the full supporting
/// line so incidences outside the trimmed extent remain reachable.
///
/// Polygons are skipped, so a polygon under the cursor is never selected as a
/// mark role even when it overlaps another hit object.
fn click_target(
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    world: Vec2,
    scale: f32,
) -> Option<Label> {
    canvas_candidates(&state.project, world, scale, state.selection_radius)
        .into_iter()
        .find(|label| !is_polygon(snapshot, label))
        .or_else(|| {
            snapshot.iter().find_map(|(label, object)| match object {
                GeometricObject::Line(line)
                    if state.project.is_visible(label)
                        && line_is_hit(*line, world, scale, state.selection_radius) =>
                {
                    Some(label.clone())
                }
                _ => None,
            })
        })
}

/// Keeps the candidates the pulsing overlay should emphasize.
///
/// With no pending object every candidate is kept. Once the first object of a
/// mark is pending, only unmarked incidences with it remain: tracks through a
/// pending point, or points on a pending trajectory.
fn overlay_candidates(
    candidates: Vec<IncidenceCandidate>,
    pending: Option<&MarkPending>,
) -> Vec<IncidenceCandidate> {
    let Some(pending) = pending else {
        return candidates;
    };
    candidates
        .into_iter()
        .filter(|candidate| {
            candidate.origin.is_none()
                && if pending.is_point {
                    candidate.key.point == pending.label
                } else {
                    candidate.key.track == pending.label
                }
        })
        .collect()
}

/// Keeps only unmarked tangencies relevant to the pending line or conic.
fn overlay_tangency_candidates(
    candidates: Vec<TangencyCandidate>,
    pending: Option<&MarkPending>,
) -> Vec<TangencyCandidate> {
    candidates
        .into_iter()
        .filter(|candidate| {
            candidate.origin.is_none()
                && pending.is_none_or(|pending| {
                    candidate.tangent == pending.label || candidate.conic == pending.label
                })
        })
        .collect()
}

/// Draws a pulsing color hint around points and trajectories that still have
/// an unmarked incidence.
#[cfg_attr(
    dylint_lib = "perfectionist",
    expect(
        perfectionist::overly_long_function,
        reason = "Incidence and tangency hints share one ordered overlay pass."
    )
)]
#[cfg_attr(
    dylint_lib = "perfectionist",
    expect(
        perfectionist::excessive_cognitive_complexity,
        reason = "The overlay coordinates two independent candidate families in draw order."
    )
)]
pub(crate) fn paint_overlay(
    painter: &mut PathPainter,
    state: &crate::state::CanvasScene<'_>,
    snapshot: &GeometrySnapshot,
    half: Vec2,
    origin: Vec2,
    scale: f32,
    time: f32,
) {
    let pulse = pulse_at(time);
    let candidates = overlay_candidates(
        incidence_candidates(&state.project, snapshot),
        state.mark_pending.as_ref(),
    );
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
        let color = mark_highlight_color(&state.display_style(&label), pulse);
        hint_disk(painter, affine_to_screen(point, origin, scale), color);
    }
    for (label, hint) in tracks {
        if !hint.unmarked {
            continue;
        }
        let Some(object) = snapshot.object(&label) else {
            continue;
        };
        let color = mark_highlight_color(&state.display_style(&label), pulse);
        hint_track(painter, &object, &hint.points, half, origin, scale, color);
    }
    let tangencies = overlay_tangency_candidates(
        tangency_candidates(&state.project, snapshot),
        state.mark_pending.as_ref(),
    );
    let mut tangent_labels = BTreeSet::new();
    let mut conic_labels = BTreeSet::new();
    for candidate in tangencies {
        tangent_labels.insert(candidate.tangent);
        conic_labels.insert(candidate.conic);
    }
    for label in tangent_labels {
        let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
            continue;
        };
        let color = mark_highlight_color(&state.display_style(&label), pulse);
        hint_full_line(painter, line, half, origin, scale, color);
    }
    for label in conic_labels {
        let Some(object) = snapshot.object(&label) else {
            continue;
        };
        let color = mark_highlight_color(&state.display_style(&label), pulse);
        hint_track(painter, &object, &[], half, origin, scale, color);
    }
}

/// Incidences collected for one trajectory.
#[derive(Default)]
struct TrackHint {
    points: Vec<ProjectivePoint>,
    unmarked: bool,
}

fn hint_track(
    painter: &mut PathPainter,
    object: &GeometricObject,
    points: &[ProjectivePoint],
    half: Vec2,
    origin: Vec2,
    scale: f32,
    color: Color,
) {
    let at = |point: crate::geodesic_core::RealAffinePoint| affine_to_screen(point, origin, scale);
    match object {
        GeometricObject::Line(line) => {
            hint_marked_line(painter, *line, points, origin, scale, color);
        }
        GeometricObject::Segment(segment) => {
            hint_line(painter, at(segment.start), at(segment.end), color);
        }
        GeometricObject::Vector(vector) => {
            hint_line(painter, at(vector.start), at(vector.end), color);
        }
        GeometricObject::Ray(ray) => hint_ray(painter, *ray, half, origin, scale, color),
        GeometricObject::Conic(conic) => hint_conic(painter, *conic, half, origin, scale, color),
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
        // Polygons never reach the overlay: mark candidates exclude them.
        GeometricObject::Point(_)
        | GeometricObject::Measurement(_)
        | GeometricObject::FilledPolygon(_) => {}
    }
}

/// Hints the marked span of a line, which may extend past the viewport.
fn hint_marked_line(
    painter: &mut PathPainter,
    line: crate::geodesic_core::ProjectiveLine,
    points: &[ProjectivePoint],
    origin: Vec2,
    scale: f32,
    color: Color,
) {
    let Some((start, end)) = marked_line_span(line, points.iter().copied(), line_extension(scale))
    else {
        return;
    };
    hint_line(
        painter,
        affine_to_screen(start, origin, scale),
        affine_to_screen(end, origin, scale),
        color,
    );
}

/// Hints the visible viewport span of an unbounded line without a marked point.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The canvas is drawn in Bevy's f32 pixel coordinates."
)]
fn hint_full_line(
    painter: &mut PathPainter,
    line: crate::geodesic_core::ProjectiveLine,
    half: Vec2,
    origin: Vec2,
    scale: f32,
    color: Color,
) {
    if !matches!(line.renderability(), Renderability::Renderable(_))
        || !scale.is_finite()
        || scale <= 0.0
    {
        return;
    }
    let [a, b, c] = line.coefficients();
    let scale = f64::from(scale);
    let screen_c = (a.re * f64::from(origin.x) + b.re * f64::from(origin.y) + c.re) / scale;
    let Some((start, end)) = super::view::clipped_line(
        a.re as f32,
        b.re as f32,
        screen_c as f32,
        -half.x,
        half.x,
        -half.y,
        half.y,
    ) else {
        return;
    };
    hint_line(painter, start, end, color);
}

/// Hints the visible part of a ray.
fn hint_ray(
    painter: &mut PathPainter,
    ray: crate::geodesic_core::AffineRay,
    half: Vec2,
    origin: Vec2,
    scale: f32,
    color: Color,
) {
    let start = affine_to_screen(ray.origin, origin, scale);
    let through = affine_to_screen(ray.through, origin, scale);
    if let Some(end) = super::view::clipped_ray(start, through, half) {
        hint_line(painter, start, end, color);
    }
}

/// Hints a conic as a circle or as its sampled polylines.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The canvas is drawn in Bevy's f32 pixel coordinates."
)]
fn hint_conic(
    painter: &mut PathPainter,
    conic: crate::geodesic_core::ComplexProjectiveConic,
    half: Vec2,
    origin: Vec2,
    scale: f32,
    color: Color,
) {
    let crate::geodesic_core::ConicRenderability::Renderable(shape) = conic.renderability() else {
        return;
    };
    if let crate::geodesic_core::AffineConic::Circle(circle) = shape {
        hint_circle(
            painter,
            affine_to_screen(circle.center, origin, scale),
            (circle.radius / f64::from(scale)) as f32,
            color,
        );
        return;
    }
    for polyline in shape.polylines(affine_view(origin, half, scale)) {
        let points: Vec<Vec2> = polyline
            .into_iter()
            .map(|point| affine_to_screen(point, origin, scale))
            .collect();
        for pair in points.windows(2) {
            painter.line(pair[0], pair[1], super::MARK_OVERLAY_STROKE_PIXELS, color);
        }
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

#[allow(
    clippy::cast_possible_truncation,
    reason = "The canvas is drawn in Bevy's f32 pixel coordinates."
)]
fn mark_highlight_color(style: &crate::geodesic_document::ObjectStyle, pulse: f32) -> Color {
    let color = crate::presentation::bevy_color(crate::geodesic_document::flandre::EMPHASIS)
        .with_alpha(style.opacity.clamp(0.0, 1.0) as f32);
    jittered_color(color, pulse)
}

fn hint_line(painter: &mut PathPainter, start: Vec2, end: Vec2, color: Color) {
    painter.line(start, end, super::MARK_OVERLAY_STROKE_PIXELS, color);
}

fn hint_disk(painter: &mut PathPainter, center: Vec2, color: Color) {
    painter.circle(
        center,
        super::MARK_OVERLAY_POINT_RADIUS_PIXELS,
        super::MARK_OVERLAY_STROKE_PIXELS,
        color,
    );
}

fn hint_circle(painter: &mut PathPainter, center: Vec2, radius: f32, color: Color) {
    painter.circle(center, radius, super::MARK_OVERLAY_STROKE_PIXELS, color);
}

fn hint_arc(painter: &mut PathPainter, center: Vec2, start: Vec2, end: Vec2, color: Color) {
    painter.arc(center, start, end, super::MARK_OVERLAY_STROKE_PIXELS, color);
}

fn hint_sector(painter: &mut PathPainter, center: Vec2, start: Vec2, end: Vec2, color: Color) {
    painter.sector(center, start, end, color.with_alpha(color.alpha() * 0.12));
    painter.arc(center, start, end, super::MARK_OVERLAY_STROKE_PIXELS, color);
    painter.line(center, start, super::MARK_OVERLAY_STROKE_PIXELS, color);
    painter.line(center, end, super::MARK_OVERLAY_STROKE_PIXELS, color);
}

#[cfg(test)]
mod tests {
    use super::{
        IncidenceCandidate, TangencyCandidate, overlay_candidates, overlay_tangency_candidates,
    };
    use crate::geodesic_core::Label;
    use crate::geodesic_document::{MarkKey, MarkKind, MarkOrigin, MarkRelation};
    use crate::path_renderer::PathPainter;
    use crate::state::{ActiveTool, GuiState, MarkPending};
    use bevy::prelude::Vec2;
    use bevy::render::mesh::{Mesh, VertexAttributeValues};

    fn label(value: &str) -> Label {
        Label::parse(value).expect("valid label")
    }

    fn candidate(track: &str, point: &str, marked: bool) -> IncidenceCandidate {
        IncidenceCandidate {
            key: MarkKey {
                track: label(track),
                point: label(point),
            },
            origin: marked.then_some(MarkOrigin::Explicit(MarkKind::Ordinary)),
        }
    }

    fn tangency_candidate(tangent: &str, conic: &str, marked: bool) -> TangencyCandidate {
        TangencyCandidate {
            tangent: label(tangent),
            conic: label(conic),
            origin: marked.then_some(MarkOrigin::Explicit(MarkKind::Ordinary)),
        }
    }

    fn keys(candidates: &[IncidenceCandidate]) -> Vec<(&str, &str)> {
        candidates
            .iter()
            .map(|candidate| (candidate.key.track.as_str(), candidate.key.point.as_str()))
            .collect()
    }

    #[test]
    fn pending_point_keeps_only_incident_tracks() {
        let candidates = vec![
            candidate("t1", "A", false),
            candidate("t2", "A", false),
            candidate("t1", "B", false),
        ];
        let pending = MarkPending {
            label: label("A"),
            is_point: true,
        };

        let kept = overlay_candidates(candidates, Some(&pending));

        assert_eq!(keys(&kept), vec![("t1", "A"), ("t2", "A")]);
    }

    #[test]
    fn pending_track_keeps_only_incident_points() {
        let candidates = vec![
            candidate("t1", "A", false),
            candidate("t1", "B", false),
            candidate("t2", "A", false),
        ];
        let pending = MarkPending {
            label: label("t1"),
            is_point: false,
        };

        let kept = overlay_candidates(candidates, Some(&pending));

        assert_eq!(keys(&kept), vec![("t1", "A"), ("t1", "B")]);
    }

    #[test]
    fn pending_object_excludes_marks_that_already_exist() {
        let candidates = vec![candidate("t1", "A", true), candidate("t2", "A", false)];
        let pending = MarkPending {
            label: label("A"),
            is_point: true,
        };

        let kept = overlay_candidates(candidates, Some(&pending));

        assert_eq!(keys(&kept), vec![("t2", "A")]);
    }

    #[test]
    fn no_pending_object_keeps_every_candidate() {
        let candidates = vec![
            candidate("t1", "A", false),
            candidate("t1", "B", true),
            candidate("t2", "A", false),
        ];

        let kept = overlay_candidates(candidates, None);

        assert_eq!(keys(&kept), vec![("t1", "A"), ("t1", "B"), ("t2", "A")]);
    }

    fn tangency_keys(candidates: &[TangencyCandidate]) -> Vec<(&str, &str)> {
        candidates
            .iter()
            .map(|candidate| (candidate.tangent.as_str(), candidate.conic.as_str()))
            .collect()
    }

    #[test]
    fn tangency_overlay_keeps_only_unmarked_pairs() {
        let candidates = vec![
            tangency_candidate("t1", "c1", false),
            tangency_candidate("t2", "c1", true),
            tangency_candidate("t1", "c2", false),
        ];
        let pending = MarkPending {
            label: label("c1"),
            is_point: false,
        };

        let kept = overlay_tangency_candidates(candidates, Some(&pending));

        assert_eq!(tangency_keys(&kept), vec![("t1", "c1")]);
    }

    #[test]
    fn tangency_overlay_without_pending_keeps_all_unmarked_pairs() {
        let candidates = vec![
            tangency_candidate("t1", "c1", false),
            tangency_candidate("t2", "c1", true),
            tangency_candidate("t1", "c2", false),
        ];

        let kept = overlay_tangency_candidates(candidates, None);

        assert_eq!(tangency_keys(&kept), vec![("t1", "c1"), ("t1", "c2")]);
    }

    #[test]
    fn mark_overlay_stroke_and_point_are_large_enough_to_read() {
        let mut painter = PathPainter::default();
        super::hint_line(
            &mut painter,
            Vec2::new(-50.0, 0.0),
            Vec2::new(50.0, 0.0),
            bevy::prelude::Color::WHITE,
        );
        let mesh = painter.mesh();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("position attribute");
        };
        let min = positions
            .iter()
            .map(|position| position[1])
            .fold(f32::INFINITY, f32::min);
        let max = positions
            .iter()
            .map(|position| position[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (max - min - super::super::MARK_OVERLAY_STROKE_PIXELS).abs() < 0.01,
            "overlay stroke width: {}",
            max - min,
        );
        assert_eq!(super::super::MARK_OVERLAY_POINT_RADIUS_PIXELS, 6.0);

        let alpha =
            super::mark_highlight_color(&crate::geodesic_document::ObjectStyle::default(), 0.0)
                .to_srgba()
                .alpha;
        assert!(alpha >= 0.5, "mark overlay alpha: {alpha}");
    }

    fn manual_tangent_state() -> GuiState {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 18 \
                 (point O 0 0) \
                 (circle_center_radius circle O 1) \
                 (line tangent 0 1 -1))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::Mark;
        state
    }

    #[test]
    fn mark_tool_records_a_manual_tangency() {
        let mut state = manual_tangent_state();

        super::handle_click(&mut state, Vec2::new(2.0, 1.0), 0.01, false);
        super::handle_click(&mut state, Vec2::new(0.0, 1.0), 0.01, false);

        assert!(
            state
                .project
                .marks
                .contains_key(&MarkRelation::tangency(label("tangent"), label("circle"))),
            "{}",
            state.message,
        );
        assert!(state.mark_pending.is_none());
    }

    #[test]
    fn mark_tool_leaves_pending_state_for_a_secant() {
        let mut state = manual_tangent_state();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 18 \
                 (point O 0 0) \
                 (circle_center_radius circle O 1) \
                 (line secant 0 1 0))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::Mark;

        super::handle_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
        let pending = state.mark_pending.clone();
        super::handle_click(&mut state, Vec2::new(0.0, 1.0), 0.01, false);

        assert_eq!(state.mark_pending, pending);
        assert!(state.project.marks.is_empty());
        assert!(state.message.contains("not tangent"), "{}", state.message);
    }

    #[test]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "The test converts a verified finite line intercept into canvas f32 coordinates."
    )]
    fn mark_tool_does_not_record_an_automatic_tangency() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 18 \
                 (point O 0 0) (point P 2 0) \
                 (circle_center_radius circle O 1) \
                 (tangent tangent P circle 1))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::Mark;
        let snapshot = state.project.construction.evaluate().expect("snapshot");
        let line = match snapshot.object(&label("tangent")) {
            Some(crate::geodesic_core::GeometricObject::Line(line)) => line,
            other => panic!("expected tangent line, got {other:?}"),
        };
        let [_, b, c] = line.coefficients();
        let x = 0.0_f64;
        let y = (-c / b).re as f32;

        super::handle_click(&mut state, Vec2::new(x as f32, y), 0.01, false);
        super::handle_click(&mut state, Vec2::new(0.0, 1.0), 0.01, false);

        let relation = MarkRelation::tangency(label("tangent"), label("circle"));
        assert!(!state.project.marks.contains_key(&relation));
        assert!(
            crate::geodesic_document::merged_marks(&state.project)
                .get(&relation)
                .is_some_and(|origin| *origin == MarkOrigin::Automatic),
        );
        assert!(state.mark_pending.is_none());
    }
}
