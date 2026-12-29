use super::drag::{apply_drag, drag_preview, drag_target};
use super::pointer::{ButtonState, CanvasPointer, TwoFingerDelta};
use super::selection::{
    apply_marquee_selection, canvas_candidates, context_menu_alternatives, context_menu_is_click,
    context_menu_target, select_canvas_object, select_canvas_object_including_hidden,
};
use super::tools::{apply_tool_click, tool_hover_target};
use super::view::{
    canvas_contains, cursor_to_pane, pan_camera, pane_at, screen_to_world, zoom_about,
};
use crate::geodesic_core::GeoCommand;
use crate::state::{
    ActiveTool, DragGesture, GuiState, InputModifiers, Marquee, MessageType, PanePointer, PaneSlot,
    PaneView, UiPlatform,
};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, egui};

#[cfg(test)]
#[path = "input/intersection_drag_tests.rs"]
mod intersection_drag_tests;

/// Everything one canvas input frame must route to a pane.
struct InputDevices<'a> {
    window: &'a Window,
    pointer: &'a CanvasPointer,
    mouse_buttons: &'a ButtonInput<MouseButton>,
    keyboard: &'a ButtonInput<KeyCode>,
    platform: UiPlatform,
}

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
    mut state: ResMut<GuiState>,
) {
    // Always drain raw messages. Otherwise a wheel or motion event received over
    // a sidebar can be applied later when the cursor returns to the canvas.
    let wheel_events: Vec<_> = mouse_wheel.read().copied().collect();
    let motion_events: Vec<_> = mouse_motion.read().copied().collect();
    let Ok(window) = windows.single() else {
        return;
    };
    let devices = InputDevices {
        window,
        pointer: &pointer,
        mouse_buttons: &mouse_buttons,
        keyboard: &keyboard,
        platform: *platform,
    };
    route_canvas_input(
        &mut state,
        &devices,
        &mut egui_contexts,
        &wheel_events,
        &motion_events,
    );
}

/// Routes one frame to the pane under the pointer and restores the previous
/// active pane after a pure hover.
fn route_canvas_input(
    state: &mut GuiState,
    devices: &InputDevices<'_>,
    egui_contexts: &mut EguiContexts,
    wheel_events: &[MouseWheel],
    motion_events: &[MouseMotion],
) {
    if devices.pointer.suppress_single {
        // A two-finger gesture owns the canvas. Discard the pending
        // single-finger gesture without committing a click or drag.
        discard_single_pointer_state(&mut state.active_pane_mut().pointer);
    }
    let Some(cursor) = devices.pointer.position else {
        clear_cursor_world(&mut state.active_pane_mut().pointer);
        return;
    };
    if overlay_blocks_canvas(state, egui_contexts, cursor) {
        return;
    }
    let cursor_slot = pane_at(cursor, devices.window, state, devices.platform);
    let two_finger = devices.pointer.two_finger.is_some();
    track_gesture_pane(state, two_finger, cursor_slot);
    let gesture_slot = state
        .workspace
        .panes()
        .gesture_slot()
        .or(state.gesture_pane);
    let Some(interaction_slot) = gesture_slot.or(cursor_slot) else {
        clear_all_pointer_state(state);
        return;
    };
    let pressed = pointer_pressed(devices, two_finger);
    activate_pressed_pane(state, pressed, gesture_slot, cursor_slot);
    let previous = state.active_slot();
    let switched = previous != interaction_slot;
    if switched {
        state.activate_pane(interaction_slot);
    }
    let restore = switched && !pressed && gesture_slot.is_none();
    clear_inactive_pointer_state(state, interaction_slot);

    let (mut view, mut pane_pointer, rect) = take_interaction(state, interaction_slot);
    process_canvas_input(
        state,
        devices,
        egui_contexts,
        &mut view,
        &mut pane_pointer,
        rect,
        wheel_events,
        motion_events,
        restore,
    );
    store_interaction(state, interaction_slot, view, pane_pointer);
    end_gesture_tracking(state, two_finger);
    if restore {
        state.activate_pane(previous);
    }
}

