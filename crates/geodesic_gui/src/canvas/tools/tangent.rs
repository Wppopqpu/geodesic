use crate::geodesic_core::{
    ComplexCoordinate, GeoCommand, GeometricObject, GeometrySnapshot, Label, ProjectiveLine,
    ProjectivePoint,
};
use bevy::prelude::*;

use crate::state::{ActiveTool, GuiState};

use super::super::selection::canvas_candidates;
use super::intersection::collect_selection_pair;
use super::naming::next_tool_labels;

/// Handles one click of the tangent tool.
///
/// A point and conic under one cursor define all available tangent slots.
/// Otherwise the shared selection buffer collects a point/conic or conic/conic
/// pair. A point marked incident with a conic always requires explicit second
/// selection, because the point may be intended for another conic.
pub(super) fn apply_tangent_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        state.set_error(state.text("error-unable-evaluate"));
        return;
    };
    if state.tool_inputs.is_empty() {
        let candidates =
            canvas_candidates(&state.project, world, camera_scale, state.selection_radius);
        let point = candidates
            .iter()
            .find(|label| matches!(snapshot.object(label), Some(GeometricObject::Point(_))));
        let conic = candidates
            .iter()
            .find(|label| matches!(snapshot.object(label), Some(GeometricObject::Conic(_))));
        if let (Some(point), Some(conic)) = (point, conic)
            && !point_has_conic_incidence_mark(&state.project, &snapshot, point, conic)
        {
            create_tangent_pair(state, point, conic);
            return;
        }
    }
    let input = select_canvas_tangent_input(state, &snapshot, world, camera_scale);
    let Some(input) = input else {
        state.set_info(state.localized_tool_hint());
        return;
    };
    let Some((first, second)) =
        collect_selection_pair(state, input, "object-kind-tangent", "select-second-object")
    else {
        return;
    };
    create_tangent_pair(state, &first, &second);
}

/// Feeds one algebra-panel label through the same selection buffer as canvas
/// clicks. The second label selects point+conic versus conic+conic.
pub(super) fn apply_tangent_label(state: &mut GuiState, snapshot: &GeometrySnapshot, label: Label) {
    if !tangent_input_allowed(snapshot, state.tool_inputs.first(), &label) {
        state.set_error(state.text_args("error-tangent-input", &[("label", label.to_string())]));
        return;
    }
    let Some((first, second)) =
        collect_selection_pair(state, label, "object-kind-tangent", "select-second-object")
    else {
        return;
    };
    create_tangent_pair(state, &first, &second);
}

fn select_canvas_tangent_input(
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    world: Vec2,
    camera_scale: f32,
) -> Option<Label> {
    canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
        .into_iter()
        .find(|label| tangent_input_allowed(snapshot, state.tool_inputs.first(), label))
}

pub(super) fn tangent_input_allowed(
    snapshot: &GeometrySnapshot,
    first: Option<&Label>,
    candidate: &Label,
) -> bool {
    let candidate_is_point = matches!(snapshot.object(candidate), Some(GeometricObject::Point(_)));
    let candidate_is_conic = matches!(snapshot.object(candidate), Some(GeometricObject::Conic(_)));
    if first.is_none() {
        return candidate_is_point || candidate_is_conic;
    }
    let Some(first) = first.and_then(|label| snapshot.object(label)) else {
        return false;
    };
    match first {
        GeometricObject::Point(_) => candidate_is_conic,
        GeometricObject::Conic(_) => candidate_is_point || candidate_is_conic,
        _ => false,
    }
}

