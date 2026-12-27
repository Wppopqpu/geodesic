use super::glass::{self, GlassSurface};
use super::tool_icons::IconPainter;
use super::touch;
use crate::file_service::{FileService, FileTarget, export_document, save_all, save_document};
use crate::state::{AboutDialog, ActiveTool, GuiState, UiPlatform};
use bevy_egui::egui;

pub(super) const TOOL_STACKS: [&[ActiveTool]; 10] = [
    &[ActiveTool::Move],
    &[ActiveTool::Visibility],
    &[ActiveTool::FilledPolygon, ActiveTool::RegularPolygon],
    &[ActiveTool::PolygonArea],
    &[
        ActiveTool::Point,
        ActiveTool::PointOnLocus,
        ActiveTool::Intersection,
        ActiveTool::Midpoint,
        ActiveTool::PerpendicularFoot,
        ActiveTool::EtcCenter,
        ActiveTool::Mark,
    ],
    &[
        ActiveTool::Line,
        ActiveTool::Segment,
        ActiveTool::Ray,
        ActiveTool::Vector,
    ],
    &[
        ActiveTool::Parallel,
        ActiveTool::Perpendicular,
        ActiveTool::PerpendicularBisector,
        ActiveTool::AngleBisector,
        ActiveTool::Tangent,
    ],
    &[ActiveTool::Polar],
    &[
        ActiveTool::CircleCenterPoint,
        ActiveTool::CircleDiameter,
        ActiveTool::CircleThreePoints,
        ActiveTool::ConicFivePoints,
        ActiveTool::Ellipse,
        ActiveTool::Hyperbola,
        ActiveTool::Parabola,
        ActiveTool::CircularArc,
        ActiveTool::CircularSector,
        ActiveTool::Semicircle,
    ],
    &[
        ActiveTool::ReflectLine,
        ActiveTool::ReflectPoint,
        ActiveTool::Rotate,
        ActiveTool::Translate,
        ActiveTool::Dilate,
    ],
];
const TOOLBAR_SCROLL_STEP: f32 = 180.0;
const TOOLBAR_SCROLL_BUTTON_WIDTH: f32 = 28.0;
/// Height of the construction-tool row inside the two-row toolbar.
const TOOL_ROW_HEIGHT: f32 = 32.0;

/// Height of the construction-tool row for the platform.
fn tool_row_height(platform: UiPlatform) -> f32 {
    if platform.touch {
        touch::icon_button_size(platform)
    } else {
        TOOL_ROW_HEIGHT
    }
}

/// Width reserved for one toolbar scroll arrow.
fn scroll_button_width(platform: UiPlatform) -> f32 {
    if platform.touch {
        touch::icon_button_size(platform)
    } else {
        TOOLBAR_SCROLL_BUTTON_WIDTH
    }
}

/// Whether a canvas context menu must close because it no longer owns input.
pub(super) fn toolbar_scroll_limit(content_width: f32, viewport_width: f32) -> f32 {
    (content_width - viewport_width).max(0.0)
}

pub(super) fn shifted_toolbar_offset(offset: f32, delta: f32, limit: f32) -> f32 {
    (offset + delta).clamp(0.0, limit)
}

fn toolbar_tool_button(
    ui: &mut egui::Ui,
    icons: &mut IconPainter,
    tool: ActiveTool,
    selected: bool,
    platform: UiPlatform,
) -> egui::Response {
    let size = touch::icon_button_size(platform);
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    let fill = if selected {
        ui.visuals().selection.bg_fill
    } else {
        visuals.bg_fill
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    icons.draw(
        ui.painter(),
        rect.shrink(2.0),
        tool,
        visuals.fg_stroke.color,
    );
    response
}

fn toolbar_menu_entry(
    ui: &mut egui::Ui,
    icons: &mut IconPainter,
    tool: ActiveTool,
    selected: bool,
    platform: UiPlatform,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(touch::tool_menu_entry_size(platform), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    if selected || response.hovered() {
        ui.painter().rect_filled(rect, 3.0, visuals.bg_fill);
    }
    let (icon_size, text_left, text_size) = touch::tool_menu_entry_metrics(platform);
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + icon_size / 2.0 + 2.0, rect.center().y),
        egui::Vec2::splat(icon_size),
    );
    icons.draw(ui.painter(), icon_rect, tool, visuals.fg_stroke.color);
    ui.painter().text(
        egui::pos2(rect.left() + text_left, rect.center().y),
        egui::Align2::LEFT_CENTER,
        tool.name(),
        egui::FontId::proportional(text_size),
        visuals.fg_stroke.color,
    );
    response
}