fn overlay_blocks_canvas(
    state: &mut GuiState,
    egui_contexts: &mut EguiContexts,
    cursor: Vec2,
) -> bool {
    let egui_overlay = egui_contexts
        .ctx_mut()
        .is_ok_and(|context| pointer_over_egui(context, cursor));
    if !overlay_owns_pointer(egui_overlay, state.workspace.panes().gesture_slot()) {
        return false;
    }
    // Pane activation happens before the per-pane focus check below. A click
    // on a floating egui surface must stop here as well, otherwise it changes
    // the active pane even though the canvas ignores the same pointer event.
    clear_all_pointer_state(state);
    true
}

/// Remembers which pane owns a touch gesture that has no press fields.
fn track_gesture_pane(state: &mut GuiState, two_finger: bool, cursor_slot: Option<PaneSlot>) {
    if two_finger
        && state.gesture_pane.is_none()
        && let Some(slot) = cursor_slot
    {
        state.gesture_pane = Some(slot);
    }
}

/// Whether this frame starts or continues a press-like gesture.
fn pointer_pressed(devices: &InputDevices<'_>, two_finger: bool) -> bool {
    devices.pointer.primary.just_pressed
        || devices.pointer.secondary.just_pressed
        || devices.mouse_buttons.just_pressed(MouseButton::Middle)
        || two_finger
        || devices.pointer.long_press.is_some()
}

/// Activates the pressed pane and dismisses the other pane's overlays.
fn activate_pressed_pane(
    state: &mut GuiState,
    pressed: bool,
    gesture_slot: Option<PaneSlot>,
    cursor_slot: Option<PaneSlot>,
) {
    if !pressed || gesture_slot.is_some() {
        return;
    }
    let Some(slot) = cursor_slot else {
        return;
    };
    for other in PaneSlot::ALL {
        if other != slot {
            let pointer = &mut state.workspace.panes_mut().pane_mut(other).pointer;
            pointer.context_menu = None;
            pointer.context_click_origin = None;
        }
    }
    state.activate_pane(slot);
}

/// Clears every pane's transient pointer state.
fn clear_all_pointer_state(state: &mut GuiState) {
    for slot in PaneSlot::ALL {
        clear_transient_state(&mut state.workspace.panes_mut().pane_mut(slot).pointer);
    }
}

/// Clears hover state outside the interaction pane without ending a gesture.
fn clear_inactive_pointer_state(state: &mut GuiState, interaction_slot: PaneSlot) {
    for slot in PaneSlot::ALL {
        if slot == interaction_slot {
            continue;
        }
        let pane = state.workspace.panes_mut().pane_mut(slot);
        if !pane.pointer.has_gesture() {
            clear_transient_state(&mut pane.pointer);
        }
    }
}

/// Moves one pane's view and pointer state out so input can borrow the
/// document separately.
fn take_interaction(state: &mut GuiState, slot: PaneSlot) -> (PaneView, PanePointer, Rect) {
    let view = state.pane(slot).view;
    let rect = state.pane(slot).rect;
    let pointer = std::mem::take(&mut state.workspace.panes_mut().pane_mut(slot).pointer);
    (view, pointer, rect)
}

/// Writes one pane's view and pointer state back after input.
fn store_interaction(state: &mut GuiState, slot: PaneSlot, view: PaneView, pointer: PanePointer) {
    let pane = state.workspace.panes_mut().pane_mut(slot);
    pane.view = view;
    pane.pointer = pointer;
}

/// Drops the recorded touch gesture once no gesture remains.
fn end_gesture_tracking(state: &mut GuiState, two_finger: bool) {
    if !two_finger && state.workspace.panes().gesture_slot().is_none() {
        state.gesture_pane = None;
    }
}

