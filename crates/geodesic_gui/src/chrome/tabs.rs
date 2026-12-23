//! Global document tab strip and the dirty-close prompt.

use bevy_egui::egui;

use super::touch;
use crate::file_service::{CloseChoice, FileService, apply_close_choice, request_close};
use crate::state::{DocumentId, GuiState, TOUCH_TARGET, UiPlatform};

/// One tab's drawing data, collected before the strip mutates the workspace.
struct Tab {
    id: DocumentId,
    title: String,
    dirty: bool,
    active: bool,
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
    let frame = egui::Frame::NONE.fill(ui.visuals().panel_fill);
    let (activate, close) = egui::Panel::top("document_tabs")
        .exact_size(platform.tab_strip_height())
        .frame(frame)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("document_tabs_scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| tab_row(ui, &tabs, platform))
                .inner
        })
        .inner;
    if let Some(id) = activate {
        state.workspace.activate(id);
    }
    if let Some(id) = close {
        request_close(state, id);
    }
}

/// Draws the tab row; returns the tab to activate and the tab to close.
fn tab_row(
    ui: &mut egui::Ui,
    tabs: &[Tab],
    platform: UiPlatform,
) -> (Option<DocumentId>, Option<DocumentId>) {
    let mut activate = None;
    let mut close = None;
    ui.horizontal_centered(|ui| {
        for tab in tabs {
            if tab_widget(ui, tab, platform, &mut close) {
                activate = Some(tab.id);
            }
        }
    });
    (activate, close)
}

/// Draws one tab; returns whether its body was clicked.
fn tab_widget(
    ui: &mut egui::Ui,
    tab: &Tab,
    platform: UiPlatform,
    close: &mut Option<DocumentId>,
) -> bool {
    let mut activate = false;
    ui.horizontal(|ui| {
        if ui.selectable_label(tab.active, &tab.title).clicked() {
            activate = true;
        }
        if tab.dirty {
            dirty_dot(ui);
        }
        let target = touch::icon_button_size(platform);
        let button = egui::Button::new("×").min_size(egui::vec2(target, target));
        if ui.add(button).on_hover_text("Close document").clicked() {
            *close = Some(tab.id);
        }
        ui.add_space(4.0);
    });
    activate
}

/// Draws the filled dot that marks unsaved changes.
///
/// A painted circle replaces the bullet character, which the bundled fonts do
/// not reliably provide.
fn dirty_dot(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 3.5, ui.visuals().strong_text_color());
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
    egui::Modal::new(id).area(area).show(context, |ui| {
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
