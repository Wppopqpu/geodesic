//! Touch-first sizing for the egui chrome.
//!
//! Every value here applies only when [`UiPlatform::touch`] is set, so the
//! desktop interface keeps egui's default sizes exactly. The shared style
//! covers standard widgets; local helpers cover the chrome controls that are
//! painted by hand and therefore ignore the style.

use bevy_egui::egui;
use egui::TextStyle;

use crate::soft_keyboard::keyboard_inset;
use crate::state::{TOUCH_TARGET, UiPlatform};

/// Horizontal and vertical gap between touch widgets.
const TOUCH_ITEM_SPACING: egui::Vec2 = egui::vec2(8.0, 8.0);
/// Inner padding of a touch button around its label.
const TOUCH_BUTTON_PADDING: egui::Vec2 = egui::vec2(8.0, 6.0);
/// Margin inside touch windows and menus.
const TOUCH_FRAME_MARGIN: i8 = 8;
/// Outer checkbox/radio icon, large enough to read on a tablet.
const TOUCH_ICON_WIDTH: f32 = 22.0;
/// Inner checkbox/radio glyph.
const TOUCH_ICON_WIDTH_INNER: f32 = 14.0;
/// Space between a checkbox/radio icon and its label.
const TOUCH_ICON_SPACING: f32 = 8.0;
/// Slider track width, kept short enough for a touch side panel.
const TOUCH_SLIDER_WIDTH: f32 = 160.0;
/// Slider rail height, thick enough to see under a finger.
const TOUCH_SLIDER_RAIL_HEIGHT: f32 = 8.0;
/// Combo-box width in a touch side panel.
const TOUCH_COMBO_WIDTH: f32 = 140.0;
/// Combo-box dropdown height before it scrolls.
const TOUCH_COMBO_HEIGHT: f32 = 320.0;
/// Default wrapping width of a touch menu.
const TOUCH_MENU_WIDTH: f32 = 240.0;
/// The visible scroll handle stays slim; its interaction strip is a finger wide.
const TOUCH_SCROLL_FLOATING_WIDTH: f32 = 12.0;
/// Text sizes raised just enough to stay legible on a tablet.
const TOUCH_SMALL_FONT: f32 = 11.0;
const TOUCH_BODY_FONT: f32 = 15.0;
const TOUCH_MONOSPACE_FONT: f32 = 15.0;
const TOUCH_HEADING_FONT: f32 = 20.0;

/// Applies the touch spacing and text sizes, or leaves the style untouched on
/// desktop.
pub(super) fn apply_touch_style(context: &egui::Context, platform: UiPlatform) {
    if !platform.touch {
        return;
    }
    context.all_styles_mut(apply_touch_style_to);
}

/// Sets absolute touch values, so applying the style every frame is stable.
fn apply_touch_style_to(style: &mut egui::Style) {
    let spacing = &mut style.spacing;
    spacing.item_spacing = TOUCH_ITEM_SPACING;
    spacing.button_padding = TOUCH_BUTTON_PADDING;
    spacing.window_margin = egui::Margin::same(TOUCH_FRAME_MARGIN);
    spacing.menu_margin = egui::Margin::same(TOUCH_FRAME_MARGIN);
    spacing.interact_size = egui::vec2(TOUCH_TARGET, TOUCH_TARGET);
    spacing.icon_width = TOUCH_ICON_WIDTH;
    spacing.icon_width_inner = TOUCH_ICON_WIDTH_INNER;
    spacing.icon_spacing = TOUCH_ICON_SPACING;
    spacing.slider_width = TOUCH_SLIDER_WIDTH;
    spacing.slider_rail_height = TOUCH_SLIDER_RAIL_HEIGHT;
    spacing.combo_width = TOUCH_COMBO_WIDTH;
    spacing.combo_height = TOUCH_COMBO_HEIGHT;
    spacing.menu_width = TOUCH_MENU_WIDTH;
    spacing.extra_text_line_spacing = 2.0;
    // egui senses the full bar width even while the handle is drawn thin, so
    // this is the scroll bar's hit target, not its visible size.
    spacing.scroll.bar_width = TOUCH_TARGET;
    spacing.scroll.handle_min_length = TOUCH_TARGET;
    spacing.scroll.floating_width = TOUCH_SCROLL_FLOATING_WIDTH;
    style.text_styles.insert(
        TextStyle::Small,
        egui::FontId::proportional(TOUCH_SMALL_FONT),
    );
    style
        .text_styles
        .insert(TextStyle::Body, egui::FontId::proportional(TOUCH_BODY_FONT));
    style.text_styles.insert(
        TextStyle::Button,
        egui::FontId::proportional(TOUCH_BODY_FONT),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        egui::FontId::proportional(TOUCH_HEADING_FONT),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        egui::FontId::monospace(TOUCH_MONOSPACE_FONT),
    );
}

