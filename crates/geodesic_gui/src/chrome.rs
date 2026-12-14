use bevy::window::PrimaryWindow;
use bevy::{
    ecs::error::Result,
    prelude::{Camera2d, Handle, Image, Projection, Query, Res, ResMut, Transform, Window, With},
};
use bevy_egui::{EguiContexts, EguiTextureHandle, egui};
use geodesic_core::Label;

use crate::{
    command::{
        command_completions, command_hint, history_next, history_previous, replace_completion,
    },
    document::{
        DEFAULT_PROJECT_FILE_NAME, export_svg, load_project, native_project_path, save_project,
    },
    presentation::{
        apply_theme, draw_axis_labels, egui_color, hex_color, submit_command, wrapped_text_height,
    },
    state::{
        AboutDialog, ActiveTool, COMMAND_BAR_HEIGHT, COMPLETION_ROW_HEIGHT, GuiState,
        MESSAGE_BAR_VERTICAL_PADDING, TOOLBAR_HEIGHT, ToolbarIcons,
    },
};

const TOOL_STACKS: [&[ActiveTool]; 7] = [
    &[ActiveTool::Move],
    &[ActiveTool::FilledPolygon, ActiveTool::RegularPolygon],
    &[ActiveTool::PolygonArea],
    &[
        ActiveTool::Point,
        ActiveTool::PointOnLocus,
        ActiveTool::Intersection,
        ActiveTool::Midpoint,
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

fn toolbar_scroll_limit(content_width: f32, viewport_width: f32) -> f32 {
    (content_width - viewport_width).max(0.0)
}

fn shifted_toolbar_offset(offset: f32, delta: f32, limit: f32) -> f32 {
    (offset + delta).clamp(0.0, limit)
}

struct ToolbarIconIds {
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
    fn from_assets(contexts: &mut EguiContexts, icons: &ToolbarIcons) -> Self {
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
            ActiveTool::Point => self.point,
            ActiveTool::CircleCenterPoint => self.circle,
            ActiveTool::CircleThreePoints => self.circle_three_points,
            ActiveTool::CircularArc => self.circular_arc,
            ActiveTool::CircularSector => self.circular_sector,
            ActiveTool::Semicircle => self.semicircle,
            ActiveTool::FilledPolygon => self.polygon,
            ActiveTool::RegularPolygon => self.regular_polygon,
            ActiveTool::PolygonArea => self.polygon_area,
            ActiveTool::PointOnLocus => self.point_on_locus,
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
    state.message = match tool.input_count() {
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
    let button = egui::Button::image(toolbar_icon(icons.for_tool(active)))
        .selected(state.active_tool == active);
    if ui.add(button).on_hover_text(active.name()).clicked() {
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

fn toolbar_contents(ui: &mut egui::Ui, state: &mut GuiState, icons: &ToolbarIconIds) {
    file_menu(ui, state);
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

fn file_menu(ui: &mut egui::Ui, state: &mut GuiState) {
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
        if ui
            .add_enabled(
                state.project_is_editable(),
                egui::Button::new("Export SVG…"),
            )
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Scalable Vector Graphics", &["svg"])
                .set_file_name("untitled.svg")
                .save_file()
            {
                state.message = export_svg(&path, &state.project).map_or_else(
                    |error| format!("error: {error}"),
                    |()| format!("exported {}", path.display()),
                );
            }
            ui.close();
        }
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

fn show_attribution_window(context: &egui::Context, about_dialog: &mut Option<AboutDialog>) {
    if about_dialog.is_none() {
        return;
    }
    let mut open = true;
    egui::Window::new("About Geodesic")
        .open(&mut open)
        .resizable(false)
        .show(context, |ui| {
            ui.heading("Geodesic");
            ui.label("Real affine canvas · complex projective kernel");
            ui.separator();
            ui.strong("Made with GeoGebra®");
            ui.label("This non-commercial application incorporates GeoGebra toolbar icons.");
            ui.label("© International GeoGebra Institute · CC BY-NC-SA 4.0 or later.");
            ui.hyperlink_to("GeoGebra website", "https://www.geogebra.org/");
            ui.hyperlink_to("GeoGebra license", "https://www.geogebra.org/license");
            ui.small("GeoGebra does not endorse Geodesic.");
            ui.separator();
            ui.small("Full asset provenance and checksums: assets/ASSET_MANIFEST.md");
        });
    if !open {
        *about_dialog = None;
    }
}

fn conic_renderability_hint(
    classification: geodesic_core::ConicRenderability,
) -> Option<&'static str> {
    use geodesic_core::ConicRenderability;
    match classification {
        ConicRenderability::Renderable(_) => None,
        ConicRenderability::NonReal => Some("Hidden: no supported real affine representation"),
        ConicRenderability::NoRealPoints => Some("Hidden: no real affine points"),
        ConicRenderability::AtInfinity => Some("Hidden: at infinity"),
        ConicRenderability::NumericallyUncertain => {
            Some("Hidden: numerically uncertain real affine projection")
        }
    }
}

fn renderability_hint<T: Copy>(
    classification: geodesic_core::Renderability<T>,
) -> Option<&'static str> {
    use geodesic_core::Renderability;
    match classification {
        Renderability::Renderable(_) => None,
        Renderability::NonReal => Some("Hidden: no supported real affine representation"),
        Renderability::AtInfinity => Some("Hidden: at infinity"),
        Renderability::NumericallyUncertain => {
            Some("Hidden: numerically uncertain real affine projection")
        }
    }
}

fn palette_swatch(ui: &mut egui::Ui, color: &str) -> egui::Response {
    ui.add(
        egui::Button::new("")
            .fill(egui_color(color))
            .min_size(egui::vec2(18.0, 18.0)),
    )
}

fn style_length_editor(
    ui: &mut egui::Ui,
    caption: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    pixels: impl Fn(f64) -> f32,
) -> bool {
    ui.label(caption);
    let mut changed = false;
    ui.horizontal(|ui| {
        // No `step_by` here: the slider snaps its bound value to the step on
        // every frame, which would silently rewrite a default style just by
        // selecting an object. Coarse increments belong to the drag value.
        changed |= ui
            .add(egui::Slider::new(value, range.clone()).show_value(false))
            .changed();
        changed |= ui
            .add(
                egui::DragValue::new(value)
                    .range(range)
                    .speed(step)
                    .suffix(" bp"),
            )
            .changed();
    });
    ui.weak(format!("≈ {:.2} px", pixels(*value)));
    changed
}

/// Lisp project-data editor with its own vertical scrolling.
///
/// The section height comes from the enclosing resizable panel, so editing
/// never moves the divider between the editor and the algebra list. The
/// validation status stays pinned below the scrolling text.
fn show_lisp_editor(ui: &mut egui::Ui, state: &mut GuiState) {
    ui.label("Project data (Lisp)");
    egui::TopBottomPanel::bottom("lisp_status").show_inside(ui, |ui| {
        match &state.lisp_draft.state {
            crate::state::LispDraftState::Clean => {
                ui.small("Validated and synchronized with the canvas.");
            }
            crate::state::LispDraftState::Pending { .. } => {
                ui.small("Validating Lisp draft…");
            }
            crate::state::LispDraftState::Invalid(error) => {
                ui.colored_label(egui::Color32::RED, error);
                if ui.button("Discard draft changes").clicked() {
                    state.discard_lisp_draft();
                }
            }
        }
    });
    egui::CentralPanel::default().show_inside(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("lisp_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let response = ui.add(
                    egui::TextEdit::multiline(&mut state.lisp_draft.source)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(12)
                        .desired_width(f32::INFINITY),
                );
                if response.changed() {
                    state.edit_lisp_draft(ui.input(|input| input.time));
                }
            });
    });
}

#[allow(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::needless_pass_by_value,
    reason = "The application chrome keeps related egui panels in one system."
)]
pub(crate) fn application_chrome(
    mut contexts: EguiContexts,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Transform, &Projection), With<Camera2d>>,
    toolbar_icons: Res<ToolbarIcons>,
    math: Res<crate::math::MathTypesetting>,
    mut state: ResMut<GuiState>,
) -> Result {
    let toolbar_icon_ids = ToolbarIconIds::from_assets(&mut contexts, toolbar_icons.as_ref());
    let context = contexts.ctx_mut()?;
    let system_theme = crate::presentation::system_theme(&windows);
    apply_theme(context, system_theme);
    if let Some((first, second)) = state.regular_polygon_input.clone() {
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new("Regular polygon")
            .collapsible(false)
            .resizable(false)
            .show(context, |ui| {
                ui.add(
                    egui::Slider::new(&mut state.regular_polygon_sides, 3..=10_000)
                        .text("Vertices"),
                );
                ui.horizontal(|ui| {
                    submit = ui.button("Create").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if submit && state.project_is_editable() {
            if let Some(label) = crate::canvas::next_tool_label(
                &state.project.construction,
                ActiveTool::RegularPolygon,
            ) {
                let sides = state.regular_polygon_sides;
                match state.project.construction.apply(
                    geodesic_core::GeoCommand::AddRegularPolygon {
                        label: label.clone(),
                        first,
                        second,
                        sides,
                    },
                ) {
                    Ok(()) => {
                        state.select_only(label.clone());
                        state.message = format!("created regular polygon {label}");
                        state.sync_lisp_draft();
                    }
                    Err(error) => state.message = format!("error: {error}"),
                }
            }
            state.regular_polygon_input = None;
        } else if cancel {
            state.regular_polygon_input = None;
        }
    }
    let mut viewport_ui = egui::Ui::new(
        context.clone(),
        "viewport".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(context.viewport_rect()),
    );
    if !state.command_bar_visible
        && !context.egui_wants_keyboard_input()
        && context.input(|input| input.key_pressed(egui::Key::Colon))
    {
        state.command_bar_visible = true;
        state.command_bar_focus_requested = true;
    }
    // Consume Tab before any toolbar widgets are laid out. Consuming it in the
    // command-bar panel is too late: the toolbar's focusable buttons are
    // created first and can receive focus during egui's traversal.
    let command_bar_tab_pressed = state.command_bar_visible
        && context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
    if command_bar_tab_pressed {
        state.command_bar_focus_requested = true;
    }
    state.reconcile_lisp_draft(context.input(|input| input.time));
    egui::Panel::top("toolbar")
        .exact_size(TOOLBAR_HEIGHT)
        .show(&mut viewport_ui, |ui| {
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
                            toolbar_contents(ui, state.as_mut(), &toolbar_icon_ids);
                        });
                    });
                let scroll_limit =
                    toolbar_scroll_limit(output.content_size.x, output.inner_rect.width());
                state.toolbar_overflows = scroll_limit > 0.0;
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
    show_attribution_window(context, &mut state.about_dialog);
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
                            menu.target
                        );
                        close = true;
                    }
                    if ui.button(format!("Delete {}", menu.target)).clicked() {
                        if state.project_is_editable() {
                            state.message = geodesic_io::apply_command(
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
    egui::Panel::left("algebra")
        .default_size(state.algebra_width)
        .min_size(160.0)
        .resizable(true)
        .show(&mut viewport_ui, |ui| {
            state.algebra_width = ui.max_rect().width();
            egui::TopBottomPanel::top("lisp_section")
                .resizable(true)
                .default_height(240.0)
                .min_height(90.0)
                .show_inside(ui, |ui| {
                    show_lisp_editor(ui, &mut state);
                });
            ui.heading("Algebra");
            ui.separator();
            let content_height = ui.available_height();
            egui::ScrollArea::vertical()
                .id_salt("algebra_scroll")
                .auto_shrink([false, false])
                .hscroll(true)
                .max_height(content_height)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| match state.project.construction.evaluate() {
                    Ok(snapshot) => {
                        let order: Vec<_> =
                            snapshot.iter().map(|(label, _)| label.clone()).collect();
                        for (label, object) in snapshot.iter() {
                            let latex = state
                                .project
                                .construction
                                .definitions()
                                .find_map(|(candidate, definition)| {
                                    (candidate == label)
                                        .then(|| crate::math::algebra_latex(label, definition))
                                })
                                .unwrap_or_else(|| label.to_string());
                            let selected = state.is_selected(label);
                            let color = if selected {
                                ui.visuals().strong_text_color()
                            } else {
                                ui.visuals().text_color()
                            };
                            let response = ui
                                .horizontal(|ui| {
                                    crate::math::paint_latex(
                                        ui,
                                        &math,
                                        &latex,
                                        color,
                                        11,
                                        egui::Sense::click(),
                                        selected,
                                    )
                                })
                                .inner;
                            if response.clicked() {
                                let modifiers = ui.input(|input| input.modifiers);
                                if modifiers.shift {
                                    state.select_range(&order, label);
                                } else if modifiers.command {
                                    state.toggle_selected(label.clone());
                                } else {
                                    state.select_only(label.clone());
                                }
                            }
                            let hint = match object {
                                geodesic_core::GeometricObject::Point(point) => {
                                    renderability_hint(point.renderability())
                                }
                                geodesic_core::GeometricObject::Line(line) => {
                                    renderability_hint(line.renderability())
                                }
                                geodesic_core::GeometricObject::Conic(conic) => {
                                    conic_renderability_hint(conic.circle_renderability())
                                }
                                geodesic_core::GeometricObject::Segment(_)
                                | geodesic_core::GeometricObject::Ray(_)
                                | geodesic_core::GeometricObject::Vector(_)
                                | geodesic_core::GeometricObject::CircularArc(_)
                                | geodesic_core::GeometricObject::CircularSector(_)
                                | geodesic_core::GeometricObject::FilledPolygon(_)
                                | geodesic_core::GeometricObject::Measurement(_) => None,
                            };
                            if let Some(hint) = hint {
                                ui.small(hint);
                            }
                        }
                        for (label, error) in snapshot.undefined() {
                            ui.monospace(format!("{label}: undefined"));
                            ui.colored_label(
                                egui::Color32::from_rgb(190, 55, 55),
                                error.to_string(),
                            );
                        }
                    }
                    Err(error) => {
                        ui.colored_label(egui::Color32::RED, error.to_string());
                    }
                });
        });
    egui::Panel::right("style_editor")
        .default_size(state.style_width)
        .min_size(160.0)
        .resizable(true)
        .show(&mut viewport_ui, |ui| {
            state.style_width = ui.max_rect().width();
            ui.heading("Style");
            ui.separator();
            let content_height = ui.available_height();
            egui::ScrollArea::vertical()
                .id_salt("style_scroll")
                .auto_shrink([false, false])
                .hscroll(false)
                .max_height(content_height)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    if !state.project_is_editable() {
                        ui.colored_label(
                            egui::Color32::RED,
                            "Style changes are disabled while the Lisp draft is unvalidated.",
                        );
                        if ui.button("Discard draft changes").clicked() {
                            state.discard_lisp_draft();
                        }
                    } else if let Some(label) = state.selected.clone() {
                        let selection = state.selection();
                        let multi = selection.len() > 1;
                        ui.horizontal(|ui| {
                            ui.label(label.to_string());
                            if multi {
                                ui.weak(format!("+ {} selected", selection.len() - 1));
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(state.can_undo(), egui::Button::new("Undo"))
                                .clicked()
                            {
                                state.undo_last();
                            }
                            if ui
                                .add_enabled(state.can_redo(), egui::Button::new("Redo"))
                                .clicked()
                            {
                                state.redo_last();
                            }
                        });
                        let category = state
                            .project
                            .construction
                            .definitions()
                            .find_map(|(candidate, definition)| {
                                (candidate == &label).then_some(
                                    geodesic_io::StyleCategory::for_definition(definition),
                                )
                            })
                            .unwrap_or(geodesic_io::StyleCategory::Point);
                        let category_name = match category {
                            geodesic_io::StyleCategory::Point => "point",
                            geodesic_io::StyleCategory::Line => "line",
                            geodesic_io::StyleCategory::Conic => "conic",
                            geodesic_io::StyleCategory::Polygon => "polygon",
                        };
                        let presets: Vec<_> = state.project.style_presets.keys().cloned().collect();
                        let bound_preset = match state.project.object_styles.get(&label) {
                            Some(geodesic_io::StyleBinding::Fallback(preset)) => {
                                Some(preset.clone())
                            }
                            Some(geodesic_io::StyleBinding::Concrete(_)) | None => None,
                        };
                        let edited_preset = if multi {
                            None
                        } else {
                            geodesic_io::resolved_style_preset(&state.project, &label)
                                .or_else(|| bound_preset.clone())
                        };
                        ui.add_enabled_ui(!multi, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Preset");
                                let selected_text = bound_preset
                                    .as_ref()
                                    .map_or_else(|| "None".to_owned(), ToString::to_string);
                                let mut chosen: Option<Option<Label>> = None;
                                egui::ComboBox::from_id_salt("style_preset_picker")
                                    .selected_text(selected_text)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_label(bound_preset.is_none(), "None")
                                            .clicked()
                                        {
                                            chosen = Some(None);
                                        }
                                        for preset in &presets {
                                            if ui
                                                .selectable_label(
                                                    bound_preset.as_ref() == Some(preset),
                                                    preset.to_string(),
                                                )
                                                .clicked()
                                            {
                                                chosen = Some(Some(preset.clone()));
                                            }
                                        }
                                    });
                                if chosen.is_some() {
                                    state.record_style_edit(false);
                                }
                                match chosen {
                                    Some(Some(preset)) => {
                                        state.project.object_styles.insert(
                                            label.clone(),
                                            geodesic_io::StyleBinding::Fallback(preset),
                                        );
                                        state.sync_lisp_draft();
                                    }
                                    Some(None) => {
                                        state.project.object_styles.remove(&label);
                                        state.sync_lisp_draft();
                                    }
                                    None => {}
                                }
                            });
                            if let Some(preset) = &edited_preset {
                                let origin = if bound_preset.is_some() {
                                    "this object"
                                } else {
                                    "category default"
                                };
                                ui.weak(format!(
                                    "Editing preset {preset} ({origin}): every user changes together."
                                ));
                                ui.horizontal(|ui| {
                                    if ui.button(format!("Make {category_name} default")).clicked()
                                    {
                                        state.record_style_edit(false);
                                        state
                                            .project
                                            .category_presets
                                            .insert(category, preset.clone());
                                        state.sync_lisp_draft();
                                    }
                                    if ui.button("Detach").clicked() {
                                        let style =
                                            geodesic_io::effective_style(&state.project, &label);
                                        state.record_style_edit(false);
                                        state.project.object_styles.insert(
                                            label.clone(),
                                            geodesic_io::StyleBinding::Concrete(style),
                                        );
                                        state.sync_lisp_draft();
                                    }
                                });
                            }
                            let draft_name = Label::parse(state.style_preset_name.trim()).ok();
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.style_preset_name)
                                        .desired_width(90.0)
                                        .hint_text("preset name"),
                                );
                                if ui.button("Create").clicked()
                                    && let Some(name) = draft_name.clone()
                                {
                                    let style =
                                        geodesic_io::effective_style(&state.project, &label);
                                    state.record_style_edit(false);
                                    state
                                        .project
                                        .style_presets
                                        .insert(name, geodesic_io::StyleBinding::Concrete(style));
                                    state.style_preset_name.clear();
                                    state.sync_lisp_draft();
                                }
                                if ui.button("Rename").clicked()
                                    && let Some(preset) = &edited_preset
                                    && let Some(name) = draft_name
                                {
                                    state.record_style_edit(false);
                                    if geodesic_io::rename_style_preset(
                                        &mut state.project,
                                        preset,
                                        &name,
                                    ) {
                                        state.style_preset_name.clear();
                                        state.sync_lisp_draft();
                                    }
                                }
                                if ui
                                    .add_enabled(
                                        edited_preset.is_some(),
                                        egui::Button::new("Delete"),
                                    )
                                    .clicked()
                                    && let Some(preset) = &edited_preset
                                {
                                    state.record_style_edit(false);
                                    geodesic_io::delete_style_preset(&mut state.project, preset);
                                    state.style_preset_name.clear();
                                    state.sync_lisp_draft();
                                }
                            });
                        });
                        let is_point = category == geodesic_io::StyleCategory::Point;
                        let is_polygon = category == geodesic_io::StyleCategory::Polygon;
                        let mut style = geodesic_io::effective_style(&state.project, &label);
                        let mut changed = false;
                        ui.horizontal_wrapped(|ui| {
                            let mut color = egui_color(&style.color);
                            if ui.color_edit_button_srgba(&mut color).changed() {
                                style.color = hex_color(color);
                                changed = true;
                            }
                            for palette in [
                                geodesic_io::flandre::PLUM,
                                geodesic_io::flandre::VIOLET,
                                geodesic_io::flandre::ORCHID,
                                geodesic_io::flandre::ROSE,
                                geodesic_io::flandre::INK,
                                geodesic_io::flandre::MATHROSE,
                                geodesic_io::flandre::EMPHASIS,
                            ] {
                                if palette_swatch(ui, palette).clicked() {
                                    palette.clone_into(&mut style.color);
                                    changed = true;
                                }
                            }
                        });
                        if is_point {
                            changed |= style_length_editor(
                                ui,
                                "Diameter",
                                &mut style.point_diameter,
                                1.5..=13.5,
                                0.5,
                                crate::canvas::point_radius_pixels_from_diameter,
                            );
                        } else if !is_polygon {
                            changed |= style_length_editor(
                                ui,
                                "Line width",
                                &mut style.line_width,
                                0.25..=5.0,
                                0.25,
                                crate::canvas::line_width_pixels,
                            );
                        }
                        changed |= ui
                            .add(egui::Slider::new(&mut style.opacity, 0.0..=1.0).text("Opacity"))
                            .changed();
                        if is_point {
                            let previous = style.point_shape;
                            egui::ComboBox::from_label("Point shape")
                                .selected_text(format!("{:?}", style.point_shape))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut style.point_shape,
                                        geodesic_io::PointShape::Circle,
                                        "Circle",
                                    );
                                    ui.selectable_value(
                                        &mut style.point_shape,
                                        geodesic_io::PointShape::Square,
                                        "Square",
                                    );
                                    ui.selectable_value(
                                        &mut style.point_shape,
                                        geodesic_io::PointShape::Diamond,
                                        "Diamond",
                                    );
                                    ui.selectable_value(
                                        &mut style.point_shape,
                                        geodesic_io::PointShape::Triangle,
                                        "Triangle",
                                    );
                                });
                            changed |= style.point_shape != previous;
                        } else if !is_polygon {
                            let previous = style.line_pattern;
                            egui::ComboBox::from_label("Line pattern")
                                .selected_text(format!("{:?}", style.line_pattern))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut style.line_pattern,
                                        geodesic_io::LinePattern::Solid,
                                        "Solid",
                                    );
                                    ui.selectable_value(
                                        &mut style.line_pattern,
                                        geodesic_io::LinePattern::Dashed,
                                        "Dashed",
                                    );
                                    ui.selectable_value(
                                        &mut style.line_pattern,
                                        geodesic_io::LinePattern::Dotted,
                                        "Dotted",
                                    );
                                });
                            changed |= style.line_pattern != previous;
                        }
                        if ui
                            .add_enabled(
                                edited_preset.is_some()
                                    || state.project.object_styles.contains_key(&label),
                                egui::Button::new("Reset to default"),
                            )
                            .clicked()
                        {
                            state.record_style_edit(false);
                            if multi {
                                for target in &selection {
                                    state.project.object_styles.remove(target);
                                }
                            } else if let Some(preset) = &edited_preset {
                                state.project.style_presets.insert(
                                    preset.clone(),
                                    geodesic_io::StyleBinding::Concrete(
                                        geodesic_io::ObjectStyle::default_for(category),
                                    ),
                                );
                            } else {
                                state.project.object_styles.remove(&label);
                            }
                            state.sync_lisp_draft();
                        }
                        if !multi {
                            ui.separator();
                            ui.label("Caption (LaTeX)");
                            let mut caption = state
                                .project
                                .captions
                                .get(&label)
                                .cloned()
                                .unwrap_or_default();
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut caption)
                                    .hint_text("e.g. \\alpha + \\beta")
                                    .desired_width(f32::INFINITY),
                            );
                            if response.changed() {
                                state.record_style_edit(true);
                                if caption.trim().is_empty() {
                                    state.project.captions.remove(&label);
                                } else {
                                    state.project.captions.insert(label.clone(), caption);
                                }
                                state.sync_lisp_draft();
                            }
                        }
                        if changed {
                            let coalesce = ui.input(|input| input.pointer.any_down())
                                || ui.memory(|memory| memory.focused().is_some());
                            state.record_style_edit(coalesce);
                            if multi {
                                for target in &selection {
                                    state.project.object_styles.insert(
                                        target.clone(),
                                        geodesic_io::StyleBinding::Concrete(style.clone()),
                                    );
                                }
                            } else if let Some(preset) = &edited_preset {
                                state.project.style_presets.insert(
                                    preset.clone(),
                                    geodesic_io::StyleBinding::Concrete(style),
                                );
                            } else {
                                state
                                    .project
                                    .object_styles
                                    .insert(label, geodesic_io::StyleBinding::Concrete(style));
                            }
                            state.sync_lisp_draft();
                        }
                        let interacting = ui.input(|input| input.pointer.any_down())
                            || ui.memory(|memory| memory.focused().is_some());
                        if !interacting {
                            state.finish_style_edit();
                        }
                    } else {
                        ui.label("Select a geometric object to edit its style.");
                    }
                });
        });
    if state.command_bar_visible {
        let candidates = command_completions(&state.project.construction, &state.command);
        if state.completion_query != state.command {
            let command = state.command.clone();
            state.completion_query.clone_from(&command);
            state.completion_index = 0;
        }
        if !candidates.is_empty() {
            state.completion_index %= candidates.len();
        }
        let hint = command_hint(&state.command);
        let hint_height = wrapped_text_height(
            context,
            hint,
            context.viewport_rect().width(),
            &egui::TextStyle::Small,
        );
        let command_height =
            COMMAND_BAR_HEIGHT + COMPLETION_ROW_HEIGHT * candidates.len() as f32 + hint_height;
        state.bottom_ui_height = command_height;
        egui::Panel::bottom("command_bar")
            .exact_size(command_height)
            .show(&mut viewport_ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(":");
                    ui.vertical(|ui| {
                        let mut text_edit = egui::TextEdit::singleline(&mut state.command)
                            .font(egui::TextStyle::Monospace)
                            .lock_focus(true)
                            .show(ui);
                        let response = &text_edit.response;
                        let mut completion_cursor = None;
                        let input = ui.input(|input| {
                            (
                                input.key_pressed(egui::Key::ArrowDown),
                                input.key_pressed(egui::Key::ArrowUp),
                                input.key_pressed(egui::Key::Enter),
                                input.key_pressed(egui::Key::Escape),
                            )
                        });
                        if state.command_bar_focus_requested {
                            response.request_focus();
                            state.command_bar_focus_requested = false;
                        }
                        let focused = response.has_focus();
                        let mut accept_completion = false;

                        if focused && !candidates.is_empty() {
                            if input.0 {
                                state.completion_index =
                                    (state.completion_index + 1) % candidates.len();
                            } else if input.1 {
                                state.completion_index = state
                                    .completion_index
                                    .checked_sub(1)
                                    .unwrap_or(candidates.len() - 1);
                            }
                            accept_completion = command_bar_tab_pressed;
                        } else if focused && input.0 {
                            let history = state.command_history.clone();
                            let mut command = state.command.clone();
                            let mut cursor = state.history_cursor;
                            history_next(&mut command, &mut cursor, &history);
                            state.command = command;
                            state.history_cursor = cursor;
                        } else if focused && input.1 {
                            let history = state.command_history.clone();
                            let mut command = state.command.clone();
                            let mut cursor = state.history_cursor;
                            history_previous(&mut command, &mut cursor, &history);
                            state.command = command;
                            state.history_cursor = cursor;
                        }

                        if accept_completion {
                            state.command = replace_completion(
                                &state.command,
                                &candidates[state.completion_index],
                            );
                            completion_cursor = Some(state.command.chars().count());
                        } else if input.2 {
                            submit_command(state.as_mut());
                        } else if input.3 {
                            state.command_bar_visible = false;
                        }

                        if !candidates.is_empty() {
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                ui.set_min_width(response.rect.width());
                                for (index, candidate) in candidates.iter().enumerate() {
                                    let button = egui::Button::new(candidate)
                                        .selected(index == state.completion_index)
                                        .sense(egui::Sense::CLICK);
                                    if ui.add(button).clicked() {
                                        state.command =
                                            replace_completion(&state.command, candidate);
                                        completion_cursor = Some(state.command.chars().count());
                                    }
                                }
                            });
                        }
                        if command_bar_tab_pressed {
                            response.request_focus();
                        }
                        if let Some(cursor) = completion_cursor {
                            text_edit.state.cursor.set_char_range(Some(
                                egui::text::CCursorRange::one(egui::text::CCursor::new(cursor)),
                            ));
                            text_edit.state.store(ui.ctx(), response.id);
                        }
                    });
                });
                ui.small(hint);
            });
    } else {
        state.bottom_ui_height = 0.0;
    }
    if !state.message.is_empty() {
        let message_height = wrapped_text_height(
            context,
            &state.message,
            context.viewport_rect().width(),
            &egui::TextStyle::Body,
        ) + MESSAGE_BAR_VERTICAL_PADDING;
        state.bottom_ui_height += message_height;
        egui::Panel::bottom("message_bar")
            .exact_size(message_height)
            .show(&mut viewport_ui, |ui| {
                let text = if state.message.starts_with("error:") {
                    egui::RichText::new(&state.message).color(egui::Color32::from_rgb(190, 55, 55))
                } else {
                    egui::RichText::new(&state.message)
                };
                ui.label(text);
            });
    }
    let caption_color = crate::presentation::canvas_palette(system_theme).axis_text;
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(&mut viewport_ui, |ui| {
            draw_axis_labels(ui.painter(), ui.max_rect(), &windows, &camera);
            draw_captions(ui, &state, &math, &windows, &camera, caption_color);
        });
    Ok(())
}