fn toolbar_symbol_button(
    ui: &mut egui::Ui,
    symbol: ToolbarSymbol,
    platform: UiPlatform,
) -> egui::Response {
    let size = touch::icon_button_size(platform);
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    ui.painter().rect_filled(rect, 4.0, visuals.bg_fill);
    let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
    // The glyph geometry was drawn for a 24-point button; scale it with the
    // touch target so the icon keeps its proportions.
    let scale = size / 24.0;
    match symbol {
        ToolbarSymbol::ChevronDown => {
            let center = rect.center();
            ui.painter().line_segment(
                [
                    center + egui::vec2(-4.0, -2.0) * scale,
                    center + egui::vec2(0.0, 2.0) * scale,
                ],
                stroke,
            );
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, 2.0) * scale,
                    center + egui::vec2(4.0, -2.0) * scale,
                ],
                stroke,
            );
        }
        ToolbarSymbol::Info => {
            let center = rect.center();
            ui.painter().circle_stroke(center, 7.0 * scale, stroke);
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, -1.0) * scale,
                    center + egui::vec2(0.0, 4.0) * scale,
                ],
                stroke,
            );
            ui.painter().circle_filled(
                center + egui::vec2(0.0, -4.0) * scale,
                1.0 * scale,
                visuals.fg_stroke.color,
            );
        }
    }
    response
}

#[derive(Clone, Copy)]
enum ToolbarSymbol {
    ChevronDown,
    Info,
}

/// Tool name, what it does, and the Ex commands that cover it.
fn tool_hover_text(tool: ActiveTool) -> String {
    let commands = crate::command::commands_for_tool(tool);
    if commands.is_empty() {
        format!("{}\n{}", tool.name(), tool.documentation())
    } else {
        format!(
            "{}\n{}\n:{}",
            tool.name(),
            tool.documentation(),
            commands.join("  :"),
        )
    }
}

fn tool_stack(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    icons: &mut IconPainter,
    tools: &[ActiveTool],
    platform: UiPlatform,
) {
    let active = tools
        .iter()
        .copied()
        .find(|tool| *tool == state.active_tool)
        .unwrap_or(tools[0]);
    if toolbar_tool_button(ui, icons, active, state.active_tool == active, platform)
        .on_hover_text(tool_hover_text(active))
        .clicked()
    {
        state.select_tool(active);
    }
    if tools.len() > 1 {
        tool_stack_menu(ui, state, icons, tools, platform);
    }
}

/// Dropdown listing every tool of one stack.
fn tool_stack_menu(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    icons: &mut IconPainter,
    tools: &[ActiveTool],
    platform: UiPlatform,
) {
    let menu = toolbar_symbol_button(ui, ToolbarSymbol::ChevronDown, platform);
    glass::popup_menu(ui, egui::Popup::menu(&menu), GlassSurface::Menu, |ui| {
        show_tool_stack_entries(ui, state, icons, tools, platform);
    });
}

/// Lists one stack's tools in a menu that scrolls when it is too tall.
fn show_tool_stack_entries(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    icons: &mut IconPainter,
    tools: &[ActiveTool],
    platform: UiPlatform,
) {
    touch::scrollable_menu(ui, platform, |ui| {
        for &tool in tools {
            activate_tool_entry(ui, state, icons, tool, platform);
        }
    });
}

