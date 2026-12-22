//! Floating controls for the marking tool.

use bevy_egui::egui;

use crate::state::{ActiveTool, GuiState};

/// Shows the mark-type selector while the marking tool is active.
pub(super) fn show_mark_window(context: &egui::Context, state: &mut GuiState) {
    if state.active_tool != ActiveTool::Mark {
        return;
    }
    egui::Window::new("Mark incidences")
        .resizable(false)
        .collapsible(false)
        .default_pos(egui::pos2(12.0, 48.0))
        .show(context, |ui| {
            ui.label("Mark type");
            for kind in [
                geodesic_document::MarkKind::Ordinary,
                geodesic_document::MarkKind::Trivial,
                geodesic_document::MarkKind::Ignored,
            ] {
                ui.radio_value(&mut state.mark_kind, kind, mark_kind_name(kind));
            }
            ui.separator();
            if let Some(pending) = &state.mark_pending {
                ui.label(format!("Pending: {}", pending.label));
            } else {
                ui.weak("Click a point and a trajectory, in either order.");
            }
            ui.weak("Automatic marks come from the construction.");
            if ui.button("Done").clicked() {
                state.set_active_tool(ActiveTool::Move);
                state.mark_pending = None;
            }
        });
}

const fn mark_kind_name(kind: geodesic_document::MarkKind) -> &'static str {
    match kind {
        geodesic_document::MarkKind::Ordinary => "ordinary",
        geodesic_document::MarkKind::Trivial => "trivial",
        geodesic_document::MarkKind::Ignored => "ignored",
    }
}
