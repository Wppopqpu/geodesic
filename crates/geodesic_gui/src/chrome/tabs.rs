//! Global document tab strip and the dirty-close prompt.

use std::sync::Arc;

use bevy_egui::egui;

use super::glass::{self, GlassSurface};
use super::touch;
use crate::file_service::{CloseChoice, FileService, apply_close_choice, request_close};
use crate::state::{DocumentId, GuiState, TOUCH_TARGET, UiPlatform};

/// Horizontal padding inside one tab, between its edge and its title.
const TAB_PADDING_X: f32 = 8.0;
/// Gap between a tab title, its dirty dot, and its close button.
const TAB_GAP: f32 = 4.0;
/// Top inset of the active tab.
const TAB_ACTIVE_INSET: f32 = 2.0;
/// Extra top inset of an inactive tab, which sits lower than the active one.
const TAB_INACTIVE_INSET: f32 = 3.0;
/// Top corner radius of a tab; the bottom stays square so the active tab
/// merges with the content region below.
const TAB_CORNER_RADIUS: u8 = 6;
/// Narrowest tab, so a short title still leaves room for its close button.
const TAB_MIN_WIDTH: f32 = 64.0;
/// How far the active tab's shape reaches over its neighbours.
const TAB_OCCLUSION: f32 = 1.0;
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
    /// Tab shape: inset from the top, full width, square bottom corners.
    paint_rect: egui::Rect,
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
}

/// Shows one tab per open document and applies the clicked tab or close button.
pub(super) fn show_tab_strip(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let active = state.workspace.active_id();
    let tabs: Vec<Tab> = state
        .workspace
        .documents()
        .map(|document| Tab {
            id: document.id,
            title: document.title().to_owned(),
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
    // Floating bars draw over the tabs instead of shrinking the strip.
    ui.spacing_mut().scroll.floating = !platform.touch;
    let mut output = TabRowOutput::default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        show_tab_arrow(ui, state, platform, height, TabArrowSide::Left);
        let mut scroll = show_tab_scroll(ui, tabs, state, platform, height);
        output = std::mem::take(&mut scroll.inner);
        update_tab_scroll(state, &scroll, output.active_rect, active_changed);
        show_tab_arrow(ui, state, platform, height, TabArrowSide::Right);
        if !platform.touch {
            let limit = state.tab_scroll_limit;
            handle_tab_wheel(ui.ctx(), scroll.inner_rect, state, limit);
        }
    });
    output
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
    platform: UiPlatform,
    height: f32,
    side: TabArrowSide,
) {
    if !platform.touch {
        return;
    }
    let (left, right) = tab_scroll_arrows(state.tab_scroll_offset, state.tab_scroll_limit);
    let (enabled, step, label) = match side {
        TabArrowSide::Left => (left, -TAB_SCROLL_STEP, "◀"),
        TabArrowSide::Right => (right, TAB_SCROLL_STEP, "▶"),
    };
    if tab_arrow_button(ui, height, label, enabled) {
        state.tab_scroll_offset =
            shifted_tab_offset(state.tab_scroll_offset, step, state.tab_scroll_limit);
    }
}

/// One touch scroll arrow, a full target wide and strip tall.
fn tab_arrow_button(ui: &mut egui::Ui, height: f32, label: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(label).min_size(egui::vec2(TOUCH_TARGET, height)),
    )
    .clicked()
}

/// The scrolling tab row, with room reserved for the right touch arrow.
fn show_tab_scroll(
    ui: &mut egui::Ui,
    tabs: &[Tab],
    state: &GuiState,
    platform: UiPlatform,
    height: f32,
) -> egui::scroll_area::ScrollAreaOutput<TabRowOutput> {
    let touch = platform.touch;
    let arrow_space = if touch { TOUCH_TARGET } else { 0.0 };
    let scroll_width = (ui.available_width() - arrow_space).max(0.0);
    egui::ScrollArea::horizontal()
        .id_salt("document_tabs_scroll")
        .auto_shrink([false, false])
        .max_width(scroll_width)
        .scroll_bar_visibility(if touch {
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        } else {
            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
        })
        .scroll_source(egui::scroll_area::ScrollSource {
            scroll_bar: !touch,
            drag: egui::scroll_area::DragScroll::OnTouch,
            mouse_wheel: false,
        })
        .horizontal_scroll_offset(state.tab_scroll_offset)
        .show(ui, |ui| tab_row(ui, tabs, platform, height))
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
            rect.left(),
            rect.right(),
            scroll.inner_rect.width(),
            state.tab_scroll_offset,
            limit,
        );
    }
}