/// Processes one frame against the interaction pane.
#[allow(
    clippy::too_many_arguments,
    reason = "One frame needs the pane, pointer state, devices, and drained events."
)]
fn process_canvas_input(
    state: &mut GuiState,
    devices: &InputDevices<'_>,
    egui_contexts: &mut EguiContexts,
    view: &mut PaneView,
    pointer: &mut PanePointer,
    rect: Rect,
    wheel_events: &[MouseWheel],
    motion_events: &[MouseMotion],
    hover_only: bool,
) {
    let Some(focus) = pointer_focus(state, pointer, devices, egui_contexts, rect) else {
        return;
    };
    apply_wheel_zoom(view, rect, wheel_events, focus, pointer);
    apply_middle_pan(view, pointer, devices.mouse_buttons, motion_events, focus);
    let frame = InputFrame::new(view, pointer_snapshot(devices.pointer), focus, rect);
    update_cursor_world(pointer, &frame);
    if handle_pointer_gesture(view, state, pointer, &frame) {
        return;
    }
    if devices.pointer.suppress_single {
        // The finger left after a pinch or long press is inert until every
        // finger lifts.
        return;
    }
    handle_tools(
        state,
        pointer,
        devices.keyboard,
        egui_contexts,
        &frame,
        view,
        hover_only,
    );
}

/// Pointer buttons needed after the pane is resolved.
#[derive(Clone, Copy)]
struct PointerSnapshot {
    primary: ButtonState,
    secondary: ButtonState,
    two_finger: Option<TwoFingerDelta>,
    long_press: Option<Vec2>,
}

fn pointer_snapshot(pointer: &CanvasPointer) -> PointerSnapshot {
    PointerSnapshot {
        primary: pointer.primary,
        secondary: pointer.secondary,
        two_finger: pointer.two_finger,
        long_press: pointer.long_press,
    }
}

/// Pointer position and canvas membership resolved before the pane is read.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PointerFocus {
    /// Window-space cursor position.
    cursor: Vec2,
    /// Whether the cursor lies over the interaction pane.
    on_canvas: bool,
}

/// Everything one canvas input frame works with after the pane is resolved.
struct InputFrame {
    pointer: PointerSnapshot,
    /// The pane's rectangle in window-logical coordinates.
    rect: Rect,
    /// Window-space cursor position.
    cursor: Vec2,
    /// World-space cursor position.
    world: Vec2,
    /// World units per screen pixel.
    scale: f32,
    /// Whether the cursor lies over the interaction pane.
    on_canvas: bool,
}

impl InputFrame {
    /// Resolves the world position of the cursor through the pane's view.
    fn new(view: &PaneView, pointer: PointerSnapshot, focus: PointerFocus, rect: Rect) -> Self {
        Self {
            pointer,
            rect,
            cursor: focus.cursor,
            world: screen_to_world(focus.cursor, rect, view.translation, view.scale),
            scale: view.scale,
            on_canvas: focus.on_canvas,
        }
    }
}

/// Resolves the cursor and decides whether the canvas should receive it.
fn pointer_focus(
    state: &GuiState,
    pointer: &mut PanePointer,
    devices: &InputDevices<'_>,
    egui_contexts: &mut EguiContexts,
    rect: Rect,
) -> Option<PointerFocus> {
    let cursor = devices.pointer.position?;
    // `egui_wants_pointer_input` reflects the previous egui pass. On touch
    // there is no hover, so a tap on a floating window arrives before egui has
    // registered the pointer there. The layer under the pointer is already
    // known from that pass, so check it in the same frame as the tap.
    let egui_wants_pointer_input = egui_contexts.ctx_mut().is_ok_and(|context| {
        context.egui_wants_pointer_input() || pointer_over_egui(context, cursor)
    });
    let gesture_active = pointer.dragging.is_some()
        || pointer.pan_cursor.is_some()
        || pointer.middle_pan_cursor.is_some()
        || pointer.marquee.is_some()
        || devices.pointer.two_finger.is_some();
    // A gesture keeps the pane it started in; otherwise membership follows the
    // pane under the pointer, which already excludes every chrome panel.
    let on_canvas = if gesture_active {
        rect.contains(cursor)
    } else {
        canvas_contains(cursor, devices.window, state, devices.platform)
    };
    // The context menu is an egui overlay on top of the canvas. Let its buttons
    // consume pointer input instead of also selecting or dragging the geometry
    // behind them.
    if egui_wants_pointer_input && !gesture_active {
        pointer.hovered.clear();
        clear_cursor_world(pointer);
        return None;
    }
    if !on_canvas && !gesture_active {
        clear_transient_state(pointer);
        return None;
    }
    Some(PointerFocus { cursor, on_canvas })
}

