use crate::geodesic_core::{Label, natural_label_cmp};
use bevy_egui::egui;

use super::glass::GlassSurface;
use super::touch;
use crate::state::{GuiState, InputModifiers, TOUCH_TARGET, UiPlatform};

#[cfg(test)]
mod large_tests;

fn conic_renderability_hint(
    classification: crate::geodesic_core::ConicRenderability,
) -> Option<&'static str> {
    use crate::geodesic_core::ConicRenderability;
    match classification {
        ConicRenderability::Renderable(_) => None,
        ConicRenderability::NonReal => Some("Hidden: no supported real affine representation"),
        ConicRenderability::NoRealPoints => Some("Hidden: no real affine points"),
        ConicRenderability::AtInfinity => Some("Hidden: at infinity"),
        ConicRenderability::Degenerate => Some("Hidden: degenerate conic"),
        ConicRenderability::NumericallyUncertain => {
            Some("Hidden: numerically uncertain real affine projection")
        }
    }
}

fn renderability_hint<T: Copy>(
    classification: crate::geodesic_core::Renderability<T>,
) -> Option<&'static str> {
    use crate::geodesic_core::Renderability;
    match classification {
        Renderability::Renderable(_) => None,
        Renderability::NonReal => Some("Hidden: no supported real affine representation"),
        Renderability::AtInfinity => Some("Hidden: at infinity"),
        Renderability::NumericallyUncertain => {
            Some("Hidden: numerically uncertain real affine projection")
        }
    }
}

/// Lisp project-data editor with its own vertical scrolling.
///
/// The section height comes from the enclosing resizable panel, so editing
/// never moves the divider between the editor and the algebra list. The
/// validation status stays pinned below the scrolling text.
fn show_lisp_editor(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    show_lisp_status(ui, state);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(8)))
        .show(ui, |ui| show_lisp_text_editor(ui, state, platform));
}

/// Scrolling source editor above the pinned status bar.
fn show_lisp_text_editor(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    egui::ScrollArea::vertical()
        .id_salt("lisp_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let response = ui.add(
                egui::TextEdit::multiline(&mut state.lisp_draft.source)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(12)
                    .min_size(touch::text_edit_min_size(platform))
                    .desired_width(f32::INFINITY),
            );
            crate::soft_keyboard::focused_text_input(platform, &response, &state.lisp_draft.source);
            if response.changed() {
                let now = ui.input(|input| input.time);
                state.edit_lisp_draft(now);
            }
        });
}

/// Validation status pinned below the Lisp editor.
fn show_lisp_status(ui: &mut egui::Ui, state: &mut GuiState) {
    use crate::state::LispDraftState;
    egui::Panel::bottom("lisp_status")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 2)))
        .show(ui, |ui| match &state.lisp_draft.state {
            LispDraftState::Clean => {
                ui.small("Validated and synchronized with the canvas.");
            }
            LispDraftState::Pending { .. } => {
                ui.small("Validating Lisp draft…");
            }
            LispDraftState::Invalid(error) => {
                ui.colored_label(egui::Color32::RED, error);
                if ui.button("Discard draft changes").clicked() {
                    state.discard_lisp_draft();
                }
            }
        });
}

/// Expanded Algebra panel: the Lisp editor above the object list.
fn show_algebra_contents(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    show_algebra_header(ui, state, platform);
    let lisp_height = if platform.touch { 260.0 } else { 240.0 };
    let divider_half_height = if platform.touch {
        TOUCH_TARGET / 2.0
    } else {
        0.0
    };
    let available_height = ui.available_height().max(0.0);
    let lower_min_height = if platform.touch { 60.0 } else { 48.0 };
    let max_lisp_height = (available_height - lower_min_height - divider_half_height).max(0.0);
    let min_lisp_height = 90.0_f32.min(max_lisp_height);
    let mut margin = egui::Margin::symmetric(8, 2);
    if platform.touch {
        margin.bottom += 18;
    }
    let resize_radius = ui.style().interaction.resize_grab_radius_side;
    if platform.touch {
        ui.style_mut().interaction.resize_grab_radius_side = divider_half_height;
    }
    let panel = egui::Panel::top("lisp_section")
        .frame(egui::Frame::NONE.inner_margin(margin))
        .resizable(true)
        .default_size(lisp_height)
        .min_size(min_lisp_height)
        .max_size(max_lisp_height)
        .show(ui, |ui| show_lisp_editor(ui, state, platform));
    ui.style_mut().interaction.resize_grab_radius_side = resize_radius;
    if platform.touch {
        let center = panel.response.rect.center_bottom();
        ui.painter().line_segment(
            [
                center - egui::vec2(18.0, 0.0),
                center + egui::vec2(18.0, 0.0),
            ],
            ui.visuals().widgets.noninteractive.fg_stroke,
        );
        ui.add_space(divider_half_height);
    }
    ui.horizontal(|ui| {
        ui.heading("Algebra");
    });
    ui.separator();
    show_algebra_list(ui, state, math, platform);
}