fn create_tangent_pair(state: &mut GuiState, first: &Label, second: &Label) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        state.set_error(state.text("error-unable-evaluate"));
        return;
    };
    match (snapshot.object(first), snapshot.object(second)) {
        (Some(GeometricObject::Point(_)), Some(GeometricObject::Conic(_))) => {
            if point_has_conic_incidence_mark(&state.project, &snapshot, first, second) {
                create_tangent_at_point(state, first, second);
            } else {
                create_all_tangents(state, first, second);
            }
        }
        (Some(GeometricObject::Conic(_)), Some(GeometricObject::Point(_))) => {
            if point_has_conic_incidence_mark(&state.project, &snapshot, second, first) {
                create_tangent_at_point(state, second, first);
            } else {
                create_all_tangents(state, second, first);
            }
        }
        (Some(GeometricObject::Conic(_)), Some(GeometricObject::Conic(_))) => {
            create_all_common_tangents(state, first, second);
        }
        _ => {
            state.set_error(state.text("error-tangent-requires"));
        }
    }
}

/// Creates every unmarked canonical tangent slot, retaining complex slots.
pub(super) fn create_all_tangents(state: &mut GuiState, point: &Label, conic: &Label) {
    let exclusions = marked_tangent_exclusions(&state.project, point, conic);
    if !exclusions.is_empty() {
        create_all_remaining_tangents(state, point, conic, &exclusions);
        return;
    }
    let Ok(snapshot) = state.project.construction.evaluate() else {
        state.set_error(state.text("error-unable-evaluate"));
        return;
    };
    let mut slots = match canonical_tangent_slots(&snapshot, point, conic) {
        Ok(slots) => slots,
        Err(error) => {
            state.set_error(state.error_detail(&error));
            return;
        }
    };
    if let Err(error) =
        remove_marked_tangent_slots(&mut slots, &snapshot, &state.project, point, conic)
    {
        state.set_error(state.error_detail(&error));
        return;
    }
    if slots.is_empty() {
        state.set_info(state.text("all-tangents-exist"));
        return;
    }
    let Some(labels) = next_tool_labels(
        &state.project.construction,
        ActiveTool::Tangent,
        u32::try_from(slots.len()).unwrap_or(u32::MAX),
    ) else {
        state.set_error(state.text("error-unable-create-labels"));
        return;
    };
    apply_tangent_slots(state, &labels, slots, point, conic);
}