/// Drops the pending single-finger gesture while a touch gesture owns the canvas.
fn discard_single_pointer_state(pointer: &mut PanePointer) {
    pointer.dragging = None;
    pointer.preview = None;
    pointer.pan_cursor = None;
    pointer.marquee = None;
    pointer.hovered.clear();
}

fn clear_cursor_world(pointer: &mut PanePointer) {
    if pointer.cursor_world.is_some() {
        pointer.cursor_world = None;
    }
}

/// Clears the pointer state of a frame that left the canvas.
///
/// Writes only when something is set, so idle frames leave the pane unchanged.
fn clear_transient_state(pointer: &mut PanePointer) {
    let has_transient_state = pointer.dragging.is_some()
        || pointer.preview.is_some()
        || pointer.pan_cursor.is_some()
        || pointer.middle_pan_cursor.is_some()
        || !pointer.hovered.is_empty()
        || pointer.cursor_world.is_some();
    if has_transient_state {
        pointer.dragging = None;
        pointer.preview = None;
        pointer.pan_cursor = None;
        pointer.middle_pan_cursor = None;
        pointer.hovered.clear();
        pointer.cursor_world = None;
    }
}

/// Zooms about the cursor for every wheel event while it is on the canvas.
fn apply_wheel_zoom(
    view: &mut PaneView,
    rect: Rect,
    wheel_events: &[MouseWheel],
    focus: PointerFocus,
    pointer: &mut PanePointer,
) {
    if !focus.on_canvas {
        return;
    }
    if !wheel_events.is_empty() {
        pointer.context_menu = None;
    }
    for event in wheel_events {
        if let Some(step) = zoom_about(
            focus.cursor,
            rect,
            view.translation,
            view.scale,
            1.0 - event.y * 0.1,
        ) {
            view.translation = step.translation;
            view.scale = step.scale;
        }
    }
}

/// Pans the pane while the middle mouse button is held.
fn apply_middle_pan(
    view: &mut PaneView,
    pointer: &mut PanePointer,
    mouse_buttons: &ButtonInput<MouseButton>,
    motion_events: &[MouseMotion],
    focus: PointerFocus,
) {
    if mouse_buttons.just_pressed(MouseButton::Middle) && focus.on_canvas {
        pointer.middle_pan_cursor = Some(focus.cursor);
    }
    if mouse_buttons.pressed(MouseButton::Middle) && pointer.middle_pan_cursor.is_some() {
        for event in motion_events {
            view.translation.x -= event.delta.x * view.scale;
            view.translation.y += event.delta.y * view.scale;
        }
    }
    if mouse_buttons.just_released(MouseButton::Middle) {
        pointer.middle_pan_cursor = None;
    }
}

fn update_cursor_world(pointer: &mut PanePointer, frame: &InputFrame) {
    if frame.on_canvas {
        if pointer.cursor_world != Some(frame.world) {
            pointer.cursor_world = Some(frame.world);
        }
    } else if pointer.cursor_world.is_some() {
        pointer.cursor_world = None;
    }
}

