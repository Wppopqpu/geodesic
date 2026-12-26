//! Shared evaluated snapshots for the canvas panes.
//!
//! A document shown in both panes is evaluated once per revision; the result
//! lives on the document and both painters read it.

use bevy::prelude::*;

use crate::state::{DocumentId, DragPreview, GuiState};

/// Evaluates a document with an optional drag preview applied.
pub(crate) fn preview_snapshot_from(
    document: &crate::state::Document,
    preview: Option<&DragPreview>,
) -> Option<crate::geodesic_core::GeometrySnapshot> {
    let Some(preview) = preview else {
        return document.project.construction.evaluate().ok();
    };
    document
        .project
        .construction
        .evaluate_preview(preview.command())
        .ok()
}

/// Evaluates the active document with any active drag preview applied.
#[cfg(test)]
pub(crate) fn preview_snapshot(state: &GuiState) -> Option<crate::geodesic_core::GeometrySnapshot> {
    preview_snapshot_from(state.workspace.active(), state.pointer().preview.as_ref())
}

/// Keeps every visible document's shared preview snapshot current.
///
/// A document shown in both panes is evaluated once. The snapshot is cached
/// per document revision and drag preview; unchanged previews reuse the result.
pub(crate) fn refresh_preview_snapshots(mut state: ResMut<GuiState>) {
    for request in preview_requests(&state) {
        refresh_document_snapshot(&mut state, request);
    }
}

type PreviewRequest = (
    DocumentId,
    Option<DragPreview>,
    Option<crate::geodesic_core::Construction>,
);

fn preview_requests(state: &GuiState) -> Vec<PreviewRequest> {
    // One request per document; a drag preview from either pane wins so the
    // document is evaluated once and both panes show it.
    let mut requests: Vec<PreviewRequest> = Vec::new();
    for slot in state.workspace.panes().visible_slots() {
        let pane = state.pane(slot);
        let preview_construction = pane
            .pointer
            .dragging
            .as_ref()
            .and_then(|gesture| gesture.preview_construction.clone());
        if let Some((_, preview, construction)) =
            requests.iter_mut().find(|(id, _, _)| *id == pane.document)
        {
            if preview.is_none() {
                preview.clone_from(&pane.pointer.preview);
                *construction = preview_construction;
            }
        } else {
            requests.push((
                pane.document,
                pane.pointer.preview.clone(),
                preview_construction,
            ));
        }
    }
    requests
}

fn refresh_document_snapshot(state: &mut GuiState, request: PreviewRequest) {
    let (id, preview, preview_construction) = request;
    let Some(document) = state.workspace.document_mut(id) else {
        return;
    };
    let key = (document.edit_revision, preview);
    // A drag construction carries branch anchors that are not represented by
    // DragPreview, so active drag frames must bypass the coordinate cache.
    if preview_construction.is_none() && document.preview_source.as_ref() == Some(&key) {
        return;
    }
    document.preview_snapshot =
        snapshot_for_request(document, key.1.as_ref(), preview_construction.as_ref());
    document.preview_source = Some(key);
    document.preview_revision = document.preview_revision.wrapping_add(1);
}

fn snapshot_for_request(
    document: &crate::state::Document,
    preview: Option<&DragPreview>,
    preview_construction: Option<&crate::geodesic_core::Construction>,
) -> Option<crate::geodesic_core::GeometrySnapshot> {
    if let Some(construction) = preview_construction {
        return evaluate_construction(construction);
    }
    if preview.is_some() {
        // Keep the last branch-carrying frame if a transient preview
        // construction error left no replacement construction.
        return document
            .preview_snapshot
            .clone()
            .or_else(|| preview_snapshot_from(document, preview));
    }
    preview_snapshot_from(document, preview)
}

fn evaluate_construction(
    construction: &crate::geodesic_core::Construction,
) -> Option<crate::geodesic_core::GeometrySnapshot> {
    construction.evaluate().ok()
}

#[cfg(test)]
mod tests {
    use super::refresh_preview_snapshots;
    use crate::geodesic_core::{Label, ProjectivePoint};
    use crate::state::{DocumentId, DragPreview, GuiState, PaneSlot};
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
        state.replace_project(
            crate::geodesic_io::load("(geodesic 1 (point A 1 2))").expect("project"),
        );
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

    #[test]
    fn hidden_document_reuses_its_snapshot_until_edited() {
        let mut app = App::new();
        app.insert_resource(GuiState::default());
        app.add_systems(Update, refresh_preview_snapshots);
        app.update();
        let first_id = app.world().resource::<GuiState>().workspace.active_id();
        let first_revision = preview_revision(&app, first_id);

        let second_id = app
            .world_mut()
            .resource_mut::<GuiState>()
            .workspace
            .new_untitled();
        app.update();
        {
            let mut state = app.world_mut().resource_mut::<GuiState>();
            assert!(state.workspace.activate(first_id));
        }
        app.update();
        assert_eq!(preview_revision(&app, first_id), first_revision);

        {
            let mut state = app.world_mut().resource_mut::<GuiState>();
            assert!(state.workspace.activate(second_id));
            state
                .workspace
                .document_mut(first_id)
                .expect("document")
                .sync_lisp_draft();
        }
        app.update();
        assert_eq!(preview_revision(&app, first_id), first_revision);
        assert!(
            app.world_mut()
                .resource_mut::<GuiState>()
                .workspace
                .activate(first_id),
        );
        app.update();
        assert_ne!(preview_revision(&app, first_id), first_revision);
    }

    #[test]
    fn unchanged_drag_preview_reuses_the_snapshot() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load("(geodesic 1 (point A 0 0))").expect("project"),
        );
        let id = state.workspace.active_id();
        let label = Label::parse("A").expect("label");
        state.active_pane_mut().pointer.preview = Some(DragPreview::Point {
            label: label.clone(),
            point: ProjectivePoint::real_affine(1.0, 2.0),
        });
        let mut app = App::new();
        app.insert_resource(state);
        app.add_systems(Update, refresh_preview_snapshots);
        app.update();
        let first = preview_revision(&app, id);
        app.update();
        assert_eq!(preview_revision(&app, id), first);

        app.world_mut()
            .resource_mut::<GuiState>()
            .active_pane_mut()
            .pointer
            .preview = Some(DragPreview::Point {
            label,
            point: ProjectivePoint::real_affine(2.0, 3.0),
        });
        app.update();
        let moved = preview_revision(&app, id);
        assert_ne!(moved, first);
        app.world_mut()
            .resource_mut::<GuiState>()
            .active_pane_mut()
            .pointer
            .preview = None;
        app.update();
        assert_ne!(preview_revision(&app, id), moved);
    }
}