pub(super) fn show_algebra_panel(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    if state.algebra_collapsed {
        show_algebra_rail(ui, state, platform);
        return;
    }
    let min_width = if platform.touch { 220.0 } else { 160.0 };
    let frame = super::glass_card_frame(ui).outer_margin(super::card_margin());
    let panel = super::glass_panel(
        ui,
        GlassSurface::Sidebar,
        frame,
        egui::Panel::left("algebra")
            .show_separator_line(false)
            .default_size(state.algebra_width)
            .min_size(min_width)
            .resizable(true),
        |ui| show_algebra_contents(ui, state, math, platform),
    );
    // The response covers the panel's outer card rect, margins included, so
    // the persisted width stays the width the canvas layout subtracts.
    super::sync_panel_width(&mut state.algebra_width, panel.response.rect.width());
}

fn show_algebra_header(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let button_height = platform.tab_strip_height();
    let button_width = platform.side_panel_rail_width() - 2.0 * crate::state::SIDE_PANEL_MARGIN;
    let button_rect = egui::Rect::from_min_size(
        ui.max_rect().min - egui::vec2(8.0, 6.0),
        egui::vec2(button_width, button_height),
    );
    if ui
        .put(button_rect, egui::Button::new("◀"))
        .on_hover_text("Collapse Algebra")
        .clicked()
    {
        state.algebra_collapsed = true;
    }
    let title_rect = egui::Rect::from_min_max(
        egui::pos2(button_rect.right() + 8.0, button_rect.top()),
        egui::pos2(ui.max_rect().right(), button_rect.bottom()),
    );
    ui.put(title_rect, egui::Label::new("Project data (Lisp)"));
}

/// Scrolling list of every evaluated object and its definition.
fn show_algebra_list(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    let document_id = state.workspace.active_id();
    let document = state.workspace.active_mut();
    let revision = document.edit_revision;
    let snapshot = document.take_algebra_snapshot();
    let content_height = ui.available_height();
    egui::ScrollArea::vertical()
        .id_salt("algebra_scroll")
        .auto_shrink([false, false])
        .hscroll(true)
        .scroll_source(algebra_scroll_source(platform))
        .max_height(content_height)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show(ui, |ui| match &snapshot {
            Ok(snapshot) => show_algebra_entries(ui, state, math, snapshot, platform),
            Err(error) => {
                ui.colored_label(egui::Color32::RED, error);
            }
        });
    if let Some(document) = state.workspace.document_mut(document_id) {
        document.algebra_snapshot = Some((revision, snapshot));
    }
}

fn algebra_scroll_source(platform: UiPlatform) -> egui::scroll_area::ScrollSource {
    egui::scroll_area::ScrollSource {
        // Register the drag target before the first touch arrives.
        drag: if platform.touch {
            egui::scroll_area::DragScroll::Always
        } else {
            egui::scroll_area::DragScroll::OnTouch
        },
        ..Default::default()
    }
}

/// Narrow rail left by a collapsed Algebra panel, with its expand affordance.
fn show_algebra_rail(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let frame = super::glass_card_frame(ui)
        .inner_margin(egui::Margin::ZERO)
        .outer_margin(super::card_margin());
    super::glass_panel(
        ui,
        GlassSurface::Sidebar,
        frame,
        egui::Panel::left("algebra_rail")
            .show_separator_line(false)
            .exact_size(platform.side_panel_rail_width())
            .resizable(false),
        |ui| {
            let size = egui::vec2(ui.available_width(), platform.tab_strip_height());
            if ui
                .add_sized(size, egui::Button::new("▶"))
                .on_hover_text("Expand Algebra")
                .clicked()
            {
                state.algebra_collapsed = false;
            }
        },
    );
}

