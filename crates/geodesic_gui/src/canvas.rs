use bevy::prelude::*;
use bevy::{
    color::Alpha,
    input::mouse::{MouseMotion, MouseWheel},
    window::PrimaryWindow,
};
use bevy_egui::EguiContexts;
use geodesic_core::{
    GeoCommand, GeometricObject, LocusParameter, ObjectDefinition, ProjectiveLine, ProjectivePoint,
    parallel_through,
};
use geodesic_io::{LinePattern, PointShape};

use crate::path_renderer::{CanvasBatch, CanvasMesh, PathPainter};
use crate::presentation::bevy_color;
use crate::state::{
    ActiveTool, CanvasContextMenu, DragPreview, DragTarget, GuiState, TOOLBAR_HEIGHT,
};

/// Logical pixels per PostScript point at the conventional 96 dpi.
///
/// Styles persist physical lengths in points; the canvas converts them to
/// screen pixels and keeps that size constant as the camera zooms.
const LOGICAL_PIXELS_PER_BP: f32 = 4.0 / 3.0;
const MIN_POINT_RADIUS_PIXELS: f32 = 1.0;
const MAX_POINT_RADIUS_PIXELS: f32 = 9.0;
const POINT_SELECTION_RADIUS_PIXELS: f32 = 15.0;
const LINE_SELECTION_RADIUS_PIXELS: f32 = 3.0;
/// Extra radius in logical pixels drawn around a selected, previewed, or
/// tool-input point. The halo is additive, so it never scales with the style.
const SELECTION_EXTRA_PIXELS: f32 = 3.0;
/// Extra width in logical pixels for stroke halos. Curves need a bolder band
/// than point markers to read as a highlight.
const SELECTION_STROKE_EXTRA_PIXELS: f32 = 6.0;
/// Movement beyond this distance turns a secondary-button gesture into a drag,
/// matching `GeoGebra`'s distinction between a context click and a selection gesture.
const CONTEXT_MENU_DRAG_THRESHOLD_PIXELS: f32 = 4.0;
/// Keep panel resize strips and panel borders owned by the chrome, not the canvas.
const CANVAS_CHROME_GUTTER: f32 = 4.0;

#[allow(
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "Bevy system resources are passed through ECS wrappers."
)]
pub(crate) fn canvas_input(
    mut mouse_wheel: MessageReader<MouseWheel>,
    mut mouse_motion: MessageReader<MouseMotion>,
    mut egui_contexts: EguiContexts,
    windows: Query<&Window, With<PrimaryWindow>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut camera: Query<(&mut Transform, &mut Projection), With<Camera2d>>,
    mut state: ResMut<GuiState>,
) {
    // Always drain raw messages. Otherwise a wheel or motion event received over
    // a sidebar can be applied later when the cursor returns to the canvas.
    let wheel_events: Vec<_> = mouse_wheel.read().copied().collect();
    let motion_events: Vec<_> = mouse_motion.read().copied().collect();
    let egui_wants_pointer_input = egui_contexts
        .ctx_mut()
        .is_ok_and(|context| context.egui_wants_pointer_input());
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let cursor_is_on_canvas = canvas_contains(cursor, window, state.as_ref());
    let canvas_gesture_active = state.dragging.is_some()
        || state.pan_cursor.is_some()
        || state.middle_pan_cursor.is_some()
        || state.marquee.is_some();
    // The context menu is an egui overlay on top of the canvas. Let its buttons
    // consume pointer input instead of also selecting or dragging the geometry
    // behind them.
    if egui_wants_pointer_input && !canvas_gesture_active {
        state.hovered = None;
        return;
    }
    if !cursor_is_on_canvas && !canvas_gesture_active {
        state.dragging = None;
        state.preview = None;
        state.pan_cursor = None;
        state.middle_pan_cursor = None;
        state.hovered = None;
        return;
    }
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let Projection::Orthographic(orthographic) = projection.as_mut() else {
        return;
    };
    if cursor_is_on_canvas {
        if !wheel_events.is_empty() {
            state.context_menu = None;
        }
        let anchor = screen_to_world(cursor, window, transform.translation, orthographic.scale);
        for event in wheel_events {
            let Some(next_scale) = next_zoom_scale(orthographic.scale, 1.0 - event.y * 0.1) else {
                continue;
            };
            orthographic.scale = next_scale;
            let after = screen_to_world(cursor, window, transform.translation, orthographic.scale);
            let correction = anchor - after;
            transform.translation.x += correction.x;
            transform.translation.y += correction.y;
        }
    }
    if mouse_buttons.just_pressed(MouseButton::Middle) && cursor_is_on_canvas {
        state.middle_pan_cursor = Some(cursor);
    }
    if mouse_buttons.pressed(MouseButton::Middle) && state.middle_pan_cursor.is_some() {
        for event in motion_events {
            transform.translation.x -= event.delta.x * orthographic.scale;
            transform.translation.y += event.delta.y * orthographic.scale;
        }
    }
    if mouse_buttons.just_released(MouseButton::Middle) {
        state.middle_pan_cursor = None;
    }

    if mouse_buttons.just_pressed(MouseButton::Right) && cursor_is_on_canvas {
        state.context_click_origin = Some(cursor);
        return;
    }
    if mouse_buttons.just_released(MouseButton::Right) {
        let Some(origin) = state.context_click_origin.take() else {
            return;
        };
        if !cursor_is_on_canvas || !context_menu_is_click(origin, cursor) {
            return;
        }
        let world = screen_to_world(cursor, window, transform.translation, orthographic.scale);
        let candidates = canvas_candidates(&state.project, world, orthographic.scale);
        let Some(target) = context_menu_target(state.selected.as_ref(), &candidates) else {
            state.context_menu = None;
            return;
        };
        state.select_only(target.clone());
        state.context_menu = Some(CanvasContextMenu {
            screen_position: cursor,
            alternatives: context_menu_alternatives(&candidates, &target),
            target,
        });
        return;
    }

    let world = screen_to_world(cursor, window, transform.translation, orthographic.scale);
    state.hovered = cursor_is_on_canvas
        .then(|| tool_hover_target(state.as_ref(), world, orthographic.scale))
        .flatten();
    let egui_wants_keyboard = egui_contexts
        .ctx_mut()
        .is_ok_and(|context| context.egui_wants_keyboard_input());
    if cursor_is_on_canvas
        && !egui_wants_keyboard
        && state.active_tool == ActiveTool::Move
        && (keyboard.just_pressed(KeyCode::Delete) || keyboard.just_pressed(KeyCode::Backspace))
    {
        delete_selection(state.as_mut());
    }
    if cursor_is_on_canvas && mouse_buttons.just_pressed(MouseButton::Left) {
        if state.active_tool != ActiveTool::Move {
            if !state.project_is_editable() {
                "resolve or discard the Lisp draft before creating objects"
                    .clone_into(&mut state.message);
                return;
            }
            apply_tool_click(state.as_mut(), world, orthographic.scale);
            return;
        }
        let extend = extend_selection_pressed(&keyboard);
        let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
        match select_canvas_object(&state.project, world, orthographic.scale) {
            Some(label) if extend => state.toggle_selected(label),
            Some(label) if state.is_selected(&label) => {
                state.selected = Some(label.clone());
                state.selection_anchor = Some(label);
            }
            Some(label) => state.select_only(label),
            None if shift => {
                let corner = cursor_to_canvas(cursor, window);
                state.marquee = Some(crate::state::Marquee {
                    start: corner,
                    current: corner,
                });
            }
            None if !extend => state.clear_selection(),
            None => {}
        }
        state.dragging = (state.project_is_editable() && !extend && state.marquee.is_none())
            .then(|| {
                state
                    .selected
                    .as_ref()
                    .and_then(|label| drag_target(&state.project.construction, label, world))
            })
            .flatten();
        state.pan_cursor = (state.selected.is_none() && state.marquee.is_none()).then_some(cursor);
    }
    if mouse_buttons.pressed(MouseButton::Left) {
        if let Some(marquee) = state.marquee.as_mut() {
            marquee.current = cursor_to_canvas(cursor, window);
        } else if let Some(target) = &state.dragging {
            state.preview = drag_preview(&state.project.construction, target, world);
        } else if let Some(previous) = state.pan_cursor {
            let delta = cursor - previous;
            transform.translation.x -= delta.x * orthographic.scale;
            transform.translation.y += delta.y * orthographic.scale;
            state.pan_cursor = Some(cursor);
        }
    }
    if mouse_buttons.just_released(MouseButton::Left) {
        if let Some(marquee) = state.marquee.take() {
            apply_marquee_selection(
                state.as_mut(),
                marquee,
                transform.translation.truncate(),
                orthographic.scale,
                window.size() / 2.0,
            );
        } else if let Some(target) = state.dragging.take() {
            state.message = apply_drag(&mut state.project.construction, target, world)
                .unwrap_or_else(|error| format!("error: {error}"));
            if !state.message.starts_with("error:") {
                state.sync_lisp_draft();
            }
        }
        state.preview = None;
        state.pan_cursor = None;
    }
}