fn activate_tool_entry(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    icons: &mut IconPainter,
    tool: ActiveTool,
    platform: UiPlatform,
) {
    if toolbar_menu_entry(ui, icons, tool, state.active_tool == tool, platform).clicked() {
        state.select_tool(tool);
        ui.close();
    }
}

fn tool_contents(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let mut icons = IconPainter::default();
    for tools in TOOL_STACKS {
        tool_stack(ui, state, &mut icons, tools, platform);
        ui.separator();
    }
    if toolbar_symbol_button(ui, ToolbarSymbol::Info, platform)
        .on_hover_text("About Geodesic")
        .clicked()
    {
        state.about_dialog = Some(AboutDialog);
    }
}

fn file_menu(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    files: &mut FileService,
    view: &crate::geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    clear_export_preview_on_release(ui, state, platform);
    glass::menu_button(ui, "File", |ui| {
        touch::scrollable_menu(ui, platform, |ui| {
            let idle = !files.is_busy();
            if new_entry(ui).clicked() {
                state.workspace.new_untitled();
                ui.close();
            }
            if open_entry(ui, idle) {
                start_file_request(files.request_open(), state);
                ui.close();
            }
            if save_entry(ui, state, idle, false) {
                save_from_menu(state, files, false);
                ui.close();
            }
            if save_entry(ui, state, idle, true) {
                save_from_menu(state, files, true);
                ui.close();
            }
            if save_all_entry(ui, state, idle) {
                save_all(state, files);
                ui.close();
            }
            ui.separator();
            export_entry_for_format(
                ui,
                state,
                files,
                view,
                math,
                platform,
                crate::ExportFormat::Svg,
            );
            export_entry_for_format(
                ui,
                state,
                files,
                view,
                math,
                platform,
                crate::ExportFormat::Png,
            );
        });
    });
}

/// Clears a touch preview even when the popup closes before its entries render.
fn clear_export_preview_on_release(ui: &egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    if !platform.touch || !ui.input(|input| input.pointer.any_down()) {
        state.export_preview = None;
    }
}

/// Opens a fresh untitled document.
fn new_entry(ui: &mut egui::Ui) -> egui::Response {
    ui.add(egui::Button::new("New"))
}

/// Saves every dirty document in tab order.
fn save_all_entry(ui: &mut egui::Ui, state: &GuiState, idle: bool) -> bool {
    ui.add_enabled(
        idle && state.workspace.has_dirty(),
        egui::Button::new("Save all"),
    )
    .clicked()
}

fn open_entry(ui: &mut egui::Ui, idle: bool) -> bool {
    ui.add_enabled(idle, egui::Button::new("Open…")).clicked()
}

fn save_entry(ui: &mut egui::Ui, state: &GuiState, idle: bool, choose_path: bool) -> bool {
    let title = if choose_path { "Save as…" } else { "Save" };
    ui.add_enabled(
        idle && state.project_is_editable(),
        egui::Button::new(title),
    )
    .clicked()
}

/// One export entry with a shared SVG-geometry thumbnail preview.
///
/// PNG deliberately uses the same preview painter as SVG. The preview is a
/// view of the export geometry, not a second PNG encoding, so the menu stays
/// responsive while still showing the exact framing used by both exports.
fn export_entry_for_format(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    files: &mut FileService,
    view: &crate::geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
    format: crate::ExportFormat,
) -> egui::Response {
    let enabled = !files.is_busy() && state.project_is_editable();
    let export = ui.add_enabled(enabled, egui::Button::new(export_label(format)));
    if export.clicked() {
        export_document(state, files, view, format, FileTarget::New);
        ui.close();
    }
    let visible = if platform.touch {
        touch_export_preview_visible(ui, state, format, &export, enabled)
    } else {
        export_preview_visible(platform, enabled && export.hovered())
    };
    if visible {
        show_export_preview(ui, state, view, export.rect, math, platform, format);
    }
    export
}

fn export_label(format: crate::ExportFormat) -> &'static str {
    match format {
        crate::ExportFormat::Svg => "Export SVG…",
        crate::ExportFormat::Png => "Export PNG…",
    }
}