/// LaTeX for an object's definition, falling back to its label.
///
/// Undefined objects keep their definition text so the algebra panel shows
/// what they were meant to be, not just an error.
fn definition_latex(project: &crate::geodesic_document::Project, label: &Label) -> String {
    project.construction.definition(label).map_or_else(
        || label.to_string(),
        |definition| crate::math::algebra_latex(label, definition),
    )
}

fn show_algebra_entries(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    platform: UiPlatform,
) {
    let mut entries: Vec<_> = snapshot.iter().collect();
    entries.sort_by(|(left, _), (right, _)| natural_label_cmp(left, right));
    for (label, object) in entries {
        show_algebra_row(ui, state, math, snapshot, label, object, platform);
    }
    let mut undefined: Vec<_> = snapshot.undefined().collect();
    undefined.sort_by(|(left, _), (right, _)| natural_label_cmp(left, right));
    for (label, error) in undefined {
        let latex = definition_latex(&state.project, label);
        let color = ui.visuals().text_color();
        let _ = algebra_formula_response(
            ui,
            math,
            &latex,
            color,
            egui::Sense::hover(),
            false,
            platform,
        );
        ui.small("undefined");
        ui.colored_label(egui::Color32::from_rgb(190, 55, 55), error.to_string());
    }
}

/// Paints one algebra formula, allocating a finger-sized row on touch.
fn algebra_formula_response(
    ui: &mut egui::Ui,
    math: &crate::math::MathTypesetting,
    latex: &str,
    color: egui::Color32,
    sense: egui::Sense,
    highlight: bool,
    platform: UiPlatform,
) -> egui::Response {
    let font_size = if platform.touch { 13 } else { 11 };
    if !platform.touch {
        return ui
            .horizontal(|ui| {
                crate::math::paint_latex(ui, math, latex, color, font_size, sense, highlight)
            })
            .inner;
    }
    let formula_width = math
        .font
        .as_ref()
        .and_then(|font| crate::math::latex_size(font, latex, font_size, color))
        .map_or_else(
            || {
                ui.painter()
                    .layout_no_wrap(latex.to_owned(), egui::FontId::monospace(13.0), color)
                    .size()
                    .x
            },
            |size| size.x,
        );
    let width = ui.available_width().max(formula_width + 8.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, TOUCH_TARGET), sense);
    if highlight {
        ui.painter()
            .rect_filled(rect, 4.0, ui.visuals().selection.bg_fill);
    }
    if ui.is_rect_visible(rect) {
        paint_algebra_formula(ui, math, latex, color, rect, font_size);
    }
    response
}

/// Paints a formula left-aligned and vertically centered inside `rect`.
#[allow(
    clippy::cast_precision_loss,
    reason = "Algebra font sizes are small integers exactly representable in f32."
)]
fn paint_algebra_formula(
    ui: &egui::Ui,
    math: &crate::math::MathTypesetting,
    latex: &str,
    color: egui::Color32,
    rect: egui::Rect,
    font_size: i64,
) {
    let text_pos = egui::pos2(rect.left() + 4.0, rect.center().y);
    if let Some(font) = math.font.as_ref()
        && let Some(size) = crate::math::latex_size(font, latex, font_size, color)
    {
        let position = egui::pos2(text_pos.x, text_pos.y - size.y / 2.0);
        if crate::math::paint_latex_at(ui.painter(), font, latex, font_size, color, position) {
            return;
        }
    }
    ui.painter().text(
        text_pos,
        egui::Align2::LEFT_CENTER,
        latex,
        egui::FontId::monospace(font_size as f32),
        color,
    );
}

fn show_algebra_row(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    label: &Label,
    object: &crate::geodesic_core::GeometricObject,
    platform: UiPlatform,
) {
    let latex = definition_latex(&state.project, label);
    let selected = state.is_selected(label);
    let color = if selected {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };
    let response = algebra_formula_response(
        ui,
        math,
        &latex,
        color,
        egui::Sense::click(),
        selected,
        platform,
    );
    if response.clicked() {
        select_algebra_row(ui, state, snapshot, label);
    }
    if !state.project.is_visible(label) {
        ui.small("Hidden from canvas");
    }
    if let Some(hint) = object_hint(object) {
        ui.small(hint);
    }
}