/// Applies a two-finger gesture or long press, either of which ends the frame.
fn handle_pointer_gesture(
    view: &mut PaneView,
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
) -> bool {
    if let Some(gesture) = frame.pointer.two_finger {
        // The gesture stays with the pane where it started even when the
        // fingers drift across the divider.
        apply_two_finger_gesture(view, frame.rect, gesture);
        if frame.on_canvas {
            pointer.cursor_world = Some(screen_to_world(
                frame.cursor,
                frame.rect,
                view.translation,
                view.scale,
            ));
        }
        return true;
    }
    if let Some(position) = frame.pointer.long_press {
        if frame.rect.contains(position) {
            let world = screen_to_world(position, frame.rect, view.translation, view.scale);
            open_context_menu(state, pointer, position, world, view.scale);
        }
        return true;
    }
    false
}

/// Handles the marking, visibility, context-menu, hover, and move input.
fn handle_tools(
    state: &mut GuiState,
    pointer: &mut PanePointer,
    keyboard: &ButtonInput<KeyCode>,
    egui_contexts: &mut EguiContexts,
    frame: &InputFrame,
    view: &mut PaneView,
    hover_only: bool,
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
        handle_marking(state, pointer, frame, frame.pointer.primary, modifiers.alt);
        return;
    }
    // The show/hide tool only toggles visibility; panning and zooming stay available.
    if state.active_tool == ActiveTool::Visibility {
        handle_visibility(state, pointer, frame, frame.pointer.primary);
        return;
    }
    if handle_secondary_button(state, pointer, frame) {
        return;
    }
    update_hover_target(state, pointer, frame, modifiers.alt);
    if !hover_only {
        handle_delete_shortcut(state, keyboard, egui_contexts, frame);
    }
    handle_primary_button(view, state, pointer, frame, modifiers);
}

/// The marking tool: clicks mark incidences, empty presses pan.
fn handle_marking(
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
    primary: ButtonState,
    alt: bool,
) {
    if frame.on_canvas && primary.just_pressed {
        if select_canvas_object(
            &state.project,
            frame.world,
            frame.scale,
            state.selection_radius,
        )
        .is_some()
        {
            super::marking::handle_click(state, frame.world, frame.scale, alt);
            pointer.pan_cursor = None;
        } else {
            pointer.pan_cursor = Some(frame.cursor);
        }
    }
    continue_pan(state, pointer, frame.cursor, primary);
    pointer.hovered.clear();
}

/// The show/hide tool: clicks toggle the object under the cursor.
fn handle_visibility(
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
    primary: ButtonState,
) {
    let target = frame
        .on_canvas
        .then(|| {
            select_canvas_object_including_hidden(
                &state.project,
                frame.world,
                frame.scale,
                state.selection_radius,
            )
        })
        .flatten();
    let hovered: Vec<_> = target.iter().cloned().collect();
    if pointer.hovered != hovered {
        pointer.hovered = hovered;
    }
    if frame.on_canvas && primary.just_pressed {
        if let Some(label) = target {
            state.toggle_visibility(&label);
            pointer.pan_cursor = None;
        } else {
            pointer.pan_cursor = Some(frame.cursor);
        }
    }
    continue_pan(state, pointer, frame.cursor, primary);
}

/// Right-click and long-press context menu handling; returns whether the
/// frame was consumed.
fn handle_secondary_button(
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
) -> bool {
    let secondary = frame.pointer.secondary;
    if secondary.just_pressed && frame.on_canvas {
        pointer.context_click_origin = Some(frame.cursor);
        return true;
    }
    if !secondary.just_released {
        return false;
    }
    let Some(origin) = pointer.context_click_origin.take() else {
        return true;
    };
    if frame.on_canvas && context_menu_is_click(origin, frame.cursor) {
        open_context_menu(state, pointer, frame.cursor, frame.world, frame.scale);
    }
    true
}

fn update_hover_target(
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
    alt: bool,
) {
    if pointer.dragging.is_some() {
        return;
    }
    let hovered = if frame.on_canvas {
        tool_hover_target(state, frame.world, frame.scale, alt)
    } else {
        Vec::new()
    };
    if pointer.hovered != hovered {
        pointer.hovered = hovered;
    }
}