/// Whether a desktop export preview should be shown.
///
/// Touch is intentionally excluded from this helper. A simulated touch pointer
/// can report hover, but that is not evidence of a real held finger.
fn export_preview_visible(platform: UiPlatform, hovered: bool) -> bool {
    if platform.touch { false } else { hovered }
}

/// Latches a touch preview at the entry where the finger pressed.
///
/// `Response::is_pointer_button_down_on` remains true for a drag that leaves
/// the widget in egui, but menu scrolling and popup boundaries can still cause
/// the entry to be rebuilt without that flag. The GUI state therefore remembers
/// the originating format until the global pointer is released.
fn touch_export_preview_visible(
    ui: &egui::Ui,
    state: &mut GuiState,
    format: crate::ExportFormat,
    response: &egui::Response,
    enabled: bool,
) -> bool {
    if !enabled {
        if state.export_preview == Some(format) {
            state.export_preview = None;
        }
        return false;
    }
    if state.export_preview.is_none() && response.is_pointer_button_down_on() {
        state.export_preview = Some(format);
    }
    if !ui.input(|input| input.pointer.any_down()) {
        state.export_preview = None;
        return false;
    }
    state.export_preview == Some(format)
}

/// Undo and redo, kept in the menu row above the tools.
fn edit_menu(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    glass::menu_button(ui, "Edit", |ui| {
        touch::scrollable_menu(ui, platform, |ui| {
            if ui
                .add_enabled(state.can_undo(), egui::Button::new("Undo"))
                .clicked()
            {
                state.undo_last();
                ui.close();
            }
            if ui
                .add_enabled(state.can_redo(), egui::Button::new("Redo"))
                .clicked()
            {
                state.redo_last();
                ui.close();
            }
        });
    });
}

/// Canvas display toggles, kept in the menu row above the tools.
fn view_menu(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    glass::menu_button(ui, "View", |ui| {
        touch::scrollable_menu(ui, platform, |ui| {
            let mut split = state.right_pane_visible();
            if ui
                .add_sized(
                    egui::vec2(ui.available_width().max(120.0), toggle_height(ui, platform)),
                    egui::Checkbox::new(&mut split, "Show second pane"),
                )
                .changed()
            {
                state.set_right_pane_visible(split);
            }
            ui.separator();
            let mut canvas = state.project.canvas;
            let editable = state.project_is_editable();
            let grid = ui.add_enabled(editable, egui::Checkbox::new(&mut canvas.grid, "Show grid"));
            let axes = ui.add_enabled(editable, egui::Checkbox::new(&mut canvas.axes, "Show axes"));
            if grid.changed() || axes.changed() {
                state.set_canvas(canvas);
            }
        });
    });
}

/// Height of a menu checkbox row, with a full finger target on touch.
fn toggle_height(ui: &egui::Ui, platform: UiPlatform) -> f32 {
    if platform.touch {
        touch::icon_button_size(platform)
    } else {
        ui.spacing().interact_size.y
    }
}

/// Shows the shared export viewport next to an export entry.
fn show_export_preview(
    ui: &egui::Ui,
    state: &GuiState,
    view: &crate::geodesic_presentation::ViewSpec,
    anchor: egui::Rect,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
    format: crate::ExportFormat,
) {
    let style = ui.ctx().style_of(ui.ctx().theme());
    let available = touch::available_rect(ui.ctx(), platform);
    // Keep the card in the visible viewport, including above the touch IME.
    // The area is non-interactive so it never steals the held menu gesture.
    let card_size = egui::vec2(252.0, 270.0);
    let right = anchor.right() + 8.0;
    let left = anchor.left() - card_size.x - 8.0;
    let x = if right + card_size.x <= available.right() {
        right
    } else {
        left.max(available.left())
    }
    .min((available.right() - card_size.x).max(available.left()));
    let y = anchor.top().clamp(
        available.top(),
        (available.bottom() - card_size.y).max(available.top()),
    );
    let title = match format {
        crate::ExportFormat::Svg => "SVG viewport",
        crate::ExportFormat::Png => "PNG viewport",
    };
    glass::area_glass(
        ui.ctx(),
        egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("svg_export_preview")),
        GlassSurface::Popup,
        style.visuals.menu_corner_radius,
        || {
            Some(
                egui::Area::new("svg_export_preview".into())
                    .order(egui::Order::Tooltip)
                    .fixed_pos(egui::pos2(x, y))
                    .interactable(false)
                    .constrain_to(available)
                    .show(ui.ctx(), |ui| {
                        super::glass_popup_frame(ui).show(ui, |ui| {
                            ui.label(title);
                            crate::canvas::paint_svg_preview(
                                ui,
                                state,
                                view,
                                egui::vec2(220.0, 220.0),
                                math,
                            );
                        });
                    })
                    .response
                    .rect,
            )
        },
    );
}