/// Whether a modifier that extends the selection instead of replacing it is held.
fn extend_selection_pressed(keyboard: &ButtonInput<KeyCode>) -> bool {
    [
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]
    .into_iter()
    .any(|key| keyboard.pressed(key))
}

/// Converts a window cursor position to viewport-local canvas pixels.
fn cursor_to_canvas(cursor: Vec2, window: &Window) -> Vec2 {
    Vec2::new(
        cursor.x - window.width() / 2.0,
        window.height() / 2.0 - cursor.y,
    )
}

/// The object a tool would accept under the cursor, used for hover previews.
fn tool_hover_target(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    if state.regular_polygon_input.is_some() {
        return None;
    }
    match state.active_tool {
        ActiveTool::Move | ActiveTool::Point => None,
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
fn is_area_target(state: &GuiState, label: &geodesic_core::Label) -> bool {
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

/// Deletes every selected object as one undo unit.
fn delete_selection(state: &mut GuiState) {
    let labels = state.selection();
    if labels.is_empty() {
        return;
    }
    if !state.project_is_editable() {
        "resolve or discard the Lisp draft before deleting objects".clone_into(&mut state.message);
        return;
    }
    // A removed object also removes its dependents, so probe on a clone to keep
    // only labels that still exist when their turn comes.
    let mut probe = state.project.construction.clone();
    let mut commands = Vec::new();
    for label in labels {
        if probe
            .definitions()
            .any(|(candidate, _)| candidate == &label)
        {
            probe
                .apply(GeoCommand::Remove {
                    label: label.clone(),
                })
                .ok();
            commands.push(GeoCommand::Remove { label });
        }
    }
    match state.project.construction.apply_batch(commands) {
        Ok(()) => {
            state.clear_selection();
            "deleted selected objects".clone_into(&mut state.message);
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

/// Selects every object fully inside the marquee rectangle.
fn apply_marquee_selection(
    state: &mut GuiState,
    marquee: crate::state::Marquee,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return;
    };
    let (minimum, maximum) = marquee.bounds();
    let labels: Vec<_> = snapshot
        .iter()
        .filter(|(_, object)| marquee_captures(object, minimum, maximum, origin, scale, half))
        .map(|(label, _)| label.clone())
        .collect();
    if labels.is_empty() {
        state.clear_selection();
    } else {
        state.select_many(labels);
    }
}

/// Whether every sampled point of an object lies inside the marquee rectangle.
fn marquee_captures(
    object: &GeometricObject,
    minimum: Vec2,
    maximum: Vec2,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) -> bool {
    let Some(points) = marquee_sample_points(object, origin, scale, half) else {
        return false;
    };
    !points.is_empty()
        && points.iter().all(|point| {
            point.x >= minimum.x
                && point.x <= maximum.x
                && point.y >= minimum.y
                && point.y <= maximum.y
        })
}

/// Viewport-local anchor where an object's caption is drawn.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "Caption anchors only need screen-space precision."
)]
pub(crate) fn caption_anchor(
    object: &GeometricObject,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) -> Option<Vec2> {
    if let GeometricObject::Conic(conic) = object {
        let geodesic_core::ConicRenderability::Renderable(circle) = conic.circle_renderability()
        else {
            return None;
        };
        let center = affine_to_screen(circle.center, origin, scale);
        return Some(center + Vec2::X * (circle.radius as f32 / scale));
    }
    let points = marquee_sample_points(object, origin, scale, half)?;
    (!points.is_empty()).then(|| points.iter().copied().sum::<Vec2>() / points.len() as f32)
}

/// Viewport-local sample points that bound an object for marquee selection.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas rendering uses Bevy f32 mesh coordinates."
)]
fn marquee_sample_points(
    object: &GeometricObject,
    origin: Vec2,
    scale: f32,
    half: Vec2,
) -> Option<Vec<Vec2>> {
    let point = |point: geodesic_core::RealAffinePoint| affine_to_screen(point, origin, scale);
    match object {
        GeometricObject::Point(point_object) => {
            let geodesic_core::Renderability::Renderable(point_object) =
                point_object.renderability()
            else {
                return None;
            };
            Some(vec![affine_to_screen(point_object, origin, scale)])
        }
        GeometricObject::Line(line) => {
            let geodesic_core::Renderability::Renderable(line) = line.renderability() else {
                return None;
            };
            let constant = (line.a * f64::from(origin.x) + line.b * f64::from(origin.y) + line.c)
                / f64::from(scale);
            if !constant.is_finite() || constant.abs() > f64::from(half.length()) {
                return None;
            }
            let (start, end) = clipped_line(
                line.a as f32,
                line.b as f32,
                constant as f32,
                -half.x,
                half.x,
                -half.y,
                half.y,
            )?;
            Some(vec![start, end])
        }
        GeometricObject::Segment(segment) => Some(vec![point(segment.start), point(segment.end)]),
        GeometricObject::Ray(ray) => {
            let start = point(ray.origin);
            let through = point(ray.through);
            let end = clipped_ray(start, through, half)?;
            Some(vec![start, end])
        }
        GeometricObject::Vector(vector) => Some(vec![point(vector.start), point(vector.end)]),
        GeometricObject::Conic(conic) => {
            let geodesic_core::ConicRenderability::Renderable(circle) =
                conic.circle_renderability()
            else {
                return None;
            };
            let center = affine_to_screen(circle.center, origin, scale);
            let radius = circle.radius as f32 / scale;
            Some(vec![
                center + Vec2::X * radius,
                center - Vec2::X * radius,
                center + Vec2::Y * radius,
                center - Vec2::Y * radius,
            ])
        }
        GeometricObject::CircularArc(arc) => {
            Some(vec![point(arc.center), point(arc.start), point(arc.end)])
        }
        GeometricObject::CircularSector(sector) => Some(vec![
            point(sector.center),
            point(sector.start),
            point(sector.end),
        ]),
        GeometricObject::FilledPolygon(polygon) => {
            Some(polygon.vertices().iter().copied().map(point).collect())
        }
        GeometricObject::Measurement(_) => None,
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "Tool input selection and one-command construction remain together."
)]
fn apply_tool_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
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

fn select_canvas_supporting_locus(
    project: &geodesic_io::Project,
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

fn select_canvas_point_path(
    project: &geodesic_io::Project,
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

fn locus_parameter(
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

fn affine_locus_parameter(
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

#[allow(
    clippy::cast_possible_truncation,
    reason = "Bevy's 2D renderer uses f32 coordinates."
)]
fn select_canvas_object(
    project: &geodesic_io::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    let snapshot = project.construction.evaluate().ok()?;
    snapshot
        .iter()
        .find_map(|(label, object)| match object {
            GeometricObject::Point(point) => match point.renderability() {
                geodesic_core::Renderability::Renderable(point)
                    if point_is_hit_radius(
                        Vec2::new(point.x as f32, point.y as f32),
                        world,
                        point_radius_pixels(project, label),
                        camera_scale,
                    ) =>
                {
                    Some(label.clone())
                }
                _ => None,
            },
            GeometricObject::Line(_)
            | GeometricObject::Segment(_)
            | GeometricObject::Ray(_)
            | GeometricObject::Vector(_)
            | GeometricObject::Conic(_)
            | GeometricObject::CircularArc(_)
            | GeometricObject::CircularSector(_)
            | GeometricObject::FilledPolygon(_)
            | GeometricObject::Measurement(_) => None,
        })
        .or_else(|| {
            snapshot.iter().find_map(|(label, object)| match object {
                GeometricObject::Line(line) if line_is_hit(*line, world, camera_scale) => {
                    Some(label.clone())
                }
                GeometricObject::Segment(segment)
                    if bounded_is_hit(segment.start, segment.end, world, camera_scale) =>
                {
                    Some(label.clone())
                }
                GeometricObject::Vector(vector)
                    if bounded_is_hit(vector.start, vector.end, world, camera_scale) =>
                {
                    Some(label.clone())
                }
                GeometricObject::Ray(ray) if ray_is_hit(ray, world, camera_scale) => {
                    Some(label.clone())
                }
                GeometricObject::Conic(conic)
                    if matches!(
                        conic.circle_renderability(),
                        geodesic_core::ConicRenderability::Renderable(circle)
                            if circle_is_hit(circle.center, circle.radius, world, camera_scale)
                    ) =>
                {
                    Some(label.clone())
                }
                GeometricObject::CircularArc(arc)
                    if arc_is_hit(arc.center, arc.start, arc.end, world, camera_scale) =>
                {
                    Some(label.clone())
                }
                GeometricObject::CircularSector(sector)
                    if sector_is_hit(sector, world, camera_scale) =>
                {
                    Some(label.clone())
                }
                GeometricObject::FilledPolygon(polygon)
                    if polygon.contains(geodesic_core::RealAffinePoint {
                        x: f64::from(world.x),
                        y: f64::from(world.y),
                    }) =>
                {
                    Some(label.clone())
                }
                GeometricObject::Point(_)
                | GeometricObject::Line(_)
                | GeometricObject::Segment(_)
                | GeometricObject::Ray(_)
                | GeometricObject::Vector(_)
                | GeometricObject::Conic(_)
                | GeometricObject::CircularArc(_)
                | GeometricObject::CircularSector(_)
                | GeometricObject::FilledPolygon(_)
                | GeometricObject::Measurement(_) => None,
            })
        })
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
fn canvas_candidates(
    project: &geodesic_io::Project,
    world: Vec2,
    camera_scale: f32,
) -> Vec<geodesic_core::Label> {
    let Ok(snapshot) = project.construction.evaluate() else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for (label, object) in snapshot.iter() {
        let hit = match object {
            GeometricObject::Measurement(_) => false,
            GeometricObject::Point(point) => matches!(
                point.renderability(),
                geodesic_core::Renderability::Renderable(point)
                    if point_is_hit_radius(
                        Vec2::new(point.x as f32, point.y as f32),
                        world,
                        point_radius_pixels(project, label),
                        camera_scale,
                    )
            ),
            GeometricObject::Line(line) => line_is_hit(*line, world, camera_scale),
            GeometricObject::Segment(segment) => {
                bounded_is_hit(segment.start, segment.end, world, camera_scale)
            }
            GeometricObject::Ray(ray) => ray_is_hit(ray, world, camera_scale),
            GeometricObject::Vector(vector) => {
                bounded_is_hit(vector.start, vector.end, world, camera_scale)
            }
            GeometricObject::Conic(conic) => matches!(
                conic.circle_renderability(),
                geodesic_core::ConicRenderability::Renderable(circle)
                    if circle_is_hit(circle.center, circle.radius, world, camera_scale)
            ),
            GeometricObject::CircularArc(arc) => {
                arc_is_hit(arc.center, arc.start, arc.end, world, camera_scale)
            }
            GeometricObject::CircularSector(sector) => sector_is_hit(sector, world, camera_scale),
            GeometricObject::FilledPolygon(polygon) => {
                polygon.contains(geodesic_core::RealAffinePoint {
                    x: f64::from(world.x),
                    y: f64::from(world.y),
                })
            }
        };
        if hit {
            candidates.push(label.clone());
        }
    }
    if let Some(primary) = select_canvas_object(project, world, camera_scale)
        && let Some(position) = candidates
            .iter()
            .position(|candidate| candidate == &primary)
    {
        candidates.swap(0, position);
    }
    candidates
}

pub(crate) fn context_menu_is_click(origin: Vec2, cursor: Vec2) -> bool {
    origin.distance(cursor) <= CONTEXT_MENU_DRAG_THRESHOLD_PIXELS
}

pub(crate) fn context_menu_target(
    selected: Option<&geodesic_core::Label>,
    candidates: &[geodesic_core::Label],
) -> Option<geodesic_core::Label> {
    selected
        .filter(|selected| candidates.contains(selected))
        .cloned()
        .or_else(|| candidates.first().cloned())
}

pub(crate) fn context_menu_alternatives(
    candidates: &[geodesic_core::Label],
    target: &geodesic_core::Label,
) -> Vec<geodesic_core::Label> {
    candidates
        .iter()
        .filter(|candidate| *candidate != target)
        .cloned()
        .collect()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
fn select_canvas_point(
    project: &geodesic_io::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    let snapshot = project.construction.evaluate().ok()?;
    snapshot.iter().find_map(|(label, object)| match object {
        GeometricObject::Point(point) => match point.renderability() {
            geodesic_core::Renderability::Renderable(point)
                if point_is_hit_radius(
                    Vec2::new(point.x as f32, point.y as f32),
                    world,
                    point_radius_pixels(project, label),
                    camera_scale,
                ) =>
            {
                Some(label.clone())
            }
            _ => None,
        },
        GeometricObject::Line(_)
        | GeometricObject::Segment(_)
        | GeometricObject::Ray(_)
        | GeometricObject::Vector(_)
        | GeometricObject::Conic(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::FilledPolygon(_)
        | GeometricObject::Measurement(_) => None,
    })
}

fn drag_preview(
    construction: &geodesic_core::Construction,
    target: &DragTarget,
    world: Vec2,
) -> Option<DragPreview> {
    match target {
        DragTarget::Point(label) => Some(DragPreview::Point {
            label: label.clone(),
            point: ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
        }),
        DragTarget::ConstrainedPoint { label, locus } => {
            let parameter = locus_parameter(construction, locus, world)?;
            let mut preview = construction.clone();
            preview
                .apply(GeoCommand::MovePointOnLocus {
                    label: label.clone(),
                    parameter: LocusParameter::real(parameter),
                })
                .ok()?;
            let GeometricObject::Point(_) = preview.evaluate().ok()?.object(label)? else {
                return None;
            };
            Some(DragPreview::ConstrainedPoint {
                label: label.clone(),
                parameter,
            })
        }
        DragTarget::Line { label, line } => parallel_through(
            ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
            *line,
        )
        .ok()
        .map(|line| DragPreview::Line {
            label: label.clone(),
            line,
        }),
        DragTarget::Polygon { label, origin } => Some(DragPreview::Polygon {
            label: label.clone(),
            delta: world - *origin,
        }),
    }
}

fn apply_drag(
    construction: &mut geodesic_core::Construction,
    target: DragTarget,
    world: Vec2,
) -> Result<String, String> {
    let (command, message) = match target {
        DragTarget::Point(label) => (
            GeoCommand::MovePoint {
                label,
                point: ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
            },
            "moved selected point",
        ),
        DragTarget::Line { label, line } => (
            GeoCommand::MoveLine {
                label,
                line: parallel_through(
                    ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
                    line,
                )
                .map_err(|error| error.to_string())?,
            },
            "moved selected line",
        ),
        DragTarget::ConstrainedPoint { label, locus } => (
            GeoCommand::MovePointOnLocus {
                label,
                parameter: LocusParameter::real(
                    locus_parameter(construction, &locus, world)
                        .ok_or_else(|| "constrained locus is unavailable".to_owned())?,
                ),
            },
            "moved constrained point",
        ),
        DragTarget::Polygon { label, origin } => (
            GeoCommand::TranslateFilledPolygon {
                label,
                dx: f64::from(world.x - origin.x),
                dy: f64::from(world.y - origin.y),
            },
            "moved selected polygon",
        ),
    };
    construction
        .apply(command)
        .map(|()| message.to_owned())
        .map_err(|error| error.to_string())
}

fn drag_target(
    construction: &geodesic_core::Construction,
    label: &geodesic_core::Label,
    world: Vec2,
) -> Option<DragTarget> {
    construction
        .definitions()
        .find_map(|(candidate, definition)| (candidate == label).then_some(definition))
        .and_then(|definition| match definition {
            ObjectDefinition::FreePoint(_) => Some(DragTarget::Point(label.clone())),
            ObjectDefinition::PointOnLocus { locus, .. } => Some(DragTarget::ConstrainedPoint {
                label: label.clone(),
                locus: locus.clone(),
            }),
            ObjectDefinition::FreeLine(line) => Some(DragTarget::Line {
                label: label.clone(),
                line: *line,
            }),
            ObjectDefinition::FilledPolygon { vertices }
                if vertices.iter().all(|vertex| {
                    construction.definitions().any(|(candidate, definition)| {
                        candidate == vertex && matches!(definition, ObjectDefinition::FreePoint(_))
                    })
                }) =>
            {
                Some(DragTarget::Polygon {
                    label: label.clone(),
                    origin: world,
                })
            }
            ObjectDefinition::RegularPolygon { first, second, .. }
                if first != second
                    && [first, second].iter().all(|vertex| {
                        construction.definitions().any(|(candidate, definition)| {
                            candidate == *vertex
                                && matches!(definition, ObjectDefinition::FreePoint(_))
                        })
                    }) =>
            {
                Some(DragTarget::Polygon {
                    label: label.clone(),
                    origin: world,
                })
            }
            ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::Intersection { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. }
            | ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. }
            | ObjectDefinition::Vector { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::AngleBisector { .. }
            | ObjectDefinition::LineAngleBisector { .. }
            | ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. }
            | ObjectDefinition::CircularArc { .. }
            | ObjectDefinition::CircularSector { .. }
            | ObjectDefinition::Semicircle { .. }
            | ObjectDefinition::FilledPolygon { .. }
            | ObjectDefinition::RegularPolygon { .. }
            | ObjectDefinition::PolygonArea { .. }
            | ObjectDefinition::TranslatedPolygon { .. } => None,
        })
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Bevy's 2D renderer uses f32 coordinates."
)]
#[cfg(test)]
pub(crate) fn point_radius_world(diameter_bp: f64, camera_scale: f32) -> f32 {
    point_radius_pixels_from_diameter(diameter_bp) * camera_scale
}

#[cfg(test)]
pub(crate) fn point_selection_radius_world(diameter_bp: f64, camera_scale: f32) -> f32 {
    point_selection_radius_pixels(point_radius_pixels_from_diameter(diameter_bp)) * camera_scale
}

#[cfg(test)]
pub(crate) fn point_is_hit(point: Vec2, cursor: Vec2, diameter_bp: f64, camera_scale: f32) -> bool {
    point_is_hit_radius(
        point,
        cursor,
        point_radius_pixels_from_diameter(diameter_bp),
        camera_scale,
    )
}

fn point_is_hit_radius(point: Vec2, cursor: Vec2, radius_pixels: f32, camera_scale: f32) -> bool {
    point.distance(cursor) <= point_selection_radius_pixels(radius_pixels) * camera_scale
}

fn point_selection_radius_pixels(radius_pixels: f32) -> f32 {
    radius_pixels.max(POINT_SELECTION_RADIUS_PIXELS)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas rendering uses f32 screen-pixel dimensions."
)]
fn bp_to_pixels(points: f64) -> f32 {
    points as f32 * LOGICAL_PIXELS_PER_BP
}

pub(crate) fn point_radius_pixels_from_diameter(diameter_bp: f64) -> f32 {
    (bp_to_pixels(diameter_bp) / 2.0).clamp(MIN_POINT_RADIUS_PIXELS, MAX_POINT_RADIUS_PIXELS)
}

/// Radius of the selection halo around a point marker.
///
/// The halo adds a fixed amount of logical pixels instead of scaling the
/// marker, so small and large points both get the same visible margin.
pub(crate) fn selection_highlight_radius(radius: f32) -> f32 {
    radius + SELECTION_EXTRA_PIXELS
}

/// Width of the selection halo around a stroke.
///
/// Like [`selection_highlight_radius`], the extra width is additive.
pub(crate) fn selection_highlight_width(width: f32) -> f32 {
    width + SELECTION_STROKE_EXTRA_PIXELS
}

pub(crate) fn line_width_pixels(line_width_bp: f64) -> f32 {
    bp_to_pixels(line_width_bp).max(0.0)
}

pub(crate) fn point_radius_pixels(
    project: &geodesic_io::Project,
    label: &geodesic_core::Label,
) -> f32 {
    point_radius_pixels_from_diameter(geodesic_io::effective_style(project, label).point_diameter)
}

pub(crate) fn line_is_hit(line: ProjectiveLine, cursor: Vec2, camera_scale: f32) -> bool {
    let geodesic_core::Renderability::Renderable(line) = line.renderability() else {
        return false;
    };
    (line.a * f64::from(cursor.x) + line.b * f64::from(cursor.y) + line.c).abs()
        <= f64::from(LINE_SELECTION_RADIUS_PIXELS * camera_scale)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
fn bounded_is_hit(
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    cursor: Vec2,
    camera_scale: f32,
) -> bool {
    let start = Vec2::new(start.x as f32, start.y as f32);
    let end = Vec2::new(end.x as f32, end.y as f32);
    let direction = end - start;
    let parameter = (cursor - start).dot(direction) / direction.length_squared();
    let nearest = start + direction * parameter.clamp(0.0, 1.0);
    cursor.distance(nearest) <= LINE_SELECTION_RADIUS_PIXELS * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing is performed in Bevy's f32 world coordinates."
)]
fn ray_is_hit(ray: &geodesic_core::AffineRay, cursor: Vec2, camera_scale: f32) -> bool {
    let origin = Vec2::new(ray.origin.x as f32, ray.origin.y as f32);
    let through = Vec2::new(ray.through.x as f32, ray.through.y as f32);
    let direction = through - origin;
    let parameter = (cursor - origin).dot(direction) / direction.length_squared();
    let nearest = origin + direction * parameter.max(0.0);
    cursor.distance(nearest) <= LINE_SELECTION_RADIUS_PIXELS * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing uses Bevy f32 world coordinates."
)]
fn circle_is_hit(
    center: geodesic_core::RealAffinePoint,
    radius: f64,
    cursor: Vec2,
    camera_scale: f32,
) -> bool {
    let center = Vec2::new(center.x as f32, center.y as f32);
    let distance = center.distance(cursor);
    (distance - radius as f32).abs() <= LINE_SELECTION_RADIUS_PIXELS * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing uses Bevy f32 world coordinates."
)]
fn arc_is_hit(
    center: geodesic_core::RealAffinePoint,
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    cursor: Vec2,
    camera_scale: f32,
) -> bool {
    let center_vec = Vec2::new(center.x as f32, center.y as f32);
    let start_vec = Vec2::new(start.x as f32, start.y as f32);
    let end_vec = Vec2::new(end.x as f32, end.y as f32);
    let radius = center_vec.distance(start_vec);
    let cursor_angle = (cursor.y - center_vec.y).atan2(cursor.x - center_vec.x);
    let start_angle = (start_vec.y - center_vec.y).atan2(start_vec.x - center_vec.x);
    let end_angle = (end_vec.y - center_vec.y).atan2(end_vec.x - center_vec.x);
    let tau = std::f32::consts::TAU;
    let sweep = (end_angle - start_angle).rem_euclid(tau);
    let cursor_sweep = (cursor_angle - start_angle).rem_euclid(tau);
    let angular_tolerance = if radius > f32::EPSILON {
        (LINE_SELECTION_RADIUS_PIXELS * camera_scale / radius).min(1.0)
    } else {
        0.0
    };
    let on_arc = cursor_sweep <= sweep + angular_tolerance
        || (sweep < tau && cursor_sweep >= tau - angular_tolerance);
    on_arc
        && (center_vec.distance(cursor) - radius).abs()
            <= LINE_SELECTION_RADIUS_PIXELS * camera_scale
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas hit testing uses Bevy f32 world coordinates."
)]
fn sector_is_hit(
    sector: &geodesic_core::AffineCircularSector,
    cursor: Vec2,
    camera_scale: f32,
) -> bool {
    if arc_is_hit(
        sector.center,
        sector.start,
        sector.end,
        cursor,
        camera_scale,
    ) || bounded_is_hit(sector.center, sector.start, cursor, camera_scale)
        || bounded_is_hit(sector.center, sector.end, cursor, camera_scale)
    {
        return true;
    }
    let center = Vec2::new(sector.center.x as f32, sector.center.y as f32);
    let start = Vec2::new(sector.start.x as f32, sector.start.y as f32) - center;
    let end = Vec2::new(sector.end.x as f32, sector.end.y as f32) - center;
    let offset = cursor - center;
    if offset.length_squared() > start.length_squared() {
        return false;
    }
    let start_angle = start.y.atan2(start.x);
    let sweep = (end.y.atan2(end.x) - start_angle).rem_euclid(std::f32::consts::TAU);
    let offset_angle = (offset.y.atan2(offset.x) - start_angle).rem_euclid(std::f32::consts::TAU);
    offset_angle <= sweep
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Bevy's color alpha channel uses f32."
)]
fn canvas_color(style: &geodesic_io::ObjectStyle) -> Color {
    bevy_color(&style.color).with_alpha(style.opacity.clamp(0.0, 1.0) as f32)
}

