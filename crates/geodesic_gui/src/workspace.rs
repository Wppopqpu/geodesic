//! Open project documents and the tab-ordered workspace that holds them.

use std::collections::BTreeSet;

use crate::geodesic_core::Label;
use crate::geodesic_document::Project;

use crate::file_service::FileLocation;
use crate::history::{DocumentSnapshot, History};
use crate::pane::{DragPreview, Pane, PaneSet, PaneSlot};

/// Stable identity of one open document in a [`Workspace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct DocumentId(u64);

/// One open project and everything that belongs to editing it.
///
/// Per-document state lives here instead of on [`GuiState`], so switching tabs
/// switches the project, selection, tool input and undo history together.
#[allow(
    clippy::struct_field_names,
    reason = "document_name is the established UI name for the platform display name."
)]
pub(crate) struct Document {
    pub(crate) id: DocumentId,
    pub(crate) project: Project,
    /// Display name of the persisted project, if it has been opened or saved.
    /// Platform backends own the real path or content URI behind it.
    pub(crate) document_name: Option<String>,
    /// Opaque platform location used by ordinary Save.
    pub(crate) file_location: Option<FileLocation>,
    /// Editable document text, separate from the validated formal project.
    pub(crate) lisp_draft: LispDraft,
    pub(crate) selected: Option<Label>,
    /// Additional selected labels beyond the primary selection.
    pub(crate) extra_selected: BTreeSet<Label>,
    /// Last label clicked without a range modifier, used by shift-range selection.
    pub(crate) selection_anchor: Option<Label>,
    /// One linear undo and redo history across construction and style edits.
    pub(crate) history: History,
    /// Latest evaluated view with any drag preview applied, shared by the
    /// painter, captions, and panels so each frame evaluates it once.
    pub(crate) preview_snapshot: Option<crate::geodesic_core::GeometrySnapshot>,
    /// Monotonic revision of `preview_snapshot`, so pane paint caches notice a
    /// shared snapshot change even when the pointer is in the other pane.
    pub(crate) preview_revision: u64,
    /// Project revision and drag preview used to produce `preview_snapshot`.
    pub(crate) preview_source: Option<(u64, Option<DragPreview>)>,
    /// Cached formal evaluation for the algebra panel, excluding drag previews.
    pub(crate) algebra_snapshot:
        Option<(u64, Result<crate::geodesic_core::GeometrySnapshot, String>)>,
    pub(crate) tool_inputs: Vec<Label>,
    /// First object chosen by the marking tool, awaiting its counterpart.
    pub(crate) mark_pending: Option<MarkPending>,
    /// Monotonic revision of the formal project, bumped by every edit.
    pub(crate) edit_revision: u64,
    /// Revision last written to a document or adopted when one opened.
    pub(crate) persisted_revision: u64,
}

impl Document {
    fn new(id: DocumentId) -> Self {
        Self {
            id,
            project: Project::default(),
            document_name: None,
            file_location: None,
            lisp_draft: LispDraft::default(),
            selected: None,
            extra_selected: BTreeSet::new(),
            selection_anchor: None,
            history: History::default(),
            preview_snapshot: None,
            preview_revision: 0,
            preview_source: None,
            algebra_snapshot: None,
            tool_inputs: Vec::new(),
            mark_pending: None,
            edit_revision: 0,
            persisted_revision: 0,
        }
    }

    /// Name shown on the document tab.
    pub(crate) fn title(&self) -> &str {
        self.document_name.as_deref().unwrap_or("Untitled")
    }

    /// Whether replacing this document's content would lose nothing.
    fn is_pristine(&self) -> bool {
        self.document_name.is_none()
            && self.project == Project::default()
            && !self.is_dirty()
            && matches!(self.lisp_draft.state, LispDraftState::Clean)
    }

    /// Takes over an opened project and its display name.
    fn adopt(&mut self, project: Project, name: String, location: FileLocation) {
        self.replace_project(project);
        self.document_name = Some(name);
        self.file_location = Some(location);
        self.mark_clean();
    }
}

