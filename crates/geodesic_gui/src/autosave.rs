//! Lifecycle snapshots of the open workspace.

use bevy::prelude::{Res, ResMut, Resource, Vec2};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use crate::document;
use crate::file_service::FileService;
use crate::geodesic_document::Project;
use crate::pane::{PaneSlot, PaneView};
use crate::state::{GuiState, UiPlatform};
use crate::workspace::{LispDraftState, Workspace};

const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(5);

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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u32,
    documents: Vec<SnapshotDocument>,
    panes: [SnapshotPane; 2],
    right_visible: bool,
    active_right: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotDocument {
    project: String,
    name: Option<String>,
    draft: String,
    draft_pending: bool,
    selection: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotPane {
    document: usize,
    translation: [f32; 2],
    scale: f32,
}

impl Snapshot {
    fn capture(state: &GuiState) -> Result<Self, String> {
        let documents: Vec<_> = state.workspace.documents().collect();
        let saved = documents
            .iter()
            .map(|document| {
                Ok(SnapshotDocument {
                    project: crate::geodesic_io::save(&document.project)
                        .map_err(|error| error.to_string())?,
                    name: document.document_name.clone(),
                    draft: document.lisp_draft.source.clone(),
                    draft_pending: !matches!(document.lisp_draft.state, LispDraftState::Clean),
                    selection: document
                        .selected
                        .iter()
                        .chain(document.extra_selected.iter())
                        .map(ToString::to_string)
                        .collect(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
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
            version: 1,
            documents: saved,
            panes: [pane(PaneSlot::Left)?, pane(PaneSlot::Right)?],
            right_visible: state.workspace.panes().right_visible(),
            active_right: state.workspace.panes().active_slot() == PaneSlot::Right,
        })
    }

    fn into_workspace(self) -> Result<Workspace, String> {
        if self.version != 1 || self.documents.is_empty() {
            return Err("unsupported or empty workspace snapshot".to_owned());
        }
        if self.active_right && !self.right_visible {
            return Err("hidden right pane cannot be active".to_owned());
        }
        for pane in &self.panes {
            if pane.document >= self.documents.len()
                || !pane.scale.is_finite()
                || pane.scale <= 0.0
                || !pane.translation.iter().all(|value| value.is_finite())
            {
                return Err("invalid pane in workspace snapshot".to_owned());
            }
        }
        let mut workspace = Workspace::default();
        let mut ids = Vec::new();
        for (index, saved) in self.documents.into_iter().enumerate() {
            if index > 0 {
                workspace.new_untitled();
            }
            restore_document(&mut workspace, saved)?;
            ids.push(workspace.active_id());
        }
        for (slot, saved) in PaneSlot::ALL.into_iter().zip(self.panes) {
            let panes = workspace.panes_mut();
            panes.assign(slot, ids[saved.document]);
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

fn restore_document(workspace: &mut Workspace, saved: SnapshotDocument) -> Result<(), String> {
    let project = crate::geodesic_io::load(&saved.project)
        .map_err(|error| format!("invalid recovered project: {error}"))?;
    let document = workspace.active_mut();
    document.replace_project(project);
    document.document_name = saved.name;
    document.lisp_draft.source = saved.draft;
    document.lisp_draft.state = if saved.draft_pending {
        LispDraftState::Pending {
            changed_at_seconds: 0.0,
        }
    } else {
        LispDraftState::Clean
    };
    let selection = saved
        .selection
        .iter()
        .map(crate::geodesic_core::Label::parse)
        .map(|result| result.map_err(|error| error.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    document.select_many(selection);
    // Locations are not persisted: every recovered document needs Save As.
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
                "restored workspace; save documents to choose their locations"
                    .clone_into(&mut state.message);
                prompt.blocked = false;
            }
        }
        RecoveryChoice::Discard => {
            if let Err(error) = files.discard_recovery() {
                state.message = format!("error: could not discard recovery copy: {error}");
                return;
            }
            prompt.workspace = None;
            prompt.blocked = false;
            "discarded the recovery copy".clone_into(&mut state.message);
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
            state.message = format!("error: {error}; recovery copy retained");
            return;
        }
    };
    prompt.blocked = true;
    let workspace = match serde_json::from_slice::<Snapshot>(&bytes) {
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
        Err(error) => state.message = format!("error: {error}; recovery copy retained"),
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
    platform: Res<UiPlatform>,
) {
    if !platform.touch {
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
        "recovery copy retained; resolve recovery before writing a new snapshot"
            .clone_into(&mut state.message);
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
        state.message = format!("error: {error}");
    }
    crate::lifecycle::complete_autosave(autosave.lifecycle_sequence);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_service::{FileBackend, FileOutcome, FileRequest};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Scratch {
        directory: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            let directory = PathBuf::from("/tmp/opencode").join(format!(
                "geodesic-recovery-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir(&directory).expect("create scratch directory");
            Self { directory }
        }

        fn current(&self) -> PathBuf {
            self.directory.join("workspace.json")
        }

        fn legacy(&self) -> PathBuf {
            self.directory.join("legacy.lisp")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.current());
            let _ = std::fs::remove_file(self.legacy());
            let _ = std::fs::remove_dir(&self.directory);
        }
    }

    struct DiskBackend {
        current: PathBuf,
        legacy: PathBuf,
        requests: Arc<AtomicUsize>,
    }

    impl FileBackend for DiskBackend {
        fn start(&self, _request: FileRequest) {
            self.requests.fetch_add(1, Ordering::Relaxed);
        }

        fn poll(&self) -> Option<FileOutcome> {
            None
        }

        fn read_recovery(&self) -> Result<Option<Vec<u8>>, String> {
            crate::read_recovery_files(&self.current, &self.legacy)
        }

        fn write_recovery(&self, contents: &[u8]) -> Result<(), String> {
            crate::write_recovery_atomically(&self.current, contents)
        }

        fn discard_recovery(&self) -> Result<(), String> {
            let _ = std::fs::remove_file(&self.current);
            let _ = std::fs::remove_file(&self.legacy);
            Ok(())
        }
    }

    fn app(scratch: &Scratch, requests: Arc<AtomicUsize>) -> bevy::prelude::App {
        let mut app = bevy::prelude::App::new();
        app.insert_resource(GuiState::default())
            .insert_resource(FileService::new(Box::new(DiskBackend {
                current: scratch.current(),
                legacy: scratch.legacy(),
                requests,
            })))
            .insert_resource(UiPlatform { touch: true })
            .init_resource::<AutosaveState>()
            .init_resource::<RecoveryPrompt>()
            .add_systems(bevy::prelude::Startup, load_recovery)
            .add_systems(bevy::prelude::Update, drive_autosave);
        app
    }

    fn restore(app: &mut bevy::prelude::App) {
        app.world_mut()
            .resource_scope(|world, mut prompt: bevy::prelude::Mut<RecoveryPrompt>| {
                world.resource_scope(|world, mut state: bevy::prelude::Mut<GuiState>| {
                    let files = world.resource::<FileService>();
                    apply_recovery_choice(RecoveryChoice::Restore, &mut prompt, &mut state, files);
                });
            });
    }

    fn assert_recovered_workspace(state: &GuiState) {
        let documents: Vec<_> = state.workspace.documents().collect();
        assert_eq!(documents.len(), 2);
        assert!(documents[0].project.canvas.grid);
        assert_eq!(documents[0].document_name, documents[1].document_name);
        assert_eq!(documents[1].lisp_draft.source, "(incomplete");
        assert!(documents.iter().all(|document| document.is_dirty()));
        assert_eq!(state.active_slot(), PaneSlot::Right);
        assert_eq!(
            state.workspace.pane(PaneSlot::Left).document,
            documents[0].id,
        );
        assert_eq!(
            state.workspace.pane(PaneSlot::Right).document,
            documents[1].id,
        );
        assert_eq!(state.view().scale, 2.0);
    }

    #[test]
    fn snapshots_all_tabs_and_panes_across_repeated_restart() {
        let scratch = Scratch::new();
        let requests = Arc::new(AtomicUsize::new(0));
        let mut writer = app(&scratch, Arc::clone(&requests));
        writer.update();
        {
            let mut state = writer.world_mut().resource_mut::<GuiState>();
            let first = state.workspace.active_id();
            state.project.canvas.grid = true;
            state.document_name = Some("same.geodesic.lisp".to_owned());
            state.mark_edited();
            let second = state.workspace.new_untitled();
            state.document_name = Some("same.geodesic.lisp".to_owned());
            state.lisp_draft.source = "(incomplete".to_owned();
            state.edit_lisp_draft(1.0);
            state.set_right_pane_visible(true);
            state.workspace.panes_mut().assign(PaneSlot::Left, first);
            state.workspace.panes_mut().assign(PaneSlot::Right, second);
            state
                .workspace
                .panes_mut()
                .pane_mut(PaneSlot::Right)
                .view
                .scale = 2.0;
            state.activate_pane(PaneSlot::Right);
        }
        writer.world_mut().resource_mut::<AutosaveState>().trigger();
        writer.update();
        assert_eq!(requests.load(Ordering::Relaxed), 0, "no document save");
        assert!(scratch.current().exists());
        drop(writer);

        for _ in 0..2 {
            let mut reader = app(&scratch, Arc::clone(&requests));
            reader.update();
            assert!(reader.world().resource::<RecoveryPrompt>().is_open());
            restore(&mut reader);
            {
                assert_recovered_workspace(reader.world().resource::<GuiState>());
            }
            reader.world_mut().resource_mut::<AutosaveState>().trigger();
            reader.update();
        }
    }

    #[test]
    fn foreground_edits_are_snapshotted_on_the_periodic_update() {
        let scratch = Scratch::new();
        let mut writer = app(&scratch, Arc::new(AtomicUsize::new(0)));
        writer.update();
        {
            let mut state = writer.world_mut().resource_mut::<GuiState>();
            state.project.canvas.grid = true;
            state.mark_edited();
        }
        writer
            .world_mut()
            .resource_mut::<AutosaveState>()
            .last_attempt = Instant::now()
            .checked_sub(SNAPSHOT_INTERVAL)
            .unwrap_or_else(Instant::now);
        writer.update();
        drop(writer);
        let mut reader = app(&scratch, Arc::new(AtomicUsize::new(0)));
        reader.update();
        restore(&mut reader);
        assert!(reader.world().resource::<GuiState>().project.canvas.grid);
    }

    #[test]
    fn legacy_is_retained_and_corruption_blocks_overwrite() {
        let scratch = Scratch::new();
        let legacy = document::save_project(&Project::default()).expect("legacy project");
        std::fs::write(scratch.legacy(), &legacy).expect("legacy write");
        let requests = Arc::new(AtomicUsize::new(0));
        let mut reader = app(&scratch, Arc::clone(&requests));
        reader.update();
        assert!(reader.world().resource::<RecoveryPrompt>().is_open());
        restore(&mut reader);
        reader.world_mut().resource_mut::<AutosaveState>().trigger();
        reader.update();
        assert_eq!(
            std::fs::read(scratch.legacy()).expect("legacy retained"),
            legacy,
        );
        drop(reader);

        std::fs::write(scratch.current(), b"damaged").expect("corrupt snapshot");
        let mut reader = app(&scratch, requests);
        reader.update();
        assert!(
            reader
                .world()
                .resource::<GuiState>()
                .message
                .contains("retained"),
        );
        reader.world_mut().resource_mut::<AutosaveState>().trigger();
        reader.update();
        assert_eq!(
            std::fs::read(scratch.current()).expect("snapshot retained"),
            b"damaged",
        );
        assert_eq!(
            std::fs::read(scratch.legacy()).expect("legacy retained"),
            legacy,
        );
    }

    #[test]
    fn dismissed_recovery_remains_protected() {
        let scratch = Scratch::new();
        let original = document::save_project(&Project::default()).expect("legacy project");
        std::fs::write(scratch.legacy(), &original).expect("legacy write");
        let mut reader = app(&scratch, Arc::new(AtomicUsize::new(0)));
        reader.update();
        reader
            .world_mut()
            .resource_mut::<RecoveryPrompt>()
            .dismiss();
        reader.world_mut().resource_mut::<AutosaveState>().trigger();
        reader.update();
        assert!(!scratch.current().exists());
        assert_eq!(
            std::fs::read(scratch.legacy()).expect("legacy retained"),
            original,
        );
    }
}