fn selected_canvas_color(style: &geodesic_io::ObjectStyle) -> Color {
    let color = canvas_color(style);
    color.with_alpha(color.alpha() * 0.2)
}

/// Whether an object draws its highlight halo: selected, a tool input, or the
/// object under the cursor while a construction tool is active.
fn is_highlighted(state: &GuiState, label: &geodesic_core::Label) -> bool {
    state.is_selected(label)
        || state.tool_inputs.contains(label)
        || state.hovered.as_ref() == Some(label)
}

pub(crate) fn canvas_contains(cursor: Vec2, window: &Window, state: &GuiState) -> bool {
    let bottom = window.height() - state.bottom_ui_height;
    cursor.x > state.algebra_width + CANVAS_CHROME_GUTTER
        && cursor.x < window.width() - state.style_width - CANVAS_CHROME_GUTTER
        && cursor.y > TOOLBAR_HEIGHT + CANVAS_CHROME_GUTTER
        && cursor.y < bottom - CANVAS_CHROME_GUTTER
}

pub(crate) fn screen_to_world(
    cursor: Vec2,
    window: &Window,
    translation: Vec3,
    scale: f32,
) -> Vec2 {
    Vec2::new(
        (cursor.x - window.width() / 2.0) * scale + translation.x,
        (window.height() / 2.0 - cursor.y) * scale + translation.y,
    )
}

