//! Open project documents and the tab-ordered workspace that holds them.

use std::collections::BTreeSet;

use geodesic_core::Label;
use geodesic_document::Project;

use crate::history::{DocumentSnapshot, History};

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
    pub(crate) preview_snapshot: Option<geodesic_core::GeometrySnapshot>,
    pub(crate) tool_inputs: Vec<Label>,
    /// First object chosen by the marking tool, awaiting its counterpart.
    pub(crate) mark_pending: Option<MarkPending>,
    /// Two chosen vertices while the regular-polygon dialog is open.
    pub(crate) regular_polygon_input: Option<(Label, Label)>,
    /// Monotonic revision of the formal project, bumped by every edit.
    pub(crate) edit_revision: u64,
    /// Revision last written to a document or adopted when one opened.
    pub(crate) persisted_revision: u64,
    /// Revision captured by the save currently in flight.
    pub(crate) saving_revision: Option<u64>,
}

impl Document {
    fn new(id: DocumentId) -> Self {
        Self {
            id,
            project: Project::default(),
            document_name: None,
            lisp_draft: LispDraft::default(),
            selected: None,
            extra_selected: BTreeSet::new(),
            selection_anchor: None,
            history: History::default(),
            preview_snapshot: None,
            tool_inputs: Vec::new(),
            mark_pending: None,
            regular_polygon_input: None,
            edit_revision: 0,
            persisted_revision: 0,
            saving_revision: None,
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
    fn adopt(&mut self, project: Project, name: String) {
        self.replace_project(project);
        self.document_name = Some(name);
        self.mark_clean();
    }
}

/// Every open document in tab order and the one shown in the canvas.
///
/// The workspace always holds at least one document.
pub(crate) struct Workspace {
    documents: Vec<Document>,
    /// Index of the active document in `documents`, never out of bounds.
    active: usize,
    next_id: u64,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            documents: vec![Document::new(DocumentId(1))],
            active: 0,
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

    /// Adds a fresh untitled document and shows it.
    fn push_untitled(&mut self) -> DocumentId {
        let id = self.allocate_id();
        self.documents.push(Document::new(id));
        self.active = self.documents.len() - 1;
        id
    }

    pub(crate) fn active_id(&self) -> DocumentId {
        self.documents[self.active].id
    }

    pub(crate) fn active(&self) -> &Document {
        &self.documents[self.active]
    }

    pub(crate) fn active_mut(&mut self) -> &mut Document {
        let active = self.active;
        &mut self.documents[active]
    }

    /// Open documents in tab order.
    pub(crate) fn documents(&self) -> impl Iterator<Item = &Document> {
        self.documents.iter()
    }

    pub(crate) fn document(&self, id: DocumentId) -> Option<&Document> {
        self.documents.iter().find(|document| document.id == id)
    }

    pub(crate) fn document_mut(&mut self, id: DocumentId) -> Option<&mut Document> {
        self.documents.iter_mut().find(|document| document.id == id)
    }

    /// Shows one document, if it is still open.
    pub(crate) fn activate(&mut self, id: DocumentId) -> bool {
        let Some(index) = self.documents.iter().position(|document| document.id == id) else {
            return false;
        };
        self.active = index;
        true
    }

    /// Opens a project: reuses a pristine tab, otherwise adds one.
    pub(crate) fn open(&mut self, project: Project, name: String) -> DocumentId {
        if self.active().is_pristine() {
            self.active_mut().adopt(project, name);
            self.active_id()
        } else {
            let id = self.push_untitled();
            self.active_mut().adopt(project, name);
            id
        }
    }

    /// Adds a fresh untitled document and shows it.
    pub(crate) fn new_untitled(&mut self) -> DocumentId {
        self.push_untitled()
    }

    /// Closes one document, keeping the workspace non-empty.
    pub(crate) fn close(&mut self, id: DocumentId) -> bool {
        let Some(index) = self.documents.iter().position(|document| document.id == id) else {
            return false;
        };
        self.documents.remove(index);
        if self.documents.is_empty() {
            self.push_untitled();
        } else if self.active > index {
            self.active -= 1;
        } else if self.active == index {
            self.active = index.min(self.documents.len() - 1);
        }
        true
    }

    /// Dirty documents in tab order.
    pub(crate) fn dirty_ids(&self) -> Vec<DocumentId> {
        self.documents
            .iter()
            .filter(|document| document.is_dirty())
            .map(|document| document.id)
            .collect()
    }

    /// Whether any open document has unsaved changes.
    pub(crate) fn has_dirty(&self) -> bool {
        self.documents.iter().any(Document::is_dirty)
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
            source: geodesic_io::save(&Project::default()),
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
        self.tool_inputs.clear();
        self.regular_polygon_input = None;
        self.sync_lisp_draft();
    }

    /// Updates the draft after a canvas, style, or command-bar mutation.
    pub(crate) fn sync_lisp_draft(&mut self) {
        self.lisp_draft.source = geodesic_io::save(&self.project);
        self.lisp_draft.state = LispDraftState::Clean;
        self.mark_edited();
    }

    /// Bumps the document revision after a project mutation.
    pub(crate) fn mark_edited(&mut self) {
        self.edit_revision = self.edit_revision.wrapping_add(1);
    }

    /// Records the revision the next save request writes.
    pub(crate) fn begin_save(&mut self) {
        self.saving_revision = Some(self.edit_revision);
    }

    /// Applies a completed save.
    ///
    /// Success persists the captured revision; a failure leaves the document
    /// dirty so the next automatic save retries it.
    pub(crate) fn finish_save(&mut self, written: bool) {
        if written {
            if let Some(revision) = self.saving_revision.take() {
                self.persisted_revision = revision;
            }
        } else {
            self.saving_revision = None;
        }
    }

    /// Drops a save request which never reached the backend.
    pub(crate) fn abandon_save(&mut self) {
        self.saving_revision = None;
    }

    /// Treats the current document as persisted, for example after opening it.
    pub(crate) fn mark_clean(&mut self) {
        self.persisted_revision = self.edit_revision;
        self.saving_revision = None;
    }

    /// Whether the formal project has changes which were not written yet.
    pub(crate) const fn is_dirty(&self) -> bool {
        self.edit_revision != self.persisted_revision
    }
}

impl Document {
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
        command: geodesic_document::MarkCommand,
    ) -> Result<(), geodesic_document::MarkError> {
        let before = DocumentSnapshot::capture(&self.project);
        geodesic_document::apply_mark_command(&mut self.project, command)?;
        self.history
            .record_document(&mut self.project.construction, before, false);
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
    use geodesic_core::Label;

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
            geodesic_document::Project::default(),
            "first.geodesic.lisp".to_owned(),
        );
        assert_eq!(opened, first, "an untouched start tab is reused");

        let second = workspace.open(
            geodesic_document::Project::default(),
            "second.geodesic.lisp".to_owned(),
        );
        assert_ne!(second, first);
        assert_eq!(workspace.documents().count(), 2);
        assert_eq!(workspace.active_id(), second);
        assert_eq!(workspace.active().title(), "second.geodesic.lisp");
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
    fn closing_the_last_tab_keeps_one_untitled_document() {
        let mut workspace = Workspace::default();
        let only = workspace.active_id();
        assert!(workspace.close(only));
        assert_eq!(workspace.documents().count(), 1);
        assert_ne!(workspace.active_id(), only);
        assert_eq!(workspace.active().title(), "Untitled");
    }
}