/// Every open document in tab order and the panes showing them.
///
/// The workspace always holds at least one document. Each pane keeps its own
/// active document, so the same document can be shown twice; the active document
/// is the one in the active pane.
pub(crate) struct Workspace {
    documents: Vec<Document>,
    panes: PaneSet,
    next_id: u64,
}

impl Default for Workspace {
    fn default() -> Self {
        let document = DocumentId(1);
        Self {
            documents: vec![Document::new(document)],
            panes: PaneSet::new(document),
            next_id: 2,
        }
    }
}

impl Workspace {
    fn allocate_id(&mut self) -> DocumentId {
        let id = DocumentId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Adds a fresh untitled document and shows it in the active pane.
    fn push_untitled(&mut self) -> DocumentId {
        let id = self.allocate_id();
        self.documents.push(Document::new(id));
        self.panes.assign_active(id);
        id
    }

    pub(crate) fn active_id(&self) -> DocumentId {
        self.panes.active_id()
    }

    #[allow(
        clippy::expect_used,
        reason = "Pane document ids are assigned only from open documents, so the lookup cannot fail."
    )]
    pub(crate) fn active(&self) -> &Document {
        let id = self.active_id();
        self.documents
            .iter()
            .find(|document| document.id == id)
            .expect("the active pane always shows an open document")
    }

    #[allow(
        clippy::expect_used,
        reason = "Pane document ids are assigned only from open documents, so the lookup cannot fail."
    )]
    pub(crate) fn active_mut(&mut self) -> &mut Document {
        let id = self.active_id();
        self.documents
            .iter_mut()
            .find(|document| document.id == id)
            .expect("the active pane always shows an open document")
    }

    /// The two panes and the active one.
    pub(crate) fn panes(&self) -> &PaneSet {
        &self.panes
    }

    pub(crate) fn panes_mut(&mut self) -> &mut PaneSet {
        &mut self.panes
    }

    pub(crate) fn pane(&self, slot: PaneSlot) -> &Pane {
        self.panes.pane(slot)
    }

    /// Makes one pane active; the active document follows it.
    pub(crate) fn activate_pane(&mut self, slot: PaneSlot) {
        self.panes.activate(slot);
    }

    /// Open documents in tab order.
    pub(crate) fn documents(&self) -> impl Iterator<Item = &Document> {
        self.documents.iter()
    }

    /// Moves a document to its final tab index without changing pane assignments.
    pub(crate) fn reorder(&mut self, id: DocumentId, index: usize) {
        let Some(from) = self.documents.iter().position(|document| document.id == id) else {
            return;
        };
        let index = index.min(self.documents.len() - 1);
        if from != index {
            let document = self.documents.remove(from);
            self.documents.insert(index, document);
        }
    }

    pub(crate) fn document(&self, id: DocumentId) -> Option<&Document> {
        self.documents.iter().find(|document| document.id == id)
    }

    pub(crate) fn document_mut(&mut self, id: DocumentId) -> Option<&mut Document> {
        self.documents.iter_mut().find(|document| document.id == id)
    }

    /// Shows one document in the active pane, if it is still open.
    ///
    /// This is what clicking a tab does: the tab strip is global, so the
    /// document lands in whichever pane is active.
    pub(crate) fn activate(&mut self, id: DocumentId) -> bool {
        if !self.documents.iter().any(|document| document.id == id) {
            return false;
        }
        self.panes.assign_active(id);
        true
    }

    /// Opens a project: reuses a pristine tab, otherwise adds one.
    pub(crate) fn open(
        &mut self,
        project: Project,
        name: String,
        location: FileLocation,
    ) -> DocumentId {
        if self.active().is_pristine() {
            self.active_mut().adopt(project, name, location);
            self.active_id()
        } else {
            let id = self.push_untitled();
            self.active_mut().adopt(project, name, location);
            id
        }
    }

    /// Adds a fresh untitled document and shows it.
    pub(crate) fn new_untitled(&mut self) -> DocumentId {
        self.push_untitled()
    }

    /// Closes one document, keeping the workspace non-empty.
    ///
    /// Every pane showing the closed document moves to its neighbour, so both
    /// panes keep showing an open document.
    pub(crate) fn close(&mut self, id: DocumentId) -> bool {
        let Some(index) = self.documents.iter().position(|document| document.id == id) else {
            return false;
        };
        self.documents.remove(index);
        if self.documents.is_empty() {
            let id = self.push_untitled();
            for slot in PaneSlot::ALL {
                self.panes.assign(slot, id);
            }
        } else {
            let fallback = self.documents[index.min(self.documents.len() - 1)].id;
            self.panes.replace_document(id, fallback);
        }
        true
    }

    /// Dirty documents in tab order.
    pub(crate) fn dirty_ids(&self) -> Vec<DocumentId> {
        self.documents
            .iter()
            .filter(|document| document.is_dirty() || !document.project_is_editable())
            .map(|document| document.id)
            .collect()
    }

    /// Whether any open document has unsaved changes.
    pub(crate) fn has_dirty(&self) -> bool {
        self.documents
            .iter()
            .any(|document| document.is_dirty() || !document.project_is_editable())
    }
}

