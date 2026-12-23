//! Shared evaluated snapshots for the canvas panes.
//!
//! A document shown in both panes is evaluated once per revision; the result
//! lives on the document and both painters read it.

use bevy::prelude::*;
use geodesic_core::{GeoCommand, LocusParameter};

use crate::state::{DocumentId, DragPreview, GuiState};

/// Evaluates a document with an optional drag preview applied.
pub(crate) fn preview_snapshot_from(
    document: &crate::state::Document,
    preview: Option<&DragPreview>,
) -> Option<geodesic_core::GeometrySnapshot> {
    let Some(preview) = preview else {
        return document.project.construction.evaluate().ok();
    };
    let command = match preview {
        DragPreview::Point { label, point } => GeoCommand::MovePoint {
            label: label.clone(),
            point: *point,
        },
        DragPreview::Line { label, line } => GeoCommand::MoveLine {
            label: label.clone(),
            line: *line,
        },
        DragPreview::ConstrainedPoint {
            label, parameter, ..
        } => GeoCommand::MovePointOnLocus {
            label: label.clone(),
            parameter: LocusParameter::real(*parameter),
        },
        DragPreview::Polygon { label, delta } => GeoCommand::TranslateFilledPolygon {
            label: label.clone(),
            dx: f64::from(delta.x),
            dy: f64::from(delta.y),
        },
    };
    document.project.construction.evaluate_preview(command).ok()
}

/// Evaluates the active document with any active drag preview applied.
#[cfg(test)]
pub(crate) fn preview_snapshot(state: &GuiState) -> Option<geodesic_core::GeometrySnapshot> {
    preview_snapshot_from(state.workspace.active(), state.pointer().preview.as_ref())
}

/// Keeps every visible document's shared preview snapshot current.
///
/// A document shown in both panes is evaluated once. The snapshot is cached
/// per document revision; while a drag preview is active it follows the
/// pointer and is refreshed every frame.
pub(crate) fn refresh_preview_snapshots(
    mut state: ResMut<GuiState>,
    mut evaluated: Local<Vec<(DocumentId, u64, bool)>>,
) {
    // One request per document; a drag preview from either pane wins so the
    // document is evaluated once and both panes show it.
    let mut requests: Vec<(DocumentId, Option<DragPreview>)> = Vec::new();
    for slot in state.workspace.panes().visible_slots() {
        let pane = state.pane(slot);
        if let Some((_, preview)) = requests.iter_mut().find(|(id, _)| *id == pane.document) {
            if preview.is_none() {
                preview.clone_from(&pane.pointer.preview);
            }
        } else {
            requests.push((pane.document, pane.pointer.preview.clone()));
        }
    }
    let mut next = Vec::with_capacity(requests.len());
    for (id, preview) in requests {
        let revision = state
            .workspace
            .document(id)
            .map_or(0, |document| document.edit_revision);
        let has_preview = preview.is_some();
        let key = (id, revision, has_preview);
        if !has_preview && evaluated.contains(&key) {
            next.push(key);
            continue;
        }
        if let Some(document) = state.workspace.document_mut(id) {
            let snapshot = preview_snapshot_from(document, preview.as_ref());
            document.preview_snapshot = snapshot;
            document.preview_revision = document.preview_revision.wrapping_add(1);
        }
        next.push(key);
    }
    *evaluated = next;
}

#[cfg(test)]
mod tests {
    use super::refresh_preview_snapshots;
    use crate::state::{DocumentId, GuiState, PaneSlot};
    use bevy::app::App;
    use bevy::prelude::Update;

    /// The shared snapshot revision of one document.
    fn preview_revision(app: &App, id: DocumentId) -> u64 {
        app.world()
            .resource::<GuiState>()
            .workspace
            .document(id)
            .expect("document")
            .preview_revision
    }

    #[test]
    fn a_document_shown_in_both_panes_is_evaluated_once_per_revision() {
        let mut state = GuiState::default();
        state.set_right_pane_visible(true);
        let id = state.workspace.active_id();
        state.workspace.panes_mut().assign(PaneSlot::Right, id);
        state.replace_project(geodesic_io::load("(geodesic 1 (point A 1 2))").expect("project"));
        let mut app = App::new();
        app.insert_resource(state);
        app.add_systems(Update, refresh_preview_snapshots);

        app.update();
        let first = preview_revision(&app, id);
        assert!(
            app.world()
                .resource::<GuiState>()
                .workspace
                .document(id)
                .expect("document")
                .preview_snapshot
                .is_some(),
        );

        // Nothing changed: the cached revision is kept.
        app.update();
        assert_eq!(preview_revision(&app, id), first);

        // A document edit invalidates the shared snapshot.
        app.world_mut().resource_mut::<GuiState>().sync_lisp_draft();
        app.update();
        assert_ne!(preview_revision(&app, id), first);
    }
}
