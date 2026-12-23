use bevy_egui::egui;

use crate::state::GuiState;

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

pub(super) fn show_context_menu(context: &egui::Context, state: &mut GuiState) {
    if state.context_menu.is_some()
        && context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        state.context_menu = None;
    }
    if let Some(menu) = state.context_menu.clone() {
        let mut close = false;
        let response = egui::Area::new("canvas_context_menu".into())
            .fixed_pos(egui::pos2(menu.screen_position.x, menu.screen_position.y))
            .order(egui::Order::Foreground)
            .show(context, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.strong(menu.target.to_string());
                    if !menu.alternatives.is_empty() {
                        ui.menu_button("Select Another", |ui| {
                            for label in &menu.alternatives {
                                if ui.button(label.to_string()).clicked() {
                                    state.select_only(label.clone());
                                    close = true;
                                }
                            }
                        });
                        ui.separator();
                    }
                    if ui.button("Properties").clicked() {
                        state.select_only(menu.target.clone());
                        state.message = format!(
                            "selected {}; edit its style in the Style panel",
                            menu.target,
                        );
                        close = true;
                    }
                    let visible = state.project.is_visible(&menu.target);
                    if ui
                        .button(format!(
                            "{} {}",
                            if visible { "Hide" } else { "Show" },
                            menu.target,
                        ))
                        .clicked()
                    {
                        state.toggle_visibility(&menu.target);
                        close = true;
                    }
                    if ui.button(format!("Delete {}", menu.target)).clicked() {
                        if state.project_is_editable() {
                            state.message = geodesic_document::apply_command(
                                &mut state.project,
                                geodesic_core::GeoCommand::Remove {
                                    label: menu.target.clone(),
                                },
                            )
                            .map_or_else(
                                |error| format!("error: {error}"),
                                |()| format!("deleted {} and dependents", menu.target),
                            );
                            if !state.message.starts_with("error:") {
                                state.clear_selection();
                                state.sync_lisp_draft();
                            }
                        } else {
                            "resolve or discard the Lisp draft before deleting objects"
                                .clone_into(&mut state.message);
                        }
                        close = true;
                    }
                });
            });
        let lost_focus = context.input(|input| {
            context_menu_lost_focus(
                response.response.rect,
                context_menu_pointer_press_origin(input),
                input.is_scrolling(),
            )
        });
        if close || lost_focus {
            state.context_menu = None;
        }
    }
}
