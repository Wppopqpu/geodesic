//! Lifecycle snapshots of the open workspace.

use bevy::prelude::{Res, ResMut, Resource, Vec2};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::document;
use crate::file_service::{FileLocation, FileService};
use crate::geodesic_document::Project;
use crate::pane::{PaneSlot, PaneView};
use crate::state::GuiState;
use crate::workspace::{LispDraftState, Workspace};

const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(5);
/// Version written by [`Snapshot::capture`]; version 1 remains readable.
const SNAPSHOT_VERSION: u32 = 2;
/// Deterministic pane target when a pane referenced an omitted clean document.
const RECOVERY_PANE_FALLBACK: usize = 0;

#[derive(Resource)]
pub(crate) struct AutosaveState {
    requested: bool,
    last_attempt: Instant,
    last_snapshot: Option<Vec<u8>>,
    lifecycle_sequence: u64,
}

impl Default for AutosaveState {
    fn default() -> Self {
        Self {
            requested: false,
            last_attempt: Instant::now(),
            last_snapshot: None,
            lifecycle_sequence: 0,
        }
    }
}

impl AutosaveState {
    pub(crate) fn trigger(&mut self) {
        self.requested = true;
    }

    pub(crate) fn trigger_lifecycle(&mut self, sequence: u64) {
        self.trigger();
        self.lifecycle_sequence = self.lifecycle_sequence.max(sequence);
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredSnapshot {
    Current(Snapshot),
    Legacy(LegacySnapshot),
}

impl StoredSnapshot {
    fn into_workspace(self) -> Result<Workspace, String> {
        match self {
            Self::Current(snapshot) => snapshot.into_workspace(),
            Self::Legacy(legacy) => legacy.into_workspace(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u32,
    documents: Vec<SnapshotDocument>,
    panes: [SnapshotPane; 2],
    right_visible: bool,
    active_right: bool,
}

/// Version 1 stored every open document, had no bound locations, and collapsed
/// pending and invalid drafts into one boolean.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacySnapshot {
    version: u32,
    documents: Vec<LegacySnapshotDocument>,
    panes: [SnapshotPane; 2],
    right_visible: bool,
    active_right: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotDocument {
    /// Tab index in the workspace at capture time, so pane targets can be
    /// remapped when clean documents are omitted.
    source_index: usize,
    project: String,
    name: Option<String>,
    file_location: Option<SnapshotFileLocation>,
    draft: String,
    draft_state: SnapshotDraftState,
    selection: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacySnapshotDocument {
    project: String,
    name: Option<String>,
    draft: String,
    draft_pending: bool,
    selection: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum SnapshotFileLocation {
    Path(PathBuf),
    Uri(String),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum SnapshotDraftState {
    Clean,
    Pending,
    Invalid(String),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotPane {
    document: usize,
    translation: [f32; 2],
    scale: f32,
}

impl SnapshotFileLocation {
    fn from_location(location: FileLocation) -> Self {
        match location {
            FileLocation::Path(path) => Self::Path(path),
            FileLocation::Uri(uri) => Self::Uri(uri),
        }
    }

    fn into_location(self) -> FileLocation {
        match self {
            Self::Path(path) => FileLocation::Path(path),
            Self::Uri(uri) => FileLocation::Uri(uri),
        }
    }
}

impl SnapshotDraftState {
    fn from_draft(state: &LispDraftState) -> Self {
        match state {
            LispDraftState::Clean => Self::Clean,
            LispDraftState::Pending { .. } => Self::Pending,
            LispDraftState::Invalid(error) => Self::Invalid(error.clone()),
        }
    }

    fn into_draft(self) -> LispDraftState {
        match self {
            Self::Clean => LispDraftState::Clean,
            Self::Pending => LispDraftState::Pending {
                changed_at_seconds: 0.0,
            },
            Self::Invalid(error) => LispDraftState::Invalid(error),
        }
    }
}

fn validate_pane_view(pane: &SnapshotPane) -> Result<(), String> {
    if !pane.scale.is_finite()
        || pane.scale <= 0.0
        || !pane.translation.iter().all(|value| value.is_finite())
    {
        return Err("invalid pane in workspace snapshot".to_owned());
    }
    Ok(())
}

impl Snapshot {
    fn capture(state: &GuiState) -> Result<Self, String> {
        let documents: Vec<_> = state.workspace.documents().collect();
        let saved = documents
            .iter()
            .enumerate()
            .filter(|(_, document)| document.is_dirty() || !document.project_is_editable())
            .map(|(source_index, document)| {
                Ok(SnapshotDocument {
                    source_index,
                    project: crate::geodesic_io::save(&document.project)
                        .map_err(|error| error.to_string())?,
                    name: document.document_name.clone(),
                    file_location: document
                        .file_location
                        .clone()
                        .map(SnapshotFileLocation::from_location),
                    draft: document.lisp_draft.source.clone(),
                    draft_state: SnapshotDraftState::from_draft(&document.lisp_draft.state),
                    selection: document
                        .selected
                        .iter()
                        .chain(document.extra_selected.iter())
                        .map(ToString::to_string)
                        .collect(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        if saved.is_empty() {
            return Err("no recoverable documents in workspace".to_owned());
        }
        let pane = |slot| -> Result<SnapshotPane, String> {
            let pane = state.workspace.pane(slot);
            let document = documents
                .iter()
                .position(|document| document.id == pane.document)
                .ok_or_else(|| "pane references a missing document".to_owned())?;
            Ok(SnapshotPane {
                document,
                translation: pane.view.translation.to_array(),
                scale: pane.view.scale,
            })
        };
        Ok(Self {
            version: SNAPSHOT_VERSION,
            documents: saved,
            panes: [pane(PaneSlot::Left)?, pane(PaneSlot::Right)?],
            right_visible: state.workspace.panes().right_visible(),
            active_right: state.workspace.panes().active_slot() == PaneSlot::Right,
        })
    }

    fn into_workspace(self) -> Result<Workspace, String> {
        if self.version != SNAPSHOT_VERSION || self.documents.is_empty() {
            return Err("unsupported or empty workspace snapshot".to_owned());
        }
        if self.active_right && !self.right_visible {
            return Err("hidden right pane cannot be active".to_owned());
        }
        for pane in &self.panes {
            validate_pane_view(pane)?;
        }
        let pane_targets: [usize; 2] = self.panes.each_ref().map(|pane| {
            self.documents
                .iter()
                .position(|document| document.source_index == pane.document)
                .unwrap_or(RECOVERY_PANE_FALLBACK)
        });
        let mut workspace = Workspace::default();
        let mut ids = Vec::new();
        for (index, saved) in self.documents.into_iter().enumerate() {
            if index > 0 {
                workspace.new_untitled();
            }
            restore_document(&mut workspace, saved)?;
            ids.push(workspace.active_id());
        }
        for ((slot, target), saved) in PaneSlot::ALL.into_iter().zip(pane_targets).zip(self.panes) {
            let panes = workspace.panes_mut();
            panes.assign(slot, ids[target]);
            panes.pane_mut(slot).view = PaneView {
                translation: Vec2::from_array(saved.translation),
                scale: saved.scale,
            };
        }
        workspace.panes_mut().set_right_visible(self.right_visible);
        workspace.activate_pane(if self.active_right {
            PaneSlot::Right
        } else {
            PaneSlot::Left
        });
        Ok(workspace)
    }
}

impl LegacySnapshot {
    /// Migrates a version 1 copy into the current shape with all documents
    /// restored and every pane index unchanged.
    fn into_workspace(self) -> Result<Workspace, String> {
        if self.version != 1 {
            return Err("unsupported workspace snapshot version".to_owned());
        }
        if self.active_right && !self.right_visible {
            return Err("hidden right pane cannot be active".to_owned());
        }
        for pane in &self.panes {
            if pane.document >= self.documents.len() {
                return Err("invalid pane in workspace snapshot".to_owned());
            }
            validate_pane_view(pane)?;
        }
        let documents = self
            .documents
            .into_iter()
            .enumerate()
            .map(|(source_index, saved)| SnapshotDocument {
                source_index,
                project: saved.project,
                name: saved.name,
                file_location: None,
                draft: saved.draft,
                draft_state: if saved.draft_pending {
                    SnapshotDraftState::Pending
                } else {
                    SnapshotDraftState::Clean
                },
                selection: saved.selection,
            })
            .collect();
        Snapshot {
            version: SNAPSHOT_VERSION,
            documents,
            panes: self.panes,
            right_visible: self.right_visible,
            active_right: self.active_right,
        }
        .into_workspace()
    }
}

fn restore_document(workspace: &mut Workspace, saved: SnapshotDocument) -> Result<(), String> {
    let project = crate::geodesic_io::load(&saved.project)
        .map_err(|error| format!("invalid recovered project: {error}"))?;
    let document = workspace.active_mut();
    document.replace_project(project);
    document.document_name = saved.name;
    document.file_location = saved.file_location.map(SnapshotFileLocation::into_location);
    document.lisp_draft.source = saved.draft;
    document.lisp_draft.state = saved.draft_state.into_draft();
    let selection = saved
        .selection
        .iter()
        .map(crate::geodesic_core::Label::parse)
        .map(|result| result.map_err(|error| error.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    document.select_many(selection);
    // Recovered work has not been written to its bound location yet; keep it
    // dirty so ordinary Save writes it back instead of forcing Save As.
    document.mark_edited();
    Ok(())
}

/// A pending snapshot stays protected even if the prompt is dismissed.
#[derive(Resource, Default)]
pub(crate) struct RecoveryPrompt {
    workspace: Option<Workspace>,
    visible: bool,
    blocked: bool,
}

impl RecoveryPrompt {
    pub(crate) const fn is_open(&self) -> bool {
        self.visible
    }

    pub(crate) fn project(&self) -> Option<&Project> {
        self.workspace
            .as_ref()
            .map(|workspace| &workspace.active().project)
    }

    pub(crate) fn document_count(&self) -> usize {
        self.workspace
            .as_ref()
            .map(Workspace::documents)
            .map_or(0, Iterator::count)
    }

    pub(crate) fn dismiss(&mut self) {
        self.visible = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecoveryChoice {
    Restore,
    Discard,
}

pub(crate) fn apply_recovery_choice(
    choice: RecoveryChoice,
    prompt: &mut RecoveryPrompt,
    state: &mut GuiState,
    files: &FileService,
) {
    match choice {
        RecoveryChoice::Restore => {
            if let Some(workspace) = prompt.workspace.take() {
                state.workspace = workspace;
                state.clear_canvas_interaction();
                state.set_info(state.text("restored-workspace"));
                prompt.blocked = false;
            }
        }
        RecoveryChoice::Discard => {
            if let Err(error) = files.discard_recovery() {
                state.set_error(state.text_args("recovery-discard-failed", &[("error", error)]));
                return;
            }
            prompt.workspace = None;
            prompt.blocked = false;
            state.set_info(state.text("discarded-recovery-copy"));
        }
    }
    prompt.visible = false;
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource wrappers by value."
)]
pub(crate) fn load_recovery(
    files: Res<FileService>,
    mut prompt: ResMut<RecoveryPrompt>,
    mut state: ResMut<GuiState>,
) {
    let bytes = match files.read_recovery() {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return,
        Err(error) => {
            prompt.blocked = true;
            let message = state.text_args("recovery-copy-retained", &[("error", error)]);
            state.set_error(message);
            return;
        }
    };
    prompt.blocked = true;
    let workspace = match serde_json::from_slice::<StoredSnapshot>(&bytes) {
        Ok(snapshot) => snapshot.into_workspace(),
        Err(json_error) => document::load_project("recovery.geodesic.lisp", &bytes)
            .map(|(project, _)| {
                let mut workspace = Workspace::default();
                workspace.active_mut().replace_project(project);
                workspace
            })
            .map_err(|_| format!("unreadable recovery copy: {json_error}")),
    };
    match workspace {
        Ok(workspace) => {
            prompt.workspace = Some(workspace);
            prompt.visible = true;
        }
        Err(error) => {
            let message = state.text_args("recovery-copy-retained", &[("error", error)]);
            state.set_error(message);
        }
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource wrappers by value."
)]
pub(crate) fn drive_autosave(
    mut state: ResMut<GuiState>,
    files: Res<FileService>,
    mut autosave: ResMut<AutosaveState>,
    prompt: Res<RecoveryPrompt>,
) {
    if !files.supports_recovery() {
        return;
    }
    let requested = autosave.requested;
    if !requested
        && (autosave.last_attempt.elapsed() < SNAPSHOT_INTERVAL || !state.workspace.has_dirty())
    {
        return;
    }
    autosave.requested = false;
    autosave.last_attempt = Instant::now();
    if prompt.blocked && !files.recovery_isolated() {
        let message = state.text("recovery-write-blocked");
        state.set_error(message);
        crate::lifecycle::complete_autosave(autosave.lifecycle_sequence);
        return;
    }
    let result = Snapshot::capture(&state)
        .and_then(|snapshot| serde_json::to_vec(&snapshot).map_err(|error| error.to_string()))
        .and_then(|bytes| {
            if !requested && autosave.last_snapshot.as_ref() == Some(&bytes) {
                return Ok(());
            }
            files.write_recovery(&bytes)?;
            autosave.last_snapshot = Some(bytes);
            Ok(())
        });
    if let Err(error) = result {
        let message = state.error_detail(&error);
        state.set_error(message);
    }
    crate::lifecycle::complete_autosave(autosave.lifecycle_sequence);
}

#[cfg(test)]
#[path = "autosave_tests.rs"]
mod tests;
