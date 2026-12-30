//! Global document tab strip and the dirty-close prompt.

pub(crate) mod tab_drag;

use std::sync::Arc;

use bevy_egui::egui;

use super::glass::{self, GlassSurface};
use super::touch;
use crate::file_service::{CloseChoice, FileService, apply_close_choice, request_close};
use crate::state::{DocumentId, GuiState, TOUCH_TARGET, UiPlatform};
use tab_drag::{TabDrag, scroll_during_tab_drag, update_tab_drag};

/// Horizontal padding inside one tab, between its edge and its title.
const TAB_PADDING_X: f32 = 8.0;
/// Gap between a tab title, its dirty dot, and its close button.
const TAB_GAP: f32 = 4.0;
/// Top inset of the active tab.
const TAB_ACTIVE_INSET: f32 = 2.0;
/// Extra top inset of an inactive tab, which sits lower than the active one.
const TAB_INACTIVE_INSET: f32 = 3.0;
/// Horizontal inset of a tab's top edge, creating the trapezoid shoulders.
const TAB_TRAPEZOID_SKEW: f32 = 8.0;
/// Narrowest tab, so a short title still leaves room for its close button.
const TAB_MIN_WIDTH: f32 = 64.0;
/// Normal overlap between adjacent tabs, like a browser tab strip.
const TAB_OVERLAP: f32 = 12.0;
/// How far the active tab's shape reaches beyond its normal overlap.
const TAB_OCCLUSION: f32 = 3.0;
/// Horizontal step of the touch arrow buttons.
const TAB_SCROLL_STEP: f32 = 160.0;
/// Diameter of the dirty marker.
const DIRTY_DOT_DIAMETER: f32 = 7.0;
/// Font size of the close glyph.
const TAB_CLOSE_FONT: f32 = 16.0;

/// One tab's drawing data, collected before the strip mutates the workspace.
struct Tab {
    id: DocumentId,
    title: String,
    dirty: bool,
    active: bool,
}

/// One laid-out tab: its allocation, hit responses, and painted pieces.
struct TabSlot {
    id: DocumentId,
    active: bool,
    rect: egui::Rect,
    paint_points: [egui::Pos2; 4],
    body: egui::Response,
    close: egui::Response,
    close_rect: egui::Rect,
    title: Arc<egui::Galley>,
    title_pos: egui::Pos2,
    dirty_center: Option<egui::Pos2>,
}

/// What one tab row reports back to the strip.
#[derive(Default)]
struct TabRowOutput {
    activate: Option<DocumentId>,
    close: Option<DocumentId>,
    active_rect: Option<egui::Rect>,
    reorder: Option<(DocumentId, usize)>,
}

/// Shows one tab per open document and applies the clicked tab or close button.
pub(super) fn show_tab_strip(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let active = state.workspace.active_id();
    let tabs: Vec<Tab> = state
        .workspace
        .documents()
        .map(|document| Tab {
            id: document.id,
            title: tab_document_title(document.title()).to_owned(),
            dirty: document.is_dirty(),
            active: document.id == active,
        })
        .collect();
    let height = platform.tab_strip_height();
    let frame = super::card_frame(ui)
        .fill(egui::Color32::TRANSPARENT)
        .inner_margin(egui::Margin::symmetric(8, 0))
        .outer_margin(egui::Margin {
            left: super::card_margin().left,
            right: super::card_margin().right,
            top: 0,
            bottom: 0,
        });
    let output = super::glass_panel(
        ui,
        GlassSurface::Tabs,
        frame,
        egui::Panel::top("document_tabs")
            .show_separator_line(false)
            .exact_size(height),
        |ui| tab_strip_contents(ui, &tabs, state, platform, height),
    )
    .inner;
    if let Some(id) = output.activate {
        state.workspace.activate(id);
    }
    if let Some(id) = output.close {
        request_close(state, id);
    }
    if let Some((id, index)) = output.reorder {
        state.workspace.reorder(id, index);
    }
}

/// Lays out the strip: touch arrows, the scrolling rows, and the scroll state.
fn tab_strip_contents(
    ui: &mut egui::Ui,
    tabs: &[Tab],
    state: &mut GuiState,
    platform: UiPlatform,
    height: f32,
) -> TabRowOutput {
    let active_changed = begin_tab_scroll(state);
    let available_width = ui.available_width();
    let show_arrows = platform.touch
        && available_width > TOUCH_TARGET * 2.0
        && touch_tabs_overflow(tab_content_width(ui, tabs, platform), available_width);
    // Floating bars draw over the tabs instead of shrinking the strip.
    ui.spacing_mut().scroll.floating = !platform.touch;
    let mut output = TabRowOutput::default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let arrow_width = if show_arrows { TOUCH_TARGET } else { 0.0 };
        let step = TAB_SCROLL_STEP.min((available_width - 2.0 * arrow_width).max(0.0));
        if show_arrows {
            show_tab_arrow(ui, state, height, arrow_width, step, TabArrowSide::Left);
        }
        let mut scroll = show_tab_scroll(ui, tabs, state, platform, height, arrow_width);
        output = std::mem::take(&mut scroll.inner);
        update_tab_scroll(state, &scroll, output.active_rect, active_changed);
        scroll_during_tab_drag(ui.ctx(), state, scroll.inner_rect);
        if show_arrows {
            show_tab_arrow(ui, state, height, arrow_width, step, TabArrowSide::Right);
        }
        if !platform.touch {
            let limit = state.tab_scroll_limit;
            handle_tab_wheel(ui.ctx(), scroll.inner_rect, state, limit);
        }
    });
    output
}

