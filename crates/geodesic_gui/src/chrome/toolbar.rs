use bevy::prelude::{Handle, Image};
use bevy_egui::{EguiContexts, EguiTextureHandle, egui};

use crate::{
    document::{
        DEFAULT_PROJECT_FILE_NAME, export_svg, load_project, native_project_path, save_project,
    },
    state::{AboutDialog, ActiveTool, GuiState, TOOLBAR_HEIGHT, ToolbarIcons},
};

pub(super) const TOOL_STACKS: [&[ActiveTool]; 8] = [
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
        ActiveTool::CircularArc,
        ActiveTool::CircularSector,
        ActiveTool::Semicircle,
    ],
];
const TOOLBAR_SCROLL_STEP: f32 = 180.0;
const TOOLBAR_SCROLL_BUTTON_WIDTH: f32 = 28.0;

/// Whether a canvas context menu must close because it no longer owns input.
pub(super) fn toolbar_scroll_limit(content_width: f32, viewport_width: f32) -> f32 {
    (content_width - viewport_width).max(0.0)
}

pub(super) fn shifted_toolbar_offset(offset: f32, delta: f32, limit: f32) -> f32 {
    (offset + delta).clamp(0.0, limit)
}

pub(super) struct ToolbarIconIds {
    move_tool: egui::TextureId,
    point: egui::TextureId,
    segment: egui::TextureId,
    ray: egui::TextureId,
    vector: egui::TextureId,
    midpoint: egui::TextureId,
    perpendicular_bisector: egui::TextureId,
    angle_bisector: egui::TextureId,
    line: egui::TextureId,
    intersection: egui::TextureId,
    parallel: egui::TextureId,
    perpendicular: egui::TextureId,
    point_on_locus: egui::TextureId,
    circle: egui::TextureId,
    circle_three_points: egui::TextureId,
    circular_arc: egui::TextureId,
    circular_sector: egui::TextureId,
    semicircle: egui::TextureId,
    polygon: egui::TextureId,
    regular_polygon: egui::TextureId,
    polygon_area: egui::TextureId,
}

impl ToolbarIconIds {
    pub(super) fn from_assets(contexts: &mut EguiContexts, icons: &ToolbarIcons) -> Self {
        Self {
            move_tool: add_toolbar_image(contexts, &icons.move_tool),
            point: add_toolbar_image(contexts, &icons.point),
            segment: add_toolbar_image(contexts, &icons.segment),
            ray: add_toolbar_image(contexts, &icons.ray),
            vector: add_toolbar_image(contexts, &icons.vector),
            midpoint: add_toolbar_image(contexts, &icons.midpoint),
            perpendicular_bisector: add_toolbar_image(contexts, &icons.perpendicular_bisector),
            angle_bisector: add_toolbar_image(contexts, &icons.angle_bisector),
            line: add_toolbar_image(contexts, &icons.line),
            intersection: add_toolbar_image(contexts, &icons.intersection),
            parallel: add_toolbar_image(contexts, &icons.parallel),
            perpendicular: add_toolbar_image(contexts, &icons.perpendicular),
            point_on_locus: add_toolbar_image(contexts, &icons.point_on_locus),
            circle: add_toolbar_image(contexts, &icons.circle),
            circle_three_points: add_toolbar_image(contexts, &icons.circle_three_points),
            circular_arc: add_toolbar_image(contexts, &icons.circular_arc),
            circular_sector: add_toolbar_image(contexts, &icons.circular_sector),
            semicircle: add_toolbar_image(contexts, &icons.semicircle),
            polygon: add_toolbar_image(contexts, &icons.polygon),
            regular_polygon: add_toolbar_image(contexts, &icons.regular_polygon),
            polygon_area: add_toolbar_image(contexts, &icons.polygon_area),
        }
    }