/// The first object of a mark, with the role chosen when it was clicked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkPending {
    pub(crate) label: Label,
    /// Whether the object was chosen as the point side. Alt-clicking a directed
    /// straight object selects it as its point at infinity.
    pub(crate) is_point: bool,
}

/// Text being edited in the project-data panel.
#[derive(Clone, Debug)]
pub(crate) struct LispDraft {
    pub(crate) source: String,
    pub(crate) state: LispDraftState,
}

impl Default for LispDraft {
    fn default() -> Self {
        Self {
            // A default project has no definitions to order, so it always saves.
            source: crate::geodesic_io::save(&Project::default()).unwrap_or_default(),
            state: LispDraftState::Clean,
        }
    }
}

/// Validation status of [`LispDraft`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum LispDraftState {
    #[default]
    Clean,
    Pending {
        changed_at_seconds: f64,
    },
    Invalid(String),
}

impl Document {
    /// Whether tools may mutate the formal project.
    pub(crate) fn project_is_editable(&self) -> bool {
        matches!(self.lisp_draft.state, LispDraftState::Clean)
    }

    /// Starts debounce validation after a user changes the Lisp source.
    pub(crate) fn edit_lisp_draft(&mut self, changed_at_seconds: f64) {
        self.lisp_draft.state = LispDraftState::Pending { changed_at_seconds };
    }

    /// Replaces the formal project and makes its canonical serialization the draft.
    pub(crate) fn replace_project(&mut self, project: Project) {
        self.project = project;
        self.clear_selection();
        self.history = History::default();
        self.preview_snapshot = None;
        self.preview_source = None;
        self.algebra_snapshot = None;
        self.preview_revision = self.preview_revision.wrapping_add(1);
        self.tool_inputs.clear();
        self.sync_lisp_draft();
    }

    /// Updates the draft after a canvas, style, or command-bar mutation.
    pub(crate) fn sync_lisp_draft(&mut self) {
        match crate::geodesic_io::save(&self.project) {
            Ok(source) => {
                self.lisp_draft.source = source;
                self.lisp_draft.state = LispDraftState::Clean;
            }
            Err(error) => self.lisp_draft.state = LispDraftState::Invalid(error.to_string()),
        }
        self.mark_edited();
    }

    /// Bumps the document revision after a project mutation.
    pub(crate) fn mark_edited(&mut self) {
        self.edit_revision = self.edit_revision.wrapping_add(1);
    }

    /// Treats the current document as persisted, for example after opening it.
    pub(crate) fn mark_clean(&mut self) {
        self.persisted_revision = self.edit_revision;
    }

