//! Opt-in measurements of the real application schedule and recovery path.

use std::time::Instant;

use bevy::app::AppExit;
use bevy::prelude::*;

use crate::autosave::{RecoveryChoice, RecoveryPrompt, apply_recovery_choice};
use crate::file_service::{FileBackend, FileOutcome, FileRequest, FileService};
use crate::state::GuiState;

struct MemoryRecovery(Vec<u8>);

impl FileBackend for MemoryRecovery {
    fn start(&self, _request: FileRequest) {}

    fn poll(&self) -> Option<FileOutcome> {
        None
    }

    fn read_recovery(&self) -> Option<Vec<u8>> {
        Some(self.0.clone())
    }
}

#[derive(Resource, Default)]
struct Measurements {
    started: Option<Instant>,
    elapsed_ns: Vec<u128>,
    frames: usize,
    restored: bool,
    two_panes: bool,
    target_frames: usize,
}

#[test]
#[ignore = "requires a desktop display and GPU; measures real application frames"]
fn measure_recovered_project_frames() {
    let path = std::env::var("GEODESIC_PERF_PROJECT").expect("GEODESIC_PERF_PROJECT");
    let two_panes = std::env::var("GEODESIC_PERF_PANES").as_deref() == Ok("2");
    let bytes = std::fs::read(path).expect("fixture");
    let target_frames = std::env::var("GEODESIC_PERF_FRAMES")
        .ok()
        .map(|value| value.parse::<usize>())
        .and_then(Result::ok)
        .filter(|&value| value > 0)
        .unwrap_or(120);
    let mut app = crate::app::build_app_with_winit(Box::new(MemoryRecovery(bytes)), true);
    app.insert_resource(Measurements {
        two_panes,
        target_frames,
        ..default()
    })
    .add_systems(First, start_frame)
    .add_systems(Last, finish_frame);
    assert_eq!(app.run(), AppExit::Success);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy systems require resource parameters by value."
)]
fn start_frame(
    mut measurements: ResMut<Measurements>,
    mut state: ResMut<GuiState>,
    mut prompt: ResMut<RecoveryPrompt>,
    files: Res<FileService>,
) {
    if !measurements.restored {
        assert!(prompt.is_open(), "recovery project was not offered");
        let started = Instant::now();
        apply_recovery_choice(RecoveryChoice::Restore, &mut prompt, &mut state, &files);
        println!("recovery_apply_ns={}", started.elapsed().as_nanos());
        state.set_right_pane_visible(measurements.two_panes);
        measurements.restored = true;
    }
    measurements.started = Some(Instant::now());
}

fn finish_frame(mut measurements: ResMut<Measurements>, mut exit: MessageWriter<AppExit>) {
    let Some(started) = measurements.started.take() else {
        return;
    };
    measurements.frames += 1;
    if measurements.frames > 30 {
        measurements.elapsed_ns.push(started.elapsed().as_nanos());
    }
    if measurements.elapsed_ns.len() == measurements.target_frames {
        for elapsed in &measurements.elapsed_ns {
            println!("frame_ns={elapsed}");
        }
        exit.write(AppExit::Success);
    }
}
