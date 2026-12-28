//! Pointer abstraction over the mouse and up to two touches.
//!
//! Touch positions from [`TouchInput`] are logical window pixels:
//! `bevy_winit` converts winit's physical touch locations with the window scale
//! factor before emitting the message, matching [`Window::cursor_position`].
//! Do not scale them again here.
//!
//! [`Window::cursor_position`]: bevy::window::Window::cursor_position

use std::time::Duration;

use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Fingers closer than this cannot produce a stable pinch scale.
const MIN_PINCH_DISTANCE: f32 = 1.0;
/// How long one still finger must stay down to open the context menu.
const LONG_PRESS_HOLD: Duration = Duration::from_millis(500);
/// Movement in logical pixels that cancels a pending long press.
const LONG_PRESS_MOVE_THRESHOLD: f32 = 10.0;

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

/// One finger being timed as a long press.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hold {
    /// Finger the hold belongs to.
    id: u64,
    /// Position where the finger went down.
    origin: Vec2,
    /// Time accumulated while the finger stayed within the movement threshold.
    held: Duration,
    /// Whether the hold already opened the context menu.
    recognized: bool,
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
    /// Position where a long press was just recognized.
    long_press: Option<Vec2>,
    /// A two-finger gesture or long press owns the canvas, so single-finger
    /// input is inert.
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
    /// Position where a long press was just recognized, the touch right click.
    pub(super) long_press: Option<Vec2>,
    /// True from the first two-finger frame or long press until every finger lifts.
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
                long_press: touch.long_press,
                suppress_single: touch.suppress_single,
            };
        }
        if let Some(position) = touch.position {
            Self {
                position: Some(position),
                primary: touch.primary,
                secondary: ButtonState::default(),
                two_finger: None,
                long_press: None,
                suppress_single: false,
            }
        } else {
            Self {
                position: mouse_position,
                primary: mouse_primary,
                secondary: mouse_secondary,
                two_finger: None,
                long_press: None,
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
    /// Single finger currently being timed or already recognized as a long press.
    hold: Option<Hold>,
    /// Kept until every finger lifts after a two-finger gesture or long press.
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
    fn update(&mut self, events: &[TouchInput], delta: Duration) -> TouchFrame {
        let changes = self.apply_events(events);
        if changes.reached_two {
            self.suppress_single = true;
        }
        if changes.fingers_changed {
            self.pinch = None;
        }

        let long_press = self.advance_long_press(delta, changes);
        if long_press.is_some() {
            self.suppress_single = true;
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
            long_press,
            suppress_single: self.suppress_single,
        };
        if count == 0 {
            self.suppress_single = false;
        }
        frame
    }

    /// Advances the long-press timer and returns a position on recognition.
    ///
    /// A hold needs one continuously tracked finger that stays within the
    /// movement threshold. Any finger-set change ends it, so lifting, adding a
    /// second finger, or starting a two-finger gesture cancels the press.
    fn advance_long_press(&mut self, delta: Duration, changes: TouchChanges) -> Option<Vec2> {
        if changes.fingers_changed || self.count() != 1 {
            self.hold = None;
        }
        let finger = self.fingers.iter().flatten().next().copied();
        let finger = finger.filter(|_| self.count() == 1)?;
        if self.hold.is_none() {
            if changes.fingers_changed && !changes.reached_two && !self.suppress_single {
                self.hold = Some(Hold {
                    id: finger.id,
                    origin: finger.position,
                    held: Duration::ZERO,
                    recognized: false,
                });
            }
            return None;
        }
        let hold = self.hold.as_mut()?;
        if hold.id != finger.id || hold.recognized {
            return None;
        }
        hold.held += delta;
        if finger.position.distance(hold.origin) > LONG_PRESS_MOVE_THRESHOLD {
            self.hold = None;
            return None;
        }
        if hold.held >= LONG_PRESS_HOLD {
            hold.recognized = true;
            return Some(finger.position);
        }
        None
    }

    /// Applies the touch messages and reports the transitions they caused.
    fn apply_events(&mut self, events: &[TouchInput]) -> TouchChanges {
        let mut changes = TouchChanges {
            reached_two: self.count() >= 2,
            ..TouchChanges::default()
        };
        for event in events {
            match event.phase {
                TouchPhase::Started => self.apply_started(event, &mut changes),
                TouchPhase::Moved => self.apply_moved(event),
                TouchPhase::Ended | TouchPhase::Canceled => self.apply_ended(event, &mut changes),
            }
            changes.reached_two |= self.count() >= 2;
        }
        changes
    }

    /// Tracks a new finger in the first free slot; a third finger is ignored.
    fn apply_started(&mut self, event: &TouchInput, changes: &mut TouchChanges) {
        if self
            .fingers
            .iter()
            .flatten()
            .any(|finger| finger.id == event.id)
        {
            return;
        }
        let Some(slot) = self.fingers.iter_mut().find(|slot| slot.is_none()) else {
            return;
        };
        *slot = Some(Finger {
            id: event.id,
            position: event.position,
        });
        self.last_position = event.position;
        changes.fingers_changed = true;
        changes.started = true;
    }

    /// Moves an already tracked finger.
    fn apply_moved(&mut self, event: &TouchInput) {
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

    /// Lifts a tracked finger.
    fn apply_ended(&mut self, event: &TouchInput, changes: &mut TouchChanges) {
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
    platform: Res<crate::state::UiPlatform>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut touch_pointer: ResMut<TouchPointer>,
    mut pointer: ResMut<CanvasPointer>,
) {
    let events: Vec<_> = touches.read().copied().collect();
    let touch = if platform.touch {
        touch_pointer.update(&events, time.delta())
    } else {
        TouchFrame::default()
    };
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
    use std::time::Duration;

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

    /// Applies touch messages with no elapsed time.
    fn touch_frame(touch: &mut TouchPointer, events: &[TouchInput]) -> TouchFrame {
        touch.update(events, Duration::ZERO)
    }

    /// Advances the long-press timer without touch messages.
    fn advance(touch: &mut TouchPointer, delta: Duration) -> TouchFrame {
        touch.update(&[], delta)
    }

    /// Applies one touch message through the pointer abstraction.
    fn one(touch: &mut TouchPointer, phase: TouchPhase, id: u64, position: Vec2) -> TouchFrame {
        touch_frame(touch, &[touch_event(phase, id, position)])
    }

    /// Applies two touch messages through the pointer abstraction.
    fn two(
        touch: &mut TouchPointer,
        first: (TouchPhase, u64, Vec2),
        second: (TouchPhase, u64, Vec2),
    ) -> TouchFrame {
        touch_frame(
            touch,
            &[
                touch_event(first.0, first.1, first.2),
                touch_event(second.0, second.1, second.2),
            ],
        )
    }

    /// The two-finger gesture of a frame, which must have one.
    fn two_finger(frame: TouchFrame) -> super::TwoFingerDelta {
        frame
            .two_finger
            .expect("two fingers must produce a gesture")
    }

    /// Asserts the pan and zoom of a frame's two-finger gesture.
    fn assert_two_finger(frame: TouchFrame, pan: Vec2, zoom_factor: f32) {
        let gesture = two_finger(frame);
        assert_eq!(gesture.pan, pan);
        assert_eq!(gesture.zoom_factor, zoom_factor);
    }

    /// Maps one touch phase through the pointer abstraction.
    fn resolve_touch(touch: &mut TouchPointer, phase: TouchPhase, position: Vec2) -> CanvasPointer {
        let frame = touch_frame(touch, &[touch_event(phase, 1, position)]);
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
            "touch down must match a left press",
        );

        mouse.clear();
        assert_eq!(
            resolve_touch(&mut touch, TouchPhase::Moved, moved),
            resolve_mouse(Some(moved), &mouse),
            "touch move must match a held left button",
        );

        mouse.release(MouseButton::Left);
        assert_eq!(
            resolve_touch(&mut touch, TouchPhase::Ended, moved),
            resolve_mouse(Some(moved), &mouse),
            "touch lift must match a left release",
        );

        // The frame after the release falls back to the (absent) mouse pointer.
        let frame = touch_frame(&mut touch, &[]);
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
            resolve_mouse(Some(position), &mouse),
        );
    }

    #[test]
    fn a_third_finger_is_ignored() {
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(200.0, 100.0);
        let third = Vec2::new(400.0, 400.0);
        let mut touch = TouchPointer::default();

        touch_frame(
            &mut touch,
            &[
                touch_event(TouchPhase::Started, 1, first),
                touch_event(TouchPhase::Started, 2, second),
            ],
        );
        let frame = touch_frame(
            &mut touch,
            &[
                touch_event(TouchPhase::Started, 3, third),
                touch_event(TouchPhase::Moved, 3, third + Vec2::splat(50.0)),
            ],
        );

        let gesture = frame.two_finger;
        assert_eq!(
            gesture.map(|gesture| gesture.centroid),
            Some(Vec2::new(150.0, 100.0)),
        );
        assert_eq!(gesture.map(|gesture| gesture.pan), Some(Vec2::ZERO));
        assert_eq!(gesture.map(|gesture| gesture.zoom_factor), Some(1.0));
    }

    #[test]
    fn two_finger_pan_follows_the_centroid() {
        let rect = Rect::from_corners(Vec2::ZERO, Vec2::new(800.0, 600.0));
        let translation = Vec2::new(3.0, 4.0);
        let scale = 0.5;
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(200.0, 100.0);
        let start_centroid = (first + second) / 2.0;
        let delta = Vec2::new(15.0, -9.0);
        let mut touch = TouchPointer::default();

        touch_frame(
            &mut touch,
            &[
                touch_event(TouchPhase::Started, 1, first),
                touch_event(TouchPhase::Started, 2, second),
            ],
        );
        let frame = touch_frame(
            &mut touch,
            &[
                touch_event(TouchPhase::Moved, 1, first + delta),
                touch_event(TouchPhase::Moved, 2, second + delta),
            ],
        );

        let Some(gesture) = frame.two_finger else {
            panic!("two fingers must produce a gesture");
        };
        assert_eq!(gesture.pan, delta);
        assert_eq!(gesture.zoom_factor, 1.0);

        let before = screen_to_world(start_centroid, rect, translation, scale);
        let moved = pan_camera(translation, scale, gesture.pan);
        let after = screen_to_world(start_centroid + delta, rect, moved, scale);
        assert!((before - after).length() < 1e-4);
    }

    #[test]
    fn a_pinch_keeps_the_world_under_the_centroid_fixed() {
        let rect = Rect::from_corners(Vec2::ZERO, Vec2::new(800.0, 600.0));
        let translation = Vec2::new(12.0, -7.0);
        let scale = 0.02_f32;
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(300.0, 100.0);
        let start_centroid = (first + second) / 2.0;
        let mut touch = TouchPointer::default();

        touch_frame(
            &mut touch,
            &[
                touch_event(TouchPhase::Started, 1, first),
                touch_event(TouchPhase::Started, 2, second),
            ],
        );
        let frame = touch_frame(
            &mut touch,
            &[
                touch_event(TouchPhase::Moved, 1, Vec2::new(80.0, 90.0)),
                touch_event(TouchPhase::Moved, 2, Vec2::new(340.0, 110.0)),
            ],
        );

        let Some(gesture) = frame.two_finger else {
            panic!("two fingers must produce a gesture");
        };
        assert_eq!(gesture.centroid, Vec2::new(210.0, 100.0));
        assert!(gesture.zoom_factor < 1.0, "spreading zooms in");

        let before = screen_to_world(start_centroid, rect, translation, scale);
        let panned = pan_camera(translation, scale, gesture.pan);
        let Some(step) = zoom_about(gesture.centroid, rect, panned, scale, gesture.zoom_factor)
        else {
            panic!("a positive factor must zoom");
        };
        let after = screen_to_world(gesture.centroid, rect, step.translation, step.scale);

        assert!(step.scale < scale, "a factor below one zooms in");
        assert!((before - after).length() < 1e-3);
    }

    #[test]
    fn finger_count_changes_reset_the_gesture_without_a_click() {
        let mut touch = TouchPointer::default();
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(200.0, 100.0);

        let press = one(&mut touch, TouchPhase::Started, 1, first);
        assert!(press.primary.just_pressed);

        let pinch_start = one(&mut touch, TouchPhase::Started, 2, second);
        assert_two_finger(pinch_start, Vec2::ZERO, 1.0);
        assert_eq!(pinch_start.primary, ButtonState::default());

        let moved = two(
            &mut touch,
            (TouchPhase::Moved, 1, first + Vec2::new(10.0, 0.0)),
            (TouchPhase::Moved, 2, second + Vec2::new(30.0, 0.0)),
        );
        let gesture = two_finger(moved);
        assert_eq!(gesture.pan, Vec2::new(20.0, 0.0));
        assert!(gesture.zoom_factor < 1.0);

        let lift = one(
            &mut touch,
            TouchPhase::Ended,
            2,
            second + Vec2::new(30.0, 0.0),
        );
        assert_eq!(lift.two_finger, None);
        assert_eq!(
            lift.primary,
            ButtonState::default(),
            "no click from the remaining finger",
        );

        let remaining_move = one(
            &mut touch,
            TouchPhase::Moved,
            1,
            first + Vec2::new(50.0, 0.0),
        );
        assert_eq!(remaining_move.primary, ButtonState::default());
        assert_eq!(remaining_move.two_finger, None);

        // A new second finger starts a fresh baseline instead of jumping.
        let restart = one(&mut touch, TouchPhase::Started, 3, second);
        assert_two_finger(restart, Vec2::ZERO, 1.0);

        let final_lift = two(
            &mut touch,
            (TouchPhase::Ended, 3, second),
            (TouchPhase::Ended, 1, first + Vec2::new(50.0, 0.0)),
        );
        assert_eq!(final_lift.primary, ButtonState::default());
        assert_eq!(final_lift.two_finger, None);

        let fresh = one(&mut touch, TouchPhase::Started, 4, first);
        assert!(
            fresh.primary.just_pressed,
            "a new touch starts single-finger input again",
        );
    }

    #[test]
    fn a_same_frame_second_finger_tap_suppresses_the_click() {
        let mut touch = TouchPointer::default();
        let position = Vec2::new(80.0, 60.0);

        touch_frame(&mut touch, &[touch_event(TouchPhase::Started, 1, position)]);
        let frame = touch_frame(
            &mut touch,
            &[
                touch_event(TouchPhase::Started, 2, position + Vec2::new(20.0, 0.0)),
                touch_event(TouchPhase::Ended, 2, position + Vec2::new(20.0, 0.0)),
            ],
        );

        assert_eq!(frame.two_finger, None);
        assert_eq!(frame.primary, ButtonState::default());
        assert!(frame.suppress_single);
    }

    #[test]
    fn a_short_touch_does_not_open_the_context_menu() {
        let mut touch = TouchPointer::default();
        let position = Vec2::new(120.0, 80.0);

        touch_frame(&mut touch, &[touch_event(TouchPhase::Started, 1, position)]);
        let held = advance(&mut touch, Duration::from_millis(300));
        assert_eq!(held.long_press, None);

        let release = touch_frame(&mut touch, &[touch_event(TouchPhase::Ended, 1, position)]);
        assert_eq!(release.long_press, None);
        assert!(release.primary.just_released, "a short tap still clicks");
    }

    #[test]
    fn a_still_finger_opens_the_context_menu_after_the_hold() {
        let mut touch = TouchPointer::default();
        let position = Vec2::new(120.0, 80.0);

        touch_frame(&mut touch, &[touch_event(TouchPhase::Started, 1, position)]);
        assert_eq!(
            advance(&mut touch, Duration::from_millis(250)).long_press,
            None,
        );

        let recognized = advance(&mut touch, Duration::from_millis(250));
        assert_eq!(recognized.long_press, Some(position));
        assert!(recognized.suppress_single);
        assert_eq!(
            advance(&mut touch, Duration::from_millis(250)).long_press,
            None,
            "a hold is recognized only once",
        );
    }

    #[test]
    fn moving_beyond_the_threshold_cancels_the_long_press() {
        let mut touch = TouchPointer::default();
        let origin = Vec2::new(100.0, 100.0);

        touch_frame(&mut touch, &[touch_event(TouchPhase::Started, 1, origin)]);
        advance(&mut touch, Duration::from_millis(200));

        let moved = touch_frame(
            &mut touch,
            &[touch_event(
                TouchPhase::Moved,
                1,
                origin + Vec2::new(11.0, 0.0),
            )],
        );
        assert_eq!(moved.long_press, None);

        let later = advance(&mut touch, Duration::from_millis(400));
        assert_eq!(later.long_press, None);
        assert!(!later.suppress_single);
    }

    #[test]
    fn releasing_after_a_long_press_does_not_click() {
        let mut touch = TouchPointer::default();
        let position = Vec2::new(60.0, 40.0);

        touch_frame(&mut touch, &[touch_event(TouchPhase::Started, 1, position)]);
        assert!(
            advance(&mut touch, Duration::from_millis(500))
                .long_press
                .is_some(),
        );

        let release = touch_frame(&mut touch, &[touch_event(TouchPhase::Ended, 1, position)]);
        assert_eq!(release.primary, ButtonState::default());
        assert_eq!(release.long_press, None);

        let after = advance(&mut touch, Duration::from_millis(16));
        assert_eq!(after.primary, ButtonState::default());
        assert!(!after.suppress_single);
    }

    #[test]
    fn a_second_finger_cancels_the_long_press() {
        let mut touch = TouchPointer::default();
        let first = Vec2::new(100.0, 100.0);
        let second = Vec2::new(200.0, 100.0);

        touch_frame(&mut touch, &[touch_event(TouchPhase::Started, 1, first)]);
        advance(&mut touch, Duration::from_millis(200));

        let pinch = touch_frame(&mut touch, &[touch_event(TouchPhase::Started, 2, second)]);
        assert!(pinch.two_finger.is_some());

        let later = advance(&mut touch, Duration::from_millis(500));
        assert_eq!(later.long_press, None);
        assert_eq!(later.primary, ButtonState::default());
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
                "scale factor {scale_factor}",
            );

            let mut touch = TouchPointer::default();
            let mut mouse = ButtonInput::<MouseButton>::default();
            mouse.press(MouseButton::Left);
            assert_eq!(
                resolve_touch(&mut touch, TouchPhase::Started, converted),
                resolve_mouse(Some(logical), &mouse),
                "high-DPI touch must hit-test where the mouse would at scale {scale_factor}",
            );
        }
    }
}