fn touch_tabs_overflow(content_width: f32, available_width: f32) -> bool {
    content_width > available_width
}

fn tab_content_width(ui: &egui::Ui, tabs: &[Tab], platform: UiPlatform) -> f32 {
    let widths: f32 = tabs
        .iter()
        .map(|tab| {
            let title = tab_title(ui, tab.title.clone());
            tab_width(&title, tab.dirty, touch::icon_button_size(platform))
        })
        .sum();
    widths - TAB_OVERLAP * tabs.len().saturating_sub(1) as f32
}

/// Records the document whose tab should be revealed, returning whether it
/// changed since the last frame.
fn begin_tab_scroll(state: &mut GuiState) -> bool {
    let active = state.workspace.active_id();
    let changed = state.tab_scroll_target != Some(active);
    if changed {
        state.tab_scroll_target = Some(active);
    }
    changed
}

/// Which end of the strip a touch arrow moves toward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TabArrowSide {
    Left,
    Right,
}

/// One touch arrow, enabled while the strip has content in that direction.
fn show_tab_arrow(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    height: f32,
    width: f32,
    scroll_step: f32,
    side: TabArrowSide,
) {
    let (left, right) = tab_scroll_arrows(state.tab_scroll_offset, state.tab_scroll_limit);
    let (enabled, step, label) = match side {
        TabArrowSide::Left => (left, -scroll_step, "◀"),
        TabArrowSide::Right => (right, scroll_step, "▶"),
    };
    if tab_arrow_button(ui, height, width, label, enabled) {
        state.tab_scroll_offset =
            shifted_tab_offset(state.tab_scroll_offset, step, state.tab_scroll_limit);
    }
}

/// One touch scroll arrow, a full target wide and strip tall.
fn tab_arrow_button(
    ui: &mut egui::Ui,
    height: f32,
    width: f32,
    label: &str,
    enabled: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let visuals = if enabled {
        ui.style().interact(&response)
    } else {
        &ui.visuals().widgets.inactive
    };
    ui.painter()
        .rect_filled(rect, visuals.corner_radius, visuals.bg_fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::TextStyle::Button.resolve(ui.style()),
        visuals.fg_stroke.color,
    );
    enabled && response.clicked()
}

/// The scrolling tab row, with room reserved for the right touch arrow.
fn show_tab_scroll(
    ui: &mut egui::Ui,
    tabs: &[Tab],
    state: &mut GuiState,
    platform: UiPlatform,
    height: f32,
    arrow_space: f32,
) -> egui::scroll_area::ScrollAreaOutput<TabRowOutput> {
    let touch = platform.touch;
    let scroll_width = (ui.available_width() - arrow_space).max(0.0);
    let mut area = egui::ScrollArea::horizontal();
    if touch {
        area = area.min_scrolled_width(0.0);
    }
    area.id_salt("document_tabs_scroll")
        .auto_shrink([false, false])
        .max_width(scroll_width)
        .scroll_bar_visibility(if touch {
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        } else {
            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
        })
        .scroll_source(egui::scroll_area::ScrollSource {
            scroll_bar: !touch,
            drag: if state.tab_drag.as_ref().is_some_and(TabDrag::is_dragging) {
                egui::scroll_area::DragScroll::Never
            } else if touch {
                egui::scroll_area::DragScroll::Always
            } else {
                egui::scroll_area::DragScroll::OnTouch
            },
            mouse_wheel: false,
        })
        .horizontal_scroll_offset(state.tab_scroll_offset)
        .show(ui, |ui| tab_row(ui, tabs, state, platform, height))
}

/// Stores the strip offset after a frame, revealing a newly active tab.
fn update_tab_scroll(
    state: &mut GuiState,
    scroll: &egui::scroll_area::ScrollAreaOutput<TabRowOutput>,
    active_rect: Option<egui::Rect>,
    active_changed: bool,
) {
    let limit = (scroll.content_size.x - scroll.inner_rect.width()).max(0.0);
    state.tab_scroll_limit = limit;
    // Keep whatever the user dragged, then reveal a newly active tab.
    state.tab_scroll_offset = scroll.state.offset.x.clamp(0.0, limit);
    if active_changed && let Some(rect) = active_rect {
        state.tab_scroll_offset = reveal_tab_offset(
            tab_content_coordinate(
                rect.left(),
                scroll.inner_rect.left(),
                state.tab_scroll_offset,
            ),
            tab_content_coordinate(
                rect.right(),
                scroll.inner_rect.left(),
                state.tab_scroll_offset,
            ),
            scroll.inner_rect.width(),
            state.tab_scroll_offset,
            limit,
        );
    }
}

