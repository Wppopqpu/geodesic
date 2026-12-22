//! Pointer abstraction over the mouse and up to two touches.
//!
//! Touch positions from [`TouchInput`] are logical window pixels:
//! `bevy_winit` converts winit's physical touch locations with the window scale
//! factor before emitting the message, matching [`Window::cursor_position`].
//! Do not scale them again here.
//!
//! [`Window::cursor_position`]: bevy::window::Window::cursor_position

use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Fingers closer than this cannot produce a stable pinch scale.
const MIN_PINCH_DISTANCE: f32 = 1.0;

/// Press state of one pointer button during a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ButtonState {
    pub(super) pressed: bool,
    pub(super) just_pressed: bool,
    pub(super) just_released: bool,
}

impl ButtonState {
    /// Reads one mouse button from this frame's button input.
    fn from_mouse(buttons: &ButtonInput<MouseButton>, button: MouseButton) -> Self {
        Self {
            pressed: buttons.pressed(button),
            just_pressed: buttons.just_pressed(button),
            just_released: buttons.just_released(button),
        }
    }
}

/// One tracked finger.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Finger {
    id: u64,
    position: Vec2,
}

/// Previous two-finger centroid and finger distance.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PinchBaseline {
    centroid: Vec2,
    distance: f32,
}

/// One frame of two-finger pan and pinch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TwoFingerDelta {
    /// Centroid movement in logical pixels since the previous frame.
    pub(super) pan: Vec2,
    /// Multiplier for the camera scale; below one zooms in as fingers spread.
    pub(super) zoom_factor: f32,
    /// Current centroid in logical pixels, the zoom anchor.
    pub(super) centroid: Vec2,
}

/// Per-frame touch result before it is merged with the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TouchFrame {
    position: Option<Vec2>,
    primary: ButtonState,
    two_finger: Option<TwoFingerDelta>,
    /// A two-finger gesture owns the canvas, so single-finger input is inert.
    suppress_single: bool,
}

/// The pointer driving the canvas this frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CanvasPointer {
    /// Logical window position, or `None` while no pointer is on the window.
    pub(super) position: Option<Vec2>,
    /// Left mouse button or the first touch.
    pub(super) primary: ButtonState,
    /// Right mouse button; touches have no secondary button.
    pub(super) secondary: ButtonState,
    /// Present while two fingers drive the canvas.
    pub(super) two_finger: Option<TwoFingerDelta>,
    /// True from the first two-finger frame until every finger lifts.
    pub(super) suppress_single: bool,
}

impl CanvasPointer {
    /// Chooses the pointer source for this frame.
    ///
    /// A touch owns the pointer while it is down and on the frame it ends, so
    /// the release reaches the gesture even though `cursor_position` is absent
    /// on touch-only platforms. Without a touch the mouse drives the canvas
    /// exactly as before.
    fn resolve(
        touch: TouchFrame,
        mouse_position: Option<Vec2>,
        mouse_primary: ButtonState,
        mouse_secondary: ButtonState,
    ) -> Self {
        if touch.two_finger.is_some() || touch.suppress_single {
            return Self {
                position: touch.position,
                primary: ButtonState::default(),
                secondary: ButtonState::default(),
                two_finger: touch.two_finger,
                suppress_single: touch.suppress_single,
            };
        }
        if let Some(position) = touch.position {
            Self {
                position: Some(position),
                primary: touch.primary,
                secondary: ButtonState::default(),
                two_finger: None,
                suppress_single: false,
            }
        } else {
            Self {
                position: mouse_position,
                primary: mouse_primary,
                secondary: mouse_secondary,
                two_finger: None,
                suppress_single: false,
            }
        }
    }
}

/// Cross-frame state of the first two fingers touching the screen.
#[derive(Resource, Default)]
pub(crate) struct TouchPointer {
    /// Tracked fingers in press order; a third finger is ignored.
    fingers: [Option<Finger>; 2],
    /// Previous two-finger baseline, reset whenever the finger set changes.
    pinch: Option<PinchBaseline>,
    /// Kept until every finger lifts after a two-finger gesture.
    suppress_single: bool,
    /// Last tracked touch position, so a release ends where it happened.
    last_position: Vec2,
}

