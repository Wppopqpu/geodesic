//! Desktop application chrome: toolbar, panels, command bar, and canvas overlays.
//!
//! One egui pass draws every panel and then the canvas overlays.

mod algebra;
mod captions;
mod command_bar;
mod command_completion;
mod context_menu;
mod dialogs;
pub(crate) mod etc_browser;
pub(crate) mod glass;
mod mark_tool;
mod polar_tool;
mod recovery_prompt;
mod similarity_tool;
mod style_panel;
pub(crate) mod tabs;
mod tool_hud;
mod tool_icons;
mod toolbar;
mod toolbar_scroll;
mod touch;
mod view_controls;

#[cfg(test)]
pub(crate) use context_menu::context_menu_lost_focus;

#[cfg(test)]
mod tests;

use crate::autosave::RecoveryPrompt;
use crate::file_service::FileService;
use crate::glass::GlassBackdrop;
use crate::presentation::apply_theme;
use crate::state::{GuiState, PaneSlot, UiPlatform};
use bevy::ecs::error::Result;
use bevy::prelude::{Assets, Query, Res, ResMut, Window, With};
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, egui};

/// Corner radius shared by every chrome card.
pub(super) const CARD_RADIUS: egui::CornerRadius = egui::CornerRadius::same(8);

/// Draws an input with the theme's dimmed text color for its placeholder.
fn dimmed_hint_input(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    ui.scope(|ui| {
        ui.visuals_mut().weak_text_color = None;
        ui.add(edit)
    })
    .inner
}

/// Floating card surface shared by the toolbar and the side panels.
///
/// The card carries its own fill, a subtle border and shadow, and rounded
/// corners; the owning panel adds the outer margin which insets it from the
/// window edge.
pub(super) fn card_frame(ui: &egui::Ui) -> egui::Frame {
    let visuals = ui.visuals();
    egui::Frame::new()
        .fill(visuals.panel_fill)
        .stroke(visuals.widgets.noninteractive.bg_stroke)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .shadow(egui::epaint::Shadow {
            offset: [0, 1],
            blur: 4,
            spread: 0,
            color: egui::Color32::from_black_alpha(24),
        })
}

/// Card frame whose fill is left to the frosted glass painted behind it.
pub(super) fn glass_card_frame(ui: &egui::Ui) -> egui::Frame {
    card_frame(ui).fill(egui::Color32::TRANSPARENT)
}

/// Window frame whose fill is left to the frosted glass painted behind it.
pub(super) fn glass_window_frame(context: &egui::Context) -> egui::Frame {
    egui::Frame::window(context.style_of(context.theme()).as_ref()).fill(egui::Color32::TRANSPARENT)
}

/// Menu or popup frame whose fill is left to the frosted glass behind it.
pub(super) fn glass_popup_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::popup(ui.style()).fill(egui::Color32::TRANSPARENT)
}

/// Shows one docked panel as a frosted card and returns its inner output.
///
/// The panel's frame owns the visible border; the glass is painted at the very
/// rectangle that frame will paint, so fill and stroke cannot drift apart.
pub(super) fn glass_panel<R>(
    ui: &mut egui::Ui,
    surface: glass::GlassSurface,
    frame: egui::Frame,
    panel: egui::Panel,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let inner_margin = frame.inner_margin;
    let stroke = frame.stroke.width;
    panel.frame(frame).show(ui, |ui| {
        // Fill the panel so the frame's rectangle is the whole card, not just
        // the space its widgets happened to use.
        ui.set_min_size(ui.available_size());
        // Reserve the backdrop slot before the widgets: the card must sit
        // behind its text, not tint it.
        let index = ui.painter().add(egui::Shape::Noop);
        let value = contents(ui);
        let rect = framed_rect(ui, inner_margin, stroke);
        let shapes = glass::surface_shapes(ui.ctx(), ui.visuals(), rect, CARD_RADIUS, surface);
        ui.painter().set(index, egui::Shape::Vec(shapes));
        value
    })
}