/// Deletes the selection on Delete or Backspace while the Move tool is active.
fn handle_delete_shortcut(
    state: &mut GuiState,
    keyboard: &ButtonInput<KeyCode>,
    egui_contexts: &mut EguiContexts,
    frame: &InputFrame,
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
    pointer: &mut PanePointer,
    frame: &InputFrame,
    modifiers: InputModifiers,
) -> bool {
    if state.active_tool != ActiveTool::Move {
        if !state.project_is_editable() {
            state.set_error(state.text("resolve-create-draft"));
            return true;
        }
        apply_tool_click(state, frame.world, frame.scale, modifiers.alt);
        return true;
    }
    apply_move_press(state, pointer, frame, modifiers);
    false
}

/// Selects under the cursor and arms a drag or pan for the Move tool.
fn apply_move_press(
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
    modifiers: InputModifiers,
) {
    let extend = modifiers.extend_selection;
    match select_canvas_object(
        &state.project,
        frame.world,
        frame.scale,
        state.selection_radius,
    ) {
        Some(label) if extend => state.toggle_selected(label),
        Some(label) if state.is_selected(&label) => {
            state.selected = Some(label.clone());
            state.selection_anchor = Some(label);
        }
        Some(label) => state.select_only(label),
        None if modifiers.marquee => {
            pointer.marquee = Some(start_marquee(state, frame.cursor, frame.rect));
        }
        None if !extend => state.clear_selection(),
        None => {}
    }
    let dragging = state.project_is_editable() && !extend && pointer.marquee.is_none();
    pointer.dragging = dragging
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
            preview_construction: None,
        });
    pointer.pan_cursor =
        (state.selected.is_none() && pointer.marquee.is_none()).then_some(frame.cursor);
}

/// Extends the marquee, drag preview, or pan while the primary button is held.
fn continue_primary_drag(
    view: &mut PaneView,
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
) {
    if let Some(marquee) = pointer.marquee.as_mut() {
        marquee.current = cursor_to_pane(frame.cursor, frame.rect);
        return;
    }
    if let Some(gesture) = pointer.dragging.as_mut() {
        advance_drag(gesture, frame.cursor);
    }
    let active_target = pointer
        .dragging
        .as_ref()
        .filter(|gesture| gesture.active)
        .map(|gesture| gesture.target.clone());
    if let Some(target) = active_target {
        pointer.preview = drag_preview(&state.project.construction, &target, frame.world);
        if let (Some(gesture), Some(preview)) =
            (pointer.dragging.as_mut(), pointer.preview.as_ref())
            && let Ok(next_preview) = state
                .project
                .construction
                .preview_construction(preview.command(), gesture.preview_construction.as_ref())
        {
            gesture.preview_construction = Some(next_preview);
        }
    } else if let Some(previous) = pointer.pan_cursor {
        let delta = frame.cursor - previous;
        view.translation.x -= delta.x * frame.scale;
        view.translation.y += delta.y * frame.scale;
        pointer.pan_cursor = Some(frame.cursor);
    }
}

/// Commits a marquee selection or a finished drag on release.
fn finish_primary_release(
    view: &mut PaneView,
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
) {
    if let Some(marquee) = pointer.marquee.take() {
        apply_marquee_selection(
            state,
            marquee,
            view.translation,
            frame.scale,
            frame.rect.size() / 2.0,
        );
    } else if let Some(gesture) = pointer.dragging.take()
        && gesture.active
    {
        let (message_type, message) = match apply_drag(
            &mut state.project.construction,
            gesture.target,
            frame.world,
            gesture.preview_construction.as_ref(),
        ) {
            Ok(message) => (MessageType::Info, message),
            Err(error) => (
                MessageType::Error,
                state.text_args("error-prefix", &[("error", error)]),
            ),
        };
        state.set_message(message_type, message);
        if state.message_type != MessageType::Error {
            state.sync_lisp_draft();
        }
    }
    pointer.preview = None;
    pointer.pan_cursor = None;
}