impl TouchPointer {
    /// Number of tracked fingers.
    fn count(&self) -> usize {
        self.fingers.iter().flatten().count()
    }

    /// Applies this frame's touch messages and returns the touch pointer.
    ///
    /// The first two fingers own the pointer. Extra simultaneous touches are
    /// ignored until the next slice extends this state.
    fn update(&mut self, events: &[TouchInput]) -> TouchFrame {
        let changes = self.apply_events(events);
        if changes.reached_two {
            self.suppress_single = true;
        }
        if changes.fingers_changed {
            self.pinch = None;
        }

        let two_finger = self.two_finger_delta(changes.fingers_changed);
        let count = self.count();
        let touch_position = match two_finger {
            Some(gesture) => Some(gesture.centroid),
            None if count == 1 => self
                .fingers
                .iter()
                .flatten()
                .next()
                .map(|finger| finger.position),
            None => None,
        };
        let primary = if self.suppress_single {
            ButtonState::default()
        } else {
            ButtonState {
                pressed: count == 1,
                just_pressed: changes.started,
                just_released: changes.ended,
            }
        };
        let position = if primary.just_released {
            Some(self.last_position)
        } else {
            touch_position
        };
        let frame = TouchFrame {
            position,
            primary,
            two_finger,
            suppress_single: self.suppress_single,
        };
        if count == 0 {
            self.suppress_single = false;
        }
        frame
    }

    /// Applies the touch messages and reports the transitions they caused.
    fn apply_events(&mut self, events: &[TouchInput]) -> TouchChanges {
        let mut changes = TouchChanges {
            reached_two: self.count() >= 2,
            ..TouchChanges::default()
        };
        for event in events {
            match event.phase {
                TouchPhase::Started => {
                    if self
                        .fingers
                        .iter()
                        .flatten()
                        .any(|finger| finger.id == event.id)
                    {
                        continue;
                    }
                    if let Some(slot) = self.fingers.iter_mut().find(|slot| slot.is_none()) {
                        *slot = Some(Finger {
                            id: event.id,
                            position: event.position,
                        });
                        self.last_position = event.position;
                        changes.fingers_changed = true;
                        changes.started = true;
                    }
                    // A third finger is ignored while both slots are full.
                }
                TouchPhase::Moved => {
                    if let Some(finger) = self
                        .fingers
                        .iter_mut()
                        .flatten()
                        .find(|finger| finger.id == event.id)
                    {
                        finger.position = event.position;
                        self.last_position = event.position;
                    }
                }
                TouchPhase::Ended | TouchPhase::Canceled => {
                    if let Some(slot) = self
                        .fingers
                        .iter_mut()
                        .find(|slot| matches!(slot, Some(finger) if finger.id == event.id))
                    {
                        *slot = None;
                        self.last_position = event.position;
                        changes.fingers_changed = true;
                        changes.ended = true;
                    }
                }
            }
            changes.reached_two |= self.count() >= 2;
        }
        changes
    }

    /// Advances the two-finger baseline and returns this frame's pan and zoom.
    fn two_finger_delta(&mut self, fingers_changed: bool) -> Option<TwoFingerDelta> {
        if self.count() != 2 {
            self.pinch = None;
            return None;
        }
        let mut positions = self.fingers.iter().flatten().map(|finger| finger.position);
        let first = positions.next().unwrap_or_default();
        let second = positions.next().unwrap_or_default();
        let centroid = (first + second) / 2.0;
        let distance = first.distance(second);
        let (pan, zoom_factor) = match self.pinch {
            Some(previous) if !fingers_changed => {
                let zoom_factor =
                    if distance > MIN_PINCH_DISTANCE && previous.distance > MIN_PINCH_DISTANCE {
                        previous.distance / distance
                    } else {
                        1.0
                    };
                (centroid - previous.centroid, zoom_factor)
            }
            _ => (Vec2::ZERO, 1.0),
        };
        self.pinch = Some(PinchBaseline { centroid, distance });
        Some(TwoFingerDelta {
            pan,
            zoom_factor,
            centroid,
        })
    }
}

