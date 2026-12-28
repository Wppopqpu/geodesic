use super::*;
use crate::file_service::{FileBackend, FileOutcome, FileRequest, FileTarget};
use crate::geodesic_core::Label;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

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
    fn supports_recovery(&self) -> bool {
        true
    }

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
    assert_eq!(documents.len(), 2, "clean documents are not recovered");
    assert!(documents[0].project.canvas.grid);
    assert_eq!(documents[0].document_name, documents[1].document_name);
    assert_eq!(
        documents[0].file_location,
        Some(FileLocation::Path(PathBuf::from(
            "/tmp/opencode/same.geodesic.lisp",
        ))),
    );
    assert_eq!(documents[1].lisp_draft.source, "(incomplete");
    assert!(matches!(
        documents[1].lisp_draft.state,
        LispDraftState::Pending { .. },
    ));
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

/// Writes a snapshot with one dirty bound tab, one clean tab, and one pending tab.
fn write_three_tab_snapshot(scratch: &Scratch, requests: &Arc<AtomicUsize>) -> Vec<u8> {
    let mut writer = app(scratch, Arc::clone(requests));
    writer.update();
    {
        let mut state = writer.world_mut().resource_mut::<GuiState>();
        let first = state.workspace.active_id();
        state.project.canvas.grid = true;
        state.document_name = Some("same.geodesic.lisp".to_owned());
        state.workspace.active_mut().file_location = Some(FileLocation::Path(PathBuf::from(
            "/tmp/opencode/same.geodesic.lisp",
        )));
        state.mark_edited();

        let clean = state.workspace.new_untitled();
        state
            .workspace
            .document_mut(clean)
            .expect("clean document")
            .replace_project(
                crate::geodesic_io::load("(geodesic 6 (point C 7 8))").expect("clean project"),
            );
        state.document_name = Some("clean.geodesic.lisp".to_owned());
        state.mark_clean();
        assert!(!state.is_dirty());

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
    assert!(scratch.current().exists());
    std::fs::read(scratch.current()).expect("snapshot bytes")
}

#[test]
fn snapshots_recoverable_tabs_and_panes_across_repeated_restart() {
    let scratch = Scratch::new();
    let requests = Arc::new(AtomicUsize::new(0));
    let bytes = write_three_tab_snapshot(&scratch, &requests);
    assert_eq!(requests.load(Ordering::Relaxed), 0, "no document save");
    let snapshot: Snapshot = serde_json::from_slice(&bytes).expect("current snapshot");
    assert_eq!(snapshot.version, SNAPSHOT_VERSION);
    assert_eq!(snapshot.documents.len(), 2, "clean tab is omitted");
    assert_eq!(
        snapshot
            .documents
            .iter()
            .map(|document| document.source_index)
            .collect::<Vec<_>>(),
        vec![0, 2],
    );
    assert_eq!(snapshot.panes.map(|pane| pane.document), [0, 2]);

    for _ in 0..2 {
        let mut reader = app(&scratch, Arc::clone(&requests));
        reader.update();
        assert!(reader.world().resource::<RecoveryPrompt>().is_open());
        restore(&mut reader);
        assert_recovered_workspace(reader.world().resource::<GuiState>());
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

#[derive(Clone, Default)]
struct RecordingBackend {
    requests: Arc<Mutex<Vec<FileRequest>>>,
}

impl RecordingBackend {
    fn requests(&self) -> Vec<FileRequest> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl FileBackend for RecordingBackend {
    fn supports_recovery(&self) -> bool {
        true
    }

    fn start(&self, request: FileRequest) {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
    }

    fn poll(&self) -> Option<FileOutcome> {
        None
    }
}

/// Adds clean, dirty, pending, and invalid documents in tab order.
fn add_mixed_documents(state: &mut GuiState) {
    // Source 0: clean and bound; it must be omitted from the snapshot.
    state.document_name = Some("clean.geodesic.lisp".to_owned());
    state.workspace.active_mut().file_location = Some(FileLocation::Path(PathBuf::from(
        "/tmp/opencode/clean.geodesic.lisp",
    )));
    state.mark_clean();

    // Source 1: dirty formal project with a clean draft and desktop path.
    state.workspace.new_untitled();
    state.project.canvas.grid = true;
    state.document_name = Some("desktop.geodesic.lisp".to_owned());
    state.workspace.active_mut().file_location = Some(FileLocation::Path(PathBuf::from(
        "/tmp/opencode/desktop.geodesic.lisp",
    )));
    state.select_only(Label::parse("A").expect("label"));
    state.mark_edited();
    assert!(state.is_dirty());
    assert!(state.project_is_editable());

    // Source 2: pending draft with an Android URI, no formal edits.
    state.workspace.new_untitled();
    state.document_name = Some("android.geodesic.lisp".to_owned());
    state.workspace.active_mut().file_location = Some(FileLocation::Uri(
        "content://provider/document/42".to_owned(),
    ));
    state.lisp_draft.source = "(incomplete".to_owned();
    state.edit_lisp_draft(1.0);
    assert!(!state.is_dirty());
    assert!(!state.project_is_editable());

    // Source 3: invalid draft with no bound location.
    state.workspace.new_untitled();
    state.document_name = Some("invalid.geodesic.lisp".to_owned());
    state.lisp_draft.source = "(geodesic 6 (point".to_owned();
    state.lisp_draft.state = LispDraftState::Invalid("missing closing paren".to_owned());
}

/// Left pane shows omitted clean source 0; right pane shows invalid source 3.
fn assign_mixed_panes(state: &mut GuiState) {
    let clean_id = state.workspace.documents().next().expect("clean").id;
    let invalid_id = state.workspace.documents().nth(3).expect("invalid").id;
    state.set_right_pane_visible(true);
    state.workspace.panes_mut().assign(PaneSlot::Left, clean_id);
    state
        .workspace
        .panes_mut()
        .assign(PaneSlot::Right, invalid_id);
    state
        .workspace
        .panes_mut()
        .pane_mut(PaneSlot::Left)
        .view
        .scale = 0.75;
    state
        .workspace
        .panes_mut()
        .pane_mut(PaneSlot::Right)
        .view
        .scale = 3.0;
    state.activate_pane(PaneSlot::Right);
}

fn write_mixed_snapshot(scratch: &Scratch) -> Vec<u8> {
    let mut writer = app(scratch, Arc::new(AtomicUsize::new(0)));
    writer.update();
    {
        let mut state = writer.world_mut().resource_mut::<GuiState>();
        add_mixed_documents(&mut state);
        assign_mixed_panes(&mut state);
    }
    writer.world_mut().resource_mut::<AutosaveState>().trigger();
    writer.update();
    std::fs::read(scratch.current()).expect("snapshot bytes")
}

fn assert_mixed_snapshot(snapshot: &Snapshot) {
    assert_eq!(snapshot.version, SNAPSHOT_VERSION);
    assert_eq!(snapshot.documents.len(), 3);
    assert_mixed_source_indices(snapshot);
    assert_mixed_names(snapshot);
    assert_mixed_locations(snapshot);
    assert_mixed_draft_states(snapshot);
    assert_eq!(
        snapshot
            .panes
            .iter()
            .map(|pane| pane.document)
            .collect::<Vec<_>>(),
        vec![0, 3],
    );
}

fn assert_mixed_source_indices(snapshot: &Snapshot) {
    assert_eq!(
        snapshot
            .documents
            .iter()
            .map(|document| document.source_index)
            .collect::<Vec<_>>(),
        vec![1, 2, 3],
    );
}

fn assert_mixed_names(snapshot: &Snapshot) {
    assert_eq!(
        snapshot
            .documents
            .iter()
            .map(|document| document.name.as_deref())
            .collect::<Vec<_>>(),
        vec![
            Some("desktop.geodesic.lisp"),
            Some("android.geodesic.lisp"),
            Some("invalid.geodesic.lisp"),
        ],
    );
}

fn assert_mixed_locations(snapshot: &Snapshot) {
    assert_eq!(
        snapshot.documents[0].file_location,
        Some(SnapshotFileLocation::Path(PathBuf::from(
            "/tmp/opencode/desktop.geodesic.lisp",
        ))),
    );
    assert_eq!(
        snapshot.documents[1].file_location,
        Some(SnapshotFileLocation::Uri(
            "content://provider/document/42".to_owned(),
        )),
    );
    assert_eq!(snapshot.documents[2].file_location, None);
}

fn assert_mixed_draft_states(snapshot: &Snapshot) {
    assert!(matches!(
        snapshot.documents[0].draft_state,
        SnapshotDraftState::Clean,
    ));
    assert!(matches!(
        snapshot.documents[1].draft_state,
        SnapshotDraftState::Pending,
    ));
    assert_eq!(
        snapshot.documents[2].draft_state,
        SnapshotDraftState::Invalid("missing closing paren".to_owned()),
    );
}

#[test]
fn snapshot_keeps_only_recoverable_documents_and_their_locations() {
    let scratch = Scratch::new();
    let bytes = write_mixed_snapshot(&scratch);
    let snapshot: Snapshot = serde_json::from_slice(&bytes).expect("v2 snapshot");
    assert_mixed_snapshot(&snapshot);
}

fn assert_restored_mixed_documents(state: &GuiState) {
    let documents: Vec<_> = state.workspace.documents().collect();
    assert_eq!(documents.len(), 3);
    assert!(documents[0].project.canvas.grid);
    assert_eq!(
        documents[0].selection(),
        vec![Label::parse("A").expect("label")],
    );
    assert_eq!(
        documents[0].file_location,
        Some(FileLocation::Path(PathBuf::from(
            "/tmp/opencode/desktop.geodesic.lisp",
        ))),
    );
    assert_eq!(documents[0].lisp_draft.state, LispDraftState::Clean);
    assert_eq!(
        documents[1].file_location,
        Some(FileLocation::Uri(
            "content://provider/document/42".to_owned(),
        )),
    );
    assert_eq!(documents[1].lisp_draft.source, "(incomplete");
    assert!(matches!(
        documents[1].lisp_draft.state,
        LispDraftState::Pending { .. },
    ));
    assert_eq!(documents[2].lisp_draft.source, "(geodesic 6 (point");
    assert_eq!(
        documents[2].lisp_draft.state,
        LispDraftState::Invalid("missing closing paren".to_owned()),
    );
    assert!(documents.iter().all(|document| document.is_dirty()));
}

fn assert_restored_mixed_panes(state: &GuiState) {
    let documents: Vec<_> = state.workspace.documents().collect();
    // The left pane referenced omitted clean source 0; it falls back to the
    // first recovered document while keeping its own view.
    assert_eq!(
        state.workspace.pane(PaneSlot::Left).document,
        documents[0].id,
    );
    assert_eq!(
        state.workspace.panes().pane(PaneSlot::Left).view.scale,
        0.75,
    );
    assert_eq!(
        state.workspace.pane(PaneSlot::Right).document,
        documents[2].id,
    );
    assert_eq!(
        state.workspace.panes().pane(PaneSlot::Right).view.scale,
        3.0,
    );
    assert_eq!(state.active_slot(), PaneSlot::Right);
}

#[test]
fn restored_workspace_preserves_draft_states_and_pane_fallback() {
    let scratch = Scratch::new();
    let bytes = write_mixed_snapshot(&scratch);
    let workspace = serde_json::from_slice::<StoredSnapshot>(&bytes)
        .expect("stored snapshot")
        .into_workspace()
        .expect("recovered workspace");
    let state = GuiState {
        workspace,
        ..GuiState::default()
    };
    assert_restored_mixed_documents(&state);
    assert_restored_mixed_panes(&state);
}

fn legacy_v1_bytes() -> Vec<u8> {
    let project = crate::geodesic_io::save(&Project::default()).expect("default project");
    let legacy = LegacySnapshot {
        version: 1,
        documents: vec![
            LegacySnapshotDocument {
                project: project.clone(),
                name: Some("first.geodesic.lisp".to_owned()),
                draft: project.clone(),
                draft_pending: false,
                selection: Vec::new(),
            },
            LegacySnapshotDocument {
                project,
                name: Some("second.geodesic.lisp".to_owned()),
                draft: "(incomplete".to_owned(),
                draft_pending: true,
                selection: Vec::new(),
            },
        ],
        panes: [
            SnapshotPane {
                document: 0,
                translation: [1.0, -2.0],
                scale: 1.5,
            },
            SnapshotPane {
                document: 1,
                translation: [0.0, 0.0],
                scale: 2.0,
            },
        ],
        right_visible: true,
        active_right: true,
    };
    serde_json::to_vec(&legacy).expect("legacy JSON")
}

fn assert_legacy_restored(state: &GuiState) {
    let documents: Vec<_> = state.workspace.documents().collect();
    assert_eq!(documents.len(), 2);
    assert_eq!(documents[0].lisp_draft.state, LispDraftState::Clean);
    assert_eq!(documents[1].lisp_draft.source, "(incomplete");
    assert!(matches!(
        documents[1].lisp_draft.state,
        LispDraftState::Pending { .. },
    ));
    assert!(documents.iter().all(|document| document.is_dirty()));
    assert!(
        documents
            .iter()
            .all(|document| document.file_location.is_none()),
    );
    assert_eq!(
        state.workspace.pane(PaneSlot::Left).document,
        documents[0].id,
    );
    assert_eq!(
        state.workspace.pane(PaneSlot::Right).document,
        documents[1].id,
    );
    assert_eq!(
        state
            .workspace
            .panes()
            .pane(PaneSlot::Left)
            .view
            .translation
            .to_array(),
        [1.0, -2.0],
    );
    assert_eq!(state.active_slot(), PaneSlot::Right);
}

#[test]
fn legacy_v1_snapshot_is_still_readable_and_preserves_panes() {
    let scratch = Scratch::new();
    let bytes = legacy_v1_bytes();
    std::fs::write(scratch.current(), &bytes).expect("legacy snapshot");
    assert!(matches!(
        serde_json::from_slice::<StoredSnapshot>(&bytes),
        Ok(StoredSnapshot::Legacy(_)),
    ));

    let mut reader = app(&scratch, Arc::new(AtomicUsize::new(0)));
    reader.update();
    assert!(reader.world().resource::<RecoveryPrompt>().is_open());
    restore(&mut reader);
    assert_legacy_restored(reader.world().resource::<GuiState>());
}

fn write_bound_snapshot(scratch: &Scratch, desktop_path: &Path, android_uri: &str) {
    let mut writer = app(scratch, Arc::new(AtomicUsize::new(0)));
    writer.update();
    {
        let mut state = writer.world_mut().resource_mut::<GuiState>();
        state.project.canvas.grid = true;
        state.document_name = Some("recovered.geodesic.lisp".to_owned());
        state.workspace.active_mut().file_location =
            Some(FileLocation::Path(desktop_path.to_owned()));
        state.mark_edited();
        state.workspace.new_untitled();
        state.document_name = Some("recovered.geodesic.lisp".to_owned());
        state.workspace.active_mut().file_location =
            Some(FileLocation::Uri(android_uri.to_owned()));
        state.project.canvas.axes = true;
        state.mark_edited();
    }
    writer.world_mut().resource_mut::<AutosaveState>().trigger();
    writer.update();
}

fn assert_desktop_bound_save(state: &mut GuiState, desktop_path: &Path) {
    let id = state.workspace.documents().next().expect("desktop").id;
    let expected =
        crate::geodesic_io::save(&state.workspace.document(id).expect("desktop").project)
            .expect("project serializes");
    // A picker would block or cancel this headless test.
    let mut files = FileService::new(Box::new(crate::file_desktop::DesktopFileBackend::default()));
    assert!(crate::file_service::save_document(
        state, &mut files, id, false,
    ));
    let outcome = files.poll().expect("desktop save outcome");
    assert!(matches!(outcome.outcome, FileOutcome::Saved { .. }));
    crate::file_service::apply_outcome(state, outcome);
    assert_eq!(
        std::fs::read(desktop_path).expect("bound file"),
        expected.as_bytes(),
    );
    assert!(!state.workspace.document(id).expect("desktop").is_dirty());
}

fn assert_android_bound_save(state: &mut GuiState, android_uri: &str) {
    let id = state.workspace.documents().nth(1).expect("android").id;
    let backend = RecordingBackend::default();
    let mut files = FileService::new(Box::new(backend.clone()));
    assert!(crate::file_service::save_document(
        state, &mut files, id, false,
    ));
    let requests = backend.requests();
    assert_eq!(requests.len(), 1);
    assert!(matches!(
        &requests[0],
        FileRequest::Save {
            target: FileTarget::Bound(FileLocation::Uri(location)),
            ..
        } if location == android_uri,
    ));
}

#[test]
fn recovered_bound_documents_save_directly_to_path_and_uri() {
    let scratch = Scratch::new();
    let desktop_path = scratch.directory.join("recovered.geodesic.lisp");
    let android_uri = "content://provider/document/42";
    write_bound_snapshot(&scratch, &desktop_path, android_uri);

    let bytes = std::fs::read(scratch.current()).expect("snapshot bytes");
    let workspace = serde_json::from_slice::<StoredSnapshot>(&bytes)
        .expect("stored snapshot")
        .into_workspace()
        .expect("recovered workspace");
    let mut state = GuiState {
        workspace,
        ..GuiState::default()
    };
    assert_desktop_bound_save(&mut state, &desktop_path);
    assert_android_bound_save(&mut state, android_uri);
}
