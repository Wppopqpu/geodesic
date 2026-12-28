//! Completion popup for the Ex command bar.
//!
//! Rows are tappable on every platform and grow to tap-target height on touch
//! screens; the candidate list keeps egui's default touch drag scrolling.

use std::fmt::Write as _;

use bevy_egui::egui;

use super::glass::{self, GlassSurface};
use crate::command::{CompletionItem, CompletionKind, CompletionState};
use crate::state::{GuiState, TOUCH_TARGET, UiPlatform};

/// Height of one completion row in the popup.
const COMPLETION_ROW_HEIGHT: f32 = 20.0;
/// Height of one completion row on touch screens, where rows are tap targets.
const TOUCH_COMPLETION_ROW_HEIGHT: f32 = TOUCH_TARGET;
/// Maximum rows shown before the completion list scrolls.
const MAX_COMPLETION_ROWS: usize = 8;
/// Maximum rows on touch screens, where each row is much taller.
const TOUCH_MAX_COMPLETION_ROWS: usize = 5;
/// Width of the candidate list.
const LIST_WIDTH: f32 = 340.0;
/// Width reserved for the documentation pane beside the list.
const DOCUMENTATION_WIDTH: f32 = 280.0;
/// Minimum popup height so the documentation pane is not clipped.
const DOCUMENTATION_MIN_HEIGHT: f32 = 160.0;
/// Height of the keyboard-shortcut footer inside the popup.
const SHORTCUT_HINT_HEIGHT: f32 = 18.0;
/// Completion keyboard shortcuts, repeated in the popup footer.
const COMPLETION_SHORTCUTS: &str = "Ctrl+J/K: navigate · Ctrl+Y: accept · Esc: dismiss";
/// Touch replacement for the keyboard shortcuts in the popup footer.
const TOUCH_COMPLETION_SHORTCUTS: &str =
    "Tap a row to insert · Prev/Next move · Accept inserts · Close dismisses";

/// Bottom-left anchor and usable size of the completion popup.
///
/// The command bar sits at the bottom of the window, so the popup always opens
/// above the input. The anchor is the popup's bottom-left corner: the actual
/// content can grow taller than the requested size without ever covering the
/// input. The popup is skipped when there is no room for even one row.
pub(super) fn popup_placement(
    input_rect: egui::Rect,
    popup_size: egui::Vec2,
    viewport: egui::Rect,
    minimum_height: f32,
) -> Option<(egui::Pos2, egui::Vec2)> {
    const GAP: f32 = 6.0;
    let space_above = (input_rect.top() - viewport.top() - GAP).max(0.0);
    if space_above < minimum_height {
        return None;
    }
    let height = popup_size.y.min(space_above);
    let left = input_rect.left().clamp(
        viewport.left(),
        (viewport.right() - popup_size.x).max(viewport.left()),
    );
    Some((
        egui::pos2(left, input_rect.top() - GAP),
        egui::vec2(popup_size.x, height),
    ))
}

/// Draws the `IntelliSense` popup next to the input.
///
/// Returns the completion accepted by a click.
pub(super) fn show_completion_popup(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    input_rect: egui::Rect,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) -> Option<String> {
    let row_height = completion_row_height(platform);
    let desired = popup_desired_size(completions, platform);
    let (position, available) =
        popup_placement(input_rect, desired, ui.ctx().viewport_rect(), row_height)?;
    let mut accepted = None;
    let area = egui::Area::new("command_completions".into());
    let style = ui.ctx().style_of(ui.ctx().theme());
    glass::area_glass(
        ui.ctx(),
        egui::LayerId::new(glass::FLOATING_ORDER, egui::Id::new("command_completions")),
        GlassSurface::Popup,
        style.visuals.menu_corner_radius,
        || {
            Some(
                area.order(glass::FLOATING_ORDER)
                    // Anchor the bottom edge: content taller than expected grows upward
                    // instead of over the input.
                    .pivot(egui::Align2::LEFT_BOTTOM)
                    .fixed_pos(position)
                    .show(ui.ctx(), |ui| {
                        super::glass_popup_frame(ui).show(ui, |ui| {
                            accepted = completion_popup_content(
                                ui,
                                state,
                                completions,
                                available,
                                math,
                                platform,
                            );
                        });
                    })
                    .response
                    .rect,
            )
        },
    );
    accepted
}

/// Height of one completion row on the current platform.
fn completion_row_height(platform: UiPlatform) -> f32 {
    if platform.shows_command_touch_ui() {
        TOUCH_COMPLETION_ROW_HEIGHT
    } else {
        COMPLETION_ROW_HEIGHT
    }
}