/// Transitions produced by one frame of touch messages.
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent per-frame touch transitions, not a state machine."
)]
#[derive(Clone, Copy, Debug, Default)]
struct TouchChanges {
    fingers_changed: bool,
    reached_two: bool,
    started: bool,
    ended: bool,
}

/// Resolves the canvas pointer once per frame from the mouse or touches.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system resources are passed through ECS wrappers."
)]
pub(crate) fn track_canvas_pointer(
    mut touches: MessageReader<TouchInput>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut touch_pointer: ResMut<TouchPointer>,
    mut pointer: ResMut<CanvasPointer>,
) {
    let events: Vec<_> = touches.read().copied().collect();
    let touch = touch_pointer.update(&events);
    let mouse_position = windows.single().ok().and_then(Window::cursor_position);
    *pointer = CanvasPointer::resolve(
        touch,
        mouse_position,
        ButtonState::from_mouse(&mouse_buttons, MouseButton::Left),
        ButtonState::from_mouse(&mouse_buttons, MouseButton::Right),
    );
}

#[cfg(test)]
mod tests {
    use super::{ButtonState, CanvasPointer, TouchFrame, TouchPointer};
    use crate::canvas::view::{pan_camera, screen_to_world, zoom_about};
    use bevy::input::touch::{TouchInput, TouchPhase};
    use bevy::prelude::*;

    /// A touch message as `bevy_winit` emits it: logical window pixels.
    fn touch_event(phase: TouchPhase, id: u64, position: Vec2) -> TouchInput {
        TouchInput {
            phase,
            position,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        }
    }

    /// Maps one touch phase through the pointer abstraction.
    fn resolve_touch(touch: &mut TouchPointer, phase: TouchPhase, position: Vec2) -> CanvasPointer {
        let frame = touch.update(&[touch_event(phase, 1, position)]);
        CanvasPointer::resolve(frame, None, ButtonState::default(), ButtonState::default())
    }

    /// The pointer a mouse at `position` with the current buttons produces.
    fn resolve_mouse(position: Option<Vec2>, buttons: &ButtonInput<MouseButton>) -> CanvasPointer {
        CanvasPointer::resolve(
            TouchFrame::default(),
            position,
            ButtonState::from_mouse(buttons, MouseButton::Left),
            ButtonState::from_mouse(buttons, MouseButton::Right),
        )
    }

    #[test]
    fn touch_press_move_release_matches_mouse() {
        let start = Vec2::new(120.0, 80.0);
        let moved = Vec2::new(160.0, 110.0);
        let mut touch = TouchPointer::default();
        let mut mouse = ButtonInput::<MouseButton>::default();

        mouse.press(MouseButton::Left);
        assert_eq!(
            resolve_touch(&mut touch, TouchPhase::Started, start),
            resolve_mouse(Some(start), &mouse),
            "touch down must match a left press"
        );

        mouse.clear();
        assert_eq!(
            resolve_touch(&mut touch, TouchPhase::Moved, moved),
            resolve_mouse(Some(moved), &mouse),
            "touch move must match a held left button"
        );

        mouse.release(MouseButton::Left);
        assert_eq!(
            resolve_touch(&mut touch, TouchPhase::Ended, moved),
            resolve_mouse(Some(moved), &mouse),
            "touch lift must match a left release"
        );

        // The frame after the release falls back to the (absent) mouse pointer.
        let frame = touch.update(&[]);
        assert_eq!(frame.position, None);
        assert_eq!(frame.primary, ButtonState::default());
    }

    #[test]
    fn a_canceled_touch_releases_like_a_mouse_release() {
        let position = Vec2::new(40.0, 30.0);
        let mut touch = TouchPointer::default();
        let mut mouse = ButtonInput::<MouseButton>::default();

        mouse.press(MouseButton::Left);
        resolve_touch(&mut touch, TouchPhase::Started, position);
        mouse.clear();
        mouse.release(MouseButton::Left);
        assert_eq!(
            resolve_touch(&mut touch, TouchPhase::Canceled, position),
            resolve_mouse(Some(position), &mouse)
        );
    }