fn tab_content_coordinate(screen_x: f32, viewport_left: f32, offset: f32) -> f32 {
    screen_x - viewport_left + offset
}

/// Draws the tabs; returns the tab to activate and the tab to close.
fn tab_row(
    ui: &mut egui::Ui,
    tabs: &[Tab],
    state: &mut GuiState,
    platform: UiPlatform,
    height: f32,
) -> TabRowOutput {
    let mut output = TabRowOutput::default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = -TAB_OVERLAP;
        let slots: Vec<TabSlot> = tabs
            .iter()
            .map(|tab| layout_tab(ui, tab, platform, height))
            .collect();
        let dragging = update_tab_drag(ui, &slots, state, platform, &mut output);
        let dragged_id = state
            .tab_drag
            .as_ref()
            .filter(|drag| drag.is_dragging())
            .map(TabDrag::id);
        // Inactive tabs first, the active one last: it overlaps its
        // neighbours and merges with the content region below.
        for slot in slots
            .iter()
            .filter(|slot| !slot.active && Some(slot.id) != dragged_id)
        {
            paint_tab(ui, slot, tab_visual_offset(ui, &slots, state, slot.id));
        }
        for slot in slots
            .iter()
            .filter(|slot| slot.active && Some(slot.id) != dragged_id)
        {
            paint_tab(ui, slot, tab_visual_offset(ui, &slots, state, slot.id));
        }
        if let Some(id) = dragged_id
            && let Some(slot) = slots.iter().find(|slot| slot.id == id)
        {
            paint_tab(ui, slot, tab_visual_offset(ui, &slots, state, id));
        }
        if dragging && let Some(drag) = state.tab_drag.as_ref() {
            tab_drag::paint_insertion_marker(ui, &slots, drag.id(), drag.position().x);
        }
        output.active_rect = slots.iter().find(|slot| slot.active).map(|slot| slot.rect);
        if !dragging {
            collect_tab_clicks(&slots, &mut output);
        }
    });
    output
}

fn collect_tab_clicks(slots: &[TabSlot], output: &mut TabRowOutput) {
    for slot in slots
        .iter()
        .filter(|slot| slot.active)
        .chain(slots.iter().filter(|slot| !slot.active).rev())
    {
        if slot.close.clicked() {
            output.close = Some(slot.id);
            return;
        } else if slot.body.clicked() {
            output.activate = Some(slot.id);
            return;
        }
    }
}

/// Allocates one tab and its close button, measuring the title first.
fn layout_tab(ui: &mut egui::Ui, tab: &Tab, platform: UiPlatform, height: f32) -> TabSlot {
    let title = tab_title(ui, tab.title.clone());
    let close_size = touch::icon_button_size(platform);
    let width = tab_width(&title, tab.dirty, close_size);
    let (rect, body) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let paint_rect = tab_paint_rect(rect, tab.active);
    let paint_points = tab_paint_points(rect, tab.active);
    let close_rect = egui::Rect::from_min_size(
        egui::pos2(rect.right() - close_size, rect.top()),
        egui::vec2(close_size, rect.height()),
    );
    let close = ui.interact(
        close_rect,
        ui.make_persistent_id(("tab_close", tab.id)),
        egui::Sense::click(),
    );
    let title_pos = egui::pos2(
        rect.left() + TAB_PADDING_X,
        paint_rect.center().y - title.size().y / 2.0,
    );
    let dirty_center = tab.dirty.then(|| {
        egui::pos2(
            title_pos.x + title.size().x + TAB_GAP + DIRTY_DOT_DIAMETER / 2.0,
            paint_rect.center().y,
        )
    });
    TabSlot {
        id: tab.id,
        active: tab.active,
        rect,
        paint_points,
        body,
        close,
        close_rect,
        title,
        title_pos,
        dirty_center,
    }
}

/// Lays out one tab title with the current button font.
fn tab_title(ui: &egui::Ui, title: String) -> Arc<egui::Galley> {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(title, font, ui.visuals().text_color())
}

/// Removes only the native compound project suffix from a tab label.
fn tab_document_title(name: &str) -> &str {
    name.strip_suffix(".geodesic.lisp").unwrap_or(name)
}

/// Width that fits the title, dirty dot, close button, and padding.
fn tab_width(title: &egui::Galley, dirty: bool, close_size: f32) -> f32 {
    let dirty_width = if dirty {
        DIRTY_DOT_DIAMETER + TAB_GAP
    } else {
        0.0
    };
    (TAB_PADDING_X * 2.0 + title.size().x + dirty_width + TAB_GAP + close_size).max(TAB_MIN_WIDTH)
}

/// Bounding rectangle of one tab: the active tab sits higher.
fn tab_paint_rect(rect: egui::Rect, active: bool) -> egui::Rect {
    let top = rect.top()
        + if active {
            TAB_ACTIVE_INSET
        } else {
            TAB_ACTIVE_INSET + TAB_INACTIVE_INSET
        };
    egui::Rect::from_min_max(egui::pos2(rect.left(), top), rect.max)
}