/// Rows the popup shows before scrolling on the current platform.
fn max_completion_rows(platform: UiPlatform) -> usize {
    if platform.shows_command_touch_ui() {
        TOUCH_MAX_COMPLETION_ROWS
    } else {
        MAX_COMPLETION_ROWS
    }
}

/// Size the popup asks for before the viewport clamps it.
#[allow(
    clippy::cast_precision_loss,
    reason = "Row counts are tiny compared with f32's exact integer range."
)]
fn popup_desired_size(completions: &CompletionState, platform: UiPlatform) -> egui::Vec2 {
    let rows = completions.items.len().min(max_completion_rows(platform));
    let list_height = rows as f32 * completion_row_height(platform) + 8.0;
    egui::vec2(
        LIST_WIDTH + DOCUMENTATION_WIDTH + 24.0,
        list_height.max(DOCUMENTATION_MIN_HEIGHT),
    )
}

/// Lays out the popup body and returns the completion accepted by a click.
fn completion_popup_content(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    available: egui::Vec2,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) -> Option<String> {
    ui.vertical(|ui| {
        let content_height =
            (available.y - SHORTCUT_HINT_HEIGHT).max(completion_row_height(platform));
        let accepted = ui
            .horizontal_top(|ui| {
                ui.set_min_height(content_height);
                completion_columns(ui, state, completions, content_height, math, platform)
            })
            .inner;
        ui.add_space(4.0);
        ui.small(if platform.shows_command_touch_ui() {
            TOUCH_COMPLETION_SHORTCUTS
        } else {
            COMPLETION_SHORTCUTS
        });
        accepted
    })
    .inner
}

/// Candidate list, divider, and documentation pane side by side.
fn completion_columns(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    height: f32,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) -> Option<String> {
    let accepted = completion_candidate_list(ui, state, completions, height, platform);
    column_divider(ui, height);
    completion_documentation(ui, state, completions, height, math);
    accepted
}

/// One monospace row per candidate, stacked top-down.
///
/// The scroll area keeps egui's default touch drag scrolling, so the list
/// swipes on the tablet without extra gesture handling.
fn completion_candidate_list(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    completions: &CompletionState,
    height: f32,
    platform: UiPlatform,
) -> Option<String> {
    let mut accepted = None;
    egui::ScrollArea::vertical()
        .id_salt("command_completions_scroll")
        .max_height(height)
        .max_width(LIST_WIDTH)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(LIST_WIDTH);
                ui.set_max_width(LIST_WIDTH);
                for (index, item) in completions.items.iter().enumerate() {
                    accepted = completion_row_interaction(ui, state, item, index, platform)
                        .or(accepted.take());
                }
            });
        });
    accepted
}

/// Handles hover and click on one candidate row, returning a clicked insert.
fn completion_row_interaction(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    item: &CompletionItem,
    index: usize,
    platform: UiPlatform,
) -> Option<String> {
    let selected = index == state.completion.index;
    let response = completion_row(
        ui,
        item,
        selected,
        completion_row_height(platform),
        platform,
    );
    if platform.shows_command_touch_ui() && response.is_pointer_button_down_on() {
        crate::soft_keyboard::refocus_last_text_input(ui.ctx());
    }
    if response.hovered() {
        state.completion.index = index;
    }
    response.clicked().then(|| item.insert.clone())
}

/// Vertical rule between the candidate list and the documentation pane.
///
/// `ui.separator()` fills the available height in a horizontal layout, which
/// feeds the Area's remembered size and makes the popup grow every frame. A
/// fixed divider breaks that loop.
fn column_divider(ui: &mut egui::Ui, height: f32) {
    let (divider, _) = ui.allocate_exact_size(egui::vec2(1.0, height), egui::Sense::hover());
    ui.painter().vline(
        divider.center().x,
        divider.y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

/// Scrollable help for the highlighted candidate.
fn completion_documentation(
    ui: &mut egui::Ui,
    state: &GuiState,
    completions: &CompletionState,
    height: f32,
    math: &crate::math::MathTypesetting,
) {
    egui::ScrollArea::vertical()
        .id_salt("command_docs_scroll")
        .max_height(height)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(DOCUMENTATION_WIDTH);
                ui.set_max_width(DOCUMENTATION_WIDTH);
                if let Some(item) = completions.items.get(state.completion.index) {
                    show_completion_docs(ui, item, math);
                }
            });
        });
}

