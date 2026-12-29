use crate::geodesic_core::Label;
use bevy_egui::egui;

use super::glass::{self, GlassSurface};
use super::touch;
use crate::state::{CanvasContextMenu, GuiState, MessageType, UiPlatform};

pub(crate) fn context_menu_lost_focus(
    menu_rect: egui::Rect,
    pointer_press_origin: Option<egui::Pos2>,
    is_scrolling: bool,
) -> bool {
    is_scrolling || pointer_press_origin.is_some_and(|position| !menu_rect.contains(position))
}

fn context_menu_pointer_press_origin(input: &egui::InputState) -> Option<egui::Pos2> {
    [
        egui::PointerButton::Primary,
        egui::PointerButton::Secondary,
        egui::PointerButton::Middle,
    ]
    .into_iter()
    .any(|button| input.pointer.button_pressed(button))
    .then(|| input.pointer.press_origin())
    .flatten()
}

pub(super) fn show_context_menu(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    dismiss_on_escape(context, state);
    let Some(menu) = state.pointer().context_menu.clone() else {
        return;
    };
    let (menu_rect, close) = show_menu_area(context, state, &menu, platform);
    let lost_focus = context.input(|input| {
        context_menu_lost_focus(
            menu_rect,
            context_menu_pointer_press_origin(input),
            input.is_scrolling(),
        )
    });
    if close || lost_focus {
        state.pointer_mut().context_menu = None;
    }
}

/// Closes the menu when Escape is pressed while it is open.
fn dismiss_on_escape(context: &egui::Context, state: &mut GuiState) {
    if state.pointer().context_menu.is_some()
        && context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        state.pointer_mut().context_menu = None;
    }
}

/// Draws the menu and returns its rectangle and whether an entry asked to close.
fn show_menu_area(
    context: &egui::Context,
    state: &mut GuiState,
    menu: &CanvasContextMenu,
    platform: UiPlatform,
) -> (egui::Rect, bool) {
    let mut close = false;
    let mut area = egui::Area::new("canvas_context_menu".into())
        .fixed_pos(egui::pos2(menu.screen_position.x, menu.screen_position.y))
        .order(glass::FLOATING_ORDER);
    if platform.touch {
        // A long press near an edge must not push the menu off screen or
        // behind the soft keyboard.
        area = area.constrain_to(touch::available_rect(context, platform));
    }
    let style = context.style_of(context.theme());
    let mut menu_rect = egui::Rect::NOTHING;
    glass::area_glass(
        context,
        egui::LayerId::new(glass::FLOATING_ORDER, egui::Id::new("canvas_context_menu")),
        GlassSurface::Menu,
        style.visuals.menu_corner_radius,
        || {
            let response = area.show(context, |ui| {
                close = show_menu_card(ui, state, menu, platform);
            });
            menu_rect = response.response.rect;
            Some(menu_rect)
        },
    );
    (menu_rect, close)
}

/// The menu card's frame and scrollable entries; reports whether to close.
fn show_menu_card(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    menu: &CanvasContextMenu,
    platform: UiPlatform,
) -> bool {
    let mut close = false;
    super::glass_popup_frame(ui).show(ui, |ui| {
        touch::scrollable_menu(ui, platform, |ui| {
            close = show_menu_entries(ui, state, menu, platform);
        });
    });
    close
}

/// One entry per menu action; the flag reports whether one asked to close.
fn show_menu_entries(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    menu: &CanvasContextMenu,
    platform: UiPlatform,
) -> bool {
    ui.strong(menu.target.to_string());
    let mut close = false;
    if !menu.alternatives.is_empty() {
        close |= show_alternatives(ui, state, menu, platform);
        ui.separator();
    }
    close |= show_properties_entry(ui, state, menu);
    close |= show_visibility_entry(ui, state, menu);
    close |= show_delete_entry(ui, state, menu);
    close
}

/// Submenu listing the other objects hit at the same canvas position.
fn show_alternatives(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    menu: &CanvasContextMenu,
    platform: UiPlatform,
) -> bool {
    let mut close = false;
    glass::menu_button(ui, &state.text("select-another"), |ui| {
        close = show_alternative_entries(ui, state, menu, platform);
    });
    close
}

/// Draws the alternative entries and reports whether one was picked.
fn show_alternative_entries(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    menu: &CanvasContextMenu,
    platform: UiPlatform,
) -> bool {
    let mut close = false;
    touch::scrollable_menu(ui, platform, |ui| {
        for label in &menu.alternatives {
            close |= show_alternative_entry(ui, state, label);
        }
    });
    close
}

fn show_alternative_entry(ui: &mut egui::Ui, state: &mut GuiState, label: &Label) -> bool {
    if !ui.button(label.to_string()).clicked() {
        return false;
    }
    state.select_only(label.clone());
    true
}

fn show_properties_entry(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    menu: &CanvasContextMenu,
) -> bool {
    if !ui.button(state.text("properties")).clicked() {
        return false;
    }
    state.select_only(menu.target.clone());
    state.set_info(state.text_args(
        "selected-edit-style",
        &[("target", menu.target.to_string())],
    ));
    true
}

fn show_visibility_entry(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    menu: &CanvasContextMenu,
) -> bool {
    let visible = state.project.is_visible(&menu.target);
    let action = if visible {
        state.text("hide")
    } else {
        state.text("show")
    };
    if !ui.button(format!("{action} {}", menu.target)).clicked() {
        return false;
    }
    state.toggle_visibility(&menu.target);
    true
}

fn show_delete_entry(ui: &mut egui::Ui, state: &mut GuiState, menu: &CanvasContextMenu) -> bool {
    if !ui
        .button(format!("{} {}", state.text("delete"), menu.target))
        .clicked()
    {
        return false;
    }
    if state.project_is_editable() {
        delete_object(state, &menu.target);
    } else {
        state.set_error(state.text("resolve-delete-draft"));
    }
    true
}

/// Removes the target and its dependents, syncing the draft on success.
fn delete_object(state: &mut GuiState, target: &Label) {
    let (message_type, message) = match state.remove_object(target.clone()) {
        Err(error) => (
            MessageType::Error,
            state.text_args("error-prefix", &[("error", error.to_string())]),
        ),
        Ok(()) => (
            MessageType::Info,
            state.text_args(
                "deleted-object-dependents",
                &[("target", target.to_string())],
            ),
        ),
    };
    state.set_message(message_type, message);
    if state.message_type != MessageType::Error {
        state.clear_selection();
    }
}