/// Four points for the trapezoid. The active tab is widened so it visibly
/// covers neighbouring inactive tabs when it is painted last.
fn tab_paint_points(rect: egui::Rect, active: bool) -> [egui::Pos2; 4] {
    let paint_rect = tab_paint_rect(rect, active);
    let overlap = if active { TAB_OCCLUSION } else { 0.0 };
    [
        egui::pos2(
            paint_rect.left() - overlap + TAB_TRAPEZOID_SKEW,
            paint_rect.top(),
        ),
        egui::pos2(
            paint_rect.right() + overlap - TAB_TRAPEZOID_SKEW,
            paint_rect.top(),
        ),
        egui::pos2(paint_rect.right() + overlap, paint_rect.bottom()),
        egui::pos2(paint_rect.left() - overlap, paint_rect.bottom()),
    ]
}

/// Paints one tab: its shape, title, dirty dot, and close glyph.
fn paint_tab(ui: &egui::Ui, slot: &TabSlot, offset: egui::Vec2) {
    let painter = ui.painter();
    let visuals = ui.visuals();
    let points: Vec<_> = slot
        .paint_points
        .iter()
        .map(|point| *point + offset)
        .collect();
    glass::paint_polygon(
        painter,
        visuals,
        &points,
        if slot.active {
            GlassSurface::ActiveTab
        } else {
            GlassSurface::InactiveTab
        },
    );
    let text_color = if slot.active {
        visuals.strong_text_color()
    } else {
        visuals.text_color()
    };
    painter.galley(slot.title_pos + offset, slot.title.clone(), text_color);
    if let Some(center) = slot.dirty_center.map(|center| center + offset) {
        painter.circle_filled(
            center,
            DIRTY_DOT_DIAMETER / 2.0,
            visuals.strong_text_color(),
        );
    }
    let close = ui.style().interact(&slot.close);
    let close_rect = slot.close_rect.translate(offset);
    if slot.close.hovered() {
        painter.rect_filled(close_rect.shrink(4.0), 4.0, close.bg_fill);
    }
    painter.text(
        close_rect.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(TAB_CLOSE_FONT),
        close.fg_stroke.color,
    );
}

fn tab_visual_offset(
    ui: &egui::Ui,
    slots: &[TabSlot],
    state: &GuiState,
    id: DocumentId,
) -> egui::Vec2 {
    let Some(drag) = state.tab_drag.as_ref().filter(|drag| drag.is_dragging()) else {
        return egui::Vec2::ZERO;
    };
    if drag.id() == id {
        return drag.visual_offset();
    }
    let Some(drag_index) = slots.iter().position(|slot| slot.id == drag.id()) else {
        return egui::Vec2::ZERO;
    };
    let Some(slot_index) = slots.iter().position(|slot| slot.id == id) else {
        return egui::Vec2::ZERO;
    };
    let current = reorder_shift(slots, drag_index, slot_index, drag.insertion_index());
    let previous = reorder_shift(
        slots,
        drag_index,
        slot_index,
        drag.previous_insertion_index(),
    );
    let progress = drag.transition_progress(ui.input(|input| input.time));
    if progress < 1.0 {
        ui.ctx().request_repaint();
    }
    egui::vec2(previous + (current - previous) * progress, 0.0)
}

fn reorder_shift(
    slots: &[TabSlot],
    drag_index: usize,
    slot_index: usize,
    insertion_index: usize,
) -> f32 {
    if slot_index == drag_index {
        return 0.0;
    }
    let drag_width = slots[drag_index].rect.width() - TAB_OVERLAP;
    if drag_index < insertion_index {
        if slot_index > drag_index && slot_index <= insertion_index {
            -drag_width
        } else {
            0.0
        }
    } else if drag_index > insertion_index
        && slot_index >= insertion_index
        && slot_index < drag_index
    {
        drag_width
    } else {
        0.0
    }
}

/// Background behind the tabs, a shade below the panel surface.
pub(super) fn tab_strip_fill(visuals: &egui::Visuals) -> egui::Color32 {
    shade(visuals.panel_fill, 0.80)
}

/// Tab fill: the active tab matches the content region, inactive ones are darker.
pub(super) fn tab_fill(visuals: &egui::Visuals, active: bool) -> egui::Color32 {
    if active {
        visuals.panel_fill
    } else {
        shade(visuals.panel_fill, 0.90)
    }
}

/// Darkens a color by multiplying its channels.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Shaded channels are clamped to 0..=255 before the cast."
)]
fn shade(color: egui::Color32, factor: f32) -> egui::Color32 {
    let channel = |value: u8| (f32::from(value) * factor).round().clamp(0.0, 255.0) as u8;
    egui::Color32::from_rgb(channel(color.r()), channel(color.g()), channel(color.b()))
}

/// Horizontal offset after one arrow step, kept inside the scroll range.
fn shifted_tab_offset(offset: f32, delta: f32, limit: f32) -> f32 {
    (offset + delta).clamp(0.0, limit)
}

/// Wheel step: a plain vertical wheel scrolls the strip sideways.
fn wheel_tab_offset(offset: f32, delta: egui::Vec2, limit: f32) -> f32 {
    shifted_tab_offset(offset, -(delta.x + delta.y), limit)
}