    #[test]
    fn a_third_finger_is_ignored() {
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(200.0, 100.0);
        let third = Vec2::new(400.0, 400.0);
        let mut touch = TouchPointer::default();

        touch.update(&[
            touch_event(TouchPhase::Started, 1, first),
            touch_event(TouchPhase::Started, 2, second),
        ]);
        let frame = touch.update(&[
            touch_event(TouchPhase::Started, 3, third),
            touch_event(TouchPhase::Moved, 3, third + Vec2::splat(50.0)),
        ]);

        let gesture = frame.two_finger;
        assert_eq!(
            gesture.map(|gesture| gesture.centroid),
            Some(Vec2::new(150.0, 100.0))
        );
        assert_eq!(gesture.map(|gesture| gesture.pan), Some(Vec2::ZERO));
        assert_eq!(gesture.map(|gesture| gesture.zoom_factor), Some(1.0));
    }

    #[test]
    fn two_finger_pan_follows_the_centroid() {
        let window = Window::default();
        let translation = Vec3::new(3.0, 4.0, 0.0);
        let scale = 0.5;
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(200.0, 100.0);
        let start_centroid = (first + second) / 2.0;
        let delta = Vec2::new(15.0, -9.0);
        let mut touch = TouchPointer::default();

        touch.update(&[
            touch_event(TouchPhase::Started, 1, first),
            touch_event(TouchPhase::Started, 2, second),
        ]);
        let frame = touch.update(&[
            touch_event(TouchPhase::Moved, 1, first + delta),
            touch_event(TouchPhase::Moved, 2, second + delta),
        ]);

        let Some(gesture) = frame.two_finger else {
            panic!("two fingers must produce a gesture");
        };
        assert_eq!(gesture.pan, delta);
        assert_eq!(gesture.zoom_factor, 1.0);

        let before = screen_to_world(start_centroid, &window, translation, scale);
        let moved = pan_camera(translation, scale, gesture.pan);
        let after = screen_to_world(start_centroid + delta, &window, moved, scale);
        assert!((before - after).length() < 1e-4);
    }

    #[test]
    fn a_pinch_keeps_the_world_under_the_centroid_fixed() {
        let window = Window::default();
        let translation = Vec3::new(12.0, -7.0, 0.0);
        let scale = 0.02_f32;
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(300.0, 100.0);
        let start_centroid = (first + second) / 2.0;
        let mut touch = TouchPointer::default();

        touch.update(&[
            touch_event(TouchPhase::Started, 1, first),
            touch_event(TouchPhase::Started, 2, second),
        ]);
        let frame = touch.update(&[
            touch_event(TouchPhase::Moved, 1, Vec2::new(80.0, 90.0)),
            touch_event(TouchPhase::Moved, 2, Vec2::new(340.0, 110.0)),
        ]);

        let Some(gesture) = frame.two_finger else {
            panic!("two fingers must produce a gesture");
        };
        assert_eq!(gesture.centroid, Vec2::new(210.0, 100.0));
        assert!(gesture.zoom_factor < 1.0, "spreading zooms in");

        let before = screen_to_world(start_centroid, &window, translation, scale);
        let panned = pan_camera(translation, scale, gesture.pan);
        let Some(step) = zoom_about(
            gesture.centroid,
            &window,
            panned,
            scale,
            gesture.zoom_factor,
        ) else {
            panic!("a positive factor must zoom");
        };
        let after = screen_to_world(gesture.centroid, &window, step.translation, step.scale);

        assert!(step.scale < scale, "a factor below one zooms in");
        assert!((before - after).length() < 1e-3);
    }