    const fn for_tool(&self, tool: ActiveTool) -> egui::TextureId {
        match tool {
            ActiveTool::Move => self.move_tool,
            ActiveTool::Point | ActiveTool::Visibility => self.point,
            ActiveTool::CircleCenterPoint => self.circle,
            ActiveTool::CircleThreePoints => self.circle_three_points,
            ActiveTool::CircularArc => self.circular_arc,
            ActiveTool::CircularSector => self.circular_sector,
            ActiveTool::Semicircle => self.semicircle,
            ActiveTool::FilledPolygon => self.polygon,
            ActiveTool::RegularPolygon => self.regular_polygon,
            ActiveTool::PolygonArea => self.polygon_area,
            ActiveTool::PointOnLocus | ActiveTool::Mark => self.point_on_locus,
            ActiveTool::Line => self.line,
            ActiveTool::Intersection => self.intersection,
            ActiveTool::Segment => self.segment,
            ActiveTool::Ray => self.ray,
            ActiveTool::Vector => self.vector,
            ActiveTool::Parallel => self.parallel,
            ActiveTool::Perpendicular => self.perpendicular,
            ActiveTool::Midpoint => self.midpoint,
            ActiveTool::PerpendicularBisector => self.perpendicular_bisector,
            ActiveTool::AngleBisector => self.angle_bisector,
        }
    }
}

fn add_toolbar_image(contexts: &mut EguiContexts, image: &Handle<Image>) -> egui::TextureId {
    contexts.add_image(EguiTextureHandle::Weak(image.id()))
}

fn toolbar_icon(texture_id: egui::TextureId) -> egui::Image<'static> {
    egui::Image::new(egui::load::SizedTexture::new(texture_id, [32.0, 32.0]))
        .fit_to_exact_size(egui::Vec2::splat(22.0))
}

fn toolbar_eye_button(ui: &mut egui::Ui, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    let fill = if selected {
        ui.visuals().selection.bg_fill
    } else {
        visuals.bg_fill
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
    let center = rect.center();
    let lens = vec![
        center + egui::vec2(-8.0, 0.0),
        center + egui::vec2(0.0, -5.0),
        center + egui::vec2(8.0, 0.0),
        center + egui::vec2(0.0, 5.0),
    ];
    ui.painter().add(egui::Shape::closed_line(lens, stroke));
    ui.painter()
        .circle_filled(center, 2.0, visuals.fg_stroke.color);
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
        0 if tool == ActiveTool::Point => "click the canvas to create a point".to_owned(),
        0 => "select and drag free objects".to_owned(),
        count => format!("select {count} points for {}", tool.name().to_lowercase()),
    };
}

fn tool_stack(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    icons: &ToolbarIconIds,
    tools: &[ActiveTool],
) {
    let active = tools
        .iter()
        .copied()
        .find(|tool| *tool == state.active_tool)
        .unwrap_or(tools[0]);
    let response = if active == ActiveTool::Visibility {
        toolbar_eye_button(ui, state.active_tool == active)
    } else {
        ui.add(
            egui::Button::image(toolbar_icon(icons.for_tool(active)))
                .selected(state.active_tool == active),
        )
    };
    if response.on_hover_text(active.name()).clicked() {
        select_tool(state, active);
    }
    if tools.len() > 1 {
        let menu = toolbar_symbol_button(ui, ToolbarSymbol::ChevronDown);
        egui::Popup::menu(&menu).show(|ui| {
            for &tool in tools {
                let button =
                    egui::Button::image_and_text(toolbar_icon(icons.for_tool(tool)), tool.name())
                        .selected(state.active_tool == tool);
                if ui.add(button).on_hover_text(tool.name()).clicked() {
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
    icons: &ToolbarIconIds,
    view: &geodesic_presentation::ViewSpec,
    math: &crate::math::MathTypesetting,
) {
    file_menu(ui, state, view, math);
    ui.separator();
    for tools in TOOL_STACKS {
        tool_stack(ui, state, icons, tools);
        ui.separator();
    }
    if toolbar_symbol_button(ui, ToolbarSymbol::Info)
        .on_hover_text("About and asset attribution")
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
                .add_filter("Geodesic project", &["lisp"])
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
            .add_filter("Geodesic project", &["lisp"])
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
    toolbar_icon_ids: &ToolbarIconIds,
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
                            toolbar_contents(ui, state, toolbar_icon_ids, view, math);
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