pub(crate) fn next_zoom_scale(current: f32, factor: f32) -> Option<f32> {
    let next = current * factor;
    (current.is_finite()
        && current > 0.0
        && factor.is_finite()
        && factor > 0.0
        && next.is_finite()
        && next > f32::MIN_POSITIVE)
        .then_some(next)
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are owned wrappers."
)]
pub(crate) fn draw_canvas(
    mut commands: Commands,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Transform, &Projection), With<Camera2d>>,
    state: Res<GuiState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut batch: Local<CanvasBatch>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((transform, Projection::Orthographic(projection))) = camera.single() else {
        return;
    };
    batch.painter.clear();
    batch.painter.set_pixel_scale(window.scale_factor());
    let palette = crate::presentation::canvas_palette(crate::presentation::system_theme(&windows));
    paint_scene(
        &mut batch.painter,
        state.as_ref(),
        window.size(),
        transform.translation.truncate(),
        projection.scale,
        palette,
    );
    let error = batch.painter.error().map(str::to_owned);
    if error != batch.last_error {
        if let Some(error) = &error {
            warn!("{error}");
        }
        batch.last_error = error;
    }
    let mesh = batch.painter.mesh();
    let mesh_transform = Transform::from_xyz(transform.translation.x, transform.translation.y, 0.0)
        .with_scale(Vec3::new(projection.scale, projection.scale, 1.0));
    if let Some(handle) = &batch.mesh {
        if let Some(mut asset) = meshes.get_mut(handle) {
            *asset = mesh;
        }
        if let Some(entity) = batch.entity {
            commands.entity(entity).insert(mesh_transform);
        }
    } else {
        let handle = meshes.add(mesh);
        let material = materials.add(ColorMaterial {
            color: Color::WHITE,
            alpha_mode: bevy::sprite_render::AlphaMode2d::Blend,
            ..default()
        });
        batch.entity = Some(
            commands
                .spawn((
                    CanvasMesh,
                    Mesh2d(handle.clone()),
                    MeshMaterial2d(material),
                    mesh_transform,
                ))
                .id(),
        );
        batch.mesh = Some(handle);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    reason = "Finite viewport-local pixel coordinates are converted to Bevy f32 meshes, and one painter order keeps grid, marquee, fills, strokes, and markers explicit."
)]
fn paint_scene(
    painter: &mut PathPainter,
    state: &GuiState,
    size: Vec2,
    origin: Vec2,
    scale: f32,
    palette: crate::presentation::CanvasPalette,
) {
    if !scale.is_finite() || scale <= 0.0 || !origin.is_finite() || !size.is_finite() {
        return;
    }
    let half = size / 2.0;
    let step = f64::from(grid_step(scale));
    let spacing = step / f64::from(scale);
    for (vertical, extent, center) in [(true, half.x, origin.x), (false, half.y, origin.y)] {
        let start =
            ((f64::from(center) - f64::from(extent) * f64::from(scale)) / step).ceil() * step;
        let start = (start - f64::from(center)) / f64::from(scale);
        let count = (f64::from(extent) * 2.0 / spacing).ceil() as usize + 1;
        for index in 0..count {
            let coordinate = (start + index as f64 * spacing) as f32;
            let (a, b) = if vertical {
                (
                    Vec2::new(coordinate, -half.y),
                    Vec2::new(coordinate, half.y),
                )
            } else {
                (
                    Vec2::new(-half.x, coordinate),
                    Vec2::new(half.x, coordinate),
                )
            };
            painter.line(a, b, 1.0, palette.grid);
        }
    }
    let axis = palette.axes;
    let zero = -origin / scale;
    if zero.y.abs() <= half.y {
        painter.line(
            Vec2::new(-half.x, zero.y),
            Vec2::new(half.x, zero.y),
            1.0,
            axis,
        );
    }
    if zero.x.abs() <= half.x {
        painter.line(
            Vec2::new(zero.x, -half.y),
            Vec2::new(zero.x, half.y),
            1.0,
            axis,
        );
    }
    let Some(snapshot) = preview_snapshot(state) else {
        return;
    };
    if let Some(marquee) = state.marquee {
        let (minimum, maximum) = marquee.bounds();
        let color = palette.axes.with_alpha(0.6);
        painter.line(minimum, Vec2::new(maximum.x, minimum.y), 1.0, color);
        painter.line(Vec2::new(maximum.x, minimum.y), maximum, 1.0, color);
        painter.line(maximum, Vec2::new(minimum.x, maximum.y), 1.0, color);
        painter.line(Vec2::new(minimum.x, maximum.y), minimum, 1.0, color);
    }
    for (label, object) in snapshot.iter() {
        if let GeometricObject::FilledPolygon(polygon) = object {
            let style = geodesic_io::effective_style(&state.project, label);
            let color = canvas_color(&style);
            let vertices: Vec<_> = polygon
                .vertices()
                .iter()
                .map(|point| affine_to_screen(*point, origin, scale))
                .collect();
            if is_highlighted(state, label) {
                painter.polygon_outline(
                    &vertices,
                    selection_highlight_width(line_width_pixels(style.line_width)),
                    selected_canvas_color(&style),
                );
            }
            painter.polygon(&vertices, color.with_alpha(color.alpha() * 0.25));
        }
    }
    // Painter order is explicit: grid, axes, lines, then point markers.
    for (label, object) in snapshot.iter() {
        if let GeometricObject::Line(line) = object {
            paint_line(painter, state, label, *line, half, origin, scale);
        }
        if let GeometricObject::Segment(segment) = object {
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
        if let GeometricObject::Ray(ray) = object {
            paint_ray(painter, state, label, *ray, half, origin, scale);
        }
        if let GeometricObject::Vector(vector) = object {
            paint_vector(painter, state, label, *vector, origin, scale);
        }
        if let GeometricObject::Conic(conic) = object {
            paint_conic(painter, state, label, *conic, origin, scale);
        }
        if let GeometricObject::CircularArc(arc) = object {
            paint_arc(painter, state, label, *arc, origin, scale);
        }
        if let GeometricObject::CircularSector(sector) = object {
            paint_sector(painter, state, label, *sector, origin, scale);
        }
    }
    for (label, object) in snapshot.iter() {
        if let GeometricObject::Point(point) = object {
            paint_point(painter, state, label, *point, half, origin, scale);
        }
    }
}

pub(crate) fn preview_snapshot(state: &GuiState) -> Option<geodesic_core::GeometrySnapshot> {
    let mut construction = state.project.construction.clone();
    match state.preview.as_ref() {
        Some(DragPreview::Point { label, point }) => construction
            .apply(GeoCommand::MovePoint {
                label: label.clone(),
                point: *point,
            })
            .ok()?,
        Some(DragPreview::Line { label, line }) => construction
            .apply(GeoCommand::MoveLine {
                label: label.clone(),
                line: *line,
            })
            .ok()?,
        Some(DragPreview::ConstrainedPoint {
            label, parameter, ..
        }) => construction
            .apply(GeoCommand::MovePointOnLocus {
                label: label.clone(),
                parameter: LocusParameter::real(*parameter),
            })
            .ok()?,
        Some(DragPreview::Polygon { label, delta }) => construction
            .apply(GeoCommand::TranslateFilledPolygon {
                label: label.clone(),
                dx: f64::from(delta.x),
                dy: f64::from(delta.y),
            })
            .ok()?,
        None => {}
    }
    construction.evaluate().ok()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Viewport-local mesh coordinates use f32."
)]
fn affine_to_screen(point: geodesic_core::RealAffinePoint, origin: Vec2, scale: f32) -> Vec2 {
    Vec2::new(
        ((point.x - f64::from(origin.x)) / f64::from(scale)) as f32,
        ((point.y - f64::from(origin.y)) / f64::from(scale)) as f32,
    )
}

