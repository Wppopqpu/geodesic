use crate::geodesic_core::{GeoCommand, GeometricObject, Label, ProjectiveLine};
use bevy::prelude::*;

use crate::state::{ActiveTool, GuiState};

use super::super::selection::canvas_candidates;
use super::intersection::{select_canvas_conic, select_point_input};
use super::naming::next_tool_labels;

/// Handles one click of the tangent tool.
///
/// A point and conic under one cursor define all available tangent slots.
/// Otherwise the two inputs are collected in point-then-conic order.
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
        if let (Some(point), Some(conic)) = (point, conic) {
            create_all_tangents(state, point, conic);
            return;
        }
    }
    let input = if state.tool_inputs.is_empty() {
        select_point_input(state, world, camera_scale, false)
    } else {
        select_canvas_conic(state, world, camera_scale)
    };
    let Some(input) = input else {
        state.message = state.tool_hint().to_owned();
        return;
    };
    if state.tool_inputs.contains(&input) {
        state.tool_inputs.clear();
        "tangent selection cleared".clone_into(&mut state.message);
        return;
    }
    state.tool_inputs.push(input);
    if state.tool_inputs.len() == 1 {
        "select the conic".clone_into(&mut state.message);
        return;
    }
    let point = state.tool_inputs.remove(0);
    let conic = state.tool_inputs.remove(0);
    create_all_tangents(state, &point, &conic);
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

fn canonical_tangent_slots(
    snapshot: &crate::geodesic_core::GeometrySnapshot,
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
}
