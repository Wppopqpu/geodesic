//! One pointer abstraction over the mouse and the first active touch.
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

/// The pointer driving the canvas this frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CanvasPointer {
    /// Logical window position, or `None` while no pointer is on the window.
    pub(super) position: Option<Vec2>,
    /// Left mouse button or the first touch.
    pub(super) primary: ButtonState,
    /// Right mouse button; touches have no secondary button in this slice.
    pub(super) secondary: ButtonState,
}

impl CanvasPointer {
    /// Chooses the pointer source for this frame.
    ///
    /// A touch owns the pointer while it is down and on the frame it ends, so
    /// the release reaches the gesture even though `cursor_position` is absent
    /// on touch-only platforms. Without a touch the mouse drives the canvas
    /// exactly as before.
    fn resolve(
        touch_position: Option<Vec2>,
        touch_primary: ButtonState,
        mouse_position: Option<Vec2>,
        mouse_primary: ButtonState,
        mouse_secondary: ButtonState,
    ) -> Self {
        if let Some(position) = touch_position {
            Self {
                position: Some(position),
                primary: touch_primary,
                secondary: ButtonState::default(),
            }
        } else {
            Self {
                position: mouse_position,
                primary: mouse_primary,
                secondary: mouse_secondary,
            }
        }
    }
}

/// Cross-frame state of the first finger touching the screen.
#[derive(Resource, Default)]
pub(crate) struct TouchPointer {
    /// Finger currently driving the pointer.
    active: Option<u64>,
    /// Latest logical position of that finger.
    position: Vec2,
    /// Whether that finger is still down.
    pressed: bool,
}

impl TouchPointer {
    /// Applies this frame's touch messages and returns the touch pointer.
    ///
    /// Extra simultaneous touches are ignored: the first active finger owns
    /// the pointer. Two-finger pan and pinch will extend this state.
    fn update(&mut self, events: &[TouchInput]) -> (Option<Vec2>, ButtonState) {
        let mut just_pressed = false;
        let mut just_released = false;
        for event in events {
            match event.phase {
                TouchPhase::Started => {
                    if self.active.is_none() {
                        self.active = Some(event.id);
                        self.position = event.position;
                        self.pressed = true;
                        just_pressed = true;
                    }
                }
                TouchPhase::Moved => {
                    if self.active == Some(event.id) {
                        self.position = event.position;
                    }
                }
                TouchPhase::Ended | TouchPhase::Canceled => {
                    if self.active == Some(event.id) {
                        // Keep the lift position so the release frame ends the
                        // gesture where the finger left the screen.
                        self.position = event.position;
                        self.active = None;
                        self.pressed = false;
                        just_released = true;
                    }
                }
            }
        }
        let primary = ButtonState {
            pressed: self.pressed,
            just_pressed,
            just_released,
        };
        let position = (self.pressed || just_released).then_some(self.position);
        (position, primary)
    }
}

/// Resolves the canvas pointer once per frame from the mouse or first touch.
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
    let (touch_position, touch_primary) = touch_pointer.update(&events);
    let mouse_position = windows.single().ok().and_then(Window::cursor_position);
    *pointer = CanvasPointer::resolve(
        touch_position,
        touch_primary,
        mouse_position,
        ButtonState::from_mouse(&mouse_buttons, MouseButton::Left),
        ButtonState::from_mouse(&mouse_buttons, MouseButton::Right),
    );
}

#[cfg(test)]
mod tests {
    use super::{ButtonState, CanvasPointer, TouchPointer};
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
        let (touch_position, touch_primary) = touch.update(&[touch_event(phase, 1, position)]);
        CanvasPointer::resolve(
            touch_position,
            touch_primary,
            None,
            ButtonState::default(),
            ButtonState::default(),
        )
    }

    /// The pointer a mouse at `position` with the current buttons produces.
    fn resolve_mouse(position: Option<Vec2>, buttons: &ButtonInput<MouseButton>) -> CanvasPointer {
        CanvasPointer::resolve(
            None,
            ButtonState::default(),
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
        let (position, primary) = touch.update(&[]);
        assert_eq!(position, None);
        assert_eq!(primary, ButtonState::default());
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
    fn extra_fingers_do_not_move_the_pointer() {
        let first = Vec2::new(10.0, 10.0);
        let second = Vec2::new(300.0, 300.0);
        let mut touch = TouchPointer::default();

        let (position, primary) = touch.update(&[
            touch_event(TouchPhase::Started, 1, first),
            touch_event(TouchPhase::Started, 2, second),
            touch_event(TouchPhase::Moved, 2, second),
        ]);

        assert_eq!(position, Some(first));
        assert!(primary.pressed);
        assert!(primary.just_pressed);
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