/// Draws the tabs; returns the tab to activate and the tab to close.
fn tab_row(ui: &mut egui::Ui, tabs: &[Tab], platform: UiPlatform, height: f32) -> TabRowOutput {
    let mut output = TabRowOutput::default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let slots: Vec<TabSlot> = tabs
            .iter()
            .map(|tab| layout_tab(ui, tab, platform, height))
            .collect();
        // Inactive tabs first, the active one last: it overlaps its
        // neighbours and merges with the content region below.
        for slot in slots.iter().filter(|slot| !slot.active) {
            paint_tab(ui, slot);
        }
        for slot in slots.iter().filter(|slot| slot.active) {
            paint_tab(ui, slot);
        }
        for slot in &slots {
            if slot.active {
                output.active_rect = Some(slot.rect);
            }
            if slot.close.clicked() {
                output.close = Some(slot.id);
            } else if slot.body.clicked() {
                output.activate = Some(slot.id);
            }
        }
    });
    output
}

/// Allocates one tab and its close button, measuring the title first.
fn layout_tab(ui: &mut egui::Ui, tab: &Tab, platform: UiPlatform, height: f32) -> TabSlot {
    let title = tab_title(ui, tab.title.clone());
    let close_size = touch::icon_button_size(platform);
    let width = tab_width(&title, tab.dirty, close_size);
    let (rect, body) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let paint_rect = tab_paint_rect(rect, tab.active);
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
        paint_rect,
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

/// Width that fits the title, dirty dot, close button, and padding.
fn tab_width(title: &egui::Galley, dirty: bool, close_size: f32) -> f32 {
    let dirty_width = if dirty {
        DIRTY_DOT_DIAMETER + TAB_GAP
    } else {
        0.0
    };
    (TAB_PADDING_X * 2.0 + title.size().x + dirty_width + TAB_GAP + close_size).max(TAB_MIN_WIDTH)
}

/// Shape of one tab: the active tab sits higher and overlaps its neighbours.
fn tab_paint_rect(rect: egui::Rect, active: bool) -> egui::Rect {
    let top = rect.top()
        + if active {
            TAB_ACTIVE_INSET
        } else {
            TAB_ACTIVE_INSET + TAB_INACTIVE_INSET
        };
    let shape = egui::Rect::from_min_max(egui::pos2(rect.left(), top), rect.max);
    if active {
        shape.expand2(egui::vec2(TAB_OCCLUSION, 0.0))
    } else {
        shape
    }
}

/// Paints one tab: its shape, title, dirty dot, and close glyph.
fn paint_tab(ui: &egui::Ui, slot: &TabSlot) {
    let painter = ui.painter();
    let visuals = ui.visuals();
    let radius = egui::CornerRadius {
        nw: TAB_CORNER_RADIUS,
        ne: TAB_CORNER_RADIUS,
        sw: 0,
        se: 0,
    };
    glass::paint(
        painter,
        visuals,
        slot.paint_rect,
        radius,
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
    painter.galley(slot.title_pos, slot.title.clone(), text_color);
    if let Some(center) = slot.dirty_center {
        painter.circle_filled(
            center,
            DIRTY_DOT_DIAMETER / 2.0,
            visuals.strong_text_color(),
        );
    }
    let close = ui.style().interact(&slot.close);
    if slot.close.hovered() {
        painter.rect_filled(slot.close_rect.shrink(4.0), 4.0, close.bg_fill);
    }
    painter.text(
        slot.close_rect.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(TAB_CLOSE_FONT),
        close.fg_stroke.color,
    );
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
            ui.heading("Close document");
            ui.label(format!("Save changes to {title} before closing?"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if close_button(ui, "Save", platform).clicked() {
                    choice = Some(CloseChoice::Save);
                }
                if close_button(ui, "Discard", platform).clicked() {
                    choice = Some(CloseChoice::Discard);
                }
                if close_button(ui, "Cancel", platform).clicked() {
                    choice = Some(CloseChoice::Cancel);
                }
            });
        });
    if let Some(choice) = choice {
        apply_close_choice(state, files, document, choice);
    }
}

/// One prompt button, enlarged to a finger target on touch.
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
        reveal_tab_offset, shifted_tab_offset, tab_fill, tab_scroll_arrows, tab_strip_fill,
        wheel_tab_offset,
    };
    use bevy_egui::egui;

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
    fn the_active_tab_matches_the_content_and_the_others_are_darker() {
        let visuals = egui::Visuals::light();
        assert_eq!(tab_fill(&visuals, true), visuals.panel_fill);
        assert_ne!(tab_fill(&visuals, false), visuals.panel_fill);
        assert_ne!(tab_strip_fill(&visuals), tab_fill(&visuals, false));
    }
}
