use bevy_egui::egui;

use crate::{
    document::{
        DEFAULT_PROJECT_FILE_NAME, PROJECT_EXTENSION, export_svg, load_project,
        native_project_path, save_project,
    },
    state::{AboutDialog, ActiveTool, GuiState, TOOLBAR_HEIGHT, ViewRequest},
};

use super::tool_icons::IconPainter;

pub(super) const TOOL_STACKS: [&[ActiveTool]; 9] = [
    &[ActiveTool::Move],
    &[ActiveTool::Visibility],
    &[ActiveTool::FilledPolygon, ActiveTool::RegularPolygon],
    &[ActiveTool::PolygonArea],
    &[
        ActiveTool::Point,
        ActiveTool::PointOnLocus,
        ActiveTool::Intersection,
        ActiveTool::Midpoint,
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
    ],
    &[
        ActiveTool::CircleCenterPoint,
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
/// Fixed width for tool entries in a stack's dropdown menu.
const TOOL_MENU_WIDTH: f32 = 168.0;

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
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::click());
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
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(TOOL_MENU_WIDTH, 22.0), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    if selected || response.hovered() {
        ui.painter().rect_filled(rect, 3.0, visuals.bg_fill);
    }
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 11.0, rect.center().y),
        egui::Vec2::splat(18.0),
    );
    icons.draw(ui.painter(), icon_rect, tool, visuals.fg_stroke.color);
    ui.painter().text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        tool.name(),
        egui::FontId::proportional(13.0),
        visuals.fg_stroke.color,
    );
    response
}

fn toolbar_symbol_button(ui: &mut egui::Ui, symbol: ToolbarSymbol) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    ui.painter().rect_filled(rect, 4.0, visuals.bg_fill);
    let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
    match symbol {
        ToolbarSymbol::ChevronDown => {
            let center = rect.center();
            ui.painter().line_segment(
                [
                    center + egui::vec2(-4.0, -2.0),
                    center + egui::vec2(0.0, 2.0),
                ],
                stroke,
            );
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, 2.0),
                    center + egui::vec2(4.0, -2.0),
                ],
                stroke,
            );
        }
        ToolbarSymbol::Info => {
            let center = rect.center();
            ui.painter().circle_stroke(center, 7.0, stroke);
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, -1.0),
                    center + egui::vec2(0.0, 4.0),
                ],
                stroke,
            );
            ui.painter().circle_filled(
                center + egui::vec2(0.0, -4.0),
                1.0,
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

fn select_tool(state: &mut GuiState, tool: ActiveTool) {
    if tool != ActiveTool::Move {
        state.clear_selection();
    }
    state.active_tool = tool;
    state.tool_inputs.clear();
    state.regular_polygon_input = None;
    state.mark_pending = None;
    state.message = match tool.input_count() {
        _ if tool == ActiveTool::Mark => {
            "click a point and a trajectory to mark their incidence".to_owned()
        }
        _ if tool == ActiveTool::PolygonArea => "select a filled polygon".to_owned(),
        _ if tool == ActiveTool::FilledPolygon => {
            "select vertices and close at the first vertex".to_owned()
        }
        _ if tool.is_transform() => state
            .tool_hint()
            .map_or_else(|| "select an object".to_owned(), str::to_owned),
        0 if tool == ActiveTool::Point => "click the canvas to create a point".to_owned(),
        0 => "select and drag free objects".to_owned(),
        count => format!("select {count} points for {}", tool.name().to_lowercase()),
    };
}

fn tool_stack(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    icons: &mut IconPainter,
    tools: &[ActiveTool],
) {
    let active = tools
        .iter()
        .copied()
        .find(|tool| *tool == state.active_tool)
        .unwrap_or(tools[0]);
    if toolbar_tool_button(ui, icons, active, state.active_tool == active)
        .on_hover_text(active.name())
        .clicked()
    {
        select_tool(state, active);
    }
    if tools.len() > 1 {
        let menu = toolbar_symbol_button(ui, ToolbarSymbol::ChevronDown);
        egui::Popup::menu(&menu).show(|ui| {
            for &tool in tools {
                if toolbar_menu_entry(ui, icons, tool, state.active_tool == tool).clicked() {
                    select_tool(state, tool);
                    ui.close();
                }
            }
        });
    }
}

fn toolbar_contents(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    view: &geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
) {
    file_menu(ui, state, view, math);
    ui.separator();
    view_controls(ui, state);
    ui.separator();
    let mut icons = IconPainter::default();
    for tools in TOOL_STACKS {
        tool_stack(ui, state, &mut icons, tools);
        ui.separator();
    }
    if toolbar_symbol_button(ui, ToolbarSymbol::Info)
        .on_hover_text("About Geodesic")
        .clicked()
    {
        state.about_dialog = Some(AboutDialog);
    }
}

fn file_menu(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    view: &geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
) {
    ui.menu_button("File", |ui| {
        if ui.button("Open…").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Geodesic project", &[PROJECT_EXTENSION])
                .add_filter("GeoGebra archive", &["ggb"])
                .pick_file()
            {
                match load_project(&path) {
                    Ok((project, message)) => {
                        let imported = path.extension().is_some_and(|extension| extension == "ggb");
                        state.replace_project(project);
                        state.document_path = (!imported).then_some(path);
                        state.message = message;
                    }
                    Err(error) => state.message = format!("error: {error}"),
                }
            }
            ui.close();
        }
        if ui
            .add_enabled(state.project_is_editable(), egui::Button::new("Save"))
            .clicked()
        {
            save_from_menu(state, false);
            ui.close();
        }
        if ui
            .add_enabled(state.project_is_editable(), egui::Button::new("Save as…"))
            .clicked()
        {
            save_from_menu(state, true);
            ui.close();
        }
        ui.separator();
        let export = ui.add_enabled(
            state.project_is_editable(),
            egui::Button::new("Export SVG…"),
        );
        if export.clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Scalable Vector Graphics", &["svg"])
                .set_file_name("untitled.svg")
                .save_file()
            {
                state.message = export_svg(&path, &state.project, view).map_or_else(
                    |error| format!("error: {error}"),
                    |()| format!("exported {}", path.display()),
                );
            }
            ui.close();
        }
        if export.hovered() {
            show_svg_preview(ui, state, view, export.rect, math);
        }
    });
}

