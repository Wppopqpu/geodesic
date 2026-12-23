//! Desktop application chrome: toolbar, panels, command bar, and canvas overlays.
//!
//! One egui pass draws every panel and then the canvas overlays.

mod algebra;
mod captions;
mod command_bar;
mod context_menu;
mod dialogs;
mod mark_tool;
mod similarity_tool;
mod style_panel;
mod tool_hud;
mod tool_icons;
mod toolbar;
mod view_controls;

#[cfg(test)]
pub(crate) use context_menu::context_menu_lost_focus;

#[cfg(test)]
mod tests;

use crate::file_service::FileService;
use crate::presentation::apply_theme;
use crate::state::{GuiState, UiPlatform};
use bevy::ecs::error::Result;
use bevy::prelude::{Camera2d, Projection, Query, Res, ResMut, Transform, Window, With};
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, egui};

/// Mirrors the live camera and canvas palette into an SVG export view.
///
/// Falls back to the default view while the window or camera is unavailable,
/// for example during the first frames of startup.
fn current_view(
    windows: &Query<&Window, With<PrimaryWindow>>,
    camera: &Query<(&Transform, &Projection), With<Camera2d>>,
    system_theme: Option<bevy::window::WindowTheme>,
    state: &GuiState,
) -> geodesic_presentation::ViewSpec {
    match (windows.single(), camera.single()) {
        (Ok(window), Ok((transform, Projection::Orthographic(projection)))) => {
            crate::presentation::canvas_view(
                window,
                transform.translation,
                projection.scale,
                system_theme,
                state.project.canvas,
            )
        }
        _ => geodesic_presentation::ViewSpec::default(),
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system resources are passed through ECS wrappers."
)]
pub(crate) fn application_chrome(
    mut contexts: EguiContexts,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Transform, &Projection), With<Camera2d>>,
    math: Res<crate::math::MathTypesetting>,
    platform: Res<UiPlatform>,
    mut files: ResMut<FileService>,
    mut state: ResMut<GuiState>,
) -> Result {
    let context = contexts.ctx_mut()?;
    let system_theme = crate::presentation::system_theme(&windows);
    apply_theme(context, system_theme);
    let view = current_view(&windows, &camera, system_theme, &state);
    dialogs::show_regular_polygon_dialog(context, &mut state);
    mark_tool::show_mark_window(context, &mut state);
    similarity_tool::show_similarity_window(context, &mut state);
    tool_hud::show_tool_hud(context, &mut state, *platform);
    let mut viewport_ui = egui::Ui::new(
        context.clone(),
        "viewport".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(context.viewport_rect()),
    );
    let command_bar_tab_pressed = command_bar::handle_command_bar_shortcuts(context, &mut state);
    state.reconcile_lisp_draft(context.input(|input| input.time));
    toolbar::show_toolbar(&mut viewport_ui, &mut state, &mut files, &view, &math);
    dialogs::show_attribution_window(context, &mut state.about_dialog);
    context_menu::show_context_menu(context, &mut state);
    algebra::show_algebra_panel(&mut viewport_ui, &mut state, &math);
    style_panel::show_style_panel(&mut viewport_ui, &mut state);
    command_bar::show_command_bar(
        &mut viewport_ui,
        &mut state,
        command_bar_tab_pressed,
        &math,
        *platform,
    );
    command_bar::show_message_bar(&mut viewport_ui, &mut state);
    let caption_color = crate::presentation::egui_color(geodesic_document::flandre::MATHROSE);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(&mut viewport_ui, |ui| {
            crate::presentation::draw_axis_labels(
                ui.painter(),
                ui.max_rect(),
                &windows,
                &camera,
                &math,
                state.project.canvas.axes,
            );
            captions::draw_captions(ui, &state, &math, &windows, &camera, caption_color);
            view_controls::show_view_overlay(ui, &mut state);
        });
    Ok(())
}