/// Routes a primary press, hold, and release to the selection and drag logic.
fn handle_primary_button(
    view: &mut PaneView,
    state: &mut GuiState,
    pointer: &mut PanePointer,
    frame: &InputFrame,
    modifiers: InputModifiers,
) {
    if frame.pointer.primary.just_pressed
        && frame.on_canvas
        && begin_primary_press(state, pointer, frame, modifiers)
    {
        return;
    }
    if frame.pointer.primary.pressed {
        continue_primary_drag(view, state, pointer, frame);
    }
    if frame.pointer.primary.just_released {
        finish_primary_release(view, state, pointer, frame);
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
    state: &mut GuiState,
    pointer: &mut PanePointer,
    cursor: Vec2,
    primary: ButtonState,
) {
    if primary.pressed
        && let Some(previous) = pointer.pan_cursor
    {
        let delta = cursor - previous;
        let mut view = state.view();
        view.translation.x -= delta.x * view.scale;
        view.translation.y += delta.y * view.scale;
        state.set_view(view);
        pointer.pan_cursor = Some(cursor);
    }
    if primary.just_released {
        pointer.pan_cursor = None;
    }
}

/// Applies one frame of two-finger pan and pinch around the centroid.
///
/// Panning keeps the grabbed world point under the centroid, then the anchored
/// zoom keeps that same point fixed while the finger distance changes.
fn apply_two_finger_gesture(view: &mut PaneView, rect: Rect, gesture: TwoFingerDelta) {
    view.translation = pan_camera(view.translation, view.scale, gesture.pan);
    if let Some(step) = zoom_about(
        gesture.centroid,
        rect,
        view.translation,
        view.scale,
        gesture.zoom_factor,
    ) {
        view.translation = step.translation;
        view.scale = step.scale;
    }
}

/// Selects the target under `position` and opens the canvas context menu there.
///
/// Shared by the right-click release and the touch long press so both open the
/// same menu with the same selection semantics.
fn open_context_menu(
    state: &mut GuiState,
    pointer: &mut PanePointer,
    position: Vec2,
    world: Vec2,
    scale: f32,
) {
    let candidates = canvas_candidates(&state.project, world, scale, state.selection_radius);
    let Some(target) = context_menu_target(state.selected.as_ref(), &candidates) else {
        pointer.context_menu = None;
        return;
    };
    state.select_only(target.clone());
    pointer.context_menu = Some(crate::state::CanvasContextMenu {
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

/// Whether an egui overlay owns this pointer without an active canvas gesture.
pub(super) fn overlay_owns_pointer(egui_overlay: bool, gesture_slot: Option<PaneSlot>) -> bool {
    egui_overlay && gesture_slot.is_none()
}

/// Starts a selection rectangle and consumes the latched marquee intent.
///
/// The active rectangle keeps the drag alive, so the latch is one-shot.
pub(super) fn start_marquee(state: &mut GuiState, cursor: Vec2, rect: Rect) -> Marquee {
    let corner = cursor_to_pane(cursor, rect);
    state.modifier_latch.marquee = false;
    Marquee {
        start: corner,
        current: corner,
    }
}

/// Deletes the current selection and its dependents as one undo unit.
pub(crate) fn delete_selection(state: &mut GuiState) {
    let labels = state.selection();
    if labels.is_empty() {
        return;
    }
    if !state.project_is_editable() {
        state.set_error(state.text("resolve-delete-draft"));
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
            crate::geodesic_document::prune_removed_object_data(&mut state.project);
            state.clear_selection();
            state.set_info(state.text("deleted-selected"));
            state.sync_lisp_draft();
        }
        Err(error) => {
            state.set_error(state.text_args("error-prefix", &[("error", error.to_string())]));
        }
    }
}