/// Canvas display toggles and camera buttons, kept next to the file menu.
fn view_controls(ui: &mut egui::Ui, state: &mut GuiState) {
    ui.menu_button("View", |ui| {
        let mut canvas = state.project.canvas;
        let editable = state.project_is_editable();
        let grid = ui.add_enabled(editable, egui::Checkbox::new(&mut canvas.grid, "Show grid"));
        let axes = ui.add_enabled(editable, egui::Checkbox::new(&mut canvas.axes, "Show axes"));
        if grid.changed() || axes.changed() {
            state.set_canvas(canvas);
        }
        ui.separator();
        for (label, request) in [
            ("Zoom in", ViewRequest::ZoomIn),
            ("Zoom out", ViewRequest::ZoomOut),
            ("Reset view", ViewRequest::Reset),
        ] {
            if ui.button(label).clicked() {
                state.view_request = Some(request);
                ui.close();
            }
        }
    });
    for (label, request, hint) in [
        ("−", ViewRequest::ZoomOut, "Zoom out (-)"),
        ("+", ViewRequest::ZoomIn, "Zoom in (+)"),
        ("⌂", ViewRequest::Reset, "Reset view (0)"),
    ] {
        if ui.button(label).on_hover_text(hint).clicked() {
            state.view_request = Some(request);
        }
    }
}

/// Shows the SVG viewport next to a hovered export entry.
fn show_svg_preview(
    ui: &egui::Ui,
    state: &GuiState,
    view: &geodesic_presentation::ViewSpec,
    anchor: egui::Rect,
    math: &crate::math::MathTypesetting,
) {
    egui::Area::new("svg_export_preview".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(anchor.right_top() + egui::vec2(8.0, 0.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label("SVG viewport");
                crate::canvas::paint_svg_preview(ui, state, view, egui::vec2(220.0, 220.0), math);
            });
        });
}