fn completion_row(
    ui: &mut egui::Ui,
    item: &CompletionItem,
    selected: bool,
    row_height: f32,
    platform: UiPlatform,
) -> egui::Response {
    let text = match item.kind {
        // Commands show only their name; the usage belongs to signature help.
        CompletionKind::Command => item.label.clone(),
        CompletionKind::Object => {
            let mut text = item.label.clone();
            if let Some(caption) = &item.caption {
                let _ = write!(text, r#"  "{caption}""#);
            }
            if !item.summary.is_empty() {
                let _ = write!(text, "  {}", item.summary);
            }
            text
        }
    };
    let text_size = if platform.touch { 15.0 } else { 13.0 };
    ui.add(
        egui::Button::new(egui::RichText::new(text).monospace().size(text_size))
            .selected(selected)
            .wrap_mode(egui::TextWrapMode::Truncate)
            .min_size(egui::vec2(ui.available_width(), row_height)),
    )
}

fn show_completion_docs(
    ui: &mut egui::Ui,
    item: &CompletionItem,
    math: &crate::math::MathTypesetting,
) {
    ui.strong(&item.label);
    match item.kind {
        CompletionKind::Command => {
            ui.label(&item.documentation);
        }
        CompletionKind::Object => {
            if let Some(caption) = &item.caption {
                ui.label(format!(r#"caption: "{caption}""#));
            }
            let color = ui.visuals().text_color();
            crate::math::paint_latex(
                ui,
                math,
                &item.definition,
                color,
                13,
                egui::Sense::hover(),
                false,
            );
            ui.separator();
            ui.label(&item.documentation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{COMPLETION_ROW_HEIGHT, completion_row_height, popup_placement};
    use crate::state::UiPlatform;
    use bevy_egui::egui;

    const DESKTOP: UiPlatform = UiPlatform { touch: false };
    const TOUCH: UiPlatform = UiPlatform { touch: true };

    fn input() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(40.0, 600.0), egui::pos2(500.0, 620.0))
    }

    fn viewport() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1200.0, 720.0))
    }

    #[test]
    fn popup_opens_above_the_input() {
        let (position, size) = popup_placement(
            input(),
            egui::vec2(700.0, 200.0),
            viewport(),
            COMPLETION_ROW_HEIGHT,
        )
        .expect("room above");
        // The position is the popup's bottom-left corner.
        assert_eq!(position, egui::pos2(40.0, 594.0));
        assert_eq!(size.y, 200.0);
        assert!(position.y <= input().top());
    }

    #[test]
    fn popup_shrinks_but_never_opens_below_the_input() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 40.0), egui::pos2(500.0, 60.0));
        let (position, size) = popup_placement(
            input,
            egui::vec2(700.0, 200.0),
            viewport(),
            COMPLETION_ROW_HEIGHT,
        )
        .expect("shrunk popup");
        assert!((size.y - 34.0).abs() < f32::EPSILON);
        assert!(position.y <= input.top());
    }

    #[test]
    fn popup_is_skipped_without_room_for_one_row() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 0.0), egui::pos2(500.0, 20.0));
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                COMPLETION_ROW_HEIGHT
            )
            .is_none(),
        );
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 10.0), egui::pos2(500.0, 30.0));
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                COMPLETION_ROW_HEIGHT
            )
            .is_none(),
        );
    }

    #[test]
    fn popup_stays_inside_the_viewport_horizontally() {
        let input = egui::Rect::from_min_max(egui::pos2(600.0, 600.0), egui::pos2(900.0, 620.0));
        let (position, _) = popup_placement(
            input,
            egui::vec2(700.0, 100.0),
            viewport(),
            COMPLETION_ROW_HEIGHT,
        )
        .expect("room above");
        assert_eq!(position.x, 500.0);
    }

    #[test]
    fn touch_rows_need_a_full_tap_target_of_room() {
        let input = egui::Rect::from_min_max(egui::pos2(40.0, 30.0), egui::pos2(500.0, 50.0));
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                COMPLETION_ROW_HEIGHT
            )
            .is_some(),
        );
        assert!(
            popup_placement(
                input,
                egui::vec2(700.0, 200.0),
                viewport(),
                completion_row_height(TOUCH)
            )
            .is_none(),
        );
    }

    #[test]
    fn touch_rows_are_taller_than_desktop_rows() {
        assert_eq!(completion_row_height(DESKTOP), COMPLETION_ROW_HEIGHT);
        assert!(completion_row_height(TOUCH) > COMPLETION_ROW_HEIGHT);
        assert!(!DESKTOP.shows_command_touch_ui());
        assert!(TOUCH.shows_command_touch_ui());
    }
}
