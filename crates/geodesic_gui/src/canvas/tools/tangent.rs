use crate::geodesic_core::{
    GeoCommand, GeometricObject, GeometrySnapshot, Label, ObjectDefinition, ProjectiveLine,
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
        "error: unable to evaluate the construction".clone_into(&mut state.message);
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
            && !point_has_conic_incidence_mark(&state.project, &snapshot, point)
        {
            create_tangent_pair(state, point, conic);
            return;
        }
    }
    let input = select_canvas_tangent_input(state, &snapshot, world, camera_scale);
    let Some(input) = input else {
        state.message = state.tool_hint().to_owned();
        return;
    };
    let Some((first, second)) = collect_selection_pair(
        state,
        input,
        "tangent selection cleared",
        "select the second object",
    ) else {
        return;
    };
    create_tangent_pair(state, &first, &second);
}

/// Feeds one algebra-panel label through the same selection buffer as canvas
/// clicks. The second label selects point+conic versus conic+conic.
pub(super) fn apply_tangent_label(state: &mut GuiState, snapshot: &GeometrySnapshot, label: Label) {
    if !tangent_input_allowed(snapshot, state.tool_inputs.first(), &label) {
        state.message = format!("{label} is not a valid tangent input");
        return;
    }
    let Some((first, second)) = collect_selection_pair(
        state,
        label,
        "tangent selection cleared",
        "select the second object",
    ) else {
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
        "error: unable to evaluate the construction".clone_into(&mut state.message);
        return;
    };
    match (snapshot.object(first), snapshot.object(second)) {
        (Some(GeometricObject::Point(_)), Some(GeometricObject::Conic(_))) => {
            create_all_tangents(state, first, second);
        }
        (Some(GeometricObject::Conic(_)), Some(GeometricObject::Point(_))) => {
            create_all_tangents(state, second, first);
        }
        (Some(GeometricObject::Conic(_)), Some(GeometricObject::Conic(_))) => {
            create_all_common_tangents(state, first, second);
        }
        _ => {
            "tangent requires a point and conic, or two conics".clone_into(&mut state.message);
        }
    }
}

/// Creates every unmarked canonical tangent slot, retaining complex slots.
pub(super) fn create_all_tangents(state: &mut GuiState, point: &Label, conic: &Label) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        "error: unable to evaluate the construction".clone_into(&mut state.message);
        return;
    };
    let mut slots = match canonical_tangent_slots(&snapshot, point, conic) {
        Ok(slots) => slots,
        Err(error) => {
            state.message = format!("error: {error}");
            return;
        }
    };
    remove_marked_tangent_slots(&mut slots, &snapshot, &state.project, point, conic);
    if slots.is_empty() {
        "all tangents already exist".clone_into(&mut state.message);
        return;
    }
    let Some(labels) = next_tool_labels(
        &state.project.construction,
        ActiveTool::Tangent,
        u32::try_from(slots.len()).unwrap_or(u32::MAX),
    ) else {
        "error: unable to create object labels".clone_into(&mut state.message);
        return;
    };
    apply_tangent_slots(state, &labels, slots, point, conic);
}

/// Creates every missing canonical common-tangent slot.
pub(super) fn create_all_common_tangents(state: &mut GuiState, first: &Label, second: &Label) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        "error: unable to evaluate the construction".clone_into(&mut state.message);
        return;
    };
    let mut slots = match canonical_common_tangent_slots(&snapshot, first, second) {
        Ok(slots) => slots,
        Err(error) => {
            state.message = format!("error: {error}");
            return;
        }
    };
    remove_existing_common_tangent_slots(&mut slots, &state.project, first, second);
    if slots.is_empty() {
        "all common tangents already exist".clone_into(&mut state.message);
        return;
    }
    let Some(labels) = next_tool_labels(
        &state.project.construction,
        ActiveTool::Tangent,
        u32::try_from(slots.len()).unwrap_or(u32::MAX),
    ) else {
        "error: unable to create object labels".clone_into(&mut state.message);
        return;
    };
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
            state.message = format!(
                "created tangents {}",
                labels
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

fn remove_existing_common_tangent_slots(
    slots: &mut Vec<(u32, ProjectiveLine)>,
    project: &crate::geodesic_document::Project,
    first: &Label,
    second: &Label,
) {
    let existing: Vec<_> = project
        .construction
        .definitions()
        .filter_map(|(_, definition)| match definition {
            ObjectDefinition::CommonTangent {
                first: saved_first,
                second: saved_second,
                index,
            } if (saved_first == first && saved_second == second)
                || (saved_first == second && saved_second == first) =>
            {
                Some(*index)
            }
            _ => None,
        })
        .collect();
    slots.retain(|(index, _)| !existing.contains(index));
}

pub(super) fn point_has_conic_incidence_mark(
    project: &crate::geodesic_document::Project,
    snapshot: &GeometrySnapshot,
    point: &Label,
) -> bool {
    crate::geodesic_document::merged_marks(project)
        .keys()
        .any(|relation| match relation {
            crate::geodesic_document::MarkRelation::Incidence(key) if &key.point == point => {
                matches!(snapshot.object(&key.track), Some(GeometricObject::Conic(_)))
            }
            _ => false,
        })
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

fn remove_marked_tangent_slots(
    slots: &mut Vec<(u32, ProjectiveLine)>,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    project: &crate::geodesic_document::Project,
    point: &Label,
    conic: &Label,
) {
    let marked = crate::geodesic_document::marked_tangents(project, point, conic);
    for marked_label in marked {
        let Some(GeometricObject::Line(marked_line)) = snapshot.object(&marked_label) else {
            continue;
        };
        if let Some(index) = slots
            .iter()
            .position(|(_, candidate)| candidate.is_equivalent_to(marked_line))
        {
            slots.remove(index);
        }
    }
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
            state.message = format!(
                "created tangents {}",
                labels
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tangent_tool_creates_remaining_slot_after_an_explicit_tangency_mark() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 18 \
                 (point O 0 0) (point A 1 0) (point P 2 0) \
                 (circle_center_point circle O A) \
                 (line marked_tangent 0.5 0.8660254037844386 -1) \
                 (mark_tangency marked_tangent circle ignored))",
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
}
