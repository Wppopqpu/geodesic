//! Floating controls for the marking tool.

use bevy_egui::egui;

use super::{glass, touch};
use crate::state::{ActiveTool, GuiState, TOUCH_TARGET, UiPlatform};

/// Shows the mark-type selector while the marking tool is active.
pub(super) fn show_mark_window(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    if state.active_tool != ActiveTool::Mark {
        return;
    }
    let id = egui::Id::new("mark_window");
    let mut window = egui::Window::new(state.text("mark-incidences"))
        .id(id)
        .frame(super::glass_window_frame(context))
        .resizable(false)
        .collapsible(true)
        .default_pos(touch::window_default_pos(platform));
    if platform.touch {
        window = window.constrain_to(touch::available_rect(context, platform));
    }
    glass::window_backdrop(context, id, window, |ui| {
        let mut contents = |ui: &mut egui::Ui| {
            ui.label(state.text("mark-type"));
            for kind in [
                crate::geodesic_document::MarkKind::Ordinary,
                crate::geodesic_document::MarkKind::Trivial,
                crate::geodesic_document::MarkKind::Ignored,
            ] {
                ui.radio_value(&mut state.mark_kind, kind, mark_kind_name(kind));
            }
            ui.separator();
            if let Some(pending) = &state.mark_pending {
                ui.label(state.text_args("pending-label", &[("label", pending.label.to_string())]));
            } else {
                ui.weak(state.text("mark-help"));
            }
            ui.weak(state.text("automatic-marks"));
            if ui.button(state.text("done")).clicked() {
                state.set_active_tool(ActiveTool::Move);
                state.mark_pending = None;
            }
        };
        if platform.touch {
            let height =
                (touch::available_rect(context, platform).height() - 120.0).max(TOUCH_TARGET);
            egui::ScrollArea::vertical()
                .id_salt("mark_window_scroll")
                .max_height(height)
                .show(ui, contents);
        } else {
            contents(ui);
        }
    });
}

const fn mark_kind_name(kind: crate::geodesic_document::MarkKind) -> &'static str {
    match kind {
        crate::geodesic_document::MarkKind::Ordinary => "ordinary",
        crate::geodesic_document::MarkKind::Trivial => "trivial",
        crate::geodesic_document::MarkKind::Ignored => "ignored",
    }
}