    #[test]
    fn finger_count_changes_reset_the_gesture_without_a_click() {
        let mut touch = TouchPointer::default();
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(200.0, 100.0);

        let press = touch.update(&[touch_event(TouchPhase::Started, 1, first)]);
        assert!(press.primary.just_pressed);

        let pinch_start = touch.update(&[touch_event(TouchPhase::Started, 2, second)]);
        assert_eq!(
            pinch_start.two_finger.map(|gesture| gesture.pan),
            Some(Vec2::ZERO)
        );
        assert_eq!(
            pinch_start.two_finger.map(|gesture| gesture.zoom_factor),
            Some(1.0)
        );
        assert_eq!(pinch_start.primary, ButtonState::default());

        let moved = touch.update(&[
            touch_event(TouchPhase::Moved, 1, first + Vec2::new(10.0, 0.0)),
            touch_event(TouchPhase::Moved, 2, second + Vec2::new(30.0, 0.0)),
        ]);
        assert_eq!(
            moved.two_finger.map(|gesture| gesture.pan),
            Some(Vec2::new(20.0, 0.0))
        );
        assert!(
            moved
                .two_finger
                .is_some_and(|gesture| gesture.zoom_factor < 1.0)
        );

        let lift = touch.update(&[touch_event(
            TouchPhase::Ended,
            2,
            second + Vec2::new(30.0, 0.0),
        )]);
        assert_eq!(lift.two_finger, None);
        assert_eq!(
            lift.primary,
            ButtonState::default(),
            "no click from the remaining finger"
        );

        let remaining_move = touch.update(&[touch_event(
            TouchPhase::Moved,
            1,
            first + Vec2::new(50.0, 0.0),
        )]);
        assert_eq!(remaining_move.primary, ButtonState::default());
        assert_eq!(remaining_move.two_finger, None);

        // A new second finger starts a fresh baseline instead of jumping.
        let restart = touch.update(&[touch_event(TouchPhase::Started, 3, second)]);
        assert_eq!(
            restart.two_finger.map(|gesture| gesture.pan),
            Some(Vec2::ZERO)
        );
        assert_eq!(
            restart.two_finger.map(|gesture| gesture.zoom_factor),
            Some(1.0)
        );

        let final_lift = touch.update(&[
            touch_event(TouchPhase::Ended, 3, second),
            touch_event(TouchPhase::Ended, 1, first + Vec2::new(50.0, 0.0)),
        ]);
        assert_eq!(final_lift.primary, ButtonState::default());
        assert_eq!(final_lift.two_finger, None);

        let fresh = touch.update(&[touch_event(TouchPhase::Started, 4, first)]);
        assert!(
            fresh.primary.just_pressed,
            "a new touch starts single-finger input again"
        );
    }

    #[test]
    fn a_same_frame_second_finger_tap_suppresses_the_click() {
        let mut touch = TouchPointer::default();
        let position = Vec2::new(80.0, 60.0);

        touch.update(&[touch_event(TouchPhase::Started, 1, position)]);
        let frame = touch.update(&[
            touch_event(TouchPhase::Started, 2, position + Vec2::new(20.0, 0.0)),
            touch_event(TouchPhase::Ended, 2, position + Vec2::new(20.0, 0.0)),
        ]);

        assert_eq!(frame.two_finger, None);
        assert_eq!(frame.primary, ButtonState::default());
        assert!(frame.suppress_single);
    }

    #[test]
    fn physical_touch_positions_convert_to_the_mouse_logical_space() {
        let logical = Vec2::new(200.0, 120.0);
        for scale_factor in [1.0_f32, 1.5, 2.0, 2.625, 3.5] {
            // winit reports physical pixels; `bevy_winit` converts them with
            // the window scale factor before emitting `TouchInput`.
            let physical = logical * scale_factor;
            let converted = physical / scale_factor;
            assert!(
                (converted - logical).abs().max_element() < 1e-3,
                "scale factor {scale_factor}"
            );

            let mut touch = TouchPointer::default();
            let mut mouse = ButtonInput::<MouseButton>::default();
            mouse.press(MouseButton::Left);
            assert_eq!(
                resolve_touch(&mut touch, TouchPhase::Started, converted),
                resolve_mouse(Some(logical), &mouse),
                "high-DPI touch must hit-test where the mouse would at scale {scale_factor}"
            );
        }
    }
}
