use crate::geodesic_core::{
    GeoCommand, GeometricObject, Label, LocusParameter, TransformDefinition,
};
use bevy::prelude::*;

use crate::state::{ActiveTool, GuiState, SimilaritySourceChoice};

use super::locus::locus_parameter;
use super::naming::next_tool_label;

/// Completes a generic construction once its inputs are collected.
pub(super) fn finish_generic_tool(state: &mut GuiState, inputs: &[Label], world: Vec2) {
    if state.active_tool == ActiveTool::RegularPolygon {
        state.regular_polygon_sides = 4;
        "4".clone_into(&mut state.regular_polygon_sides_text);
        state.set_info(state.text("enter-vertex-count"));
        return;
    }
    if state.active_tool == ActiveTool::Polar
        && state
            .project
            .construction
            .evaluate()
            .ok()
            .and_then(|snapshot| snapshot.object(&inputs[0]))
            .is_some_and(|object| matches!(object, GeometricObject::Conic(_)))
    {
        state.polar_conic_pending = Some((inputs[0].clone(), inputs[1].clone()));
        state.polar_conic_mode = crate::geodesic_core::PolarConicMode::PolarLines;
        state.set_info(state.text("choose-polarity-mode"));
        return;
    }
    let Some(label) = next_tool_label(&state.project.construction, state.active_tool) else {
        state.set_error(state.text("unable-create-label"));
        return;
    };
    let command = if let Some(command) = straight_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = bisector_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = circular_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = conic_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = polar_tool_command(state, &label, inputs) {
        command
    } else if let Some(command) = transform_tool_command(state, &label, inputs) {
        command
    } else if let Some(command) = locus_tool_command(state, &label, inputs, world) {
        command
    } else {
        return;
    };
    commit_tool_command(state, &label, command);
}

fn polar_tool_command(state: &GuiState, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    if state.active_tool != ActiveTool::Polar {
        return None;
    }
    let object = state
        .project
        .construction
        .evaluate()
        .ok()?
        .object(&inputs[0])?;
    Some(match object {
        GeometricObject::Point(_) => GeoCommand::AddPolarFromPoint {
            label: label.clone(),
            point: inputs[0].clone(),
            conic: inputs[1].clone(),
        },
        GeometricObject::Line(_) | GeometricObject::Segment(_) | GeometricObject::Ray(_) => {
            GeoCommand::AddPoleFromLine {
                label: label.clone(),
                line: inputs[0].clone(),
                conic: inputs[1].clone(),
            }
        }
        _ => return None,
    })
}

/// Commands for tools that build a straight object from two inputs.
fn straight_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
        ActiveTool::Line => GeoCommand::AddLineThrough {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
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
        ActiveTool::PerpendicularFoot => GeoCommand::AddPerpendicularFoot {
            label: label.clone(),
            point: inputs[0].clone(),
            line: inputs[1].clone(),
        },
        _ => return None,
    })
}

/// Commands for tools that build a midpoint or bisector.
fn bisector_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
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
        _ => return None,
    })
}

/// Commands for tools that build a circle, arc, or sector.
fn circular_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
        ActiveTool::CircleCenterPoint => GeoCommand::AddCircleCenterPoint {
            label: label.clone(),
            center: inputs[0].clone(),
            point: inputs[1].clone(),
        },
        ActiveTool::CircleDiameter => GeoCommand::AddCircleDiameter {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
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
        _ => return None,
    })
}

/// Commands for tools that build a conic.
fn conic_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
        ActiveTool::ConicFivePoints => GeoCommand::AddConicFivePoints {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
            third: inputs[2].clone(),
            fourth: inputs[3].clone(),
            fifth: inputs[4].clone(),
        },
        ActiveTool::Ellipse => GeoCommand::AddEllipseFociPoint {
            label: label.clone(),
            first_focus: inputs[0].clone(),
            second_focus: inputs[1].clone(),
            point: inputs[2].clone(),
        },
        ActiveTool::Hyperbola => GeoCommand::AddHyperbolaFociPoint {
            label: label.clone(),
            first_focus: inputs[0].clone(),
            second_focus: inputs[1].clone(),
            point: inputs[2].clone(),
        },
        ActiveTool::Parabola => GeoCommand::AddParabolaFocusDirectrix {
            label: label.clone(),
            focus: inputs[0].clone(),
            directrix: inputs[1].clone(),
        },
        _ => return None,
    })
}

/// Commands for tools that map an object through a transform.
fn transform_tool_command(state: &GuiState, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    let transform = match state.active_tool {
        ActiveTool::ReflectLine => TransformDefinition::ReflectLine {
            axis: inputs[1].clone(),
        },
        ActiveTool::ReflectPoint => TransformDefinition::ReflectPoint {
            center: inputs[1].clone(),
        },
        ActiveTool::Translate => TransformDefinition::Translate {
            from: inputs[1].clone(),
            to: inputs[2].clone(),
        },
        ActiveTool::Rotate => match state.similarity_source {
            SimilaritySourceChoice::CenterPair => TransformDefinition::Rotate {
                center: inputs[1].clone(),
                from: inputs[2].clone(),
                to: inputs[3].clone(),
            },
            SimilaritySourceChoice::TwoPairs => TransformDefinition::RotatePairs {
                first: inputs[1].clone(),
                first_image: inputs[2].clone(),
                second: inputs[3].clone(),
                second_image: inputs[4].clone(),
            },
        },
        ActiveTool::Dilate => TransformDefinition::Dilate {
            center: inputs[1].clone(),
            from: inputs[2].clone(),
            to: inputs[3].clone(),
        },
        _ => return None,
    };
    Some(GeoCommand::AddTransformed {
        label: label.clone(),
        object: inputs[0].clone(),
        transform,
    })
}

/// The point-on-locus command, whose parameter comes from the clicked position.
fn locus_tool_command(
    state: &mut GuiState,
    label: &Label,
    inputs: &[Label],
    world: Vec2,
) -> Option<GeoCommand> {
    if state.active_tool != ActiveTool::PointOnLocus {
        return None;
    }
    let Some(parameter) = locus_parameter(&state.project.construction, &inputs[0], world) else {
        state.set_error(state.text("error-point-on-locus-unsupported"));
        return None;
    };
    Some(GeoCommand::AddPointOnLocus {
        label: label.clone(),
        locus: inputs[0].clone(),
        parameter: LocusParameter::real(parameter),
    })
}

/// Applies a finished construction and reports it.
fn commit_tool_command(state: &mut GuiState, label: &Label, command: GeoCommand) {
    match state.project.construction.apply(command) {
        Ok(()) => {
            state.select_only(label.clone());
            state.set_info(state.text_args(
                "created-object",
                &[
                    ("kind", state.tool_name(state.active_tool)),
                    ("label", label.to_string()),
                ],
            ));
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}