/// Viewport area that stays visible above the soft keyboard.
///
/// Floating windows, menus and prompts constrain themselves to this rectangle
/// so the IME never covers them on the tablet.
pub(super) fn available_rect(context: &egui::Context, platform: UiPlatform) -> egui::Rect {
    available_rect_for(context.viewport_rect(), keyboard_inset(), platform)
}

/// Pure form of [`available_rect`], for tests.
fn available_rect_for(viewport: egui::Rect, inset: f32, platform: UiPlatform) -> egui::Rect {
    if !platform.touch || !inset.is_finite() || inset <= 0.0 {
        return viewport;
    }
    let bottom = (viewport.bottom() - inset).max(viewport.top());
    egui::Rect::from_min_max(viewport.min, egui::pos2(viewport.max.x, bottom))
}

/// Runs menu contents inside a vertical scroll area on touch.
///
/// egui menus are plain areas, so a menu taller than the screen would run off
/// it; scrolling keeps every entry reachable.
pub(super) fn scrollable_menu(
    ui: &mut egui::Ui,
    platform: UiPlatform,
    contents: impl FnOnce(&mut egui::Ui),
) {
    if !platform.touch {
        contents(ui);
        return;
    }
    let max_height = (available_rect(ui.ctx(), platform).height() - 32.0).max(TOUCH_TARGET);
    egui::ScrollArea::vertical()
        .id_salt(ui.id().with("touch_menu_scroll"))
        .max_height(max_height)
        .show(ui, contents);
}

/// Top-left default of a floating window.
///
/// Touch places it below the taller toolbar; desktop keeps its original spot.
pub(super) fn window_default_pos(platform: UiPlatform) -> egui::Pos2 {
    if platform.touch {
        egui::pos2(12.0, platform.toolbar_height() + 12.0)
    } else {
        egui::pos2(12.0, 48.0)
    }
}

/// Minimum size of a text edit on touch, so the field is a finger target.
pub(super) fn text_edit_min_size(platform: UiPlatform) -> egui::Vec2 {
    if platform.touch {
        egui::vec2(0.0, TOUCH_TARGET)
    } else {
        egui::Vec2::ZERO
    }
}

/// Size of a hand-painted toolbar icon button.
pub(super) fn icon_button_size(platform: UiPlatform) -> f32 {
    if platform.touch { TOUCH_TARGET } else { 24.0 }
}

/// Size of one entry in a toolbar stack dropdown.
pub(super) fn tool_menu_entry_size(platform: UiPlatform) -> egui::Vec2 {
    if platform.touch {
        egui::vec2(200.0, TOUCH_TARGET)
    } else {
        egui::vec2(168.0, 22.0)
    }
}