fn save_from_menu(state: &mut GuiState, files: &mut FileService, force_choose_path: bool) {
    let document = state.workspace.active_id();
    save_document(state, files, document, force_choose_path);
}

/// Starts a request, keeping the reason visible when another picker is open.
fn start_file_request(requested: bool, state: &mut GuiState) {
    if !requested {
        "a file dialog is already open".clone_into(&mut state.message);
    }
}

pub(super) fn show_toolbar(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    files: &mut FileService,
    view: &crate::geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    let frame = super::glass_card_frame(ui)
        .inner_margin(egui::Margin::symmetric(8, 0))
        .outer_margin(egui::Margin {
            left: super::card_margin().left,
            right: super::card_margin().right,
            top: 4,
            bottom: 0,
        });
    super::glass_panel(
        ui,
        GlassSurface::Toolbar,
        frame,
        egui::Panel::top("toolbar")
            .show_separator_line(false)
            .exact_size(platform.toolbar_height()),
        |ui| {
            // The menu row owns the full width so File and View read as one
            // group, while the construction tools scroll on their own row.
            ui.horizontal(|ui| {
                file_menu(ui, state, files, view, math, platform);
                edit_menu(ui, state, platform);
                view_menu(ui, state, platform);
            });
            tool_row(ui, state, platform);
        },
    );
}

/// One tool-row scroll pass: viewport, scroll limit, and full content width.
struct ToolScrollLayout {
    inner_rect: egui::Rect,
    scroll_limit: f32,
    content_width: f32,
}

fn tool_row(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let context = ui.ctx().clone();
    if state.toolbar_overflows {
        ui.horizontal(|ui| {
            scroll_left_button(ui, state, platform);
            let layout = tool_scroll(ui, state, platform, false);
            sync_toolbar_overflow(state, layout.scroll_limit);
            scroll_right_button(ui, state, layout.scroll_limit, platform);
            handle_toolbar_wheel(&context, state, layout.inner_rect, layout.scroll_limit);
        });
    } else {
        // The row fits: let the scroll area shrink to its content and center it.
        // A content wider than the card switches to the scrolling row next frame.
        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            let available = ui.available_width();
            let layout = tool_scroll(ui, state, platform, true);
            let overflows = layout.content_width > available + 0.5;
            state.toolbar_overflows = overflows;
            if overflows {
                state.toolbar_scroll_offset = 0.0;
            } else {
                state.toolbar_scroll_offset = state.toolbar_scroll_offset.min(layout.scroll_limit);
            }
        });
    }
}

/// Scrollable construction-tool row.
fn tool_scroll(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    platform: UiPlatform,
    centered: bool,
) -> ToolScrollLayout {
    let right_button_width = if !centered && state.toolbar_overflows {
        scroll_button_width(platform)
    } else {
        0.0
    };
    let scroll_width = (ui.available_width() - right_button_width).max(0.0);
    let output = egui::ScrollArea::horizontal()
        .id_salt("toolbar_scroll")
        .auto_shrink([centered, false])
        .vscroll(false)
        .max_width(scroll_width)
        .max_height(tool_row_height(platform))
        .horizontal_scroll_offset(state.toolbar_scroll_offset)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .scroll_source(egui::scroll_area::ScrollSource {
            mouse_wheel: false,
            ..Default::default()
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                tool_contents(ui, state, platform);
            });
        });
    ToolScrollLayout {
        inner_rect: output.inner_rect,
        scroll_limit: toolbar_scroll_limit(output.content_size.x, output.inner_rect.width()),
        content_width: output.content_size.x,
    }
}

