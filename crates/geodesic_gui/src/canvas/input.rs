use super::drag::{apply_drag, drag_preview, drag_target};
use super::pointer::{ButtonState, CanvasPointer, TwoFingerDelta};
use super::selection::{
    apply_marquee_selection, canvas_candidates, context_menu_alternatives, context_menu_is_click,
    context_menu_target, select_canvas_object, select_canvas_object_including_hidden,
};
use super::tools::{apply_tool_click, tool_hover_target};
use super::view::{canvas_contains, pan_camera, screen_to_world, zoom_about};
use crate::state::{
    ActiveTool, CanvasContextMenu, DragGesture, GuiState, InputModifiers, UiPlatform,
};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, egui};
use geodesic_core::GeoCommand;

#[allow(
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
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
    platform: Res<UiPlatform>,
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
        discard_single_pointer_state(&mut state);
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(focus) = pointer_focus(&mut state, window, &pointer, &mut egui_contexts, *platform)
    else {
        return;
    };
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let Projection::Orthographic(orthographic) = projection.as_mut() else {
        return;
    };
    let mut view = CanvasView {
        transform: &mut transform,
        orthographic,
        window,
    };
    apply_wheel_zoom(&mut view, &wheel_events, focus, &mut state);
    apply_middle_pan(&mut view, &mouse_buttons, &motion_events, focus, &mut state);
    let frame = InputFrame::new(&view, &pointer, focus);
    update_cursor_world(&mut state, &frame);
    if handle_pointer_gesture(&mut view, &mut state, &frame, *platform) {
        return;
    }
    if pointer.suppress_single {
        // The finger left after a pinch or long press is inert until every
        // finger lifts.
        return;
    }
    handle_tools(&mut view, &mut state, &keyboard, &mut egui_contexts, &frame);
}

/// The camera and window one canvas input frame draws into.
struct CanvasView<'a> {
    transform: &'a mut Transform,
    orthographic: &'a mut OrthographicProjection,
    window: &'a Window,
}

/// Pointer position and canvas membership resolved before the camera is read.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PointerFocus {
    /// Window-space cursor position.
    cursor: Vec2,
    /// Whether the cursor lies over the canvas area.
    on_canvas: bool,
}

/// Everything one canvas input frame works with after the camera is resolved.
struct InputFrame<'a> {
    pointer: &'a CanvasPointer,
    /// Window-space cursor position.
    cursor: Vec2,
    /// World-space cursor position.
    world: Vec2,
    /// World units per screen pixel.
    scale: f32,
    /// Whether the cursor lies over the canvas area.
    on_canvas: bool,
}

impl<'a> InputFrame<'a> {
    /// Resolves the world position of the cursor through the current camera.
    fn new(view: &CanvasView<'_>, pointer: &'a CanvasPointer, focus: PointerFocus) -> Self {
        Self {
            pointer,
            cursor: focus.cursor,
            world: screen_to_world(
                focus.cursor,
                view.window,
                view.transform.translation,
                view.orthographic.scale,
            ),
            scale: view.orthographic.scale,
            on_canvas: focus.on_canvas,
        }
    }
}

/// Resolves the cursor and decides whether the canvas should receive it.
fn pointer_focus(
    state: &mut GuiState,
    window: &Window,
    pointer: &CanvasPointer,
    egui_contexts: &mut EguiContexts,
    platform: UiPlatform,
) -> Option<PointerFocus> {
    let Some(cursor) = pointer.position else {
        clear_cursor_world(state);
        return None;
    };
    // `egui_wants_pointer_input` reflects the previous egui pass. On touch
    // there is no hover, so a tap on a floating window arrives before egui has
    // registered the pointer there. The layer under the pointer is already
    // known from that pass, so check it in the same frame as the tap.
    let egui_wants_pointer_input = egui_contexts.ctx_mut().is_ok_and(|context| {
        context.egui_wants_pointer_input() || pointer_over_egui(context, cursor)
    });
    let on_canvas = canvas_contains(cursor, window, state, platform);
    let gesture_active = state.dragging.is_some()
        || state.pan_cursor.is_some()
        || state.middle_pan_cursor.is_some()
        || state.marquee.is_some()
        || pointer.two_finger.is_some();
    // The context menu is an egui overlay on top of the canvas. Let its buttons
    // consume pointer input instead of also selecting or dragging the geometry
    // behind them.
    if egui_wants_pointer_input && !gesture_active {
        state.hovered.clear();
        clear_cursor_world(state);
        return None;
    }
    if !on_canvas && !gesture_active {
        clear_transient_state(state);
        return None;
    }
    Some(PointerFocus { cursor, on_canvas })
}