/// Paints each object's LaTeX caption at its projected canvas anchor.
fn draw_captions(
    ui: &egui::Ui,
    state: &GuiState,
    typesetting: &crate::math::MathTypesetting,
    windows: &Query<&Window, With<PrimaryWindow>>,
    camera: &Query<(&Transform, &Projection), With<Camera2d>>,
    color: egui::Color32,
) {
    let (Ok(window), Ok((transform, Projection::Orthographic(projection)))) =
        (windows.single(), camera.single())
    else {
        return;
    };
    let Some(font) = typesetting.font.as_ref() else {
        return;
    };
    // Follow the drag preview, so a caption moves with its object.
    let Some(snapshot) = crate::canvas::preview_snapshot(state) else {
        return;
    };
    let origin = transform.translation.truncate();
    let half = window.size() / 2.0;
    let painter = ui.painter();
    for (label, object) in snapshot.iter() {
        let Some(caption) = state.project.captions.get(label) else {
            continue;
        };
        let Some(anchor) = crate::canvas::caption_anchor(object, origin, projection.scale, half)
        else {
            continue;
        };
        let position = egui::pos2(anchor.x + half.x, half.y - anchor.y - 12.0);
        let options = latex_rust::EguiOptions {
            font_size_pt: latex_rust::Dim::from_i64(13),
            color: latex_rust::Color::rgb(color.r(), color.g(), color.b()),
            display: false,
        };
        match latex_rust::latex_to_shapes(
            caption,
            font,
            &options,
            position,
            ui.ctx().pixels_per_point(),
        ) {
            Ok((shapes, _)) => painter.extend(shapes),
            Err(_) => {
                painter.text(
                    position,
                    egui::Align2::LEFT_BOTTOM,
                    caption,
                    egui::FontId::proportional(13.0),
                    color,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TOOL_STACKS, shifted_toolbar_offset, style_length_editor, toolbar_scroll_limit};
    use crate::state::ActiveTool;
    use bevy_egui::egui;

    #[test]
    fn tool_stacks_cover_each_available_tool_once() {
        let mut tools: Vec<_> = TOOL_STACKS.into_iter().flatten().copied().collect();
        tools.sort_by_key(|tool| *tool as u8);
        assert_eq!(tools, ActiveTool::ALL);
    }

    #[test]
    fn showing_the_length_editor_does_not_snap_a_default_style() {
        let context = egui::Context::default();
        let mut value = 2.1;
        let mut changed = false;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            changed = style_length_editor(ui, "Line width", &mut value, 0.25..=5.0, 0.25, |_| 0.0);
        });
        output.textures_delta.clear();
        assert!(
            !changed,
            "merely showing the editor must not report a change"
        );
        assert!(
            (value - 2.1).abs() < f64::EPSILON,
            "value was snapped to {value}"
        );
    }

    #[test]
    fn toolbar_scroll_stays_inside_the_overflow_range() {
        assert_eq!(toolbar_scroll_limit(200.0, 240.0), 0.0);
        let limit = toolbar_scroll_limit(640.0, 240.0);
        assert_eq!(limit, 400.0);
        assert_eq!(shifted_toolbar_offset(0.0, -180.0, limit), 0.0);
        assert_eq!(shifted_toolbar_offset(320.0, 180.0, limit), limit);
        assert_eq!(shifted_toolbar_offset(100.0, 180.0, limit), 280.0);
    }
}