fn save_from_menu(state: &mut GuiState, force_choose_path: bool) {
    let path = if force_choose_path {
        None
    } else {
        state.document_path.clone()
    }
    .or_else(|| {
        rfd::FileDialog::new()
            .add_filter("Geodesic project", &[PROJECT_EXTENSION])
            .set_file_name(DEFAULT_PROJECT_FILE_NAME)
            .save_file()
            .map(|path| native_project_path(&path))
    });
    let Some(path) = path else {
        return;
    };
    state.message = save_project(&path, &state.project).map_or_else(
        |error| format!("error: {error}"),
        |()| {
            state.document_path = Some(path.clone());
            format!("saved {}", path.display())
        },
    );
}

pub(super) fn show_toolbar(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    view: &geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
) {
    let context = ui.ctx().clone();
    egui::Panel::top("toolbar")
        .exact_size(TOOLBAR_HEIGHT)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if state.toolbar_overflows
                    && ui
                        .add_enabled(state.toolbar_scroll_offset > 0.0, egui::Button::new("◀"))
                        .clicked()
                {
                    state.toolbar_scroll_offset = shifted_toolbar_offset(
                        state.toolbar_scroll_offset,
                        -TOOLBAR_SCROLL_STEP,
                        f32::INFINITY,
                    );
                }

                let right_button_width = if state.toolbar_overflows {
                    TOOLBAR_SCROLL_BUTTON_WIDTH
                } else {
                    0.0
                };
                let scroll_width = (ui.available_width() - right_button_width).max(0.0);
                let output = egui::ScrollArea::horizontal()
                    .id_salt("toolbar_scroll")
                    .auto_shrink([false, false])
                    .vscroll(false)
                    .max_width(scroll_width)
                    .max_height(TOOLBAR_HEIGHT)
                    .horizontal_scroll_offset(state.toolbar_scroll_offset)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .scroll_source(egui::scroll_area::ScrollSource {
                        mouse_wheel: false,
                        ..Default::default()
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            toolbar_contents(ui, state, view, math);
                        });
                    });
                let scroll_limit =
                    toolbar_scroll_limit(output.content_size.x, output.inner_rect.width());
                let overflows = scroll_limit > 0.0;
                if state.toolbar_overflows != overflows {
                    state.toolbar_overflows = overflows;
                }
                state.toolbar_scroll_offset = state.toolbar_scroll_offset.min(scroll_limit);

                if state.toolbar_overflows
                    && ui
                        .add_enabled(
                            state.toolbar_scroll_offset < scroll_limit,
                            egui::Button::new("▶"),
                        )
                        .clicked()
                {
                    state.toolbar_scroll_offset = shifted_toolbar_offset(
                        state.toolbar_scroll_offset,
                        TOOLBAR_SCROLL_STEP,
                        scroll_limit,
                    );
                }

                if context
                    .pointer_latest_pos()
                    .is_some_and(|position| output.inner_rect.contains(position))
                {
                    let wheel_delta = context.input(|input| input.smooth_scroll_delta);
                    if wheel_delta != egui::Vec2::ZERO && scroll_limit > 0.0 {
                        state.toolbar_scroll_offset = shifted_toolbar_offset(
                            state.toolbar_scroll_offset,
                            -(wheel_delta.x + wheel_delta.y),
                            scroll_limit,
                        );
                        context.input_mut(|input| input.smooth_scroll_delta = egui::Vec2::ZERO);
                    }
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::select_tool;
    use crate::state::{ActiveTool, GuiState};
    use geodesic_core::Label;

    #[test]
    fn selecting_a_construction_tool_clears_the_selection() {
        let mut state = GuiState::default();
        let label = Label::parse("A").expect("label");
        state.select_only(label.clone());
        select_tool(&mut state, ActiveTool::Line);
        assert_eq!(state.selection(), Vec::new());
        state.select_only(label.clone());
        select_tool(&mut state, ActiveTool::Move);
        assert_eq!(state.selection(), vec![label]);
    }
}