/// Which touch arrows have room to move: left, then right.
fn tab_scroll_arrows(offset: f32, limit: f32) -> (bool, bool) {
    (offset > 0.5, offset < limit - 0.5)
}

/// Offset that brings a tab fully into the viewport.
fn reveal_tab_offset(
    tab_left: f32,
    tab_right: f32,
    viewport_width: f32,
    offset: f32,
    limit: f32,
) -> f32 {
    if tab_left < offset {
        tab_left.clamp(0.0, limit)
    } else if tab_right > offset + viewport_width {
        (tab_right - viewport_width).clamp(0.0, limit)
    } else {
        offset
    }
}

/// Turns a wheel gesture over the desktop strip into horizontal scrolling.
fn handle_tab_wheel(context: &egui::Context, strip: egui::Rect, state: &mut GuiState, limit: f32) {
    let pointer_inside = context
        .pointer_latest_pos()
        .is_some_and(|position| strip.contains(position));
    if !pointer_inside {
        return;
    }
    let delta = context.input(|input| input.smooth_scroll_delta);
    if delta == egui::Vec2::ZERO || limit <= 0.0 {
        return;
    }
    state.tab_scroll_offset = wheel_tab_offset(state.tab_scroll_offset, delta, limit);
    context.input_mut(|input| input.smooth_scroll_delta = egui::Vec2::ZERO);
}

/// Offers Save, Discard or Cancel for a dirty tab that is being closed.
pub(super) fn show_close_prompt(
    context: &egui::Context,
    state: &mut GuiState,
    files: &mut FileService,
    platform: UiPlatform,
) {
    let Some(document) = state.close_prompt else {
        return;
    };
    let Some(open) = state.workspace.document(document) else {
        state.close_prompt = None;
        return;
    };
    let title = open.title().to_owned();
    let mut choice = None;
    let id = egui::Id::new("close_document_prompt");
    let area = egui::Modal::default_area(id).constrain_to(touch::available_rect(context, platform));
    glass::modal_backdrop(context, id);
    egui::Modal::new(id)
        .area(area)
        .backdrop_color(egui::Color32::TRANSPARENT)
        .show(context, |ui| {
            ui.set_max_width(420.0);
            ui.heading(state.text("close-document"));
            ui.label(state.text_args("save-changes-before-closing", &[("title", title.clone())]));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if close_button(ui, &state.text("save"), platform).clicked() {
                    choice = Some(CloseChoice::Save);
                }
                if close_button(ui, &state.text("discard"), platform).clicked() {
                    choice = Some(CloseChoice::Discard);
                }
                if close_button(ui, &state.text("cancel"), platform).clicked() {
                    choice = Some(CloseChoice::Cancel);
                }
            });
        });
    if let Some(choice) = choice {
        apply_close_choice(state, files, document, choice);
    }
}

fn close_button(ui: &mut egui::Ui, label: &str, platform: UiPlatform) -> egui::Response {
    let mut button = egui::Button::new(label);
    if platform.touch {
        button = button.min_size(egui::vec2(120.0, TOUCH_TARGET));
    }
    ui.add(button)
}

#[cfg(test)]
mod tests {
    use super::{
        Tab, reveal_tab_offset, shifted_tab_offset, tab_content_coordinate, tab_content_width,
        tab_document_title, tab_fill, tab_paint_points, tab_scroll_arrows, tab_strip_contents,
        tab_strip_fill, touch_tabs_overflow, wheel_tab_offset,
    };
    use crate::state::{GuiState, UiPlatform};
    use bevy_egui::egui;

    #[test]
    fn tab_title_removes_only_the_compound_project_suffix() {
        assert_eq!(tab_document_title("diagram.geodesic.lisp"), "diagram");
        assert_eq!(
            tab_document_title("diagram.geodesic.lisp.txt"),
            "diagram.geodesic.lisp.txt",
        );
        assert_eq!(tab_document_title("diagram.lisp"), "diagram.lisp");
        assert_eq!(tab_document_title("geodesic.lisp"), "geodesic.lisp");
    }

    #[test]
    fn tab_scroll_arrows_follow_the_offset() {
        assert_eq!(tab_scroll_arrows(0.0, 400.0), (false, true));
        assert_eq!(tab_scroll_arrows(200.0, 400.0), (true, true));
        assert_eq!(tab_scroll_arrows(400.0, 400.0), (true, false));
        assert_eq!(tab_scroll_arrows(0.0, 0.0), (false, false));
    }

    #[test]
    fn tab_offsets_clamp_to_the_content() {
        assert_eq!(shifted_tab_offset(0.0, -100.0, 400.0), 0.0);
        assert_eq!(shifted_tab_offset(300.0, 200.0, 400.0), 400.0);
        assert_eq!(shifted_tab_offset(100.0, 100.0, 400.0), 200.0);
        // A plain vertical wheel moves the strip sideways.
        assert_eq!(wheel_tab_offset(0.0, egui::vec2(0.0, -120.0), 400.0), 120.0);
        assert_eq!(
            wheel_tab_offset(100.0, egui::vec2(-50.0, 0.0), 400.0),
            150.0,
        );
        assert_eq!(wheel_tab_offset(0.0, egui::vec2(0.0, 120.0), 400.0), 0.0);
    }

