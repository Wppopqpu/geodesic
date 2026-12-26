//! Linear undo and redo history across construction and document edits.

use std::collections::{BTreeMap, BTreeSet};

use crate::geodesic_core::{Construction, Label};
use crate::geodesic_document::{MarkKind, MarkRelation, Project, StyleBinding, StyleCategory};

/// Project document maps captured for one undo unit.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DocumentSnapshot {
    construction: Construction,
    object_styles: BTreeMap<Label, StyleBinding>,
    style_presets: BTreeMap<Label, StyleBinding>,
    category_presets: BTreeMap<StyleCategory, Label>,
    captions: BTreeMap<Label, String>,
    marks: BTreeMap<MarkRelation, MarkKind>,
    hidden: BTreeSet<Label>,
}

impl DocumentSnapshot {
    pub(crate) fn capture(project: &Project) -> Self {
        Self {
            construction: project.construction.clone(),
            object_styles: project.object_styles.clone(),
            style_presets: project.style_presets.clone(),
            category_presets: project.category_presets.clone(),
            captions: project.captions.clone(),
            marks: project.marks.clone(),
            hidden: project.hidden.clone(),
        }
    }

    fn restore(self, project: &mut Project) {
        project.construction = self.construction;
        project.object_styles = self.object_styles;
        project.style_presets = self.style_presets;
        project.category_presets = self.category_presets;
        project.captions = self.captions;
        project.marks = self.marks;
        project.hidden = self.hidden;
    }
}

/// One entry in the shared undo history.
enum HistoryEntry {
    /// A construction command tracked by the construction's own history.
    Construction,
    /// A document edit with the maps before and after it.
    DocumentEdit {
        before: Box<DocumentSnapshot>,
        after: Box<DocumentSnapshot>,
    },
    /// A construction command which also changed document metadata.
    ConstructionDocumentEdit {
        before: Box<DocumentSnapshot>,
        after: Box<DocumentSnapshot>,
    },
}

/// One linear undo and redo history across construction and style edits.
///
/// Construction commands stay in the construction's own stacks; this history
/// records a marker per command and reconciles the markers with the
/// construction's undo depth when it synchronizes.
///
/// One interaction is one unit: a whole slider drag coalesces into a single
/// entry even though it produces changes on many frames.
#[derive(Default)]
pub(crate) struct History {
    entries: Vec<HistoryEntry>,
    /// Number of applied entries; later entries are redoable.
    position: usize,
    /// Further style changes join the same unit until the interaction ends.
    open: bool,
}

impl History {
    fn tracked_construction(&self) -> usize {
        self.entries[..self.position]
            .iter()
            .filter(|entry| {
                matches!(
                    entry,
                    HistoryEntry::Construction | HistoryEntry::ConstructionDocumentEdit { .. },
                )
            })
            .count()
    }

    /// Pulls construction commands applied since the last synchronization in.
    fn sync(&mut self, construction: &mut Construction) {
        let depth = construction.undo_len();
        let tracked = self.tracked_construction();
        if depth > tracked {
            self.entries.truncate(self.position);
            for _ in tracked..depth {
                self.entries.push(HistoryEntry::Construction);
            }
            self.position = self.entries.len();
            construction.discard_redo();
            self.open = false;
        }
    }

    pub(crate) fn can_undo(&self, construction: &Construction) -> bool {
        self.position > 0 || construction.undo_len() > self.tracked_construction()
    }

    pub(crate) fn can_redo(&self, construction: &Construction) -> bool {
        construction.undo_len() == self.tracked_construction() && self.position < self.entries.len()
    }

    pub(crate) fn record_document(
        &mut self,
        construction: &mut Construction,
        snapshot: DocumentSnapshot,
        coalesce: bool,
    ) {
        self.sync(construction);
        if coalesce && self.open {
            return;
        }
        self.entries.truncate(self.position);
        construction.discard_redo();
        self.entries.push(HistoryEntry::DocumentEdit {
            before: Box::new(snapshot.clone()),
            after: Box::new(snapshot),
        });
        self.position = self.entries.len();
        self.open = coalesce;
    }

    /// Records one construction command together with its document metadata.
    ///
    /// The construction has already been mutated when this method is called.
    /// Synchronizing only to the pre-command depth keeps the command and its
    /// metadata in one shared undo unit.
    pub(crate) fn record_construction_document(
        &mut self,
        construction: &mut Construction,
        before: DocumentSnapshot,
    ) {
        let previous_depth = before.construction.undo_len();
        self.sync_to_depth(construction, previous_depth);
        self.entries.truncate(self.position);
        construction.discard_redo();
        self.entries.push(HistoryEntry::ConstructionDocumentEdit {
            before: Box::new(before.clone()),
            after: Box::new(before),
        });
        self.position = self.entries.len();
        self.open = false;
    }

    fn sync_to_depth(&mut self, construction: &mut Construction, depth: usize) {
        let tracked = self.tracked_construction();
        if depth > tracked {
            self.entries.truncate(self.position);
            for _ in tracked..depth {
                self.entries.push(HistoryEntry::Construction);
            }
            self.position = self.entries.len();
            construction.discard_redo();
        }
    }

    pub(crate) fn finish_interaction(&mut self) {
        self.open = false;
    }

    pub(crate) fn undo(&mut self, project: &mut Project) -> bool {
        self.sync(&mut project.construction);
        let Some(index) = self.position.checked_sub(1) else {
            return false;
        };
        match &mut self.entries[index] {
            HistoryEntry::Construction => {
                if project.construction.undo().is_err() {
                    return false;
                }
            }
            HistoryEntry::DocumentEdit { before, after }
            | HistoryEntry::ConstructionDocumentEdit { before, after } => {
                **after = DocumentSnapshot::capture(project);
                before.as_ref().clone().restore(project);
            }
        }
        self.position = index;
        self.open = false;
        true
    }

    pub(crate) fn redo(&mut self, project: &mut Project) -> bool {
        self.sync(&mut project.construction);
        let Some(entry) = self.entries.get(self.position) else {
            return false;
        };
        match entry {
            HistoryEntry::Construction => {
                if project.construction.redo().is_err() {
                    return false;
                }
            }
            HistoryEntry::DocumentEdit { after, .. }
            | HistoryEntry::ConstructionDocumentEdit { after, .. } => {
                after.as_ref().clone().restore(project);
            }
        }
        self.position += 1;
        true
    }
}
