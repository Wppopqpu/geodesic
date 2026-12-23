use super::drag::{apply_drag, drag_preview, drag_target};
use super::pointer::{ButtonState, CanvasPointer, TwoFingerDelta};
use super::selection::{
    apply_marquee_selection, canvas_candidates, context_menu_alternatives, context_menu_is_click,
    context_menu_target, select_canvas_object, select_canvas_object_including_hidden,
};
use super::tools::{apply_tool_click, tool_hover_target};
use super::view::{canvas_contains, pan_camera, screen_to_world, zoom_about};
use crate::state::{ActiveTool, CanvasContextMenu, DragGesture, GuiState, InputModifiers};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, egui};
use geodesic_core::GeoCommand;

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
    pointer: Res<CanvasPointer>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut camera: Query<(&mut Transform, &mut Projection), With<Camera2d>>,
    mut state: ResMut<GuiState>,
) {
    // Always drain raw messages. Otherwise a wheel or motion event received over
    // a sidebar can be applied later when the cursor returns to the canvas.
    let wheel_events: Vec<_> = mouse_wheel.read().copied().collect();
    let motion_events: Vec<_> = mouse_motion.read().copied().collect();
    if pointer.suppress_single {
        // A two-finger gesture owns the canvas. Discard the pending
        // single-finger gesture without committing a click or drag.
        state.dragging = None;
        state.preview = None;
        state.pan_cursor = None;
        state.marquee = None;
        state.hovered.clear();
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = pointer.position else {
        if state.cursor_world.is_some() {
            state.cursor_world = None;
        }
        return;
    };
    // `egui_wants_pointer_input` reflects the previous egui pass. On touch
    // there is no hover, so a tap on a floating window arrives before egui has
    // registered the pointer there. The layer under the pointer is already
    // known from that pass, so check it in the same frame as the tap.
    let egui_wants_pointer_input = egui_contexts.ctx_mut().is_ok_and(|context| {
        context.egui_wants_pointer_input() || pointer_over_egui(context, cursor)
    });
    let cursor_is_on_canvas = canvas_contains(cursor, window, state.as_ref());
    let canvas_gesture_active = state.dragging.is_some()
        || state.pan_cursor.is_some()
        || state.middle_pan_cursor.is_some()
        || state.marquee.is_some()
        || pointer.two_finger.is_some();
    // The context menu is an egui overlay on top of the canvas. Let its buttons
    // consume pointer input instead of also selecting or dragging the geometry
    // behind them.
    if egui_wants_pointer_input && !canvas_gesture_active {
        state.hovered.clear();
        if state.cursor_world.is_some() {
            state.cursor_world = None;
        }
        return;
    }
    if !cursor_is_on_canvas && !canvas_gesture_active {
        // Write only when something is set, so idle frames leave `GuiState`
        // unchanged and the canvas can skip rebuilding its mesh.
        let has_transient_state = state.dragging.is_some()
            || state.preview.is_some()
            || state.pan_cursor.is_some()
            || state.middle_pan_cursor.is_some()
            || !state.hovered.is_empty()
            || state.cursor_world.is_some();
        if has_transient_state {
            state.dragging = None;
            state.preview = None;
            state.pan_cursor = None;
            state.middle_pan_cursor = None;
            state.hovered.clear();
            state.cursor_world = None;
        }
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
        for event in wheel_events {
            if let Some(step) = zoom_about(
                cursor,
                window,
                transform.translation,
                orthographic.scale,
                1.0 - event.y * 0.1,
            ) {
                transform.translation = step.translation;
                orthographic.scale = step.scale;
            }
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
    let world = screen_to_world(cursor, window, transform.translation, orthographic.scale);
    if cursor_is_on_canvas {
        if state.cursor_world != Some(world) {
            state.cursor_world = Some(world);
        }
    } else if state.cursor_world.is_some() {
        state.cursor_world = None;
    }
    if let Some(gesture) = pointer.two_finger {
        if cursor_is_on_canvas {
            apply_two_finger_gesture(&mut transform, orthographic, window, gesture);
            state.cursor_world = Some(screen_to_world(
                cursor,
                window,
                transform.translation,
                orthographic.scale,
            ));
        }
        return;
    }
    if let Some(position) = pointer.long_press {
        if canvas_contains(position, window, state.as_ref()) {
            let world =
                screen_to_world(position, window, transform.translation, orthographic.scale);
            open_context_menu(state.as_mut(), position, world, orthographic.scale);
        }
        return;
    }
    if pointer.suppress_single {
        // The finger left after a pinch or long press is inert until every
        // finger lifts.
        return;
    }

    // The marking tool locks construction, but panning and zooming stay available.
    // Held keys and touch latches feed one modifier source for every decision below.
    let modifiers = InputModifiers::from_sources(
        alt_pressed(&keyboard),
        extend_selection_pressed(&keyboard),
        shift_pressed(&keyboard),
        state.modifier_latch,
    );
    if state.active_tool == ActiveTool::Mark {
        if cursor_is_on_canvas && pointer.primary.just_pressed {
            if select_canvas_object(&state.project, world, orthographic.scale).is_some() {
                super::marking::handle_click(
                    state.as_mut(),
                    world,
                    orthographic.scale,
                    modifiers.alt,
                );
                state.pan_cursor = None;
            } else {
                state.pan_cursor = Some(cursor);
            }
        }
        continue_pan(
            &mut transform,
            orthographic.scale,
            state.as_mut(),
            cursor,
            pointer.primary,
        );
        state.hovered.clear();
        return;
    }

    // The show/hide tool only toggles visibility; panning and zooming stay available.
    if state.active_tool == ActiveTool::Visibility {
        let target = cursor_is_on_canvas
            .then(|| {
                select_canvas_object_including_hidden(&state.project, world, orthographic.scale)
            })
            .flatten();
        let hovered: Vec<_> = target.iter().cloned().collect();
        if state.hovered != hovered {
            state.hovered = hovered;
        }
        if cursor_is_on_canvas && pointer.primary.just_pressed {
            if let Some(label) = target {
                state.toggle_visibility(&label);
                state.pan_cursor = None;
            } else {
                state.pan_cursor = Some(cursor);
            }
        }
        continue_pan(
            &mut transform,
            orthographic.scale,
            state.as_mut(),
            cursor,
            pointer.primary,
        );
        return;
    }

    if pointer.secondary.just_pressed && cursor_is_on_canvas {
        state.context_click_origin = Some(cursor);
        return;
    }
    if pointer.secondary.just_released {
        let Some(origin) = state.context_click_origin.take() else {
            return;
        };
        if !cursor_is_on_canvas || !context_menu_is_click(origin, cursor) {
            return;
        }
        open_context_menu(state.as_mut(), cursor, world, orthographic.scale);
        return;
    }

    let hovered = if cursor_is_on_canvas {
        tool_hover_target(state.as_ref(), world, orthographic.scale, modifiers.alt)
    } else {
        Vec::new()
    };
    if state.hovered != hovered {
        state.hovered = hovered;
    }
    let egui_wants_keyboard = egui_contexts
        .ctx_mut()
        .is_ok_and(|context| context.egui_wants_keyboard_input());
    let delete_pressed =
        keyboard.just_pressed(KeyCode::Delete) || keyboard.just_pressed(KeyCode::Backspace);
    if cursor_is_on_canvas
        && !egui_wants_keyboard
        && state.active_tool == ActiveTool::Move
        && delete_pressed
    {
        delete_selection(state.as_mut());
    }
    if cursor_is_on_canvas && pointer.primary.just_pressed {
        if state.active_tool != ActiveTool::Move {
            if !state.project_is_editable() {
                "resolve or discard the Lisp draft before creating objects"
                    .clone_into(&mut state.message);
                return;
            }
            apply_tool_click(state.as_mut(), world, orthographic.scale, modifiers.alt);
            return;
        }
        let extend = modifiers.extend_selection;
        let marquee = modifiers.marquee;
        match select_canvas_object(&state.project, world, orthographic.scale) {
            Some(label) if extend => state.toggle_selected(label),
            Some(label) if state.is_selected(&label) => {
                state.selected = Some(label.clone());
                state.selection_anchor = Some(label);
            }
            Some(label) => state.select_only(label),
            None if marquee => start_marquee(state.as_mut(), cursor, window),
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
            .flatten()
            .map(|target| DragGesture {
                origin: cursor,
                target,
                active: false,
            });
        state.pan_cursor = (state.selected.is_none() && state.marquee.is_none()).then_some(cursor);
    }
    if pointer.primary.pressed {
        if let Some(marquee) = state.marquee.as_mut() {
            marquee.current = cursor_to_canvas(cursor, window);
        } else {
            if let Some(gesture) = state.dragging.as_mut() {
                advance_drag(gesture, cursor);
            }
            let active_target = state
                .dragging
                .as_ref()
                .filter(|gesture| gesture.active)
                .map(|gesture| gesture.target.clone());
            if let Some(target) = active_target {
                state.preview = drag_preview(&state.project.construction, &target, world);
            } else if let Some(previous) = state.pan_cursor {
                let delta = cursor - previous;
                transform.translation.x -= delta.x * orthographic.scale;
                transform.translation.y += delta.y * orthographic.scale;
                state.pan_cursor = Some(cursor);
            }
        }
    }
    if pointer.primary.just_released {
        if let Some(marquee) = state.marquee.take() {
            apply_marquee_selection(
                state.as_mut(),
                marquee,
                transform.translation.truncate(),
                orthographic.scale,
                window.size() / 2.0,
            );
        } else if let Some(gesture) = state.dragging.take()
            && gesture.active
        {
            state.message = apply_drag(&mut state.project.construction, gesture.target, world)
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
pub(super) fn extend_selection_pressed(keyboard: &ButtonInput<KeyCode>) -> bool {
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

/// Whether either Alt key is held.
fn alt_pressed(keyboard: &ButtonInput<KeyCode>) -> bool {
    keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight)
}

/// Whether either Shift key is held.
fn shift_pressed(keyboard: &ButtonInput<KeyCode>) -> bool {
    keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight)
}

/// Promotes a pending press to a drag once the pointer leaves the click radius.
///
/// A drag never becomes a click again, even if the pointer returns to its origin.
pub(super) fn advance_drag(gesture: &mut DragGesture, cursor: Vec2) {
    gesture.active |= cursor.distance(gesture.origin) > super::DRAG_START_THRESHOLD_PIXELS;
}

/// Continues a left-button or single-finger pan started on empty canvas.
fn continue_pan(
    transform: &mut Transform,
    scale: f32,
    state: &mut GuiState,
    cursor: Vec2,
    primary: ButtonState,
) {
    if primary.pressed
        && let Some(previous) = state.pan_cursor
    {
        let delta = cursor - previous;
        transform.translation.x -= delta.x * scale;
        transform.translation.y += delta.y * scale;
        state.pan_cursor = Some(cursor);
    }
    if primary.just_released {
        state.pan_cursor = None;
    }
}

/// Applies one frame of two-finger pan and pinch around the centroid.
///
/// Panning keeps the grabbed world point under the centroid, then the anchored
/// zoom keeps that same point fixed while the finger distance changes.
fn apply_two_finger_gesture(
    transform: &mut Transform,
    orthographic: &mut OrthographicProjection,
    window: &Window,
    gesture: TwoFingerDelta,
) {
    transform.translation = pan_camera(transform.translation, orthographic.scale, gesture.pan);
    if let Some(step) = zoom_about(
        gesture.centroid,
        window,
        transform.translation,
        orthographic.scale,
        gesture.zoom_factor,
    ) {
        transform.translation = step.translation;
        orthographic.scale = step.scale;
    }
}

/// Selects the target under `position` and opens the canvas context menu there.
///
/// Shared by the right-click release and the touch long press so both open the
/// same menu with the same selection semantics.
fn open_context_menu(state: &mut GuiState, position: Vec2, world: Vec2, scale: f32) {
    let candidates = canvas_candidates(&state.project, world, scale);
    let Some(target) = context_menu_target(state.selected.as_ref(), &candidates) else {
        state.context_menu = None;
        return;
    };
    state.select_only(target.clone());
    state.context_menu = Some(CanvasContextMenu {
        screen_position: position,
        alternatives: context_menu_alternatives(&candidates, &target),
        target,
    });
}

/// Whether `position` lies over an egui layer other than the canvas background.
///
/// Menus, dialogs, and floating tool windows each own a layer, so a pointer
/// over one of them must not also reach the geometry underneath.
pub(super) fn pointer_over_egui(context: &egui::Context, position: Vec2) -> bool {
    context
        .layer_id_at(egui::pos2(position.x, position.y))
        .is_some_and(|layer| layer != egui::LayerId::background())
}

/// Converts a window cursor position to viewport-local canvas pixels.
pub(super) fn cursor_to_canvas(cursor: Vec2, window: &Window) -> Vec2 {
    Vec2::new(
        cursor.x - window.width() / 2.0,
        window.height() / 2.0 - cursor.y,
    )
}

/// Starts a selection rectangle and consumes the latched marquee intent.
///
/// The active rectangle keeps the drag alive, so the latch is one-shot.
pub(super) fn start_marquee(state: &mut GuiState, cursor: Vec2, window: &Window) {
    let corner = cursor_to_canvas(cursor, window);
    state.marquee = Some(crate::state::Marquee {
        start: corner,
        current: corner,
    });
    state.modifier_latch.marquee = false;
}

/// Deletes the current selection and its dependents as one undo unit.
pub(crate) fn delete_selection(state: &mut GuiState) {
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