    /// Whether the formal project has changes which were not written yet.
    pub(crate) const fn is_dirty(&self) -> bool {
        self.edit_revision != self.persisted_revision
    }
}

impl Document {
    /// Takes the cached formal evaluation, refreshing it when the project changed.
    pub(crate) fn take_algebra_snapshot(
        &mut self,
    ) -> Result<crate::geodesic_core::GeometrySnapshot, String> {
        match self.algebra_snapshot.take() {
            Some((revision, snapshot)) if revision == self.edit_revision => snapshot,
            _ => self
                .project
                .construction
                .evaluate()
                .map_err(|error| error.to_string()),
        }
    }

    /// How many times an object was chosen as input of the active tool.
    ///
    /// Each occurrence earns its own highlight ring on the canvas.
    pub(crate) fn input_ring_count(&self, label: &Label) -> usize {
        self.tool_inputs
            .iter()
            .filter(|input| *input == label)
            .count()
    }

    /// Whether a label belongs to the current selection.
    pub(crate) fn is_selected(&self, label: &Label) -> bool {
        self.selected.as_ref() == Some(label) || self.extra_selected.contains(label)
    }

    /// Returns every selected label, with the primary selection last.
    pub(crate) fn selection(&self) -> Vec<Label> {
        let mut selection: Vec<_> = self.extra_selected.iter().cloned().collect();
        if let Some(primary) = &self.selected {
            selection.push(primary.clone());
        }
        selection
    }

    /// Replaces the selection with one label.
    pub(crate) fn select_only(&mut self, label: Label) {
        self.selection_anchor = Some(label.clone());
        self.selected = Some(label);
        self.extra_selected.clear();
    }

    /// Replaces the selection with many labels, keeping the first as primary.
    pub(crate) fn select_many(&mut self, labels: impl IntoIterator<Item = Label>) {
        let mut labels = labels.into_iter();
        self.selected = labels.next();
        self.extra_selected = labels.collect();
        self.selection_anchor = self.selected.clone();
    }

    /// Adds or removes a label, keeping the primary selection when possible.
    pub(crate) fn toggle_selected(&mut self, label: Label) {
        if self.selected.as_ref() == Some(&label) {
            self.selected = self.extra_selected.pop_first();
        } else if !self.extra_selected.remove(&label) {
            if self.selected.is_none() {
                self.selected = Some(label.clone());
            } else {
                self.extra_selected.insert(label.clone());
            }
        }
        self.selection_anchor = Some(label);
    }

    /// Selects the contiguous range between the anchor and `label` in `order`.
    pub(crate) fn select_range(&mut self, order: &[Label], label: &Label) {
        let start = self
            .selection_anchor
            .as_ref()
            .and_then(|anchor| order.iter().position(|candidate| candidate == anchor));
        let end = order.iter().position(|candidate| candidate == label);
        let (Some(start), Some(end)) = (start, end) else {
            self.select_only(label.clone());
            return;
        };
        let (low, high) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        self.selected = Some(label.clone());
        self.extra_selected = order[low..=high]
            .iter()
            .filter(|candidate| *candidate != label)
            .cloned()
            .collect();
    }

    /// Clears every selected label.
    pub(crate) fn clear_selection(&mut self) {
        self.selected = None;
        self.extra_selected.clear();
        self.selection_anchor = None;
    }
}

impl Document {
    /// Records the document maps before an edit; `coalesce` joins an ongoing drag.
    pub(crate) fn record_style_edit(&mut self, coalesce: bool) {
        let snapshot = DocumentSnapshot::capture(&self.project);
        self.history
            .record_document(&mut self.project.construction, snapshot, coalesce);
    }

    /// Applies a mark edit and records it as its own undo unit.
    pub(crate) fn edit_mark(
        &mut self,
        command: crate::geodesic_document::MarkCommand,
    ) -> Result<(), crate::geodesic_document::MarkError> {
        let before = DocumentSnapshot::capture(&self.project);
        crate::geodesic_document::apply_mark_command(&mut self.project, command)?;
        self.history
            .record_document(&mut self.project.construction, before, false);
        self.sync_lisp_draft();
        Ok(())
    }