fn paint_bounded_line(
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
    let style = geodesic_io::effective_style(&state.project, label);
    let width = line_width_pixels(style.line_width);
    if is_highlighted(state, label) {
        painter.line(
            start,
            end,
            selection_highlight_width(width),
            selected_canvas_color(&style),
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

fn paint_styled_line(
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
fn arc_points(center: Vec2, radius: f32, start_angle: f32, sweep: f32) -> Vec<Vec2> {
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

fn flattened_arc_points(center: Vec2, start: Vec2, end: Vec2) -> Vec<Vec2> {
    let radius = start.distance(center);
    let start_angle = (start.y - center.y).atan2(start.x - center.x);
    let tau = std::f32::consts::TAU;
    let mut sweep = (end.y - center.y).atan2(end.x - center.x) - start_angle;
    while sweep <= 0.0 {
        sweep += tau;
    }
    arc_points(center, radius, start_angle, sweep)
}

fn flattened_circle_points(center: Vec2, radius: f32) -> Vec<Vec2> {
    arc_points(center, radius, 0.0, std::f32::consts::TAU)
}

fn paint_styled_stroke(
    painter: &mut PathPainter,
    points: &[Vec2],
    width: f32,
    color: Color,
    pattern: LinePattern,
) {
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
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
            bp_to_pixels(geodesic_io::flandre::DASHED_BP.0),
            bp_to_pixels(geodesic_io::flandre::DASHED_BP.1),
        ),
        LinePattern::Dotted => paint_dotted_stroke(painter, first, rest, width, color),
    }
}

/// Draws Asymptote's `dotted` pattern: round dots one pen width across.
fn paint_dotted_stroke(
    painter: &mut PathPainter,
    first: Vec2,
    rest: &[Vec2],
    width: f32,
    color: Color,
) {
    let gap = bp_to_pixels(geodesic_io::flandre::DOTTED_BP.1);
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

#[allow(
    clippy::too_many_arguments,
    reason = "The dash state is local and passing the unchanged endpoints keeps the accumulator obvious."
)]
fn paint_dashed_stroke(
    painter: &mut PathPainter,
    first: Vec2,
    rest: &[Vec2],
    width: f32,
    color: Color,
    dash: f32,
    gap: f32,
) {
    let mut draw = true;
    let mut remaining = dash;
    let mut segment_start = first;
    for &segment_end in rest {
        let segment = segment_end - segment_start;
        let length = segment.length();
        if length <= f32::EPSILON {
            continue;
        }
        let unit = segment / length;
        let mut drawn_from = segment_start;
        let mut position = 0.0;
        while position < length {
            let left = length - position;
            if remaining <= left {
                let drawn_to = drawn_from + unit * remaining;
                if draw {
                    painter.line(drawn_from, drawn_to, width, color);
                }
                position += remaining;
                drawn_from = drawn_to;
                draw = !draw;
                remaining = if draw { dash } else { gap };
            } else {
                if draw {
                    painter.line(drawn_from, segment_end, width, color);
                }
                remaining -= left;
                position = length;
            }
        }
        segment_start = segment_end;
    }
}

fn paint_ray(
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

fn paint_vector(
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
    let style = geodesic_io::effective_style(&state.project, label);
    let head = (12.0 + line_width_pixels(style.line_width) * 2.0).min(direction.length() / 2.0);
    let base = end - unit * head;
    let offset = unit.perp() * (head / 2.0);
    painter.triangle(end, base + offset, base - offset, canvas_color(&style));
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Canvas rendering uses Bevy f32 mesh coordinates."
)]
fn paint_conic(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    conic: geodesic_core::ComplexProjectiveConic,
    origin: Vec2,
    scale: f32,
) {
    let geodesic_core::ConicRenderability::Renderable(circle) = conic.circle_renderability() else {
        return;
    };
    let style = geodesic_io::effective_style(&state.project, label);
    let center = affine_to_screen(circle.center, origin, scale);
    let radius = circle.radius as f32 / scale;
    if radius.is_finite() {
        if is_highlighted(state, label) {
            painter.circle(
                center,
                radius,
                selection_highlight_width(line_width_pixels(style.line_width)),
                selected_canvas_color(&style),
            );
        }
        match style.line_pattern {
            LinePattern::Solid => painter.circle(
                center,
                radius,
                line_width_pixels(style.line_width),
                canvas_color(&style),
            ),
            LinePattern::Dashed | LinePattern::Dotted => paint_styled_stroke(
                painter,
                &flattened_circle_points(center, radius),
                line_width_pixels(style.line_width),
                canvas_color(&style),
                style.line_pattern,
            ),
        }
    }
}

fn paint_arc(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    arc: geodesic_core::AffineCircularArc,
    origin: Vec2,
    scale: f32,
) {
    let style = geodesic_io::effective_style(&state.project, label);
    let center = affine_to_screen(arc.center, origin, scale);
    let start = affine_to_screen(arc.start, origin, scale);
    let end = affine_to_screen(arc.end, origin, scale);
    if is_highlighted(state, label) {
        painter.arc(
            center,
            start,
            end,
            selection_highlight_width(line_width_pixels(style.line_width)),
            selected_canvas_color(&style),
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

fn paint_sector(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    sector: geodesic_core::AffineCircularSector,
    origin: Vec2,
    scale: f32,
) {
    let style = geodesic_io::effective_style(&state.project, label);
    let center = affine_to_screen(sector.center, origin, scale);
    let start = affine_to_screen(sector.start, origin, scale);
    let end = affine_to_screen(sector.end, origin, scale);
    let color = canvas_color(&style);
    if is_highlighted(state, label) {
        let highlight = selection_highlight_width(line_width_pixels(style.line_width));
        let highlight_color = selected_canvas_color(&style);
        painter.arc(center, start, end, highlight, highlight_color);
        painter.line(center, start, highlight, highlight_color);
        painter.line(center, end, highlight, highlight_color);
    }
    painter.sector(center, start, end, color.with_alpha(color.alpha() * 0.25));
    match style.line_pattern {
        LinePattern::Solid => {
            painter.arc(
                center,
                start,
                end,
                line_width_pixels(style.line_width),
                color,
            );
            painter.line(center, start, line_width_pixels(style.line_width), color);
            painter.line(center, end, line_width_pixels(style.line_width), color);
        }
        LinePattern::Dashed | LinePattern::Dotted => {
            paint_styled_stroke(
                painter,
                &flattened_arc_points(center, start, end),
                line_width_pixels(style.line_width),
                color,
                style.line_pattern,
            );
            paint_styled_line(
                painter,
                center,
                start,
                line_width_pixels(style.line_width),
                color,
                style.line_pattern,
            );
            paint_styled_line(
                painter,
                center,
                end,
                line_width_pixels(style.line_width),
                color,
                style.line_pattern,
            );
        }
    }
}

fn clipped_ray(origin: Vec2, through: Vec2, half: Vec2) -> Option<Vec2> {
    let direction = through - origin;
    let mut parameters = Vec::with_capacity(4);
    if direction.x.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
        parameters.extend([-half.x, half.x].into_iter().filter_map(|x| {
            let parameter = (x - origin.x) / direction.x;
            let y = origin.y + parameter * direction.y;
            (parameter >= 0.0 && (-half.y..=half.y).contains(&y)).then_some(parameter)
        }));
    }
    if direction.y.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
        parameters.extend([-half.y, half.y].into_iter().filter_map(|y| {
            let parameter = (y - origin.y) / direction.y;
            let x = origin.x + parameter * direction.x;
            (parameter >= 0.0 && (-half.x..=half.x).contains(&x)).then_some(parameter)
        }));
    }
    parameters
        .into_iter()
        .reduce(f32::max)
        .map(|parameter| origin + direction * parameter)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Convert only viewport-local positions to mesh precision."
)]
fn paint_point(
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
    let style = geodesic_io::effective_style(&state.project, label);
    let color = canvas_color(&style);
    if is_highlighted(state, label) {
        painter.disk(center, highlight, selected_canvas_color(&style));
        painter.circle(center, highlight, 2.0, color);
    }
    match style.point_shape {
        PointShape::Circle => {
            painter.disk(center, radius, color);
        }
        PointShape::Square => painter.polygon(
            &[
                center + Vec2::new(-radius, -radius),
                center + Vec2::new(radius, -radius),
                center + Vec2::new(radius, radius),
                center + Vec2::new(-radius, radius),
            ],
            color,
        ),
        PointShape::Diamond => painter.polygon(
            &[
                center + Vec2::new(0.0, -radius),
                center + Vec2::new(radius, 0.0),
                center + Vec2::new(0.0, radius),
                center + Vec2::new(-radius, 0.0),
            ],
            color,
        ),
        PointShape::Triangle => painter.triangle(
            center + Vec2::new(0.0, -radius),
            center + Vec2::new(radius, radius),
            center + Vec2::new(-radius, radius),
            color,
        ),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Transform in f64 before producing viewport-local f32 coefficients."
)]
fn paint_line(
    painter: &mut PathPainter,
    state: &GuiState,
    label: &geodesic_core::Label,
    line: ProjectiveLine,
    half: Vec2,
    origin: Vec2,
    scale: f32,
) {
    let geodesic_core::Renderability::Renderable(line) = line.renderability() else {
        return;
    };
    let constant =
        (line.a * f64::from(origin.x) + line.b * f64::from(origin.y) + line.c) / f64::from(scale);
    if !constant.is_finite() || constant.abs() > f64::from(half.length()) {
        return;
    }
    let Some((start, end)) = clipped_line(
        line.a as f32,
        line.b as f32,
        constant as f32,
        -half.x,
        half.x,
        -half.y,
        half.y,
    ) else {
        return;
    };
    let style = geodesic_io::effective_style(&state.project, label);
    let width = line_width_pixels(style.line_width);
    if is_highlighted(state, label) {
        painter.line(
            start,
            end,
            selection_highlight_width(width),
            selected_canvas_color(&style),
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

pub(crate) fn visible_world_bounds(
    windows: &Query<&Window, With<PrimaryWindow>>,
    camera: &Query<(&Transform, &Projection), With<Camera2d>>,
) -> Option<(f32, f32, f32, f32, f32)> {
    let window = windows.single().ok()?;
    let (transform, projection) = camera.single().ok()?;
    let Projection::Orthographic(orthographic) = projection else {
        return None;
    };
    let half_width = window.width() * orthographic.scale / 2.0;
    let half_height = window.height() * orthographic.scale / 2.0;
    Some((
        transform.translation.x - half_width,
        transform.translation.x + half_width,
        transform.translation.y - half_height,
        transform.translation.y + half_height,
        orthographic.scale,
    ))
}

/// Chooses a 1/2/5 grid step that keeps adjacent grid lines about 50 pixels apart.
pub(crate) fn grid_step(scale: f32) -> f32 {
    nice_step((50.0 * scale).max(f32::MIN_POSITIVE))
}

pub(crate) fn nice_step(minimum: f32) -> f32 {
    let exponent = minimum.log10().floor();
    let magnitude = 10.0_f32.powf(exponent);
    let normalized = minimum / magnitude;
    let multiplier = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    multiplier * magnitude
}

pub(crate) fn clipped_line(
    a: f32,
    b: f32,
    c: f32,
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
) -> Option<(Vec2, Vec2)> {
    let mut points = Vec::with_capacity(4);
    if b.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
        for x in [left, right] {
            let y = -(a * x + c) / b;
            if (bottom..=top).contains(&y) {
                points.push(Vec2::new(x, y));
            }
        }
    }
    if a.abs() >= geodesic_core::STANDARD_PRECISION_F32 {
        for y in [bottom, top] {
            let x = -(b * y + c) / a;
            if (left..=right).contains(&x)
                && !points.iter().any(|point| {
                    point.distance(Vec2::new(x, y)) < geodesic_core::STANDARD_PRECISION_F32
                })
            {
                points.push(Vec2::new(x, y));
            }
        }
    }
    points.first().copied().zip(points.get(1).copied())
}

#[cfg(test)]
mod circular_selection_tests {
    use super::{
        apply_tool_click, arc_is_hit, canvas_candidates, delete_selection, marquee_captures,
        paint_arc, paint_conic, paint_sector, select_canvas_object, selection_highlight_radius,
        selection_highlight_width,
    };
    use crate::path_renderer::PathPainter;
    use crate::state::{ActiveTool, GuiState};
    use bevy::prelude::Vec2;
    use bevy::render::mesh::{Indices, Mesh, VertexAttributeValues};
    use geodesic_core::{GeometricObject, Label, ProjectivePoint};

    #[test]
    fn selection_highlight_grows_by_a_fixed_amount() {
        assert!((selection_highlight_radius(2.0) - 5.0).abs() < f32::EPSILON);
        assert!((selection_highlight_radius(8.0) - 11.0).abs() < f32::EPSILON);
        assert!((selection_highlight_width(1.5) - 7.5).abs() < f32::EPSILON);
        assert!((selection_highlight_width(4.0) - 10.0).abs() < f32::EPSILON);
    }

    #[test]
    fn marquee_requires_the_whole_object() {
        let point = GeometricObject::Point(ProjectivePoint::real_affine(1.0, 1.0));
        let half = Vec2::splat(100.0);
        assert!(marquee_captures(
            &point,
            Vec2::ZERO,
            Vec2::splat(2.0),
            Vec2::ZERO,
            1.0,
            half
        ));
        assert!(!marquee_captures(
            &point,
            Vec2::ZERO,
            Vec2::splat(0.5),
            Vec2::ZERO,
            1.0,
            half
        ));
        let segment = GeometricObject::Segment(geodesic_core::AffineSegment {
            start: geodesic_core::RealAffinePoint { x: 0.0, y: 0.0 },
            end: geodesic_core::RealAffinePoint { x: 2.0, y: 0.0 },
        });
        assert!(!marquee_captures(
            &segment,
            Vec2::ZERO,
            Vec2::splat(1.0),
            Vec2::ZERO,
            1.0,
            half
        ));
    }

    #[test]
    fn deleting_a_multi_selection_is_one_undo_unit() {
        let mut state = GuiState::default();
        state.replace_project(
            geodesic_io::load("(geodesic 1 (point A 0 0) (point B 1 0) (segment s A B))")
                .expect("project"),
        );
        let point = Label::parse("A").expect("label");
        let segment = Label::parse("s").expect("label");
        state.select_many([segment.clone(), point.clone()]);
        delete_selection(&mut state);
        assert_eq!(state.project.construction.definitions().count(), 1);
        assert_eq!(state.selection(), Vec::<Label>::new());
        assert!(state.undo_last());
        assert_eq!(state.project.construction.definitions().count(), 3);
    }

    #[test]
    fn polygon_tool_closes_on_first_vertex_and_undoes_as_one_action() {
        let mut state = GuiState::default();
        state.replace_project(
            geodesic_io::load("(geodesic 1 (point A 0 0) (point B 10 0) (point C 0 10))")
                .expect("project"),
        );
        state.active_tool = ActiveTool::FilledPolygon;
        for cursor in [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)] {
            apply_tool_click(&mut state, cursor, 0.01);
        }
        assert_eq!(state.tool_inputs.len(), 3);
        apply_tool_click(&mut state, Vec2::ZERO, 0.01);
        let label = Label::parse("polygon_1").expect("label");
        assert!(matches!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&label),
            Some(GeometricObject::FilledPolygon(_))
        ));
        assert_eq!(state.tool_inputs.len(), 0);
        state.project.construction.undo().expect("undo");
        assert!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&label)
                .is_none()
        );
        state.project.construction.redo().expect("redo");
        assert!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&label)
                .is_some()
        );
    }

    #[test]
    fn point_on_locus_tool_selects_supporting_locus_on_first_click() {
        let mut state = GuiState::default();
        state.replace_project(
            geodesic_io::load("(geodesic 1 (line my_line 0 1 -3))").expect("project"),
        );
        state.active_tool = ActiveTool::PointOnLocus;
        // Clicking the straight locus itself (not a point) must work on the first click.
        apply_tool_click(&mut state, Vec2::new(4.0, 3.0), 0.01);
        let label = Label::parse("point_on_locus_1").expect("label");
        assert!(
            matches!(
                state
                    .project
                    .construction
                    .evaluate()
                    .expect("snapshot")
                    .object(&label),
                Some(GeometricObject::Point(_))
            ),
            "first click on a line should create a constrained point"
        );
    }

    #[test]
    fn point_on_locus_tool_accepts_a_circle() {
        let mut state = GuiState::default();
        state.replace_project(
            geodesic_io::load("(geodesic 1 (point O 0 0) (circle_center_radius c O 2))")
                .expect("project"),
        );
        state.active_tool = ActiveTool::PointOnLocus;
        apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01);
        let label = Label::parse("point_on_locus_1").expect("label");
        assert!(
            matches!(
                state
                    .project
                    .construction
                    .evaluate()
                    .expect("snapshot")
                    .object(&label),
                Some(GeometricObject::Point(_))
            ),
            "clicking a circle should create a constrained point"
        );
    }

    #[test]
    fn regular_polygon_tool_waits_for_side_count_after_two_points() {
        let mut state = GuiState::default();
        state.replace_project(
            geodesic_io::load("(geodesic 1 (point A 0 0) (point B 10 0))").expect("project"),
        );
        state.active_tool = ActiveTool::RegularPolygon;
        apply_tool_click(&mut state, Vec2::ZERO, 0.01);
        apply_tool_click(&mut state, Vec2::new(10.0, 0.0), 0.01);
        assert_eq!(
            state.regular_polygon_input,
            Some((
                Label::parse("A").expect("label"),
                Label::parse("B").expect("label")
            ))
        );
        assert_eq!(state.regular_polygon_sides, 4);
        assert_eq!(state.project.construction.definitions().count(), 2);
    }

    #[test]
    fn polygon_drag_previews_and_commits_one_undo_unit() {
        let mut state = GuiState::default();
        state.replace_project(
            geodesic_io::load(
                "(geodesic 1 (point A 0 0) (point B 10 0) (point C 0 10) (filled_polygon P A B C))",
            )
            .expect("project"),
        );
        let label = Label::parse("P").expect("label");
        let target = super::drag_target(&state.project.construction, &label, Vec2::new(2.0, 2.0))
            .expect("drag target");
        state.preview =
            super::drag_preview(&state.project.construction, &target, Vec2::new(4.0, 5.0));
        let preview = super::preview_snapshot(&state).expect("preview");
        assert_eq!(
            preview.object(&Label::parse("A").expect("label")),
            Some(GeometricObject::Point(
                geodesic_core::ProjectivePoint::real_affine(2.0, 3.0)
            ))
        );
        assert_eq!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&Label::parse("A").expect("label")),
            Some(GeometricObject::Point(
                geodesic_core::ProjectivePoint::real_affine(0.0, 0.0)
            ))
        );
        super::apply_drag(&mut state.project.construction, target, Vec2::new(4.0, 5.0))
            .expect("commit drag");
        assert_eq!(
            state.project.construction.evaluate().expect("snapshot"),
            preview
        );
        state.project.construction.undo().expect("undo drag");
        assert_eq!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&Label::parse("A").expect("label")),
            Some(GeometricObject::Point(
                geodesic_core::ProjectivePoint::real_affine(0.0, 0.0)
            ))
        );
    }

    #[test]
    fn area_tool_selects_filled_region_and_creates_measurement() {
        let mut state = GuiState::default();
        state.replace_project(
            geodesic_io::load(
                "(geodesic 2 (point A 0 0) (point B 10 0) (point C 0 10) (filled_polygon P A B C))",
            )
            .expect("project"),
        );
        state.active_tool = ActiveTool::PolygonArea;
        apply_tool_click(&mut state, Vec2::new(2.0, 2.0), 0.01);
        assert_eq!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&Label::parse("area_1").expect("label")),
            Some(GeometricObject::Measurement(50.0))
        );
        state.project.construction.undo().expect("undo");
        assert!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&Label::parse("area_1").expect("label"))
                .is_none()
        );
    }

    fn stroke_area(mesh: &Mesh, opacity: f32) -> f32 {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("position attribute");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("color attribute");
        };
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("indices");
        };
        indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|triangle| {
                let indices = [
                    triangle[0] as usize,
                    triangle[1] as usize,
                    triangle[2] as usize,
                ];
                if (colors[indices[0]][3] - opacity).abs() > 0.0001 {
                    return None;
                }
                let [a, b, c] =
                    indices.map(|index| Vec2::new(positions[index][0], positions[index][1]));
                Some((b - a).perp_dot(c - a).abs() * 0.5)
            })
            .sum()
    }

    #[test]
    fn circular_canvas_strokes_apply_patterns_and_sector_opacity() {
        for object_name in ["circle", "arc", "sector"] {
            let mut areas = Vec::new();
            for pattern in ["solid", "dashed", "dotted"] {
                let source = format!(
                    "(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circle_center_point circle O A) (circular_arc arc O A B) (circular_sector sector O A B) (style {object_name} \"#ff0000\" 0.15 0.8 circle {pattern}))"
                );
                let mut state = GuiState::default();
                state.replace_project(geodesic_io::load(&source).expect("project"));
                let label = Label::parse(object_name).expect("label");
                let object = state
                    .project
                    .construction
                    .evaluate()
                    .expect("snapshot")
                    .object(&label)
                    .expect("object");
                let mut painter = PathPainter::default();
                match object {
                    GeometricObject::Conic(conic) => {
                        paint_conic(&mut painter, &state, &label, conic, Vec2::ZERO, 0.1);
                    }
                    GeometricObject::CircularArc(arc) => {
                        paint_arc(&mut painter, &state, &label, arc, Vec2::ZERO, 0.1);
                    }
                    GeometricObject::CircularSector(sector) => {
                        paint_sector(&mut painter, &state, &label, sector, Vec2::ZERO, 0.1);
                    }
                    _ => panic!("unexpected object"),
                }
                assert!(painter.error().is_none(), "{object_name} {pattern}");
                let mesh = painter.mesh();
                areas.push(stroke_area(&mesh, 0.8));
                if object_name == "sector" {
                    assert!(
                        stroke_area(&mesh, 0.2) > 7000.0,
                        "sector fill missing for {pattern}"
                    );
                }
            }
            assert!(
                areas[0] > areas[1] && areas[1] > areas[2] && areas[2] > 0.0,
                "{object_name}: {areas:?}"
            );
        }
    }

    #[test]
    fn circular_toolbar_tools_create_single_undoable_constructions() {
        let cases = [
            (ActiveTool::CircleCenterPoint, "circle_1", 2),
            (ActiveTool::CircleThreePoints, "circle_three_points_1", 3),
            (ActiveTool::CircularArc, "circular_arc_1", 3),
            (ActiveTool::CircularSector, "circular_sector_1", 3),
            (ActiveTool::Semicircle, "semicircle_1", 2),
        ];
        for (tool, name, count) in cases {
            let project =
                geodesic_io::load("(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10))")
                    .expect("project");
            let mut state = GuiState::default();
            state.replace_project(project);
            state.active_tool = tool;
            let label = Label::parse(name).expect("label");
            let points = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
            for (index, point) in points[..count].iter().enumerate() {
                apply_tool_click(&mut state, *point, 0.01);
                if index + 1 < count {
                    assert_eq!(state.tool_inputs.len(), index + 1, "{tool:?}");
                    assert!(
                        state
                            .project
                            .construction
                            .evaluate()
                            .expect("snapshot")
                            .object(&label)
                            .is_none(),
                        "{tool:?} created an object too early"
                    );
                }
            }
            assert!(state.tool_inputs.is_empty(), "{tool:?}");
            assert_eq!(
                state.selected.as_ref(),
                Some(&label),
                "{tool:?}: {}",
                state.message
            );
            let snapshot = state.project.construction.evaluate().expect("snapshot");
            let object = snapshot.object(&label).expect("created object");
            assert!(
                match tool {
                    ActiveTool::CircleCenterPoint | ActiveTool::CircleThreePoints =>
                        matches!(object, GeometricObject::Conic(_)),
                    ActiveTool::CircularArc | ActiveTool::Semicircle =>
                        matches!(object, GeometricObject::CircularArc(_)),
                    ActiveTool::CircularSector =>
                        matches!(object, GeometricObject::CircularSector(_)),
                    _ => false,
                },
                "unexpected object for {tool:?}: {object:?}"
            );
            crate::command::execute_command(&mut state.project.construction, ":undo")
                .expect("undo");
            let undone = state.project.construction.evaluate().expect("snapshot");
            assert!(
                undone.object(&label).is_none(),
                "{tool:?} must be removed by one undo"
            );
            for point in ["O", "A", "B"] {
                assert!(
                    undone
                        .object(&Label::parse(point).expect("point label"))
                        .is_some(),
                    "{tool:?} removed input {point}"
                );
            }
            crate::command::execute_command(&mut state.project.construction, ":redo")
                .expect("redo");
            let redone = state.project.construction.evaluate().expect("snapshot");
            assert_eq!(redone.object(&label), Some(object), "{tool:?}");
        }
    }

    #[test]
    fn sector_interior_and_radial_edges_are_selectable() {
        let project = geodesic_io::load("(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circular_sector sector O A B))").expect("project");
        let sector = Label::parse("sector").expect("label");
        for cursor in [
            Vec2::new(4.0, 4.0),
            Vec2::new(5.0, -0.02),
            Vec2::new(-0.02, 5.0),
        ] {
            assert_eq!(
                select_canvas_object(&project, cursor, 0.01),
                Some(sector.clone()),
                "cursor {cursor:?}"
            );
            assert!(canvas_candidates(&project, cursor, 0.01).contains(&sector));
        }
        for cursor in [Vec2::new(-3.0, 3.0), Vec2::new(8.0, 8.0)] {
            assert!(
                !canvas_candidates(&project, cursor, 0.01).contains(&sector),
                "cursor {cursor:?}"
            );
        }
    }

    #[test]
    fn circle_and_arc_selection_respects_stroke_and_sweep() {
        let project = geodesic_io::load("(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circle_center_point circle O A) (circular_arc arc O A B))").expect("project");
        let circle = Label::parse("circle").expect("label");
        let arc = Label::parse("arc").expect("label");
        for (cursor, circle_hit, arc_hit) in [
            (Vec2::new(6.0, 8.0), true, true),
            (Vec2::new(-6.0, 8.0), true, false),
            (Vec2::new(3.0, 4.0), false, false),
            (Vec2::new(6.06, 8.08), false, false),
        ] {
            let candidates = canvas_candidates(&project, cursor, 0.01);
            assert_eq!(
                candidates.contains(&circle),
                circle_hit,
                "circle at {cursor:?}"
            );
            assert_eq!(candidates.contains(&arc), arc_hit, "arc at {cursor:?}");
        }
    }

    #[test]
    fn arc_hit_tolerance_uses_the_arc_radius() {
        let center = geodesic_core::RealAffinePoint { x: 0.0, y: 0.0 };
        let start = geodesic_core::RealAffinePoint { x: 10.0, y: 0.0 };
        let end = geodesic_core::RealAffinePoint { x: 0.0, y: 10.0 };
        let radius = 10.0_f32;
        let angle = std::f32::consts::FRAC_PI_2 + 0.002;
        let near_end = Vec2::new(angle.cos() * radius, angle.sin() * radius);
        let outside_end = Vec2::new(
            (std::f32::consts::FRAC_PI_2 + 0.02).cos() * radius,
            (std::f32::consts::FRAC_PI_2 + 0.02).sin() * radius,
        );
        let before_start = Vec2::new(radius * 0.0_f32.cos(), -0.002_f32);
        assert!(arc_is_hit(center, start, end, near_end, 0.01));
        assert!(!arc_is_hit(center, start, end, outside_end, 0.01));
        assert!(arc_is_hit(center, start, end, before_start, 0.01));
    }
}
