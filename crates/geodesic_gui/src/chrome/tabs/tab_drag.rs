//! Pointer gesture and edge scrolling for document tab reordering.

use bevy_egui::egui;

use super::{TAB_OVERLAP, TabRowOutput, TabSlot, shifted_tab_offset, tab_visual_offset};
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

pub(super) fn paint_insertion_preview(
    ui: &egui::Ui,
    slots: &[TabSlot],
    state: &GuiState,
    id: DocumentId,
    x: f32,
) {
    let Some(dragged) = slots.iter().find(|slot| slot.id == id) else {
        return;
    };
    let others: Vec<_> = slots.iter().filter(|slot| slot.id != id).collect();
    let index = insertion_index(slots, id, x);
    let visual_others: Vec<_> = others
        .iter()
        .map(|slot| (slot.rect, tab_visual_offset(ui, slots, state, slot.id).x))
        .collect();
    let drag_width = dragged.rect.width() - TAB_OVERLAP;
    let preview_left = insertion_preview_left(
        &visual_others,
        index,
        drag_width,
        dragged.rect.left() + tab_visual_offset(ui, slots, state, id).x,
    );
    let offset = egui::vec2(preview_left - dragged.rect.left(), 0.0);
    let points: Vec<_> = dragged
        .paint_points
        .iter()
        .map(|point| *point + offset)
        .collect();
    let visuals = ui.visuals();
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        visuals.selection.bg_fill,
        visuals.selection.stroke,
    ));
}

fn insertion_preview_left(
    others: &[(egui::Rect, f32)],
    index: usize,
    drag_width: f32,
    fallback: f32,
) -> f32 {
    if index == 0 {
        others
            .first()
            .map_or(fallback, |(rect, offset)| rect.left() + offset - drag_width)
    } else {
        others.get(index - 1).map_or(fallback, |(rect, offset)| {
            rect.right() + offset - TAB_OVERLAP
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{horizontal_offset, insertion_preview_left};
    use bevy_egui::egui;

    #[test]
    fn drag_visual_offset_is_horizontal_only() {
        assert_eq!(
            horizontal_offset(egui::pos2(100.0, 50.0), egui::pos2(145.0, 180.0)),
            egui::vec2(45.0, 0.0),
        );
    }

    #[test]
    fn insertion_preview_follows_the_animated_gap() {
        let middle = [
            (
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 40.0)),
                0.0,
            ),
            (
                egui::Rect::from_min_max(egui::pos2(88.0, 0.0), egui::pos2(188.0, 40.0)),
                -88.0,
            ),
        ];
        assert_eq!(insertion_preview_left(&middle, 1, 88.0, 200.0), 88.0);
        let first = [(
            egui::Rect::from_min_max(egui::pos2(88.0, 0.0), egui::pos2(188.0, 40.0)),
            0.0,
        )];
        assert_eq!(insertion_preview_left(&first, 0, 88.0, 200.0), 0.0);
        let end = [
            (
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 40.0)),
                0.0,
            ),
            (
                egui::Rect::from_min_max(egui::pos2(176.0, 0.0), egui::pos2(276.0, 40.0)),
                -88.0,
            ),
        ];
        assert_eq!(insertion_preview_left(&end, 2, 88.0, 200.0), 176.0);
    }
}