/// Icon and label sizes inside a toolbar stack dropdown entry.
///
/// The touch text stays at its readable size; only the icon shrinks with the
/// button, so the smaller target never costs legibility.
pub(super) fn tool_menu_entry_metrics(platform: UiPlatform) -> (f32, f32, f32) {
    if platform.touch {
        (18.0, 28.0, 15.0)
    } else {
        (18.0, 24.0, 13.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_touch_style, apply_touch_style_to, available_rect_for, icon_button_size,
        scrollable_menu, text_edit_min_size, tool_menu_entry_size,
    };
    use crate::state::{TOUCH_TARGET, UiPlatform};
    use bevy_egui::egui;

    const DESKTOP: UiPlatform = UiPlatform { touch: false };
    const TOUCH: UiPlatform = UiPlatform { touch: true };

    fn button_height(context: &egui::Context) -> f32 {
        let mut height = 0.0;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            height = ui.button("Open").rect.height();
        });
        output.textures_delta.clear();
        height
    }

    #[test]
    fn desktop_keeps_egui_default_sizes() {
        let context = egui::Context::default();
        let before = button_height(&context);
        apply_touch_style(&context, DESKTOP);
        assert_eq!(button_height(&context), before);
        assert_eq!(
            context.style_of(context.theme()).spacing.interact_size,
            egui::Spacing::default().interact_size,
        );
        assert_eq!(
            context.style_of(context.theme()).spacing.scroll.bar_width,
            egui::Spacing::default().scroll.bar_width,
        );
        assert_eq!(icon_button_size(DESKTOP), 24.0);
        assert_eq!(tool_menu_entry_size(DESKTOP), egui::vec2(168.0, 22.0));
        assert_eq!(text_edit_min_size(DESKTOP), egui::Vec2::ZERO);
    }

    #[test]
    fn touch_style_sets_finger_sized_targets() {
        let context = egui::Context::default();
        apply_touch_style(&context, TOUCH);
        let spacing = context.style_of(context.theme()).spacing.clone();
        assert!(spacing.interact_size.x >= TOUCH_TARGET);
        assert!(spacing.interact_size.y >= TOUCH_TARGET);
        assert!(spacing.button_padding.x > egui::Spacing::default().button_padding.x);
        assert!(spacing.item_spacing.y > egui::Spacing::default().item_spacing.y);
        assert!(spacing.scroll.bar_width >= TOUCH_TARGET);
        assert!(spacing.scroll.handle_min_length >= TOUCH_TARGET);
        assert!(spacing.combo_height >= 320.0);
        assert!(button_height(&context) >= TOUCH_TARGET);
        assert!(icon_button_size(TOUCH) >= TOUCH_TARGET);
        assert!(tool_menu_entry_size(TOUCH).y >= TOUCH_TARGET);
        assert!(text_edit_min_size(TOUCH).y >= TOUCH_TARGET);
    }

    #[test]
    fn touch_targets_are_36_points_everywhere_they_are_derived() {
        assert_eq!(TOUCH_TARGET, 36.0);
        let context = egui::Context::default();
        apply_touch_style(&context, TOUCH);
        let spacing = context.style_of(context.theme()).spacing.clone();
        assert_eq!(spacing.interact_size, egui::vec2(36.0, 36.0));
        assert_eq!(spacing.scroll.bar_width, 36.0);
        assert_eq!(spacing.scroll.handle_min_length, 36.0);
        assert_eq!(icon_button_size(TOUCH), 36.0);
        assert_eq!(tool_menu_entry_size(TOUCH).y, 36.0);
        assert_eq!(text_edit_min_size(TOUCH).y, 36.0);
        // The 36-point target must not come from shrinking text.
        assert!(spacing.button_padding.y < 8.0);
    }

    #[test]
    fn platform_layout_keeps_desktop_and_grows_touch() {
        use crate::state::{COMMAND_BAR_HEIGHT, SIDE_PANEL_WIDTH, TOOLBAR_HEIGHT};
        assert_eq!(DESKTOP.toolbar_height(), TOOLBAR_HEIGHT);
        assert_eq!(DESKTOP.side_panel_width(), SIDE_PANEL_WIDTH);
        assert_eq!(DESKTOP.command_bar_height(), COMMAND_BAR_HEIGHT);
        assert!(TOUCH.toolbar_height() >= 2.0 * TOUCH_TARGET);
        assert!(TOUCH.side_panel_width() > SIDE_PANEL_WIDTH);
        assert!(TOUCH.command_bar_height() >= TOUCH_TARGET);
    }

    #[test]
    fn touch_style_bumps_text_sizes() {
        let mut style = egui::Style::default();
        let defaults = style.text_styles.clone();
        apply_touch_style_to(&mut style);
        for (text_style, default) in defaults {
            let touch = style.text_styles[&text_style].size;
            assert!(touch > default.size, "{text_style:?} did not grow");
        }
    }

    #[test]
    fn touch_style_is_idempotent_across_frames() {
        let mut once = egui::Style::default();
        apply_touch_style_to(&mut once);
        let mut twice = once.clone();
        apply_touch_style_to(&mut twice);
        assert_eq!(once, twice);
    }

    #[test]
    fn keyboard_inset_only_shrinks_touch_rectangles() {
        let viewport = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1280.0, 800.0));
        assert_eq!(available_rect_for(viewport, 300.0, DESKTOP), viewport);
        assert_eq!(
            available_rect_for(viewport, 300.0, TOUCH),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1280.0, 500.0)),
        );
        assert_eq!(available_rect_for(viewport, -10.0, TOUCH), viewport);
        assert_eq!(available_rect_for(viewport, f32::NAN, TOUCH), viewport);
        assert_eq!(available_rect_for(viewport, 10_000.0, TOUCH).height(), 0.0);
    }

    #[test]
    fn a_tall_menu_scrolls_on_touch_and_stays_plain_on_desktop() {
        fn menu_height(platform: UiPlatform) -> f32 {
            let context = egui::Context::default();
            apply_touch_style(&context, platform);
            let mut height = 0.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                scrollable_menu(ui, platform, |ui| {
                    for index in 0..40 {
                        let _ = ui.button(format!("entry {index}"));
                    }
                });
                height = ui.min_rect().height();
            });
            output.textures_delta.clear();
            height
        }

        let desktop = menu_height(DESKTOP);
        let touch = menu_height(TOUCH);
        assert!(
            touch < desktop,
            "touch menu must scroll: touch {touch}, desktop {desktop}",
        );
    }
}