    #[test]
    fn a_newly_active_tab_is_revealed() {
        // A tab left of the viewport pulls it back.
        assert_eq!(reveal_tab_offset(40.0, 120.0, 300.0, 200.0, 500.0), 40.0);
        // A tab right of the viewport pushes it forward.
        assert_eq!(reveal_tab_offset(420.0, 480.0, 300.0, 100.0, 500.0), 180.0);
        // A visible tab leaves the offset alone.
        assert_eq!(reveal_tab_offset(150.0, 220.0, 300.0, 100.0, 500.0), 100.0);
        // Revealing clamps to the scrollable range.
        assert_eq!(reveal_tab_offset(900.0, 980.0, 300.0, 100.0, 500.0), 500.0);
    }

    #[test]
    fn touch_navigation_depends_on_full_unobstructed_width() {
        assert!(!touch_tabs_overflow(200.0, 200.0));
        assert!(!touch_tabs_overflow(199.0, 200.0));
        assert!(touch_tabs_overflow(200.1, 200.0));
        assert!(touch_tabs_overflow(64.0, 0.0));
    }

    #[test]
    fn active_tab_coordinates_account_for_viewport_and_scroll() {
        assert_eq!(tab_content_coordinate(180.0, 100.0, 50.0), 130.0);
    }

    fn strip_frame(
        context: &egui::Context,
        state: &mut GuiState,
        titles: &[(&str, bool)],
        rect: egui::Rect,
        platform: UiPlatform,
        events: Vec<egui::Event>,
    ) -> f32 {
        let ids: Vec<_> = state
            .workspace
            .documents()
            .map(|document| document.id)
            .collect();
        let tabs: Vec<_> = titles
            .iter()
            .zip(ids)
            .map(|(&(title, dirty), id)| Tab {
                id,
                title: title.to_owned(),
                dirty,
                active: id == state.workspace.active_id(),
            })
            .collect();
        let mut measured = 0.0;
        let input = egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        let mut frame = context.run_ui(input, |ui| {
            measured = tab_content_width(ui, &tabs, platform);
            let output =
                tab_strip_contents(ui, &tabs, state, platform, platform.tab_strip_height());
            if let Some(id) = output.activate {
                state.workspace.activate(id);
            }
            if let Some(id) = output.close {
                state.workspace.close(id);
            }
            if let Some((id, index)) = output.reorder {
                state.workspace.reorder(id, index);
            }
        });
        frame.textures_delta.clear();
        measured
    }

    fn click_events(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    fn reorder_gesture(run: &mut impl FnMut(Vec<egui::Event>) -> f32, touch: bool) {
        let start = egui::pos2(110.0, 68.0);
        let end = egui::pos2(390.0, 68.0);
        let touch_event = |pos, phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        let mut press = click_events(start, true);
        if touch {
            press.insert(0, touch_event(start, egui::TouchPhase::Start));
        }
        run(press);
        if touch {
            for _ in 0..40 {
                run(vec![]);
            }
        }
        let mut movement = vec![egui::Event::PointerMoved(end)];
        if touch {
            movement.insert(0, touch_event(end, egui::TouchPhase::Move));
        }
        run(movement);
        let mut release = click_events(end, false);
        if touch {
            release.insert(0, touch_event(end, egui::TouchPhase::End));
        }
        run(release);
    }

    #[test]
    fn desktop_drag_and_touch_long_press_reorder_tabs() {
        for touch in [false, true] {
            let context = egui::Context::default();
            let mut state = GuiState::default();
            let first = state.workspace.active_id();
            let second = state.workspace.new_untitled();
            let third = state.workspace.new_untitled();
            state.workspace.activate(first);
            let platform = UiPlatform { touch };
            let titles = [("First", false), ("Second", false), ("Third", false)];
            let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(500.0, 80.0));
            let mut run =
                |events| strip_frame(&context, &mut state, &titles, rect, platform, events);
            run(vec![]);
            run(vec![]);
            reorder_gesture(&mut run, touch);
            let ids: Vec<_> = state.workspace.documents().map(|doc| doc.id).collect();
            assert_eq!(ids, [second, third, first], "touch={touch}");
            assert_eq!(state.workspace.active_id(), first);
        }
    }

    fn touch_drag(run: &mut impl FnMut(Vec<egui::Event>) -> f32) {
        let start = egui::pos2(135.0, 68.0);
        let end = egui::pos2(103.0, 68.0);
        let touch = |pos, phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        let mut press = click_events(start, true);
        press.insert(0, touch(start, egui::TouchPhase::Start));
        run(press);
        run(vec![
            touch(end, egui::TouchPhase::Move),
            egui::Event::PointerMoved(end),
        ]);
        let mut release = click_events(end, false);
        release.insert(0, touch(end, egui::TouchPhase::End));
        run(release);
    }