/// Rectangle an enclosing [`egui::Frame`] paints around the content it holds.
pub(super) fn framed_rect(
    ui: &egui::Ui,
    inner_margin: egui::Margin,
    stroke_width: f32,
) -> egui::Rect {
    ui.min_rect() + inner_margin + egui::epaint::MarginF32::from(stroke_width)
}

/// Keeps a side panel's persisted width in step with its measured outer rect.
pub(super) fn sync_panel_width(width: &mut f32, measured: f32) {
    if (*width - measured).abs() > f32::EPSILON {
        *width = measured;
    }
}

/// Outer margin which insets a floating card from the window edge.
pub(super) fn card_margin() -> egui::Margin {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "The card margin is a small whole number of points."
    )]
    egui::Margin::same(crate::state::SIDE_PANEL_MARGIN as i8)
}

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

/// Supplies the active pane as the base for the content-framed export.
/// Falls back to the default while the window is unavailable.
fn current_view(
    windows: &Query<&Window, With<PrimaryWindow>>,
    system_theme: Option<bevy::window::WindowTheme>,
    state: &GuiState,
) -> crate::geodesic_presentation::ViewSpec {
    let Ok(_window) = windows.single() else {
        return crate::geodesic_presentation::ViewSpec::default();
    };
    current_pane_view(state, system_theme)
}

fn current_pane_view(
    state: &GuiState,
    system_theme: Option<bevy::window::WindowTheme>,
) -> crate::geodesic_presentation::ViewSpec {
    let pane = state.pane(state.active_slot());
    crate::presentation::canvas_view(
        pane.rect.size(),
        pane.view.translation,
        pane.view.scale,
        system_theme,
        state.project.canvas,
    )
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "Bevy system resources are passed through ECS wrappers, and one chrome pass needs every shared surface."
)]
pub(crate) fn application_chrome(
    mut contexts: EguiContexts,
    windows: Query<&Window, With<PrimaryWindow>>,
    math: Res<crate::math::MathTypesetting>,
    platform: Res<UiPlatform>,
    glass: Res<GlassBackdrop>,
    etc_archive: Res<etc_browser::EtcArchiveAssets>,
    etc_assets: Res<Assets<etc_browser::EtcArchiveAsset>>,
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
    let view = current_view(&windows, system_theme, &state);
    let etc_asset = etc_assets.get(&etc_archive.handle);
    show_chrome_dialogs(context, &mut state, *platform);
    let mut viewport_ui = viewport_ui(context);
    paint_canvas_backdrop(context, &viewport_ui, &glass);
    show_canvas_captions(&viewport_ui, &state, &math, &windows, *platform);
    command_bar::reset_bottom_ui_height(&mut state);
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
    etc_browser::show(context, &mut state, *platform, etc_asset);
    dialogs::show_attribution_window(context, &mut state, *platform);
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
    if let Some((format, target)) = state.export_request.take() {
        crate::file_service::export_document(&mut state, &mut files, &view, format, target);
    }
    command_bar::show_message_bar(&mut viewport_ui, &mut state);
    show_canvas_overlays(&mut viewport_ui, &mut state, &math, &windows, *platform);
    // Every panel has been drawn: hide the IME if no text input kept focus.
    crate::soft_keyboard::finish_text_input_pass(context, *platform);
    Ok(())
}

fn show_chrome_dialogs(context: &egui::Context, state: &mut GuiState, platform: UiPlatform) {
    dialogs::show_regular_polygon_dialog(context, state, platform);
    mark_tool::show_mark_window(context, state, platform);
    polar_tool::show_polar_window(context, state, platform);
    similarity_tool::show_similarity_window(context, state, platform);
    tool_hud::show_tool_hud(context, state, platform);
}