/// Records whether the tools overflow and keeps the offset inside the content.
fn sync_toolbar_overflow(state: &mut GuiState, scroll_limit: f32) {
    let overflows = scroll_limit > 0.0;
    if state.toolbar_overflows != overflows {
        state.toolbar_overflows = overflows;
    }
    state.toolbar_scroll_offset = state.toolbar_scroll_offset.min(scroll_limit);
}

fn scroll_left_button(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    if !state.toolbar_overflows
        || !scroll_button(ui, state.toolbar_scroll_offset > 0.0, "◀", platform)
    {
        return;
    }
    state.toolbar_scroll_offset = shifted_toolbar_offset(
        state.toolbar_scroll_offset,
        -TOOLBAR_SCROLL_STEP,
        f32::INFINITY,
    );
}

fn scroll_right_button(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    scroll_limit: f32,
    platform: UiPlatform,
) {
    if !state.toolbar_overflows
        || !scroll_button(
            ui,
            state.toolbar_scroll_offset < scroll_limit,
            "▶",
            platform,
        )
    {
        return;
    }
    state.toolbar_scroll_offset = shifted_toolbar_offset(
        state.toolbar_scroll_offset,
        TOOLBAR_SCROLL_STEP,
        scroll_limit,
    );
}

/// One arrow button, enlarged to a finger target on touch.
fn scroll_button(ui: &mut egui::Ui, enabled: bool, label: &str, platform: UiPlatform) -> bool {
    let mut button = egui::Button::new(label);
    if platform.touch {
        let size = touch::icon_button_size(platform);
        button = button.min_size(egui::vec2(size, size));
    }
    ui.add_enabled(enabled, button).clicked()
}

/// Turns a wheel gesture over the tool row into horizontal scrolling.
fn handle_toolbar_wheel(
    context: &egui::Context,
    state: &mut GuiState,
    inner_rect: egui::Rect,
    scroll_limit: f32,
) {
    let pointer_inside = context
        .pointer_latest_pos()
        .is_some_and(|position| inner_rect.contains(position));
    if !pointer_inside {
        return;
    }
    let wheel_delta = context.input(|input| input.smooth_scroll_delta);
    if wheel_delta == egui::Vec2::ZERO || scroll_limit <= 0.0 {
        return;
    }
    state.toolbar_scroll_offset = shifted_toolbar_offset(
        state.toolbar_scroll_offset,
        -(wheel_delta.x + wheel_delta.y),
        scroll_limit,
    );
    context.input_mut(|input| input.smooth_scroll_delta = egui::Vec2::ZERO);
}

#[cfg(test)]
mod tests {
    use super::{export_preview_visible, tool_hover_text};
    use crate::file_service::{FileBackend, FileOutcome, FileRequest, FileService, FileTarget};
    use crate::geodesic_core::Label;
    use crate::state::{ActiveTool, GuiState, UiPlatform};
    use bevy_egui::egui;
    use std::sync::{Arc, Mutex};

    struct Capture(Arc<Mutex<Vec<FileRequest>>>);

    impl FileBackend for Capture {
        fn start(&self, request: FileRequest) {
            self.0.lock().expect("requests").push(request);
        }

        fn poll(&self) -> Option<FileOutcome> {
            None
        }
    }

