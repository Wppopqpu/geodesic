use bevy::prelude::*;
use geodesic_core::{
    GeoCommand, GeometricObject, LocusParameter, ObjectDefinition, ProjectivePoint,
};

use crate::state::{ActiveTool, GuiState};

use super::selection::{canvas_candidates, select_canvas_object, select_canvas_point};

pub(super) fn tool_hover_target(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    if state.regular_polygon_input.is_some() {
        return None;
    }
    match state.active_tool {
        ActiveTool::Move | ActiveTool::Point | ActiveTool::Mark | ActiveTool::Visibility => None,
        ActiveTool::PolygonArea => canvas_candidates(&state.project, world, camera_scale)
            .into_iter()
            .find(|label| is_area_target(state, label)),
        ActiveTool::PointOnLocus => select_canvas_point_path(&state.project, world, camera_scale),
        ActiveTool::Intersection => {
            select_canvas_supporting_locus(&state.project, world, camera_scale)
        }
        ActiveTool::Parallel | ActiveTool::Perpendicular if !state.tool_inputs.is_empty() => {
            select_canvas_supporting_locus(&state.project, world, camera_scale)
        }
        _ => select_canvas_point(&state.project, world, camera_scale),
    }
}

/// Whether a label names a filled polygon the area tool can measure.
pub(super) fn is_area_target(state: &GuiState, label: &geodesic_core::Label) -> bool {
    state
        .project
        .construction
        .definitions()
        .any(|(candidate, definition)| {
            candidate == label
                && matches!(
                    definition,
                    ObjectDefinition::FilledPolygon { .. }
                        | ObjectDefinition::RegularPolygon { .. }
                )
        })
}

