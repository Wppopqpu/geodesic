//! Desktop application chrome: toolbar, panels, command bar, and canvas overlays.
//!
//! One egui pass draws every panel and then the canvas overlays.

mod algebra;
mod captions;
mod command_bar;
mod command_completion;
mod context_menu;
mod dialogs;
mod mark_tool;
mod recovery_prompt;
mod similarity_tool;
mod style_panel;
mod tabs;
mod tool_hud;
mod tool_icons;
mod toolbar;
mod touch;
mod view_controls;

#[cfg(test)]
pub(crate) use context_menu::context_menu_lost_focus;

#[cfg(test)]
mod tests;

use crate::autosave::RecoveryPrompt;
use crate::file_service::FileService;
use crate::presentation::apply_theme;
use crate::state::{GuiState, UiPlatform};
use bevy::ecs::error::Result;
use bevy::prelude::{Camera2d, Projection, Query, Res, ResMut, Transform, Window, With};
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, egui};

/// Root UI of the application viewport, in the background layer.
fn viewport_ui(context: &egui::Context) -> egui::Ui {
    egui::Ui::new(
        context.clone(),
        "viewport".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(context.viewport_rect()),
    )
}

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
    clippy::too_many_arguments,
    reason = "Bevy system resources are passed through ECS wrappers, and one chrome pass needs every shared surface."
)]
pub(crate) fn application_chrome(
    mut contexts: EguiContexts,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Transform, &Projection), With<Camera2d>>,
    math: Res<crate::math::MathTypesetting>,
    platform: Res<UiPlatform>,
    mut files: ResMut<FileService>,
    mut recovery: ResMut<RecoveryPrompt>,
    mut state: ResMut<GuiState>,
) -> Result {
    let context = contexts.ctx_mut()?;
    let system_theme = crate::presentation::system_theme(&windows);
    apply_theme(context, system_theme);
    // Touch sizing is applied after the theme so both live in the same pass,
    // and only on touch so desktop keeps egui's defaults.
    touch::apply_touch_style(context, *platform);
    let view = current_view(&windows, &camera, system_theme, &state);
    dialogs::show_regular_polygon_dialog(context, &mut state, *platform);
    mark_tool::show_mark_window(context, &mut state, *platform);
    similarity_tool::show_similarity_window(context, &mut state, *platform);
    tool_hud::show_tool_hud(context, &mut state, *platform);
    let mut viewport_ui = viewport_ui(context);
    let command_bar_tab_pressed = command_bar::handle_command_bar_shortcuts(context, &mut state);
    state.reconcile_lisp_draft(context.input(|input| input.time));
    show_document_chrome(
        &mut viewport_ui,
        &mut state,
        &mut files,
        &view,
        &math,
        *platform,
    );
    dialogs::show_attribution_window(context, &mut state.about_dialog, *platform);
    tabs::show_close_prompt(context, &mut state, &mut files, *platform);
    context_menu::show_context_menu(context, &mut state, *platform);
    recovery_prompt::show_recovery_prompt(
        context,
        &mut state,
        &mut recovery,
        &mut files,
        *platform,
    );
    algebra::show_algebra_panel(&mut viewport_ui, &mut state, &math, *platform);
    style_panel::show_style_panel(&mut viewport_ui, &mut state, *platform);
    command_bar::show_command_bar(
        &mut viewport_ui,
        &mut state,
        command_bar_tab_pressed,
        &math,
        *platform,
    );
    command_bar::show_message_bar(&mut viewport_ui, &mut state);
    show_canvas_overlays(
        &mut viewport_ui,
        &mut state,
        &math,
        &windows,
        &camera,
        *platform,
    );
    // Every panel has been drawn: hide the IME if no text input kept focus.
    crate::soft_keyboard::finish_text_input_pass(context, *platform);
    Ok(())
}

/// Draws the document tab strip and the toolbar above the canvas.
fn show_document_chrome(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    files: &mut FileService,
    view: &geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    tabs::show_tab_strip(ui, state, platform);
    toolbar::show_toolbar(ui, state, files, view, math, platform);
}

/// Draws the canvas overlays: axis labels, captions, and the view controls.
fn show_canvas_overlays(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    windows: &Query<&Window, With<PrimaryWindow>>,
    camera: &Query<(&Transform, &Projection), With<Camera2d>>,
    platform: UiPlatform,
) {
    let caption_color = crate::presentation::egui_color(geodesic_document::flandre::MATHROSE);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            crate::presentation::draw_axis_labels(
                ui.painter(),
                ui.max_rect(),
                windows,
                camera,
                math,
                state.project.canvas.axes,
            );
            captions::draw_captions(ui, state, math, windows, camera, caption_color);
            view_controls::show_view_overlay(ui, state, platform);
        });
}
