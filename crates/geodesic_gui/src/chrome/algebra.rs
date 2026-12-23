use bevy_egui::egui;
use geodesic_core::{Label, natural_label_cmp};

use crate::state::{GuiState, InputModifiers};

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
fn show_lisp_editor(ui: &mut egui::Ui, state: &mut GuiState) {
    ui.label("Project data (Lisp)");
    show_lisp_status(ui, state);
    egui::CentralPanel::default().show(ui, |ui| show_lisp_text_editor(ui, state));
}

/// Scrolling source editor above the pinned status bar.
fn show_lisp_text_editor(ui: &mut egui::Ui, state: &mut GuiState) {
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
                let now = ui.input(|input| input.time);
                state.edit_lisp_draft(now);
            }
        });
}

/// Validation status pinned below the Lisp editor.
fn show_lisp_status(ui: &mut egui::Ui, state: &mut GuiState) {
    use crate::state::LispDraftState;
    egui::Panel::bottom("lisp_status").show(ui, |ui| match &state.lisp_draft.state {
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
) {
    egui::Panel::left("algebra")
        .default_size(state.algebra_width)
        .min_size(160.0)
        .resizable(true)
        .show(ui, |ui| {
            let width = ui.max_rect().width();
            if (state.algebra_width - width).abs() > f32::EPSILON {
                state.algebra_width = width;
            }
            egui::Panel::top("lisp_section")
                .resizable(true)
                .default_size(240.0)
                .min_size(90.0)
                .show(ui, |ui| {
                    show_lisp_editor(ui, state);
                });
            ui.horizontal(|ui| {
                ui.heading("Algebra");
                if ui
                    .add_enabled(
                        state.selected.is_some(),
                        egui::Button::new("Delete selected"),
                    )
                    .clicked()
                {
                    crate::canvas::delete_selection(state);
                }
            });
            ui.separator();
            let content_height = ui.available_height();
            egui::ScrollArea::vertical()
                .id_salt("algebra_scroll")
                .auto_shrink([false, false])
                .hscroll(true)
                .max_height(content_height)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| match state.project.construction.evaluate() {
                    Ok(snapshot) => show_algebra_entries(ui, state, math, &snapshot),
                    Err(error) => {
                        ui.colored_label(egui::Color32::RED, error.to_string());
                    }
                });
        });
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
) {
    let mut entries: Vec<_> = snapshot.iter().collect();
    entries.sort_by(|(left, _), (right, _)| natural_label_cmp(left, right));
    for (label, object) in entries {
        show_algebra_row(ui, state, math, snapshot, label, object);
    }
    let mut undefined: Vec<_> = snapshot.undefined().collect();
    undefined.sort_by(|(left, _), (right, _)| natural_label_cmp(left, right));
    for (label, error) in undefined {
        let latex = definition_latex(&state.project, label);
        let color = ui.visuals().text_color();
        ui.horizontal(|ui| {
            crate::math::paint_latex(ui, math, &latex, color, 11, egui::Sense::hover(), false);
        });
        ui.small("undefined");
        ui.colored_label(egui::Color32::from_rgb(190, 55, 55), error.to_string());
    }
}

fn show_algebra_row(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    math: &crate::math::MathTypesetting,
    snapshot: &geodesic_core::GeometrySnapshot,
    label: &Label,
    object: &geodesic_core::GeometricObject,
) {
    let latex = definition_latex(&state.project, label);
    let selected = state.is_selected(label);
    let color = if selected {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };
    let response = ui
        .horizontal(|ui| {
            crate::math::paint_latex(ui, math, &latex, color, 11, egui::Sense::click(), selected)
        })
        .inner;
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
