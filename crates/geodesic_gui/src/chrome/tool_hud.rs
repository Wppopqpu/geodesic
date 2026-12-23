//! Floating tool and modifier controls for touch-first devices.

use bevy_egui::egui;

use super::{glass, touch};
use crate::state::{GuiState, ModifierLatch, TOUCH_TARGET, UiPlatform};

/// Minimum height of a touch control in logical points (dp at scale one).
const TOUCH_CONTROL_HEIGHT: f32 = TOUCH_TARGET;

/// One modifier latch exposed as a HUD button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LatchControl {
    Alt,
    ExtendSelection,
    Marquee,
}

impl LatchControl {
    /// Every latch in display order.
    const ALL: [Self; 3] = [Self::Alt, Self::ExtendSelection, Self::Marquee];

    /// User-facing button text.
    const fn label(self) -> &'static str {
        match self {
            Self::Alt => "Point value",
            Self::ExtendSelection => "Extend selection",
            Self::Marquee => "Marquee",
        }
    }

    /// Whether this control's latch is active.
    const fn is_on(self, latch: ModifierLatch) -> bool {
        match self {
            Self::Alt => latch.alt,
            Self::ExtendSelection => latch.extend_selection,
            Self::Marquee => latch.marquee,
        }
    }

    /// Flips this control's latch and leaves the others untouched.
    fn toggle(self, latch: &mut ModifierLatch) {
        match self {
            Self::Alt => latch.alt = !latch.alt,
            Self::ExtendSelection => latch.extend_selection = !latch.extend_selection,
            Self::Marquee => latch.marquee = !latch.marquee,
        }
    }
}

/// Shows the floating tool HUD on touch-first platforms only.
pub(super) fn show_tool_hud(context: &egui::Context, state: &mut GuiState, platform: UiPlatform) {
    if !platform.shows_tool_hud() {
        return;
    }
    let id = egui::Id::new("tool_hud_window");
    glass::window_backdrop(context, id);
    egui::Window::new("Tools")
        .id(id)
        .frame(super::glass_window_frame(context))
        .movable(true)
        .collapsible(true)
        .resizable(false)
        .default_pos(touch::window_default_pos(platform))
        .default_width(240.0)
        .constrain_to(touch::available_rect(context, platform))
        .show(context, |ui| {
            ui.heading(state.active_tool.name());
            ui.separator();
            for control in LatchControl::ALL {
                let selected = control.is_on(state.modifier_latch);
                let response = ui.add_sized(
                    [ui.available_width(), TOUCH_CONTROL_HEIGHT],
                    egui::Button::selectable(selected, control.label()),
                );
                if response.clicked() {
                    control.toggle(&mut state.modifier_latch);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::LatchControl;
    use crate::state::{ActiveTool, GuiState, ModifierLatch, UiPlatform};

    #[test]
    fn the_tool_hud_is_only_visible_on_touch_platforms() {
        assert!(UiPlatform { touch: true }.shows_tool_hud());
        assert!(!UiPlatform { touch: false }.shows_tool_hud());
        assert_eq!(
            UiPlatform::from_target().touch,
            cfg!(target_os = "android"),
            "the startup mode follows the build target",
        );
    }

    #[test]
    fn latch_controls_toggle_only_their_own_modifier() {
        let mut latch = ModifierLatch::default();
        for control in LatchControl::ALL {
            control.toggle(&mut latch);
            assert!(control.is_on(latch));
            for other in LatchControl::ALL {
                assert_eq!(
                    other.is_on(latch),
                    other == control,
                    "{other:?} changed with {control:?}",
                );
            }
            control.toggle(&mut latch);
            assert_eq!(latch, ModifierLatch::default());
        }
    }

    #[test]
    fn switching_tools_drops_latched_modifiers() {
        let mut state = GuiState::default();
        LatchControl::Alt.toggle(&mut state.modifier_latch);
        LatchControl::ExtendSelection.toggle(&mut state.modifier_latch);
        state.set_active_tool(ActiveTool::Line);
        assert_eq!(state.modifier_latch, ModifierLatch::default());
    }
}