    /// Removes an object and its dependents through the document command boundary.
    pub(crate) fn remove_object(
        &mut self,
        label: Label,
    ) -> Result<(), crate::geodesic_core::CommandError> {
        let before = DocumentSnapshot::capture(&self.project);
        crate::geodesic_document::apply_command(
            &mut self.project,
            crate::geodesic_core::GeoCommand::Remove { label },
        )?;
        self.history
            .record_construction_document(&mut self.project.construction, before);
        self.sync_lisp_draft();
        Ok(())
    }

    /// Ends the current style interaction so the next change is a new unit.
    pub(crate) fn finish_style_edit(&mut self) {
        self.history.finish_interaction();
    }
}

impl Document {
    /// Returns whether the shared history has an action to undo.
    pub(crate) fn can_undo(&self) -> bool {
        self.history.can_undo(&self.project.construction)
    }

    /// Returns whether the shared history has an action to redo.
    pub(crate) fn can_redo(&self) -> bool {
        self.history.can_redo(&self.project.construction)
    }

    /// Undoes the most recent construction or style action.
    pub(crate) fn undo_last(&mut self) -> bool {
        let undone = self.history.undo(&mut self.project);
        if undone {
            self.sync_lisp_draft();
        }
        undone
    }

    /// Redoes the most recently undone construction or style action.
    pub(crate) fn redo_last(&mut self) -> bool {
        let redone = self.history.redo(&mut self.project);
        if redone {
            self.sync_lisp_draft();
        }
        redone
    }
}

#[cfg(test)]
mod tests {
    use super::{DocumentId, Workspace};
    use crate::file_service::FileLocation;
    use crate::geodesic_core::Label;
    use crate::pane::{PaneSlot, PaneView};
    use bevy::prelude::Vec2;