/// Creates every tangent slot after consuming the marked point/conic tangents.
fn create_all_remaining_tangents(
    state: &mut GuiState,
    point: &Label,
    conic: &Label,
    excluded: &[Label],
) {
    let slots = match state
        .project
        .construction
        .remaining_tangent_candidates(point, conic, excluded)
    {
        Ok(slots) => slots,
        Err(error) => {
            state.set_error(state.error_detail(&error));
            return;
        }
    };
    if slots.is_empty() {
        state.set_info(state.text("all-tangents-exist"));
        return;
    }
    let Some(labels) = next_tool_labels(
        &state.project.construction,
        ActiveTool::Tangent,
        u32::try_from(slots.len()).unwrap_or(u32::MAX),
    ) else {
        state.set_error(state.text("error-unable-create-labels"));
        return;
    };
    let commands = labels.iter().zip(slots).map(|(label, (index, _))| {
        GeoCommand::AddRemainingTangentFromPoint {
            label: label.clone(),
            point: point.clone(),
            conic: conic.clone(),
            excluded: excluded.to_vec(),
            index,
        }
    });
    match state.project.construction.apply_batch(commands) {
        Ok(()) => {
            state.select_many(labels.iter().cloned());
            state.set_info(
                state.text_args(
                    "created-objects",
                    &[
                        ("kind", state.text("tool-name-tangent")),
                        (
                            "labels",
                            labels
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(" "),
                        ),
                    ],
                ),
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

/// Creates every missing canonical common-tangent slot.
pub(super) fn create_all_common_tangents(state: &mut GuiState, first: &Label, second: &Label) {
    let exclusions = marked_common_tangent_exclusions(&state.project, first, second);
    if !exclusions.is_empty() {
        create_all_remaining_common_tangents(state, first, second, &exclusions);
        return;
    }
    let Ok(snapshot) = state.project.construction.evaluate() else {
        state.set_error(state.text("error-unable-evaluate"));
        return;
    };
    let mut slots = match canonical_common_tangent_slots(&snapshot, first, second) {
        Ok(slots) => slots,
        Err(error) => {
            state.set_error(state.error_detail(&error));
            return;
        }
    };
    if let Err(error) =
        remove_marked_common_tangent_slots(&mut slots, &snapshot, &state.project, first, second)
    {
        state.set_error(state.error_detail(&error));
        return;
    }
    if slots.is_empty() {
        state.set_info(state.text("all-common-tangents-exist"));
        return;
    }
    let Some(labels) = next_tool_labels(
        &state.project.construction,
        ActiveTool::Tangent,
        u32::try_from(slots.len()).unwrap_or(u32::MAX),
    ) else {
        state.set_error(state.text("error-unable-create-labels"));
        return;
    };
    apply_common_tangent_slots(state, &labels, slots, first, second);
}

/// Creates every common tangent after consuming lines marked on both conics.
fn create_all_remaining_common_tangents(
    state: &mut GuiState,
    first: &Label,
    second: &Label,
    excluded: &[Label],
) {
    let slots = match state
        .project
        .construction
        .remaining_common_tangent_candidates(first, second, excluded)
    {
        Ok(slots) => slots,
        Err(error) => {
            state.set_error(state.error_detail(&error));
            return;
        }
    };
    if slots.is_empty() {
        state.set_info(state.text("all-common-tangents-exist"));
        return;
    }
    let Some(labels) = next_tool_labels(
        &state.project.construction,
        ActiveTool::Tangent,
        u32::try_from(slots.len()).unwrap_or(u32::MAX),
    ) else {
        state.set_error(state.text("error-unable-create-labels"));
        return;
    };
    let commands =
        labels.iter().zip(slots).map(
            |(label, (index, _))| GeoCommand::AddRemainingCommonTangent {
                label: label.clone(),
                first: first.clone(),
                second: second.clone(),
                excluded: excluded.to_vec(),
                index,
            },
        );
    match state.project.construction.apply_batch(commands) {
        Ok(()) => {
            state.select_many(labels.iter().cloned());
            state.set_info(
                state.text_args(
                    "created-objects",
                    &[
                        ("kind", state.text("tool-name-tangent")),
                        (
                            "labels",
                            labels
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(" "),
                        ),
                    ],
                ),
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

fn apply_common_tangent_slots(
    state: &mut GuiState,
    labels: &[Label],
    slots: Vec<(u32, ProjectiveLine)>,
    first: &Label,
    second: &Label,
) {
    let commands =
        labels
            .iter()
            .zip(slots)
            .map(|(label, (index, _))| GeoCommand::AddCommonTangent {
                label: label.clone(),
                first: first.clone(),
                second: second.clone(),
                index,
            });
    match state.project.construction.apply_batch(commands) {
        Ok(()) => {
            state.select_many(labels.iter().cloned());
            state.set_info(
                state.text_args(
                    "created-objects",
                    &[
                        ("kind", state.text("tool-name-tangent")),
                        (
                            "labels",
                            labels
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(" "),
                        ),
                    ],
                ),
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

pub(super) fn remove_marked_common_tangent_slots(
    slots: &mut Vec<(u32, ProjectiveLine)>,
    snapshot: &GeometrySnapshot,
    project: &crate::geodesic_document::Project,
    first: &Label,
    second: &Label,
) -> Result<(), String> {
    let marked_lines = marked_common_tangent_exclusions(project, first, second)
        .into_iter()
        .filter_map(|tangent| match snapshot.object(&tangent) {
            Some(GeometricObject::Line(line)) => Some(line),
            _ => None,
        });
    consume_marked_tangent_occurrences(slots, marked_lines)
}

pub(super) fn marked_common_tangent_exclusions(
    project: &crate::geodesic_document::Project,
    first: &Label,
    second: &Label,
) -> Vec<Label> {
    let marks = crate::geodesic_document::merged_marks(project);
    let mut seen = std::collections::BTreeSet::new();
    marks
        .keys()
        .filter_map(|relation| {
            let crate::geodesic_document::MarkRelation::Tangency { tangent, conic } = relation
            else {
                return None;
            };
            if conic != first && conic != second {
                return None;
            }
            let other = if conic == first { second } else { first };
            let counterpart =
                crate::geodesic_document::MarkRelation::tangency(tangent.clone(), other.clone());
            (marks.contains_key(&counterpart) && seen.insert(tangent.clone()))
                .then_some(tangent.clone())
        })
        .collect()
}

pub(super) fn point_has_conic_incidence_mark(
    project: &crate::geodesic_document::Project,
    snapshot: &GeometrySnapshot,
    point: &Label,
    conic: &Label,
) -> bool {
    crate::geodesic_document::merged_marks(project)
        .keys()
        .any(|relation| match relation {
            crate::geodesic_document::MarkRelation::Incidence(key)
                if &key.point == point && &key.track == conic =>
            {
                matches!(snapshot.object(&key.track), Some(GeometricObject::Conic(_)))
            }
            _ => false,
        })
}

fn create_tangent_at_point(state: &mut GuiState, point: &Label, conic: &Label) {
    let Some(label) = next_tool_labels(&state.project.construction, ActiveTool::Tangent, 1)
        .map(IntoIterator::into_iter)
        .and_then(|mut labels| labels.next())
    else {
        state.set_error(state.text("error-unable-create-labels"));
        return;
    };
    match state
        .project
        .construction
        .apply(GeoCommand::AddTangentAtPoint {
            label: label.clone(),
            point: point.clone(),
            conic: conic.clone(),
        }) {
        Ok(()) => {
            state.select_many([label.clone()]);
            state.set_info(state.text_args(
                "created-object",
                &[
                    ("kind", state.text("tool-name-tangent")),
                    ("label", label.to_string()),
                ],
            ));
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

pub(super) fn canonical_tangent_slots(
    snapshot: &GeometrySnapshot,
    point: &Label,
    conic: &Label,
) -> Result<Vec<(u32, ProjectiveLine)>, String> {
    let (Some(GeometricObject::Point(point_value)), Some(GeometricObject::Conic(conic_value))) =
        (snapshot.object(point), snapshot.object(conic))
    else {
        return Err("tangent requires a point and conic".to_owned());
    };
    let candidates = conic_value
        .canonical_tangent_lines_from_point(point_value)
        .map_err(|error| error.to_string())?;
    flatten_tangent_slots(candidates)
}

pub(super) fn canonical_common_tangent_slots(
    snapshot: &GeometrySnapshot,
    first: &Label,
    second: &Label,
) -> Result<Vec<(u32, ProjectiveLine)>, String> {
    let (Some(GeometricObject::Conic(first_value)), Some(GeometricObject::Conic(second_value))) =
        (snapshot.object(first), snapshot.object(second))
    else {
        return Err("common tangent requires two conics".to_owned());
    };
    flatten_tangent_slots(
        first_value
            .canonical_common_tangent_lines(&second_value)
            .map_err(|error| error.to_string())?,
    )
}

fn flatten_tangent_slots(
    candidates: Vec<(ProjectiveLine, usize)>,
) -> Result<Vec<(u32, ProjectiveLine)>, String> {
    let mut slots = Vec::new();
    for (line, multiplicity) in candidates {
        for _ in 0..multiplicity {
            let index = u32::try_from(slots.len() + 1)
                .map_err(|_| "too many tangent candidates".to_owned())?;
            slots.push((index, line));
        }
    }
    Ok(slots)
}

pub(super) fn remove_marked_tangent_slots(
    slots: &mut Vec<(u32, ProjectiveLine)>,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    project: &crate::geodesic_document::Project,
    point: &Label,
    conic: &Label,
) -> Result<(), String> {
    let marked_lines = marked_tangent_exclusions(project, point, conic)
        .into_iter()
        .filter_map(|tangent| match snapshot.object(&tangent) {
            Some(GeometricObject::Line(line)) => Some(line),
            _ => None,
        });
    consume_marked_tangent_occurrences(slots, marked_lines)
}

pub(super) fn marked_tangent_exclusions(
    project: &crate::geodesic_document::Project,
    point: &Label,
    conic: &Label,
) -> Vec<Label> {
    let marks = crate::geodesic_document::merged_marks(project);
    marks
        .keys()
        .filter_map(|relation| {
            let crate::geodesic_document::MarkRelation::Tangency {
                tangent,
                conic: marked_conic,
            } = relation
            else {
                return None;
            };
            if marked_conic != conic {
                return None;
            }
            let incidence =
                crate::geodesic_document::MarkRelation::incidence(tangent.clone(), point.clone());
            marks.contains_key(&incidence).then_some(tangent.clone())
        })
        .collect()
}

fn consume_marked_tangent_occurrences(
    slots: &mut Vec<(u32, ProjectiveLine)>,
    marked_lines: impl IntoIterator<Item = ProjectiveLine>,
) -> Result<(), String> {
    for marked_line in marked_lines {
        let Some(index) = slots
            .iter()
            .enumerate()
            .min_by(|(left_index, (_, left)), (right_index, (_, right))| {
                tangent_distance(marked_line, *left)
                    .total_cmp(&tangent_distance(marked_line, *right))
                    .then_with(|| left_index.cmp(right_index))
            })
            .map(|(index, _)| index)
        else {
            return Err("tangent candidate exhausted".to_owned());
        };
        slots.remove(index);
    }
    Ok(())
}

/// Returns the phase-invariant distance between two projective dual lines.
fn tangent_distance(first: ProjectiveLine, second: ProjectiveLine) -> f64 {
    let dual_point = |line: ProjectiveLine| {
        let [a, b, c] = line.coefficients();
        ProjectivePoint::new(a, b, c)
            .ok()
            .and_then(ProjectivePoint::normalized_coordinates)
    };
    let Some(first) = dual_point(first) else {
        return f64::INFINITY;
    };
    let Some(second) = dual_point(second) else {
        return f64::INFINITY;
    };
    let first_norm: f64 = first.iter().map(ComplexCoordinate::norm_sqr).sum();
    let second_norm: f64 = second.iter().map(ComplexCoordinate::norm_sqr).sum();
    let minors = [
        first[0] * second[1] - first[1] * second[0],
        first[0] * second[2] - first[2] * second[0],
        first[1] * second[2] - first[2] * second[1],
    ];
    (minors.iter().map(ComplexCoordinate::norm_sqr).sum::<f64>() / (first_norm * second_norm))
        .clamp(0.0, 1.0)
}

fn apply_tangent_slots(
    state: &mut GuiState,
    labels: &[Label],
    slots: Vec<(u32, ProjectiveLine)>,
    point: &Label,
    conic: &Label,
) {
    let commands =
        labels
            .iter()
            .zip(slots)
            .map(|(label, (index, _))| GeoCommand::AddTangentFromPoint {
                label: label.clone(),
                point: point.clone(),
                conic: conic.clone(),
                index,
            });
    match state.project.construction.apply_batch(commands) {
        Ok(()) => {
            state.select_many(labels.iter().cloned());
            state.set_info(
                state.text_args(
                    "created-objects",
                    &[
                        ("kind", state.text("tool-name-tangent")),
                        (
                            "labels",
                            labels
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(" "),
                        ),
                    ],
                ),
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geodesic_core::ObjectDefinition;

    #[test]
    fn tangent_tool_creates_remaining_slot_after_an_explicit_tangency_mark() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 18 \
                 (point O 0 0) (point A 1 0) (point P 2 0) \
                  (circle_center_point circle O A) \
                  (line marked_tangent 0.5 0.8660254037844386 -1) \
                  (mark_tangency marked_tangent circle ignored) \
                  (mark marked_tangent P ignored))",
            )
            .expect("project"),
        );
        let point = Label::parse("P").expect("point");
        let conic = Label::parse("circle").expect("circle");
        create_all_tangents(&mut state, &point, &conic);
        let snapshot = state.project.construction.evaluate().expect("snapshot");
        assert!(
            snapshot
                .object(&Label::parse("tangent_1").expect("label"))
                .is_some(),
        );
        assert_eq!(
            snapshot
                .iter()
                .filter(|(label, object)| {
                    label.as_str().starts_with("tangent_")
                        && matches!(object, GeometricObject::Line(_))
                })
                .count(),
            1,
        );
    }

    #[test]
    fn point_tangent_marks_consume_the_nearest_occurrence_once() {
        let project = crate::geodesic_io::load(
            "(geodesic 19 \
             (point O 0 0) (point A 1 0) (point P 2 0) \
             (circle_center_point circle O A) \
             (line marked 0.5 0.8 -1) \
             (mark_tangency marked circle ignored) \
             (mark marked P ignored))",
        )
        .expect("project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let mut slots = canonical_tangent_slots(
            &snapshot,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("tangent slots");
        let original = slots.clone();
        remove_marked_tangent_slots(
            &mut slots,
            &snapshot,
            &project,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("mark consumption");
        assert_eq!(slots.len(), 1);
        assert!(
            slots[0].1.is_equivalent_to(original[1].1),
            "the closest marked line must consume the first stable slot",
        );
    }

    #[test]
    fn point_tangent_marks_consume_repeated_occurrences_separately() {
        let project = crate::geodesic_io::load(
            "(geodesic 19 \
             (point O 0 0) (point P 1 0) \
             (circle_center_radius circle O 1) \
             (line first 1 0 -1) \
             (line second 1 0 -1) \
             (mark_tangency first circle ignored) \
             (mark first P ignored) \
             (mark_tangency second circle ignored) \
             (mark second P ignored))",
        )
        .expect("project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let mut slots = canonical_tangent_slots(
            &snapshot,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("tangent slots");
        assert_eq!(slots.len(), 2);
        remove_marked_tangent_slots(
            &mut slots,
            &snapshot,
            &project,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("mark consumption");
        assert!(slots.is_empty(), "two marks consume two repeated slots");
    }

    #[test]
    fn point_tangent_ties_use_stable_candidate_order() {
        let project = crate::geodesic_io::load(
            "(geodesic 19 \
             (point O 0 0) (point A 1 0) (point P 2 0) \
             (circle_center_point circle O A) \
             (line middle 0.5 0 -1) \
             (mark_tangency middle circle ignored) \
             (mark middle P ignored))",
        )
        .expect("project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let mut slots = canonical_tangent_slots(
            &snapshot,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("tangent slots");
        let original = slots.clone();
        remove_marked_tangent_slots(
            &mut slots,
            &snapshot,
            &project,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("mark consumption");
        assert_eq!(slots.len(), 1);
        assert!(
            slots[0].1.is_equivalent_to(original[1].1),
            "an equal-distance mark consumes the first stable slot",
        );
    }

    #[test]
    fn point_tangent_without_a_matching_incidence_keeps_old_candidates() {
        let project = crate::geodesic_io::load(
            "(geodesic 19 \
             (point O 0 0) (point A 1 0) (point P 2 0) (point Q 0 2) \
             (circle_center_point circle O A) \
             (line marked 0.5 0.8660254037844386 -1) \
             (mark_tangency marked circle ignored) \
             (mark marked Q ignored))",
        )
        .expect("project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let mut slots = canonical_tangent_slots(
            &snapshot,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("tangent slots");
        remove_marked_tangent_slots(
            &mut slots,
            &snapshot,
            &project,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        )
        .expect("mark consumption");
        assert_eq!(slots.len(), 2, "an incidence for another point is ignored");
    }

    #[test]
    fn tangent_preview_and_creation_consume_the_same_point_marks() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 19 \
                 (point O 0 0) (point A 1 0) (point P 2 0) \
                 (circle_center_point circle O A) \
                 (line marked 0.5 0.8660254037844386 -1) \
                 (mark_tangency marked circle ignored) \
                 (mark marked P ignored))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::Tangent;
        state.tool_inputs.push(Label::parse("P").expect("point"));
        let preview =
            crate::canvas::tools::tool_point_preview(&state.scene(), Vec2::new(0.0, 1.0), 0.01);
        assert_eq!(preview.len(), 1, "preview shows the one unconsumed tangent");
        create_all_tangents(
            &mut state,
            &Label::parse("P").expect("point"),
            &Label::parse("circle").expect("circle"),
        );
        assert_eq!(
            state
                .project
                .construction
                .definitions()
                .filter(|(_, definition)| matches!(
                    definition,
                    ObjectDefinition::RemainingTangentFromPoint { .. }
                ))
                .count(),
            1,
            "formal creation matches the preview",
        );
    }

    #[test]
    fn tangent_tool_creates_all_common_tangent_slots_once() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 19 \
                 (point O1 -3 0) (point A1 -2 0) \
                 (point O2 3 0) (point A2 4 0) \
                 (circle_center_point c1 O1 A1) \
                 (circle_center_point c2 O2 A2))",
            )
            .expect("project"),
        );
        let first = Label::parse("c1").expect("first conic");
        let second = Label::parse("c2").expect("second conic");
        create_all_common_tangents(&mut state, &first, &second);
        create_all_common_tangents(&mut state, &second, &first);
        assert_eq!(
            state
                .project
                .construction
                .definitions()
                .filter(|(_, definition)| matches!(
                    definition,
                    ObjectDefinition::CommonTangent { .. }
                ))
                .count(),
            4,
        );
    }

    #[test]
    fn tangent_tool_dispatches_common_marks_to_remaining_definitions() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 22 \
                 (point O1 -3 0) (point A1 -2 0) \
                 (point O2 3 0) (point A2 4 0) \
                 (circle_center_point c1 O1 A1) \
                 (circle_center_point c2 O2 A2) \
                 (line marked 0 1 -1) \
                 (mark_tangency marked c1 ignored) \
                 (mark_tangency marked c2 ignored))",
            )
            .expect("project"),
        );
        let first = Label::parse("c1").expect("first conic");
        let second = Label::parse("c2").expect("second conic");

        create_all_common_tangents(&mut state, &first, &second);

        assert_eq!(
            state
                .project
                .construction
                .definitions()
                .filter(|(_, definition)| matches!(
                    definition,
                    ObjectDefinition::RemainingCommonTangent { .. }
                ))
                .count(),
            3,
        );
    }

    #[test]
    fn common_tangent_marks_require_both_conics_and_consume_nearest_once() {
        let mut project = crate::geodesic_io::load(
            "(geodesic 19 \
             (point O1 -3 0) (point A1 -2 0) \
             (point O2 3 0) (point A2 4 0) \
             (circle_center_point c1 O1 A1) \
             (circle_center_point c2 O2 A2) \
             (line marked 0 1 -0.8) \
             (mark_tangency marked c1 ignored))",
        )
        .expect("project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let first = Label::parse("c1").expect("first conic");
        let second = Label::parse("c2").expect("second conic");
        let mut slots = canonical_common_tangent_slots(&snapshot, &first, &second)
            .expect("common tangent slots");
        remove_marked_common_tangent_slots(&mut slots, &snapshot, &project, &first, &second)
            .expect("single-sided mark is ignored");
        assert_eq!(slots.len(), 4);

        crate::geodesic_document::apply_mark_command(
            &mut project,
            crate::geodesic_document::MarkCommand::AddTangency {
                tangent: Label::parse("marked").expect("line"),
                conic: second.clone(),
                kind: crate::geodesic_document::MarkKind::Ignored,
            },
        )
        .expect("second tangency mark");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let mut slots = canonical_common_tangent_slots(&snapshot, &first, &second)
            .expect("common tangent slots");
        remove_marked_common_tangent_slots(&mut slots, &snapshot, &project, &first, &second)
            .expect("paired mark consumption");
        assert_eq!(slots.len(), 3);
    }

    #[test]
    fn common_tangent_ties_use_stable_candidate_order() {
        let project = crate::geodesic_io::load(
            "(geodesic 19 \
             (point O1 -3 0) (point A1 -2 0) \
             (point O2 3 0) (point A2 4 0) \
             (circle_center_point c1 O1 A1) \
             (circle_center_point c2 O2 A2) \
             (line middle 0 1 0) \
             (mark_tangency middle c1 ignored) \
             (mark_tangency middle c2 ignored))",
        )
        .expect("project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let first = Label::parse("c1").expect("first conic");
        let second = Label::parse("c2").expect("second conic");
        let mut slots =
            canonical_common_tangent_slots(&snapshot, &first, &second).expect("common slots");
        let original = slots.clone();
        remove_marked_common_tangent_slots(&mut slots, &snapshot, &project, &first, &second)
            .expect("mark consumption");
        assert_eq!(slots.len(), 3);
        assert!(
            slots[2].1.is_equivalent_to(original[3].1),
            "an equal-distance common mark consumes the first stable slot: slots={slots:?}, original={original:?}",
        );
    }

    #[test]
    fn incidence_mark_requires_a_second_tangent_input() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 19 \
                 (point O 0 0) (point A 1 0) (point P 0 1) \
                 (circle_center_point c O A) (mark c P ignored))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::Tangent;
        apply_tangent_click(&mut state, Vec2::new(0.0, 1.0), 0.01);
        assert_eq!(state.tool_inputs, vec![Label::parse("P").expect("point")]);
        assert!(
            !state
                .project
                .construction
                .definitions()
                .any(|(_, definition)| matches!(
                    definition,
                    ObjectDefinition::TangentFromPoint { .. }
                )),
            "the ambiguous first hit must not construct a tangent",
        );
    }

    #[test]
    fn marked_point_on_conic_creates_tangent_at_point_definition() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 20 \
                 (point O 0 0) (point A 1 0) (point P 0 1) \
                 (circle_center_point c O A) (mark c P ignored))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::Tangent;
        state.tool_inputs.push(Label::parse("P").expect("point"));
        assert_eq!(
            crate::canvas::tools::tool_point_preview(&state.scene(), Vec2::new(0.0, 1.0), 0.01),
            vec![ProjectivePoint::real_affine(0.0, 1.0)],
        );
        let snapshot = state.project.construction.evaluate().expect("snapshot");
        apply_tangent_label(&mut state, &snapshot, Label::parse("c").expect("conic"));
        assert!(
            state
                .project
                .construction
                .definitions()
                .any(|(_, definition)| {
                    matches!(definition, ObjectDefinition::TangentAtPoint { .. })
                }),
        );
        assert!(
            !state
                .project
                .construction
                .definitions()
                .any(|(_, definition)| {
                    matches!(definition, ObjectDefinition::TangentFromPoint { .. })
                }),
        );
    }

    #[test]
    fn unmarked_point_on_conic_keeps_candidate_tangent_definitions() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 20 \
                 (point O 0 0) (point A 1 0) (point P 2 0) \
                 (circle_center_point c O A))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::Tangent;
        state.tool_inputs.push(Label::parse("P").expect("point"));
        let snapshot = state.project.construction.evaluate().expect("snapshot");
        apply_tangent_label(&mut state, &snapshot, Label::parse("c").expect("conic"));
        assert_eq!(
            state
                .project
                .construction
                .definitions()
                .filter(|(_, definition)| {
                    matches!(definition, ObjectDefinition::TangentFromPoint { .. })
                })
                .count(),
            2,
        );
        assert!(
            !state
                .project
                .construction
                .definitions()
                .any(|(_, definition)| {
                    matches!(definition, ObjectDefinition::TangentAtPoint { .. })
                }),
        );
    }
}
