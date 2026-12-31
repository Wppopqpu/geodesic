//! Pointer gesture and edge scrolling for document tab reordering.

use bevy_egui::egui;

use super::{TabRowOutput, TabSlot, shifted_tab_offset};
use crate::state::{DocumentId, GuiState, UiPlatform};

const HOLD_SECONDS: f64 = 0.5;
const TOUCH_MOVE_THRESHOLD: f32 = 10.0;
const MOUSE_MOVE_THRESHOLD: f32 = 5.0;
const DRAG_EDGE: f32 = 24.0;
const DRAG_SCROLL_SPEED: f32 = 240.0;

/// A pending press or an active tab reorder gesture.
pub(crate) struct TabDrag {
    id: DocumentId,
    origin: egui::Pos2,
    position: egui::Pos2,
    started: f64,
    dragging: bool,
    insertion_index: usize,
    previous_insertion_index: usize,
    transition_started: f64,
}

impl TabDrag {
    pub(super) fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub(super) fn id(&self) -> DocumentId {
        self.id
    }

    pub(super) fn visual_offset(&self) -> egui::Vec2 {
        horizontal_offset(self.origin, self.position)
    }

    pub(super) fn position(&self) -> egui::Pos2 {
        self.position
    }

    pub(super) fn insertion_index(&self) -> usize {
        self.insertion_index
    }

    pub(super) fn previous_insertion_index(&self) -> usize {
        self.previous_insertion_index
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "The elapsed ratio is clamped to the exact f32 range 0..=1."
    )]
    pub(super) fn transition_progress(&self, time: f64) -> f32 {
        ((time - self.transition_started) / 0.12).clamp(0.0, 1.0) as f32
    }

    /// Returns false when motion cancels a touch hold.
    fn advance(
        &mut self,
        ui: &egui::Ui,
        pos: egui::Pos2,
        down: bool,
        touch: bool,
        time: f64,
    ) -> bool {
        self.position = pos;
        if self.dragging {
            return true;
        }
        let distance = pos.distance(self.origin);
        if !touch {
            self.dragging = distance >= MOUSE_MOVE_THRESHOLD;
            return true;
        }
        if distance > TOUCH_MOVE_THRESHOLD {
            return false;
        }
        if down && time - self.started >= HOLD_SECONDS {
            self.dragging = true;
        } else if down {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(
                    (HOLD_SECONDS - (time - self.started)).max(0.0),
                ));
        }
        true
    }
}

fn horizontal_offset(origin: egui::Pos2, position: egui::Pos2) -> egui::Vec2 {
    egui::vec2(position.x - origin.x, 0.0)
}

/// Scrolls the strip while a dragged tab is held near either viewport edge.
pub(super) fn scroll_during_tab_drag(
    context: &egui::Context,
    state: &mut GuiState,
    viewport: egui::Rect,
) {
    if !state.tab_drag.as_ref().is_some_and(TabDrag::is_dragging) {
        return;
    }
    let Some(position) = context.pointer_interact_pos() else {
        return;
    };
    let direction = if position.x < viewport.left() + DRAG_EDGE {
        -1.0
    } else if position.x > viewport.right() - DRAG_EDGE {
        1.0
    } else {
        0.0
    };
    if direction != 0.0 {
        let delta = context.input(|input| input.unstable_dt.min(0.1));
        state.tab_scroll_offset = shifted_tab_offset(
            state.tab_scroll_offset,
            direction * DRAG_SCROLL_SPEED * delta,
            state.tab_scroll_limit,
        );
        context.request_repaint();
    }
}

/// Tracks a press separately from scrolling so a touch swipe remains a swipe.
pub(super) fn update_tab_drag(
    ui: &egui::Ui,
    slots: &[TabSlot],
    state: &mut GuiState,
    platform: UiPlatform,
    output: &mut TabRowOutput,
) -> bool {
    if platform.touch && ui.ctx().multi_touch().is_some() {
        state.tab_drag = None;
        return false;
    }
    let (pressed, down, released, position, time) = ui.input(|input| {
        (
            input.pointer.primary_pressed(),
            input.pointer.primary_down(),
            input.pointer.primary_released(),
            input.pointer.interact_pos(),
            input.time,
        )
    });
    if pressed
        && let Some(pos) = position
        && ui.clip_rect().contains(pos)
    {
        state.tab_drag = pressed_tab(slots, pos, time);
    }
    let Some(pos) = position else {
        state.tab_drag = None;
        return false;
    };
    let Some(drag) = state.tab_drag.as_mut() else {
        return false;
    };
    if !drag.advance(ui, pos, down, platform.touch, time) {
        state.tab_drag = None;
        return false;
    }
    let dragging = drag.dragging;
    if dragging {
        let index = insertion_index(slots, drag.id, pos.x);
        if index != drag.insertion_index {
            drag.previous_insertion_index = drag.insertion_index;
            drag.insertion_index = index;
            drag.transition_started = time;
            ui.ctx().request_repaint();
        }
        if released {
            output.reorder = Some((drag.id, index));
        }
    }
    if released || !down {
        state.tab_drag = None;
    }
    dragging
}

fn pressed_tab(slots: &[TabSlot], pos: egui::Pos2, time: f64) -> Option<TabDrag> {
    slots
        .iter()
        .filter(|slot| slot.active)
        .chain(slots.iter().filter(|slot| !slot.active).rev())
        .find(|slot| {
            slot.body.is_pointer_button_down_on()
                && slot.rect.contains(pos)
                && !slot.close_rect.contains(pos)
        })
        .map(|slot| TabDrag {
            id: slot.id,
            origin: pos,
            position: pos,
            started: time,
            dragging: false,
            insertion_index: 0,
            previous_insertion_index: 0,
            transition_started: time,
        })
}

fn insertion_index(slots: &[TabSlot], id: DocumentId, x: f32) -> usize {
    slots
        .iter()
        .filter(|slot| slot.id != id)
        .filter(|slot| x > slot.rect.center().x)
        .count()
}

pub(super) fn paint_insertion_marker(
    ui: &egui::Ui,
    slots: &[TabSlot],
    id: DocumentId,
    x: f32,
) -> usize {
    let others: Vec<_> = slots.iter().filter(|slot| slot.id != id).collect();
    let index = insertion_index(slots, id, x);
    let marker_x = others.get(index).map_or_else(
        || slots.last().map_or(x, |slot| slot.rect.right()),
        |slot| slot.rect.left(),
    );
    if let Some(slot) = slots.first() {
        ui.painter().line_segment(
            [
                egui::pos2(marker_x, slot.rect.top()),
                egui::pos2(marker_x, slot.rect.bottom()),
            ],
            egui::Stroke::new(2.0, ui.visuals().selection.stroke.color),
        );
    }
    index
}

#[cfg(test)]
mod tests {
    use super::horizontal_offset;
    use bevy_egui::egui;

    #[test]
    fn drag_visual_offset_is_horizontal_only() {
        assert_eq!(
            horizontal_offset(egui::pos2(100.0, 50.0), egui::pos2(145.0, 180.0)),
            egui::vec2(45.0, 0.0),
        );
    }
}