/// Drops the pending single-finger gesture while a touch gesture owns the canvas.
fn discard_single_pointer_state(state: &mut GuiState) {
    state.dragging = None;
    state.preview = None;
    state.pan_cursor = None;
    state.marquee = None;
    state.hovered.clear();
}

fn clear_cursor_world(state: &mut GuiState) {
    if state.cursor_world.is_some() {
        state.cursor_world = None;
    }
}

/// Clears the pointer state of a frame that left the canvas.
///
/// Writes only when something is set, so idle frames leave [`GuiState`]
/// unchanged and the canvas can skip rebuilding its mesh.
fn clear_transient_state(state: &mut GuiState) {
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
}

/// Zooms about the cursor for every wheel event while it is on the canvas.
fn apply_wheel_zoom(
    view: &mut CanvasView<'_>,
    wheel_events: &[MouseWheel],
    focus: PointerFocus,
    state: &mut GuiState,
) {
    if !focus.on_canvas {
        return;
    }
    if !wheel_events.is_empty() {
        state.context_menu = None;
    }
    for event in wheel_events {
        if let Some(step) = zoom_about(
            focus.cursor,
            view.window,
            view.transform.translation,
            view.orthographic.scale,
            1.0 - event.y * 0.1,
        ) {
            view.transform.translation = step.translation;
            view.orthographic.scale = step.scale;
        }
    }
}

/// Pans the camera while the middle mouse button is held.
fn apply_middle_pan(
    view: &mut CanvasView<'_>,
    mouse_buttons: &ButtonInput<MouseButton>,
    motion_events: &[MouseMotion],
    focus: PointerFocus,
    state: &mut GuiState,
) {
    if mouse_buttons.just_pressed(MouseButton::Middle) && focus.on_canvas {
        state.middle_pan_cursor = Some(focus.cursor);
    }
    if mouse_buttons.pressed(MouseButton::Middle) && state.middle_pan_cursor.is_some() {
        for event in motion_events {
            view.transform.translation.x -= event.delta.x * view.orthographic.scale;
            view.transform.translation.y += event.delta.y * view.orthographic.scale;
        }
    }
    if mouse_buttons.just_released(MouseButton::Middle) {
        state.middle_pan_cursor = None;
    }
}

fn update_cursor_world(state: &mut GuiState, frame: &InputFrame<'_>) {
    if frame.on_canvas {
        if state.cursor_world != Some(frame.world) {
            state.cursor_world = Some(frame.world);
        }
    } else if state.cursor_world.is_some() {
        state.cursor_world = None;
    }
}

/// Applies a two-finger gesture or long press, either of which ends the frame.
fn handle_pointer_gesture(
    view: &mut CanvasView<'_>,
    state: &mut GuiState,
    frame: &InputFrame<'_>,
    platform: UiPlatform,
) -> bool {
    if let Some(gesture) = frame.pointer.two_finger {
        if frame.on_canvas {
            apply_two_finger_gesture(view, gesture);
            state.cursor_world = Some(screen_to_world(
                frame.cursor,
                view.window,
                view.transform.translation,
                view.orthographic.scale,
            ));
        }
        return true;
    }
    if let Some(position) = frame.pointer.long_press {
        if canvas_contains(position, view.window, state, platform) {
            let world = screen_to_world(
                position,
                view.window,
                view.transform.translation,
                view.orthographic.scale,
            );
            open_context_menu(state, position, world, view.orthographic.scale);
        }
        return true;
    }
    false
}

/// Handles the marking, visibility, context-menu, hover, and move input.
fn handle_tools(
    view: &mut CanvasView<'_>,
    state: &mut GuiState,
    keyboard: &ButtonInput<KeyCode>,
    egui_contexts: &mut EguiContexts,
    frame: &InputFrame<'_>,
) {
    // The marking tool locks construction, but panning and zooming stay available.
    // Held keys and touch latches feed one modifier source for every decision.
    let modifiers = InputModifiers::from_sources(
        alt_pressed(keyboard),
        extend_selection_pressed(keyboard),
        shift_pressed(keyboard),
        state.modifier_latch,
    );
    if state.active_tool == ActiveTool::Mark {
        handle_marking(view, state, frame, frame.pointer.primary, modifiers.alt);
        return;
    }
    // The show/hide tool only toggles visibility; panning and zooming stay available.
    if state.active_tool == ActiveTool::Visibility {
        handle_visibility(view, state, frame, frame.pointer.primary);
        return;
    }
    if handle_secondary_button(state, frame) {
        return;
    }
    update_hover_target(state, frame, modifiers.alt);
    handle_delete_shortcut(state, keyboard, egui_contexts, frame);
    handle_primary_button(view, state, frame, modifiers);
}