    #[test]
    fn touch_strip_fits_without_arrow_reservation_and_recovers_after_resize() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        state.workspace.new_untitled();
        let platform = UiPlatform { touch: true };
        let titles = [("Alpha", false), ("Beta", true)];
        let rect =
            |width| egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(width, 80.0));
        let measured = strip_frame(&context, &mut state, &titles, rect(500.0), platform, vec![]);
        strip_frame(
            &context,
            &mut state,
            &titles,
            rect(measured),
            platform,
            vec![],
        );
        assert_eq!(
            state.tab_scroll_limit, 0.0,
            "exact fit must not reserve arrows",
        );
        strip_frame(
            &context,
            &mut state,
            &titles,
            rect(measured - 1.0),
            platform,
            vec![],
        );
        assert!(
            state.tab_scroll_limit > 70.0,
            "overflow must reserve arrows",
        );
        strip_frame(&context, &mut state, &titles, rect(500.0), platform, vec![]);
        assert_eq!(state.tab_scroll_limit, 0.0);
        assert_eq!(state.tab_scroll_offset, 0.0);
    }

    #[test]
    fn dirty_marker_and_tab_removal_update_touch_overflow() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let first = state.workspace.active_id();
        let second = state.workspace.new_untitled();
        state.workspace.activate(first);
        let platform = UiPlatform { touch: true };
        let clean = [("Alpha", false), ("Beta", false)];
        let dirty = [("Alpha", false), ("Beta", true)];
        let rect =
            |width| egui::Rect::from_min_size(egui::pos2(30.0, 20.0), egui::vec2(width, 80.0));
        let clean_width = strip_frame(&context, &mut state, &clean, rect(500.0), platform, vec![]);
        let width = clean_width + 5.0;
        strip_frame(&context, &mut state, &clean, rect(width), platform, vec![]);
        assert_eq!(state.tab_scroll_limit, 0.0);
        strip_frame(&context, &mut state, &dirty, rect(width), platform, vec![]);
        assert!(state.tab_scroll_limit > 0.0);
        state.workspace.close(second);
        strip_frame(
            &context,
            &mut state,
            &clean[..1],
            rect(width),
            platform,
            vec![],
        );
        assert_eq!(state.tab_scroll_limit, 0.0);
        assert_eq!(state.tab_scroll_offset, 0.0);
    }

    #[test]
    fn touch_arrow_responds_to_a_real_click() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let first = state.workspace.active_id();
        state.workspace.new_untitled();
        state.workspace.new_untitled();
        state.workspace.activate(first);
        let platform = UiPlatform { touch: true };
        let titles = [("First", false), ("Second", false), ("Third", true)];
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(180.0, 80.0));
        let mut run = |events| strip_frame(&context, &mut state, &titles, rect, platform, events);
        run(vec![]);
        run(vec![]);
        let arrow = egui::pos2(262.0, 68.0);
        run(click_events(arrow, true));
        run(click_events(arrow, false));
        assert!(state.tab_scroll_offset > 0.0, "right arrow must scroll");
    }

    #[test]
    fn very_narrow_touch_strip_keeps_tabs_visible_and_draggable() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let first = state.workspace.active_id();
        state.workspace.new_untitled();
        state.workspace.activate(first);
        let platform = UiPlatform { touch: true };
        let titles = [("First", false), ("Second", false)];
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(40.0, 80.0));
        let wide = egui::Rect::from_min_size(rect.min, egui::vec2(500.0, 80.0));
        let first_width = strip_frame(&context, &mut state, &titles[..1], wide, platform, vec![]);
        let mut run = |events| strip_frame(&context, &mut state, &titles, rect, platform, events);
        run(vec![]);
        run(vec![]);
        touch_drag(&mut run);
        assert_eq!(
            state.workspace.documents().next().map(|doc| doc.id),
            Some(first),
            "a swipe must not reorder tabs",
        );
        assert!(
            state.tab_scroll_offset > 0.0,
            "touch drag must scroll the visible tab",
        );
        let close_x = 100.0 + first_width - 18.0 - state.tab_scroll_offset;
        assert!((100.0..140.0).contains(&close_x), "close target: {close_x}");
        let mut run = |events| strip_frame(&context, &mut state, &titles, rect, platform, events);
        let close = egui::pos2(close_x, 68.0);
        run(click_events(close, true));
        run(click_events(close, false));
        assert!(
            state.workspace.document(first).is_none(),
            "visible close target must work",
        );
    }

    fn assert_arrow_coverage(
        context: &egui::Context,
        state: &mut GuiState,
        titles: &[(&str, bool)],
        rect: egui::Rect,
        targets: [f32; 6],
    ) {
        let platform = UiPlatform { touch: true };
        let mut visited = [false; 6];
        strip_frame(context, state, titles, rect, platform, vec![]);
        strip_frame(context, state, titles, rect, platform, vec![]);
        let arrow = egui::pos2(182.0, 68.0);
        for _ in 0..40 {
            let before = state.tab_scroll_offset;
            for (seen, target) in visited.iter_mut().zip(targets) {
                *seen |= target >= before && target <= before + 28.0;
            }
            if before >= state.tab_scroll_limit - 0.5 {
                break;
            }
            strip_frame(
                context,
                state,
                titles,
                rect,
                platform,
                click_events(arrow, true),
            );
            strip_frame(
                context,
                state,
                titles,
                rect,
                platform,
                click_events(arrow, false),
            );
            assert!(
                state.tab_scroll_offset > before,
                "arrow did not advance: before={before}, after={}, limit={}",
                state.tab_scroll_offset,
                state.tab_scroll_limit,
            );
            assert!(state.tab_scroll_offset - before <= 28.0 + 0.01);
        }
        assert!(
            visited.into_iter().all(|seen| seen),
            "all body and close targets must be reachable",
        );
    }

    #[test]
    fn narrow_arrow_steps_cover_every_tab_and_close_target() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let first = state.workspace.active_id();
        state.workspace.new_untitled();
        state.workspace.new_untitled();
        state.workspace.activate(first);
        let platform = UiPlatform { touch: true };
        let titles = [
            ("First long tab", false),
            ("Second long tab", true),
            ("Third long tab", false),
        ];
        let wide = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(1000.0, 80.0));
        let one = strip_frame(&context, &mut state, &titles[..1], wide, platform, vec![]);
        let two = strip_frame(&context, &mut state, &titles[..2], wide, platform, vec![]);
        let total = strip_frame(&context, &mut state, &titles, wide, platform, vec![]);
        let targets = [
            10.0,
            one - 18.0,
            one + 10.0,
            two - 18.0,
            two + 10.0,
            total - 18.0,
        ];
        let rect = egui::Rect::from_min_size(wide.min, egui::vec2(100.0, 80.0));
        assert_arrow_coverage(&context, &mut state, &titles, rect, targets);
    }

    #[test]
    fn touch_tabs_activate_and_close_with_real_clicks() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let first = state.workspace.active_id();
        let second = state.workspace.new_untitled();
        state.workspace.activate(first);
        let platform = UiPlatform { touch: true };
        let titles = [("First", false), ("Second", true)];
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(500.0, 80.0));
        let first_width = strip_frame(&context, &mut state, &titles[..1], rect, platform, vec![]);
        let mut run = |events| strip_frame(&context, &mut state, &titles, rect, platform, events);
        run(vec![]);
        run(vec![]);
        let second_body = egui::pos2(100.0 + first_width + 10.0, 68.0);
        run(click_events(second_body, true));
        run(click_events(second_body, false));
        assert_eq!(state.workspace.active_id(), second);
        let mut run = |events| strip_frame(&context, &mut state, &titles, rect, platform, events);
        let first_close = egui::pos2(100.0 + first_width - 18.0, 68.0);
        run(click_events(first_close, true));
        run(click_events(first_close, false));
        assert!(state.workspace.document(first).is_none());
        assert!(state.workspace.document(second).is_some());
    }

    #[test]
    fn active_tabs_are_revealed_after_scrolling_and_viewport_changes() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let first = state.workspace.active_id();
        state.workspace.new_untitled();
        let last = state.workspace.new_untitled();
        state.workspace.activate(first);
        let platform = UiPlatform { touch: true };
        let titles = [("First", false), ("Second", true), ("Third", false)];
        let rect =
            |width| egui::Rect::from_min_size(egui::pos2(120.0, 50.0), egui::vec2(width, 80.0));
        let total = strip_frame(&context, &mut state, &titles, rect(180.0), platform, vec![]);
        assert_eq!(state.tab_scroll_offset, 0.0);
        state.workspace.activate(last);
        strip_frame(&context, &mut state, &titles, rect(180.0), platform, vec![]);
        let expected = total - (180.0 - 72.0);
        assert!(
            (state.tab_scroll_offset - expected).abs() < 1.0,
            "last tab should be fully visible: offset={} expected={expected}",
            state.tab_scroll_offset,
        );
        state.workspace.activate(first);
        strip_frame(&context, &mut state, &titles, rect(180.0), platform, vec![]);
        assert_eq!(state.tab_scroll_offset, 0.0);
        strip_frame(&context, &mut state, &titles, rect(500.0), platform, vec![]);
        assert_eq!(state.tab_scroll_limit, 0.0);
        assert_eq!(state.tab_scroll_offset, 0.0);
    }

    #[test]
    fn the_active_tab_matches_the_content_and_the_others_are_darker() {
        let visuals = egui::Visuals::light();
        assert_eq!(tab_fill(&visuals, true), visuals.panel_fill);
        assert_ne!(tab_fill(&visuals, false), visuals.panel_fill);
        assert_ne!(tab_strip_fill(&visuals), tab_fill(&visuals, false));
    }

    #[test]
    fn tabs_use_trapezoid_shoulders_and_active_overlap() {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(120.0, 30.0));
        let inactive = tab_paint_points(rect, false);
        let active = tab_paint_points(rect, true);
        assert!(inactive[0].x > inactive[3].x);
        assert!(inactive[1].x < inactive[2].x);
        assert!(active[3].x < inactive[3].x);
        assert!(active[2].x > inactive[2].x);
        assert!(active[0].y < inactive[0].y);
    }
}