/// Applies a click on one algebra row with the same modifier semantics as the
/// canvas, so touch latches reach algebra clicks too.
fn select_algebra_row(
    ui: &egui::Ui,
    state: &mut GuiState,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    label: &Label,
) {
    let keyboard = ui.input(|input| input.modifiers);
    let modifiers = InputModifiers::from_sources(
        keyboard.alt,
        keyboard.command || keyboard.shift,
        keyboard.shift,
        state.modifier_latch,
    );
    if state.active_tool != crate::state::ActiveTool::Move {
        crate::canvas::apply_tool_label(state, label.clone(), modifiers.alt);
    } else if modifiers.marquee {
        // Only a range selection needs the ordered labels.
        let order: Vec<_> = snapshot.iter().map(|(label, _)| label.clone()).collect();
        state.select_range(&order, label);
    } else if modifiers.extend_selection {
        state.toggle_selected(label.clone());
    } else {
        state.select_only(label.clone());
    }
}

/// Why an evaluated object is missing from the canvas, if it is.
fn object_hint(object: &crate::geodesic_core::GeometricObject) -> Option<&'static str> {
    use crate::geodesic_core::GeometricObject;
    match object {
        GeometricObject::Point(point) => renderability_hint(point.renderability()),
        GeometricObject::Line(line) => renderability_hint(line.renderability()),
        GeometricObject::Conic(conic) => conic_renderability_hint(conic.renderability()),
        GeometricObject::Segment(_)
        | GeometricObject::Ray(_)
        | GeometricObject::Vector(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::FilledPolygon(_)
        | GeometricObject::Measurement(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        algebra_formula_response, algebra_scroll_source, definition_latex, show_algebra_contents,
        show_algebra_list, show_algebra_panel,
    };
    use crate::geodesic_core::Label;
    use crate::math::MathTypesetting;
    use crate::state::{GuiState, TOUCH_TARGET, UiPlatform};
    use bevy_egui::egui;

    const LONG_FORMULA: &str = r"\mathrm{VeryLongAlgebraObjectNameVeryLongAlgebraObjectName}";

    struct FormulaFrame {
        content_width: f32,
        viewport: egui::Rect,
        offset: f32,
        row: egui::Rect,
        clicked: bool,
    }

    fn formula_frame(
        context: &egui::Context,
        math: &MathTypesetting,
        formula: &str,
        platform: UiPlatform,
        events: Vec<egui::Event>,
    ) -> FormulaFrame {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 120.0),
            )),
            events,
            ..Default::default()
        };
        let mut frame = None;
        let mut output = context.run_ui(input, |ui| {
            let scroll = egui::ScrollArea::vertical()
                .id_salt("test_algebra_scroll")
                .auto_shrink([false, false])
                .hscroll(true)
                .scroll_source(algebra_scroll_source(platform))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    algebra_formula_response(
                        ui,
                        math,
                        formula,
                        egui::Color32::WHITE,
                        egui::Sense::click(),
                        false,
                        platform,
                    )
                });
            frame = Some(FormulaFrame {
                content_width: scroll.content_size.x,
                viewport: scroll.inner_rect,
                offset: scroll.state.offset.x,
                row: scroll.inner.rect,
                clicked: scroll.inner.clicked(),
            });
        });
        output.textures_delta.clear();
        frame.expect("formula frame")
    }

    #[test]
    fn touch_formula_width_provides_scroll_range_for_typeset_and_fallback() {
        let math = MathTypesetting::load();
        let missing_font = MathTypesetting { font: None };
        let platform = UiPlatform { touch: true };
        assert!(math.font.is_some(), "embedded math font must load");
        let invalid = r"\notarealcommand{VeryLongAlgebraObjectNameVeryLongAlgebraObjectName}";
        assert!(
            crate::math::latex_size(
                math.font.as_ref().expect("font"),
                invalid,
                13,
                egui::Color32::WHITE,
            )
            .is_none(),
            "invalid formula must exercise the fallback",
        );

        for (typesetting, formula) in [
            (&math, LONG_FORMULA),
            (&math, invalid),
            (&missing_font, LONG_FORMULA),
        ] {
            let context = egui::Context::default();
            for _ in 0..3 {
                let frame = formula_frame(&context, typesetting, formula, platform, vec![]);
                assert!(
                    frame.content_width > frame.viewport.width() + 30.0,
                    "{formula}: content {} viewport {}",
                    frame.content_width,
                    frame.viewport.width(),
                );
                assert_eq!(frame.row.height(), TOUCH_TARGET);
            }
        }
        let context = egui::Context::default();
        let frame = formula_frame(&context, &math, "A", platform, vec![]);
        assert!(frame.content_width <= frame.viewport.width() + 1.0);
        assert_eq!(frame.row.height(), TOUCH_TARGET);
    }

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn sidebar_toggle_position(platform: UiPlatform) -> egui::Pos2 {
        let margin = crate::state::SIDE_PANEL_MARGIN;
        if platform.touch {
            egui::pos2(margin + 2.0, margin + 2.0)
        } else {
            egui::pos2(
                margin + (platform.side_panel_rail_width() - 2.0 * margin) / 2.0,
                margin + platform.tab_strip_height() / 2.0,
            )
        }
    }

    #[test]
    fn sidebar_toggle_uses_the_same_top_position_in_both_states() {
        for touch in [true, false] {
            let context = egui::Context::default();
            let mut state = GuiState::default();
            let math = MathTypesetting::load();
            let platform = UiPlatform { touch };
            let pos = sidebar_toggle_position(platform);
            let mut run = |events| {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(500.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    show_algebra_panel(ui, &mut state, &math, platform);
                });
                output.textures_delta.clear();
                state.algebra_collapsed
            };
            run(vec![]);
            run(vec![]);
            run(vec![
                egui::Event::PointerMoved(pos),
                pointer_button(pos, true),
            ]);
            assert!(
                run(vec![pointer_button(pos, false)]),
                "collapse touch={touch}",
            );
            run(vec![]);
            run(vec![
                egui::Event::PointerMoved(pos),
                pointer_button(pos, true),
            ]);
            assert!(
                !run(vec![pointer_button(pos, false)]),
                "expand touch={touch}",
            );
        }
    }

    fn drag_pointer<T>(
        run: &mut impl FnMut(Vec<egui::Event>) -> T,
        start: egui::Pos2,
        end: egui::Pos2,
        touch: bool,
    ) -> T {
        let mut press = vec![
            egui::Event::PointerMoved(start),
            pointer_button(start, true),
        ];
        if touch {
            press.insert(0, touch_event(start, egui::TouchPhase::Start));
        }
        run(press);
        let mut drag = vec![egui::Event::PointerMoved(end)];
        if touch {
            drag.insert(0, touch_event(end, egui::TouchPhase::Move));
        }
        run(drag);
        let mut release = vec![pointer_button(end, false)];
        if touch {
            release.insert(0, touch_event(end, egui::TouchPhase::End));
            release.push(egui::Event::PointerGone);
        }
        run(release)
    }

    fn divider_frame(
        context: &egui::Context,
        state: &mut GuiState,
        math: &MathTypesetting,
        platform: UiPlatform,
        height: f32,
        events: Vec<egui::Event>,
    ) -> Option<egui::Rect> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(300.0, height),
            )),
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            if state.algebra_collapsed {
                show_algebra_panel(ui, state, math, platform);
            } else {
                show_algebra_contents(ui, state, math, platform);
            }
        });
        output.textures_delta.clear();
        egui::containers::panel::PanelState::load(context, egui::Id::new("lisp_section"))
            .map(|state| state.outer_rect)
    }

    #[test]
    fn divider_drag_works_on_first_touch_and_with_mouse() {
        for touch in [true, false] {
            let context = egui::Context::default();
            let mut state = GuiState::default();
            let project = crate::geodesic_io::load("(geodesic 6 (point A 0 0))").expect("project");
            state.workspace.active_mut().replace_project(project);
            let math = MathTypesetting::load();
            let platform = UiPlatform { touch };
            let original_source = state.lisp_draft.source.clone();
            let mut run = |events| {
                divider_frame(&context, &mut state, &math, platform, 600.0, events)
                    .expect("expanded editor panel")
            };
            let initial = run(vec![]);
            run(vec![]);
            let start = egui::pos2(150.0, initial.bottom() + if touch { 12.0 } else { 0.0 });
            let end = start + egui::vec2(0.0, 70.0);
            let resized = drag_pointer(&mut run, start, end, touch);
            assert!(
                resized.height() > initial.height() + 40.0,
                "touch={touch}: {initial:?} -> {resized:?}",
            );
            assert_eq!(state.lisp_draft.source, original_source);
            assert_eq!(state.selection(), [] as [Label; 0]);
        }
    }

    #[test]
    fn divider_keeps_room_for_algebra_on_small_screens_and_disappears_when_collapsed() {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let math = MathTypesetting::load();
        let platform = UiPlatform { touch: true };
        let mut run = |events| {
            divider_frame(&context, &mut state, &math, platform, 250.0, events)
                .expect("expanded editor panel")
        };
        let initial = run(vec![]);
        run(vec![]);
        let start = egui::pos2(150.0, initial.bottom());
        let end = egui::pos2(150.0, 245.0);
        let resized = drag_pointer(&mut run, start, end, true);
        assert!(resized.bottom() <= 172.0, "{resized:?}");
        let maximum_height = resized.height();
        let start = egui::pos2(150.0, resized.bottom());
        let end = egui::pos2(150.0, 1.0);
        let resized = drag_pointer(&mut run, start, end, true);
        assert!(
            resized.height() >= 90.0 && resized.height() < maximum_height - 3.0,
            "{resized:?}",
        );

        let collapsed_context = egui::Context::default();
        let mut collapsed = GuiState {
            algebra_collapsed: true,
            ..GuiState::default()
        };
        assert!(
            divider_frame(
                &collapsed_context,
                &mut collapsed,
                &math,
                platform,
                220.0,
                vec![],
            )
            .is_none(),
            "collapsed panel must not create a divider",
        );
    }

    #[test]
    fn divider_remains_draggable_at_220_points() {
        let small_context = egui::Context::default();
        let mut small = GuiState::default();
        let math = MathTypesetting::load();
        let platform = UiPlatform { touch: true };
        let mut small_run = |events| {
            divider_frame(&small_context, &mut small, &math, platform, 220.0, events)
                .expect("small editor panel")
        };
        let small_editor = small_run(vec![]);
        small_run(vec![]);
        let start = egui::pos2(150.0, small_editor.bottom());
        let maximum = drag_pointer(&mut small_run, start, egui::pos2(150.0, 215.0), true);
        assert!(maximum.bottom() <= 142.0, "{maximum:?}");
        let start = egui::pos2(150.0, maximum.bottom());
        let minimum = drag_pointer(&mut small_run, start, egui::pos2(150.0, 1.0), true);
        assert!(
            minimum.height() < maximum.height() - 3.0,
            "220-point divider did not move: {maximum:?} -> {minimum:?}",
        );
    }

    fn touch_event(pos: egui::Pos2, phase: egui::TouchPhase) -> egui::Event {
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        }
    }

    #[test]
    fn touch_drag_scrolls_without_clicking_and_row_remains_clickable() {
        let context = egui::Context::default();
        let math = MathTypesetting::load();
        let platform = UiPlatform { touch: true };
        let run = |events| formula_frame(&context, &math, LONG_FORMULA, platform, events);
        for _ in 0..3 {
            run(vec![]);
        }
        let start = egui::pos2(150.0, 18.0);
        let end = egui::pos2(65.0, 18.0);
        run(vec![
            touch_event(start, egui::TouchPhase::Start),
            egui::Event::PointerMoved(start),
            pointer_button(start, true),
        ]);
        let dragged = run(vec![
            touch_event(end, egui::TouchPhase::Move),
            egui::Event::PointerMoved(end),
        ]);
        let released = run(vec![
            touch_event(end, egui::TouchPhase::End),
            pointer_button(end, false),
            egui::Event::PointerGone,
        ]);
        assert!(
            dragged.offset > 0.0 || released.offset > 0.0,
            "drag did not scroll",
        );
        assert!(
            !dragged.clicked && !released.clicked,
            "drag selected the row",
        );

        let click = egui::pos2(100.0, 18.0);
        run(vec![
            touch_event(click, egui::TouchPhase::Start),
            egui::Event::PointerMoved(click),
            pointer_button(click, true),
        ]);
        let clicked = run(vec![
            touch_event(click, egui::TouchPhase::End),
            pointer_button(click, false),
            egui::Event::PointerGone,
        ]);
        assert!(clicked.offset > 0.0, "click lost the scroll position");
        assert!(clicked.clicked, "row must remain clickable after scrolling");
    }

    fn list_frame(
        context: &egui::Context,
        state: &mut GuiState,
        math: &MathTypesetting,
        label: &Label,
        events: Vec<egui::Event>,
    ) -> (f32, bool) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 120.0),
            )),
            events,
            ..Default::default()
        };
        let mut offset = None;
        let mut output = context.run_ui(input, |ui| {
            let id = ui.make_persistent_id(egui::IdSalt::new("algebra_scroll"));
            show_algebra_list(ui, state, math, UiPlatform { touch: true });
            offset = egui::scroll_area::State::load(ui.ctx(), id).map(|state| state.offset.x);
        });
        output.textures_delta.clear();
        (
            offset.expect("algebra scroll state"),
            state.is_selected(label),
        )
    }

    #[test]
    fn touch_drag_then_tap_selects_the_scrolled_object() {
        let context = egui::Context::default();
        let math = MathTypesetting::load();
        let label =
            Label::parse("VeryLongAlgebraObjectNameVeryLongAlgebraObjectName").expect("label");
        let project = crate::geodesic_io::load(
            "(geodesic 6 (point VeryLongAlgebraObjectNameVeryLongAlgebraObjectName 0 0))",
        )
        .expect("project");
        let mut state = GuiState::default();
        state.workspace.active_mut().replace_project(project);
        let mut run = |events| list_frame(&context, &mut state, &math, &label, events);
        for _ in 0..3 {
            run(vec![]);
        }
        let start = egui::pos2(150.0, 18.0);
        let end = egui::pos2(65.0, 18.0);
        let (offset, selected) = drag_pointer(&mut run, start, end, true);
        assert!(offset > 0.0, "the algebra list did not scroll");
        assert!(!selected, "dragging must not select an object");
        let pos = egui::pos2(100.0, 18.0);
        run(vec![
            touch_event(pos, egui::TouchPhase::Start),
            egui::Event::PointerMoved(pos),
            pointer_button(pos, true),
        ]);
        let (offset, selected) = run(vec![
            touch_event(pos, egui::TouchPhase::End),
            pointer_button(pos, false),
            egui::Event::PointerGone,
        ]);
        assert!(offset > 0.0, "tap lost the scroll position");
        assert!(selected, "tap must select the scrolled object");
    }

    #[test]
    fn desktop_formula_scrolls_with_horizontal_wheel_and_scrollbar() {
        let context = egui::Context::default();
        let math = MathTypesetting::load();
        let platform = UiPlatform { touch: false };
        let run = |events| formula_frame(&context, &math, LONG_FORMULA, platform, events);
        for _ in 0..3 {
            run(vec![]);
        }
        let frame = run(vec![
            egui::Event::PointerMoved(egui::pos2(80.0, 20.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(-80.0, 0.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert!(frame.content_width > frame.viewport.width());
        assert!(frame.offset > 0.0, "horizontal wheel did not scroll");

        let bar = egui::pos2(frame.viewport.right() - 5.0, frame.viewport.bottom() - 3.0);
        run(vec![
            egui::Event::PointerMoved(bar),
            pointer_button(bar, true),
        ]);
        let released = run(vec![pointer_button(bar, false)]);
        assert!(
            released.offset > frame.offset,
            "scrollbar did not advance: {} -> {}",
            frame.offset,
            released.offset,
        );
    }

    #[test]
    fn undefined_objects_keep_their_definition() {
        // A circle through three collinear points has no value.
        let project = crate::geodesic_io::load(
            "(geodesic 6 (point A 0 0) (point B 1 0) (point C 2 0) (circle_three_points k A B C))",
        )
        .expect("project");
        let snapshot = project.construction.evaluate().expect("snapshot");
        let label = Label::parse("k").expect("label");
        assert!(
            snapshot
                .undefined()
                .any(|(undefined, _)| undefined == &label),
            "expected k to be undefined",
        );
        let latex = definition_latex(&project, &label);
        assert!(latex.contains('k'), "{latex}");
        assert!(latex.contains("Circle"), "{latex}");
    }
}