#[allow(
    clippy::too_many_lines,
    reason = "Tool input selection and one-command construction remain together."
)]
pub(super) fn apply_tool_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
    if state.regular_polygon_input.is_some() {
        return;
    }
    if state.active_tool == ActiveTool::PolygonArea {
        let Some(polygon) = canvas_candidates(&state.project, world, camera_scale)
            .into_iter()
            .find(|label| is_area_target(state, label))
        else {
            "select a filled polygon".clone_into(&mut state.message);
            return;
        };
        let Some(label) = next_tool_label(&state.project.construction, state.active_tool) else {
            "error: unable to create an object label".clone_into(&mut state.message);
            return;
        };
        match state
            .project
            .construction
            .apply(GeoCommand::AddPolygonArea {
                label: label.clone(),
                polygon,
            }) {
            Ok(()) => {
                state.select_only(label.clone());
                state.message = format!("created area {label}");
                state.sync_lisp_draft();
            }
            Err(error) => state.message = format!("error: {error}"),
        }
        return;
    }
    if state.active_tool == ActiveTool::Point {
        let Some(label) = next_tool_label(&state.project.construction, ActiveTool::Point) else {
            "error: unable to create an object label".clone_into(&mut state.message);
            return;
        };
        match state.project.construction.apply(GeoCommand::AddPoint {
            label: label.clone(),
            point: ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
        }) {
            Ok(()) => {
                state.select_only(label.clone());
                state.message = format!("created point {label}");
                state.sync_lisp_draft();
            }
            Err(error) => state.message = format!("error: {error}"),
        }
        return;
    }
    let expects_supporting_locus = matches!(
        state.active_tool,
        ActiveTool::Intersection
            | ActiveTool::PointOnLocus
            | ActiveTool::Parallel
            | ActiveTool::Perpendicular
    ) && (state.active_tool == ActiveTool::Intersection
        || state.active_tool == ActiveTool::PointOnLocus
        || !state.tool_inputs.is_empty());
    let input = if state.active_tool == ActiveTool::PointOnLocus {
        select_canvas_point_path(&state.project, world, camera_scale)
    } else if expects_supporting_locus {
        select_canvas_supporting_locus(&state.project, world, camera_scale)
    } else {
        select_canvas_point(&state.project, world, camera_scale)
    };
    let Some(input) = input else {
        if state.active_tool == ActiveTool::PointOnLocus {
            "select a line, segment, ray, or circle".clone_into(&mut state.message);
        } else if expects_supporting_locus {
            "select a line, segment, or ray".clone_into(&mut state.message);
        } else {
            "select a real affine point".clone_into(&mut state.message);
        }
        return;
    };
    if state.active_tool == ActiveTool::FilledPolygon {
        if state.tool_inputs.first() == Some(&input) && state.tool_inputs.len() >= 3 {
            let vertices = std::mem::take(&mut state.tool_inputs);
            let Some(label) = next_tool_label(&state.project.construction, state.active_tool)
            else {
                "error: unable to create an object label".clone_into(&mut state.message);
                return;
            };
            match state
                .project
                .construction
                .apply(GeoCommand::AddFilledPolygon {
                    label: label.clone(),
                    vertices,
                }) {
                Ok(()) => {
                    state.select_only(label.clone());
                    state.message = format!("created polygon {label}");
                    state.sync_lisp_draft();
                }
                Err(error) => state.message = format!("error: {error}"),
            }
        } else if state.tool_inputs.contains(&input) {
            "select a new vertex or close at the first vertex".clone_into(&mut state.message);
        } else {
            state.tool_inputs.push(input);
            "select another vertex; close at the first vertex".clone_into(&mut state.message);
        }
        return;
    }
    if state.tool_inputs.last() != Some(&input) {
        state.tool_inputs.push(input);
    }
    let expected = state.active_tool.input_count();
    if state.tool_inputs.len() < expected {
        state.message = format!(
            "select {} more point(s)",
            expected - state.tool_inputs.len()
        );
        return;
    }
    let inputs = std::mem::take(&mut state.tool_inputs);
    if state.active_tool == ActiveTool::RegularPolygon {
        state.regular_polygon_input = Some((inputs[0].clone(), inputs[1].clone()));
        state.regular_polygon_sides = 4;
        "enter the number of vertices".clone_into(&mut state.message);
        return;
    }
    let Some(label) = next_tool_label(&state.project.construction, state.active_tool) else {
        "error: unable to create an object label".clone_into(&mut state.message);
        return;
    };
    let command = match state.active_tool {
        ActiveTool::Line => GeoCommand::AddLineThrough {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
        },
        ActiveTool::Intersection => GeoCommand::AddIntersection {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
        },
        ActiveTool::PointOnLocus => GeoCommand::AddPointOnLocus {
            label: label.clone(),
            locus: inputs[0].clone(),
            parameter: LocusParameter::real(
                locus_parameter(&state.project.construction, &inputs[0], world).unwrap_or(0.0),
            ),
        },
        ActiveTool::Segment => GeoCommand::AddSegment {
            label: label.clone(),
            start: inputs[0].clone(),
            end: inputs[1].clone(),
        },
        ActiveTool::Ray => GeoCommand::AddRay {
            label: label.clone(),
            origin: inputs[0].clone(),
            through: inputs[1].clone(),
        },
        ActiveTool::Vector => GeoCommand::AddVector {
            label: label.clone(),
            start: inputs[0].clone(),
            end: inputs[1].clone(),
        },
        ActiveTool::Parallel => GeoCommand::AddParallelThrough {
            label: label.clone(),
            point: inputs[0].clone(),
            line: inputs[1].clone(),
        },
        ActiveTool::Perpendicular => GeoCommand::AddPerpendicularThrough {
            label: label.clone(),
            point: inputs[0].clone(),
            line: inputs[1].clone(),
        },
        ActiveTool::Midpoint => GeoCommand::AddMidpoint {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
        },
        ActiveTool::PerpendicularBisector => GeoCommand::AddPerpendicularBisector {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
        },
        ActiveTool::AngleBisector => GeoCommand::AddAngleBisector {
            label: label.clone(),
            first: inputs[0].clone(),
            vertex: inputs[1].clone(),
            second: inputs[2].clone(),
        },
        ActiveTool::CircleCenterPoint => GeoCommand::AddCircleCenterPoint {
            label: label.clone(),
            center: inputs[0].clone(),
            point: inputs[1].clone(),
        },
        ActiveTool::CircleThreePoints => GeoCommand::AddCircleThreePoints {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
            third: inputs[2].clone(),
        },
        ActiveTool::CircularArc => GeoCommand::AddCircularArc {
            label: label.clone(),
            center: inputs[0].clone(),
            start: inputs[1].clone(),
            end: inputs[2].clone(),
        },
        ActiveTool::CircularSector => GeoCommand::AddCircularSector {
            label: label.clone(),
            center: inputs[0].clone(),
            start: inputs[1].clone(),
            end: inputs[2].clone(),
        },
        ActiveTool::Semicircle => GeoCommand::AddSemicircle {
            label: label.clone(),
            start: inputs[0].clone(),
            end: inputs[1].clone(),
        },
        ActiveTool::Move
        | ActiveTool::Point
        | ActiveTool::FilledPolygon
        | ActiveTool::RegularPolygon
        | ActiveTool::Mark
        | ActiveTool::Visibility
        | ActiveTool::PolygonArea => return,
    };
    match state.project.construction.apply(command) {
        Ok(()) => {
            state.select_only(label.clone());
            state.message = format!(
                "created {} {label}",
                state.active_tool.name().to_lowercase()
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

pub(super) fn select_canvas_supporting_locus(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    let label = select_canvas_object(project, world, camera_scale)?;
    matches!(
        project.construction.evaluate().ok()?.object(&label),
        Some(GeometricObject::Line(_) | GeometricObject::Segment(_) | GeometricObject::Ray(_))
    )
    .then_some(label)
}

pub(super) fn select_canvas_point_path(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    let label = select_canvas_object(project, world, camera_scale)?;
    matches!(
        project.construction.evaluate().ok()?.object(&label),
        Some(
            GeometricObject::Line(_)
                | GeometricObject::Segment(_)
                | GeometricObject::Ray(_)
                | GeometricObject::Conic(_)
        )
    )
    .then_some(label)
}

pub(super) fn locus_parameter(
    construction: &geodesic_core::Construction,
    label: &geodesic_core::Label,
    world: Vec2,
) -> Option<f64> {
    match construction.evaluate().ok()?.object(label)? {
        GeometricObject::Line(line) => line.affine_parameter(geodesic_core::RealAffinePoint {
            x: f64::from(world.x),
            y: f64::from(world.y),
        }),
        GeometricObject::Segment(segment) => {
            Some(affine_locus_parameter(segment.start, segment.end, world).clamp(0.0, 1.0))
        }
        GeometricObject::Ray(ray) => {
            Some(affine_locus_parameter(ray.origin, ray.through, world).max(0.0))
        }
        GeometricObject::Conic(conic) => {
            let geodesic_core::ConicRenderability::Renderable(circle) =
                conic.circle_renderability()
            else {
                return None;
            };
            Some((f64::from(world.y) - circle.center.y).atan2(f64::from(world.x) - circle.center.x))
        }
        GeometricObject::Point(_)
        | GeometricObject::Vector(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::FilledPolygon(_)
        | GeometricObject::Measurement(_) => None,
    }
}

pub(super) fn affine_locus_parameter(
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    world: Vec2,
) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    ((f64::from(world.x) - start.x) * dx + (f64::from(world.y) - start.y) * dy)
        / (dx * dx + dy * dy)
}

pub(crate) fn next_tool_label(
    construction: &geodesic_core::Construction,
    tool: ActiveTool,
) -> Option<geodesic_core::Label> {
    (1_u32..).find_map(|index| {
        let label = geodesic_core::Label::parse(format!("{}_{index}", tool.label_prefix())).ok()?;
        construction
            .definitions()
            .all(|(existing, _)| existing != &label)
            .then_some(label)
    })
}
