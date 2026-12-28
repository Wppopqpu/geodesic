//! Opt-in timings for the shared recovery driver and a scratch file backend.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use bevy::prelude::*;

use crate::autosave::{AutosaveState, RecoveryPrompt, drive_autosave, load_recovery};
use crate::file_service::{FileBackend, FileOutcome, FileRequest, FileService};
use crate::state::{GuiState, UiPlatform};

struct ScratchRecovery {
    path: PathBuf,
    writes: Arc<AtomicUsize>,
}

impl FileBackend for ScratchRecovery {
    fn supports_recovery(&self) -> bool {
        true
    }

    fn start(&self, _request: FileRequest) {}

    fn poll(&self) -> Option<FileOutcome> {
        None
    }

    fn read_recovery(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(std::fs::read(&self.path).ok())
    }

    fn write_recovery(&self, contents: &[u8]) -> Result<(), String> {
        std::fs::write(&self.path, contents).map_err(|error| error.to_string())?;
        self.writes.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

struct OwnedScratch(PathBuf);

impl Drop for OwnedScratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn scratch_path() -> OwnedScratch {
    let path = PathBuf::from(std::env::var("GEODESIC_PERF_RECOVERY").expect("scratch file path"));
    std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("scratch file must not already exist");
    OwnedScratch(path)
}

fn recovery_app(path: PathBuf, state: GuiState, writes: Arc<AtomicUsize>) -> App {
    let mut app = App::new();
    app.insert_resource(state)
        .insert_resource(FileService::new(Box::new(ScratchRecovery { path, writes })))
        .insert_resource(UiPlatform { touch: true })
        .init_resource::<AutosaveState>()
        .init_resource::<RecoveryPrompt>();
    app
}

#[test]
#[ignore = "requires an exclusive benchmark window and a new scratch file"]
fn measure_recovery_file_round_trip() {
    let source = std::env::var("GEODESIC_PERF_PROJECT").expect("project path");
    let bytes = std::fs::read(source).expect("fixture");
    let project = crate::document::load_project("fixture.geodesic.lisp", &bytes)
        .expect("project")
        .0;
    let scratch = scratch_path();
    let mut state = GuiState::default();
    state.replace_project(project.clone());
    let write_count = Arc::new(AtomicUsize::new(0));
    let mut writer = recovery_app(scratch.0.clone(), state, Arc::clone(&write_count));
    writer.add_systems(Update, drive_autosave);
    let mut reader = recovery_app(
        scratch.0.clone(),
        GuiState::default(),
        Arc::clone(&write_count),
    );
    reader.add_systems(Update, load_recovery);
    for iteration in 0..=10 {
        writer
            .world_mut()
            .resource_mut::<GuiState>()
            .workspace
            .active_mut()
            .mark_edited();
        writer.world_mut().resource_mut::<AutosaveState>().trigger();
        let started = Instant::now();
        writer.update();
        let write_ns = started.elapsed().as_nanos();
        assert_eq!(write_count.load(Ordering::Relaxed), iteration + 1);
        reader
            .world_mut()
            .resource_mut::<RecoveryPrompt>()
            .dismiss();
        let started = Instant::now();
        reader.update();
        let read_parse_ns = started.elapsed().as_nanos();
        assert!(reader.world().resource::<RecoveryPrompt>().is_open());
        println!(
            r#"{{"iteration":{iteration},"warmup":{},"write_ns":{write_ns},"read_parse_ns":{read_parse_ns}}}"#,
            iteration == 0,
        );
    }
    let prompt = reader.world().resource::<RecoveryPrompt>();
    let actual = crate::document::save_project(prompt.project().expect("recovered project"))
        .expect("save recovered project");
    let expected = crate::document::save_project(&project).expect("original project");
    assert_eq!(actual, expected);
}
