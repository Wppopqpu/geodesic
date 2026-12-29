use bevy_egui::egui;

use crate::state::GuiState;

use super::toolbar::shifted_toolbar_offset;

/// Turns a wheel gesture over the tool row into horizontal scrolling.
pub(super) fn handle_toolbar_wheel(
    context: &egui::Context,
    state: &mut GuiState,
    inner_rect: egui::Rect,
    scroll_limit: f32,
) {
    let pointer_inside = context
        .pointer_latest_pos()
        .is_some_and(|position| inner_rect.contains(position));
    if !pointer_inside {
        return;
    }
    let wheel_delta = context.input(|input| input.smooth_scroll_delta);
    if wheel_delta == egui::Vec2::ZERO || scroll_limit <= 0.0 {
        return;
    }
    state.toolbar_scroll_offset = shifted_toolbar_offset(
        state.toolbar_scroll_offset,
        -(wheel_delta.x + wheel_delta.y),
        scroll_limit,
    );
    context.input_mut(|input| input.smooth_scroll_delta = egui::Vec2::ZERO);
}