    fn export_entry_frame(
        context: &egui::Context,
        state: &mut GuiState,
        files: &mut FileService,
        platform: UiPlatform,
        format: crate::ExportFormat,
        events: Vec<egui::Event>,
    ) -> egui::Rect {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            events,
            ..Default::default()
        };
        let mut rect = egui::Rect::NOTHING;
        let mut output = context.run_ui(input, |ui| {
            rect = super::export_entry_for_format(
                ui,
                state,
                files,
                &crate::geodesic_presentation::ViewSpec::default(),
                &crate::math::MathTypesetting { font: None },
                platform,
                format,
            )
            .rect;
        });
        output.textures_delta.clear();
        rect
    }

    fn touch_export_frame(
        context: &egui::Context,
        state: &mut GuiState,
        files: &mut FileService,
        format: crate::ExportFormat,
        events: Vec<egui::Event>,
    ) -> egui::Rect {
        export_entry_frame(
            context,
            state,
            files,
            UiPlatform { touch: true },
            format,
            events,
        )
    }

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn png_menu_entry_dispatches_on_desktop_and_touch() {
        for touch in [false, true] {
            let context = egui::Context::default();
            let platform = UiPlatform { touch };
            let requests = Arc::new(Mutex::new(Vec::new()));
            let mut files = FileService::new(Box::new(Capture(Arc::clone(&requests))));
            let mut state = GuiState::default();
            crate::chrome::touch::apply_touch_style(&context, platform);
            let mut frame = |events| {
                export_entry_frame(
                    &context,
                    &mut state,
                    &mut files,
                    platform,
                    crate::ExportFormat::Png,
                    events,
                )
            };
            let rect = frame(vec![]);
            if touch {
                assert!(rect.height() >= crate::state::TOUCH_TARGET);
            }
            let pos = rect.center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)]);
            let requests = requests.lock().expect("requests");
            assert!(
                matches!(
                    requests.as_slice(),
                    [FileRequest::Export {
                        format: crate::ExportFormat::Png,
                        target: FileTarget::New,
                        contents,
                        ..
                    }] if contents.starts_with(b"\x89PNG\r\n\x1a\n")
                ),
                "touch={touch}",
            );
        }
    }

    #[test]
    fn every_tool_has_hover_documentation() {
        for tool in ActiveTool::ALL {
            assert!(!tool.documentation().is_empty(), "{tool:?}");
            let text = tool_hover_text(tool);
            assert!(text.contains(tool.name()), "{text}");
            assert!(text.contains(tool.documentation()), "{text}");
        }
    }

    #[test]
    fn point_tools_include_etc_and_perpendicular_foot() {
        let point_stack = super::TOOL_STACKS
            .iter()
            .find(|stack| stack.contains(&ActiveTool::Point))
            .expect("point stack");
        assert!(point_stack.contains(&ActiveTool::EtcCenter));
        assert!(point_stack.contains(&ActiveTool::PerpendicularFoot));
    }

    #[test]
    fn export_preview_follows_hover_on_desktop() {
        let desktop = UiPlatform { touch: false };
        assert!(export_preview_visible(desktop, true));
        assert!(!export_preview_visible(desktop, false));
    }

    #[test]
    fn export_preview_follows_the_press_on_touch() {
        let touch = UiPlatform { touch: true };
        // A touch hover is never enough to summon the preview.
        assert!(!export_preview_visible(touch, true));
        assert!(!export_preview_visible(touch, false));
    }

    #[test]
    fn touch_preview_latches_across_menu_motion_and_releases() {
        let context = egui::Context::default();
        let platform = UiPlatform { touch: true };
        crate::chrome::touch::apply_touch_style(&context, platform);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let mut files = FileService::new(Box::new(Capture(Arc::clone(&requests))));
        let mut state = GuiState::default();
        let svg_rect = touch_export_frame(
            &context,
            &mut state,
            &mut files,
            crate::ExportFormat::Svg,
            vec![],
        );
        let start = svg_rect.center();
        touch_export_frame(
            &context,
            &mut state,
            &mut files,
            crate::ExportFormat::Svg,
            vec![
                egui::Event::PointerMoved(start),
                pointer_button(start, true),
            ],
        );
        assert_eq!(state.export_preview, Some(crate::ExportFormat::Svg));
        // The finger has moved over the other entry while the original press
        // remains held; the originating SVG preview must stay selected.
        let moved = start + egui::vec2(200.0, 0.0);
        touch_export_frame(
            &context,
            &mut state,
            &mut files,
            crate::ExportFormat::Svg,
            vec![egui::Event::PointerMoved(moved)],
        );
        assert_eq!(state.export_preview, Some(crate::ExportFormat::Svg));
        touch_export_frame(
            &context,
            &mut state,
            &mut files,
            crate::ExportFormat::Svg,
            vec![pointer_button(moved, false)],
        );
        assert_eq!(state.export_preview, None);
        assert!(requests.lock().expect("requests").is_empty());
    }

    #[test]
    fn both_export_formats_latch_a_touch_preview_without_hover() {
        for format in [crate::ExportFormat::Svg, crate::ExportFormat::Png] {
            let context = egui::Context::default();
            let platform = UiPlatform { touch: true };
            crate::chrome::touch::apply_touch_style(&context, platform);
            let mut files = FileService::new(Box::new(Capture(Arc::new(Mutex::new(Vec::new())))));
            let mut state = GuiState::default();
            let rect =
                export_entry_frame(&context, &mut state, &mut files, platform, format, vec![]);
            let pos = rect.center();
            export_entry_frame(
                &context,
                &mut state,
                &mut files,
                platform,
                format,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            assert_eq!(state.export_preview, Some(format), "{format:?}");
            export_entry_frame(
                &context,
                &mut state,
                &mut files,
                platform,
                format,
                vec![egui::Event::PointerButton {
                    pos: pos + egui::vec2(200.0, 0.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(state.export_preview, None, "{format:?}");
        }
    }

    #[test]
    fn desktop_hover_lays_out_svg_geometry_preview_for_both_formats() {
        for format in [crate::ExportFormat::Svg, crate::ExportFormat::Png] {
            let context = egui::Context::default();
            let platform = UiPlatform { touch: false };
            let mut files = FileService::new(Box::new(Capture(Arc::new(Mutex::new(Vec::new())))));
            let mut state = GuiState::default();
            let rect =
                export_entry_frame(&context, &mut state, &mut files, platform, format, vec![]);
            export_entry_frame(
                &context,
                &mut state,
                &mut files,
                platform,
                format,
                vec![egui::Event::PointerMoved(rect.center())],
            );
            let preview =
                context.memory(|memory| memory.area_rect(egui::Id::new("svg_export_preview")));
            assert!(
                preview.is_some_and(|rect| rect.width() > 200.0 && rect.height() > 200.0),
                "{format:?} preview was not laid out",
            );
        }
    }

    #[test]
    fn disabled_or_invalid_export_never_latches_a_preview() {
        let context = egui::Context::default();
        let platform = UiPlatform { touch: true };
        crate::chrome::touch::apply_touch_style(&context, platform);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let mut files = FileService::new(Box::new(Capture(Arc::clone(&requests))));
        assert!(files.request_open());
        let mut state = GuiState::default();
        let rect = export_entry_frame(
            &context,
            &mut state,
            &mut files,
            platform,
            crate::ExportFormat::Png,
            vec![],
        );
        export_entry_frame(
            &context,
            &mut state,
            &mut files,
            platform,
            crate::ExportFormat::Png,
            vec![
                egui::Event::PointerMoved(rect.center()),
                egui::Event::PointerButton {
                    pos: rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(state.export_preview, None);
        assert_eq!(requests.lock().expect("requests").len(), 1);
    }

    #[test]
    fn selecting_a_construction_tool_clears_the_selection() {
        let mut state = GuiState::default();
        let label = Label::parse("A").expect("label");
        state.select_only(label.clone());
        state.select_tool(ActiveTool::Line);
        assert_eq!(state.selection(), Vec::new());
        state.select_only(label.clone());
        state.select_tool(ActiveTool::Move);
        assert_eq!(state.selection(), vec![label]);
    }
}
