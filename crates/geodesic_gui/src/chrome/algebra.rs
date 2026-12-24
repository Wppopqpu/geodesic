use bevy_egui::egui;
use geodesic_core::{Label, natural_label_cmp};

use super::glass::GlassSurface;
use super::touch;
use crate::state::{GuiState, InputModifiers, TOUCH_TARGET, UiPlatform};

fn conic_renderability_hint(
    classification: geodesic_core::ConicRenderability,
) -> Option<&'static str> {
    use geodesic_core::ConicRenderability;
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

/// Lisp project-data editor with its own vertical scrolling.
///
/// The section height comes from the enclosing resizable panel, so editing
/// never moves the divider between the editor and the algebra list. The
/// validation status stays pinned below the scrolling text.
fn show_lisp_editor(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    ui.label("Project data (Lisp)");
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

/// Expanded Algebra panel: the Lisp editor above the object list.
fn show_algebra_contents(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    platform: UiPlatform,
) {
    let lisp_height = if platform.touch { 260.0 } else { 240.0 };
    egui::Panel::top("lisp_section")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 2)))
        .resizable(true)
        .default_size(lisp_height)
        .min_size(90.0)
        .show(ui, |ui| show_lisp_editor(ui, state, platform));
    ui.horizontal(|ui| {
        ui.heading("Algebra");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("◀").on_hover_text("Collapse Algebra").clicked() {
                state.algebra_collapsed = true;
            }
        });
    });
    ui.separator();
    show_algebra_list(ui, state, math, platform);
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
fn definition_latex(project: &geodesic_document::Project, label: &Label) -> String {
    project.construction.definition(label).map_or_else(
        || label.to_string(),
        |definition| crate::math::algebra_latex(label, definition),
    )
}

fn show_algebra_entries(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    snapshot: &geodesic_core::GeometrySnapshot,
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
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), TOUCH_TARGET), sense);
    if highlight {
        ui.painter()
            .rect_filled(rect, 4.0, ui.visuals().selection.bg_fill);
    }
    paint_algebra_formula(ui, math, latex, color, rect, font_size);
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
    snapshot: &geodesic_core::GeometrySnapshot,
    label: &Label,
    object: &geodesic_core::GeometricObject,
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
    snapshot: &geodesic_core::GeometrySnapshot,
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
fn object_hint(object: &geodesic_core::GeometricObject) -> Option<&'static str> {
    use geodesic_core::GeometricObject;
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
    use super::definition_latex;
    use geodesic_core::Label;

    #[test]
    fn undefined_objects_keep_their_definition() {
        // A circle through three collinear points has no value.
        let project = geodesic_io::load(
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