/// The marking tool: clicks mark incidences, empty presses pan.
fn handle_marking(
    view: &mut CanvasView<'_>,
    state: &mut GuiState,
    frame: &InputFrame<'_>,
    primary: ButtonState,
    alt: bool,
) {
    if frame.on_canvas && primary.just_pressed {
        if select_canvas_object(&state.project, frame.world, frame.scale).is_some() {
            super::marking::handle_click(state, frame.world, frame.scale, alt);
            state.pan_cursor = None;
        } else {
            state.pan_cursor = Some(frame.cursor);
        }
    }
    continue_pan(view, state, frame.cursor, primary);
    state.hovered.clear();
}

/// The show/hide tool: clicks toggle the object under the cursor.
fn handle_visibility(
    view: &mut CanvasView<'_>,
    state: &mut GuiState,
    frame: &InputFrame<'_>,
    primary: ButtonState,
) {
    let target = frame
        .on_canvas
        .then(|| select_canvas_object_including_hidden(&state.project, frame.world, frame.scale))
        .flatten();
    let hovered: Vec<_> = target.iter().cloned().collect();
    if state.hovered != hovered {
        state.hovered = hovered;
    }
    if frame.on_canvas && primary.just_pressed {
        if let Some(label) = target {
            state.toggle_visibility(&label);
            state.pan_cursor = None;
        } else {
            state.pan_cursor = Some(frame.cursor);
        }
    }
    continue_pan(view, state, frame.cursor, primary);
}

/// Right-click and long-press context menu handling; returns whether the
/// frame was consumed.
fn handle_secondary_button(state: &mut GuiState, frame: &InputFrame<'_>) -> bool {
    let secondary = frame.pointer.secondary;
    if secondary.just_pressed && frame.on_canvas {
        state.context_click_origin = Some(frame.cursor);
        return true;
    }
    if !secondary.just_released {
        return false;
    }
    let Some(origin) = state.context_click_origin.take() else {
        return true;
    };
    if frame.on_canvas && context_menu_is_click(origin, frame.cursor) {
        open_context_menu(state, frame.cursor, frame.world, frame.scale);
    }
    true
}

fn update_hover_target(state: &mut GuiState, frame: &InputFrame<'_>, alt: bool) {
    let hovered = if frame.on_canvas {
        tool_hover_target(state, frame.world, frame.scale, alt)
    } else {
        Vec::new()
    };
    if state.hovered != hovered {
        state.hovered = hovered;
    }
}

/// Deletes the selection on Delete or Backspace while the Move tool is active.
fn handle_delete_shortcut(
    state: &mut GuiState,
    keyboard: &ButtonInput<KeyCode>,
    egui_contexts: &mut EguiContexts,
    frame: &InputFrame<'_>,
) {
    let egui_wants_keyboard = egui_contexts
        .ctx_mut()
        .is_ok_and(|context| context.egui_wants_keyboard_input());
    let delete_pressed =
        keyboard.just_pressed(KeyCode::Delete) || keyboard.just_pressed(KeyCode::Backspace);
    if frame.on_canvas
        && !egui_wants_keyboard
        && state.active_tool == ActiveTool::Move
        && delete_pressed
    {
        delete_selection(state);
    }
}

/// Starts a tool click, a selection, or a drag on a primary press.
///
/// Returns whether the press belongs to a tool, which ends the frame.
fn begin_primary_press(
    state: &mut GuiState,
    frame: &InputFrame<'_>,
    modifiers: InputModifiers,
    window: &Window,
) -> bool {
    if state.active_tool != ActiveTool::Move {
        if !state.project_is_editable() {
            "resolve or discard the Lisp draft before creating objects"
                .clone_into(&mut state.message);
            return true;
        }
        apply_tool_click(state, frame.world, frame.scale, modifiers.alt);
        return true;
    }
    apply_move_press(state, frame, modifiers, window);
    false
}