/// Publishes the backdrop textures and paints the sharp canvas under the chrome.
fn paint_canvas_backdrop(context: &egui::Context, ui: &egui::Ui, backdrop: &GlassBackdrop) {
    glass::publish(
        context,
        glass::GlassTextures {
            canvas: Some(backdrop.canvas_texture()),
            backdrop: Some(backdrop.blurred_texture()),
        },
    );
    glass::paint_canvas(ui.painter(), context.viewport_rect());
}

/// Draws the document tab strip and the toolbar above the canvas.
fn show_document_chrome(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    files: &mut FileService,
    view: &crate::geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    tabs::show_tab_strip(ui, state, platform);
    toolbar::show_toolbar(ui, state, files, view, math, platform);
}

/// Draws every visible pane's captions in the canvas layer, under the chrome.
///
/// Captions belong to the canvas: drawing them before the frosted panels keeps
/// them from floating over the UI, and the pane clip stops them at its edge.
fn show_canvas_captions(
    ui: &egui::Ui,
    state: &GuiState,
    math: &crate::math::MathTypesetting,
    windows: &Query<&Window, With<PrimaryWindow>>,
    platform: UiPlatform,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let rects = crate::canvas::pane_rects(window, state, platform);
    let caption_color =
        crate::presentation::egui_color(crate::geodesic_document::flandre::MATHROSE);
    for slot in PaneSlot::ALL {
        if slot == PaneSlot::Right && !state.right_pane_visible() {
            continue;
        }
        let Some(rect) = rects[slot.index()] else {
            continue;
        };
        let pane_rect = egui::Rect::from_min_max(
            egui::pos2(rect.min.x, rect.min.y),
            egui::pos2(rect.max.x, rect.max.y),
        );
        let view = state.pane(slot).view;
        if let Some(document) = state.workspace.document(state.pane(slot).document) {
            captions::draw_captions(ui, document, view, pane_rect, math, caption_color);
        }
    }
}

/// Draws the canvas overlays for every visible pane: axis labels,
/// the view controls, and the active-pane indication.
fn show_canvas_overlays(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    windows: &Query<&Window, With<PrimaryWindow>>,
    platform: UiPlatform,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let rects = crate::canvas::pane_rects(window, state, platform);
    let system_theme = crate::presentation::system_theme(windows);
    let palette = crate::presentation::canvas_palette(system_theme);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            for slot in PaneSlot::ALL {
                if slot == PaneSlot::Right && !state.right_pane_visible() {
                    continue;
                }
                let Some(rect) = rects[slot.index()] else {
                    continue;
                };
                let pane_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.min.x, rect.min.y),
                    egui::pos2(rect.max.x, rect.max.y),
                );
                let view = state.pane(slot).view;
                if let Some(document) = state.workspace.document(state.pane(slot).document) {
                    crate::presentation::draw_axis_labels(
                        ui.painter(),
                        pane_rect,
                        view,
                        palette,
                        math,
                        document.project.canvas.axes,
                    );
                }
                view_controls::show_view_overlay(ui, state, platform, pane_rect, slot);
            }
            if state.right_pane_visible() {
                paint_active_pane(ui, state, &rects);
            }
        });
}

/// Outlines the active pane so the pane driving the chrome is visible.
fn paint_active_pane(ui: &egui::Ui, state: &GuiState, rects: &[Option<bevy::math::Rect>; 2]) {
    let Some(rect) = rects[state.active_slot().index()] else {
        return;
    };
    let rect = egui::Rect::from_min_max(
        egui::pos2(rect.min.x, rect.min.y),
        egui::pos2(rect.max.x, rect.max.y),
    );
    ui.painter().rect_stroke(
        rect.shrink(1.5),
        0.0,
        egui::Stroke::new(
            3.0,
            crate::presentation::egui_color(crate::geodesic_document::flandre::EMPHASIS),
        ),
        egui::StrokeKind::Inside,
    );
}
