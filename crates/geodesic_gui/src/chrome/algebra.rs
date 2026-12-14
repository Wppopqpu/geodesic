use bevy_egui::egui;

use crate::state::GuiState;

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

/// Lisp project-data editor with its own vertical scrolling.
///
/// The section height comes from the enclosing resizable panel, so editing
/// never moves the divider between the editor and the algebra list. The
/// validation status stays pinned below the scrolling text.
fn show_lisp_editor(ui: &mut egui::Ui, state: &mut GuiState) {
    ui.label("Project data (Lisp)");
    egui::Panel::bottom("lisp_status").show(ui, |ui| match &state.lisp_draft.state {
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
    });
    egui::CentralPanel::default().show(ui, |ui| {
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
            state.algebra_width = ui.max_rect().width();
            egui::Panel::top("lisp_section")
                .resizable(true)
                .default_size(240.0)
                .min_size(90.0)
                .show(ui, |ui| {
                    show_lisp_editor(ui, state);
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
                                        math,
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
}