/// Selects under the cursor and arms a drag or pan for the Move tool.
fn apply_move_press(
    state: &mut GuiState,
    frame: &InputFrame<'_>,
    modifiers: InputModifiers,
    window: &Window,
) {
    let extend = modifiers.extend_selection;
    match select_canvas_object(&state.project, frame.world, frame.scale) {
        Some(label) if extend => state.toggle_selected(label),
        Some(label) if state.is_selected(&label) => {
            state.selected = Some(label.clone());
            state.selection_anchor = Some(label);
        }
        Some(label) => state.select_only(label),
        None if modifiers.marquee => start_marquee(state, frame.cursor, window),
        None if !extend => state.clear_selection(),
        None => {}
    }
    let dragging = state.project_is_editable() && !extend && state.marquee.is_none();
    state.dragging = dragging
        .then(|| {
            state
                .selected
                .as_ref()
                .and_then(|label| drag_target(&state.project.construction, label, frame.world))
        })
        .flatten()
        .map(|target| DragGesture {
            origin: frame.cursor,
            target,
            active: false,
        });
    state.pan_cursor =
        (state.selected.is_none() && state.marquee.is_none()).then_some(frame.cursor);
}

/// Extends the marquee, drag preview, or pan while the primary button is held.
fn continue_primary_drag(view: &mut CanvasView<'_>, state: &mut GuiState, frame: &InputFrame<'_>) {
    if let Some(marquee) = state.marquee.as_mut() {
        marquee.current = cursor_to_canvas(frame.cursor, view.window);
        return;
    }
    if let Some(gesture) = state.dragging.as_mut() {
        advance_drag(gesture, frame.cursor);
    }
    let active_target = state
        .dragging
        .as_ref()
        .filter(|gesture| gesture.active)
        .map(|gesture| gesture.target.clone());
    if let Some(target) = active_target {
        state.preview = drag_preview(&state.project.construction, &target, frame.world);
    } else if let Some(previous) = state.pan_cursor {
        let delta = frame.cursor - previous;
        view.transform.translation.x -= delta.x * frame.scale;
        view.transform.translation.y += delta.y * frame.scale;
        state.pan_cursor = Some(frame.cursor);
    }
}

/// Commits a marquee selection or a finished drag on release.
fn finish_primary_release(view: &mut CanvasView<'_>, state: &mut GuiState, frame: &InputFrame<'_>) {
    if let Some(marquee) = state.marquee.take() {
        apply_marquee_selection(
            state,
            marquee,
            view.transform.translation.truncate(),
            frame.scale,
            view.window.size() / 2.0,
        );
    } else if let Some(gesture) = state.dragging.take()
        && gesture.active
    {
        state.message = apply_drag(&mut state.project.construction, gesture.target, frame.world)
            .unwrap_or_else(|error| format!("error: {error}"));
        if !state.message.starts_with("error:") {
            state.sync_lisp_draft();
        }
    }
    state.preview = None;
    state.pan_cursor = None;
}

/// Routes a primary press, hold, and release to the selection and drag logic.
fn handle_primary_button(
    view: &mut CanvasView<'_>,
    state: &mut GuiState,
    frame: &InputFrame<'_>,
    modifiers: InputModifiers,
) {
    if frame.pointer.primary.just_pressed
        && frame.on_canvas
        && begin_primary_press(state, frame, modifiers, view.window)
    {
        return;
    }
    if frame.pointer.primary.pressed {
        continue_primary_drag(view, state, frame);
    }
    if frame.pointer.primary.just_released {
        finish_primary_release(view, state, frame);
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
    view: &mut CanvasView<'_>,
    state: &mut GuiState,
    cursor: Vec2,
    primary: ButtonState,
) {
    if primary.pressed
        && let Some(previous) = state.pan_cursor
    {
        let delta = cursor - previous;
        view.transform.translation.x -= delta.x * view.orthographic.scale;
        view.transform.translation.y += delta.y * view.orthographic.scale;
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
fn apply_two_finger_gesture(view: &mut CanvasView<'_>, gesture: TwoFingerDelta) {
    view.transform.translation = pan_camera(
        view.transform.translation,
        view.orthographic.scale,
        gesture.pan,
    );
    if let Some(step) = zoom_about(
        gesture.centroid,
        view.window,
        view.transform.translation,
        view.orthographic.scale,
        gesture.zoom_factor,
    ) {
        view.transform.translation = step.translation;
        view.orthographic.scale = step.scale;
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
            geodesic_document::prune_removed_object_data(&mut state.project);
            state.clear_selection();
            "deleted selected objects".clone_into(&mut state.message);
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}