    #[test]
    fn reordering_preserves_pane_assignments_and_document_state() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        workspace.active_mut().mark_edited();
        let second = workspace.new_untitled();
        let third = workspace.new_untitled();
        workspace.panes_mut().assign(PaneSlot::Left, first);
        workspace.panes_mut().assign(PaneSlot::Right, second);
        workspace.activate_pane(PaneSlot::Right);
        workspace.reorder(first, 2);
        assert_eq!(
            workspace.documents().map(|doc| doc.id).collect::<Vec<_>>(),
            [second, third, first],
        );
        assert_eq!(workspace.pane(PaneSlot::Left).document, first);
        assert_eq!(workspace.active_id(), second);
        assert!(workspace.document(first).expect("first").is_dirty());
        workspace.reorder(third, 0);
        workspace.reorder(DocumentId(u64::MAX), 0);
        assert_eq!(
            workspace.documents().map(|doc| doc.id).collect::<Vec<_>>(),
            [third, second, first],
        );
    }

    #[test]
    fn algebra_cache_is_reused_only_for_its_document_revision() {
        let mut workspace = Workspace::default();
        let document = workspace.active_mut();
        let revision = document.edit_revision;
        document.algebra_snapshot = Some((revision, Err("cached result".to_owned())));
        assert_eq!(
            document.take_algebra_snapshot().expect_err("cached error"),
            "cached result",
        );

        document.algebra_snapshot = Some((revision, Err("stale result".to_owned())));
        document.mark_edited();
        assert!(document.take_algebra_snapshot().is_ok());
    }

    #[test]
    fn new_file_adds_an_untitled_tab_and_activates_it() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        let second = workspace.new_untitled();
        assert_ne!(first, second);
        assert_eq!(workspace.active_id(), second);
        assert_eq!(workspace.documents().count(), 2);
        assert_eq!(workspace.active().title(), "Untitled");
    }

    #[test]
    fn opening_reuses_a_pristine_tab_and_later_opens_add_tabs() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        let opened = workspace.open(
            crate::geodesic_document::Project::default(),
            "first.geodesic.lisp".to_owned(),
            FileLocation::Path("first.geodesic.lisp".into()),
        );
        assert_eq!(opened, first, "an untouched start tab is reused");

        let second = workspace.open(
            crate::geodesic_document::Project::default(),
            "second.geodesic.lisp".to_owned(),
            FileLocation::Path("second.geodesic.lisp".into()),
        );
        assert_ne!(second, first);
        assert_eq!(workspace.documents().count(), 2);
        assert_eq!(workspace.active_id(), second);
        assert_eq!(workspace.active().title(), "second.geodesic.lisp");
    }

    #[test]
    fn bound_location_and_draft_state_survive_revision_changes() {
        let mut workspace = Workspace::default();
        let id = workspace.active_id();
        let location = FileLocation::Uri("content://provider/document/42".to_owned());
        {
            let document = workspace.active_mut();
            document.file_location = Some(location.clone());
            document.document_name = Some("diagram.geodesic.lisp".to_owned());
            document.lisp_draft.source = "(incomplete".to_owned();
            document.edit_lisp_draft(1.0);
            document.mark_edited();
            assert!(document.is_dirty());
            assert!(!document.project_is_editable());
            document.mark_clean();
            assert!(!document.is_dirty());
            assert!(!document.project_is_editable());
            assert_eq!(document.file_location, Some(location));
            assert_eq!(
                document.lisp_draft.state,
                super::LispDraftState::Pending {
                    changed_at_seconds: 1.0,
                },
            );
        }
        assert_eq!(workspace.dirty_ids(), vec![id]);
    }

    #[test]
    fn activating_a_tab_switches_the_active_document() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        let second = workspace.new_untitled();
        assert_eq!(workspace.active_id(), second);
        assert!(workspace.activate(first));
        assert_eq!(workspace.active_id(), first);
        assert!(!workspace.activate(DocumentId(999)));
        assert_eq!(workspace.active_id(), first);
    }

    #[test]
    fn documents_keep_independent_projects_selections_and_histories() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        workspace.active_mut().project.canvas.grid = true;
        let point = Label::parse("point_a").expect("label");
        workspace.active_mut().select_only(point.clone());

        let second = workspace.new_untitled();
        assert!(!workspace.active().project.canvas.grid);
        assert_eq!(workspace.active().selection(), Vec::<Label>::new());

        assert!(workspace.activate(first));
        assert!(workspace.active().project.canvas.grid);
        assert_eq!(workspace.active().selection(), vec![point]);
        assert_eq!(workspace.active_id(), first);
        assert_ne!(first, second);
    }

    #[test]
    fn closing_the_active_tab_activates_its_neighbour() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        let second = workspace.new_untitled();
        let third = workspace.new_untitled();
        assert_eq!(workspace.active_id(), third);
        assert!(workspace.close(third));
        assert_eq!(workspace.active_id(), second);
        assert!(workspace.close(second));
        assert_eq!(workspace.active_id(), first);
    }

    #[test]
    fn tabs_assign_to_the_active_pane() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        let second = workspace.new_untitled();
        assert_eq!(workspace.pane(PaneSlot::Left).document, second);

        // The right pane still shows the first document until a tab lands there.
        workspace.activate_pane(PaneSlot::Right);
        assert_eq!(workspace.active_id(), first);
        assert!(workspace.activate(second));
        assert_eq!(workspace.pane(PaneSlot::Right).document, second);
        assert_eq!(
            workspace.pane(PaneSlot::Left).document,
            second,
            "the other pane keeps its document",
        );
        assert_eq!(workspace.active_id(), second);
    }

    #[test]
    fn activating_a_pane_changes_the_active_document() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        let second = workspace.new_untitled();
        assert_eq!(workspace.active_id(), second);

        workspace.activate_pane(PaneSlot::Right);
        assert_eq!(workspace.pane(PaneSlot::Right).document, first);
        assert_eq!(workspace.active_id(), first);
        assert_eq!(workspace.active().id, first);

        workspace.activate_pane(PaneSlot::Left);
        assert_eq!(workspace.active_id(), second);
    }

    #[test]
    fn the_same_document_can_show_in_both_panes_with_independent_views() {
        let mut workspace = Workspace::default();
        let id = workspace.active_id();
        workspace.panes_mut().set_right_visible(true);
        workspace.panes_mut().assign(PaneSlot::Right, id);

        workspace.panes_mut().pane_mut(PaneSlot::Left).view = PaneView {
            translation: Vec2::new(1.0, 2.0),
            scale: 0.5,
        };
        workspace.panes_mut().pane_mut(PaneSlot::Right).view = PaneView {
            translation: Vec2::new(-3.0, 4.0),
            scale: 2.0,
        };

        assert_eq!(workspace.pane(PaneSlot::Left).document, id);
        assert_eq!(workspace.pane(PaneSlot::Right).document, id);
        assert_ne!(
            workspace.pane(PaneSlot::Left).view,
            workspace.pane(PaneSlot::Right).view,
        );
        // Both panes point at the one shared document, not a clone.
        assert_eq!(
            workspace.pane(PaneSlot::Left).document,
            workspace.pane(PaneSlot::Right).document,
        );
    }

    #[test]
    fn panes_keep_independent_pointer_state_for_the_same_document() {
        let mut workspace = Workspace::default();
        let id = workspace.active_id();
        workspace.panes_mut().set_right_visible(true);
        workspace.panes_mut().assign(PaneSlot::Right, id);
        workspace
            .panes_mut()
            .pane_mut(PaneSlot::Left)
            .pointer
            .cursor_world = Some(Vec2::new(1.0, 2.0));

        assert_eq!(
            workspace.panes().pane(PaneSlot::Left).pointer.cursor_world,
            Some(Vec2::new(1.0, 2.0)),
        );
        assert_eq!(
            workspace.panes().pane(PaneSlot::Right).pointer.cursor_world,
            None,
            "the other pane keeps its own pointer state",
        );
        assert_eq!(
            workspace.pane(PaneSlot::Left).document,
            workspace.pane(PaneSlot::Right).document,
            "while both show the same document",
        );
    }

    #[test]
    fn hiding_the_right_pane_returns_activation_to_the_left() {
        let mut workspace = Workspace::default();
        workspace.activate_pane(PaneSlot::Right);
        workspace.panes_mut().set_right_visible(true);
        assert_eq!(workspace.panes().active_slot(), PaneSlot::Right);
        workspace.panes_mut().set_right_visible(false);
        assert_eq!(workspace.panes().active_slot(), PaneSlot::Left);
    }

    #[test]
    fn closing_a_document_reassigns_every_pane_showing_it() {
        let mut workspace = Workspace::default();
        let first = workspace.active_id();
        let second = workspace.new_untitled();
        workspace.panes_mut().set_right_visible(true);
        workspace.panes_mut().assign(PaneSlot::Left, second);
        workspace.panes_mut().assign(PaneSlot::Right, second);

        assert!(workspace.close(second));

        assert_eq!(workspace.pane(PaneSlot::Left).document, first);
        assert_eq!(workspace.pane(PaneSlot::Right).document, first);
    }

    #[test]
    fn closing_the_last_tab_keeps_one_untitled_document() {
        let mut workspace = Workspace::default();
        let only = workspace.active_id();
        workspace.panes_mut().set_right_visible(true);
        workspace.panes_mut().assign(PaneSlot::Right, only);
        assert!(workspace.close(only));
        assert_eq!(workspace.documents().count(), 1);
        assert_ne!(workspace.active_id(), only);
        assert_eq!(workspace.active().title(), "Untitled");
        for slot in PaneSlot::ALL {
            assert_eq!(workspace.pane(slot).document, workspace.active_id());
        }
    }
}
