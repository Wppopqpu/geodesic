//! Opt-in measurements of the real application schedule and recovery path.

use std::time::Instant;

use bevy::app::AppExit;
use bevy::prelude::*;

use crate::autosave::{RecoveryChoice, RecoveryPrompt, apply_recovery_choice};
use crate::file_service::{FileBackend, FileOutcome, FileRequest, FileService};
use crate::state::GuiState;

pub(crate) static TOTAL_TYPESET_MISSES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

struct MemoryRecovery(Vec<u8>);

impl FileBackend for MemoryRecovery {
    fn supports_recovery(&self) -> bool {
        true
    }

    fn start(&self, _request: FileRequest) {}

    fn poll(&self) -> Option<FileOutcome> {
        None
    }

    fn read_recovery(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0.clone()))
    }
}

#[derive(Resource, Default)]
struct Measurements {
    started: Option<Instant>,
    started_misses: usize,
    elapsed_ns: Vec<u128>,
    typeset_misses: Vec<usize>,
    algebra_widths: Vec<f32>,
    panel_widths: Vec<f32>,
    frames: usize,
    restored: bool,
    two_panes: bool,
    target_frames: usize,
    warmup_frames: usize,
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
    let warmup_frames = std::env::var("GEODESIC_PERF_WARMUP")
        .ok()
        .map(|value| value.parse())
        .and_then(Result::ok)
        .unwrap_or(30);
    let mut app = crate::app::build_app_with_winit(Box::new(MemoryRecovery(bytes)), true);
    app.insert_resource(Measurements {
        two_panes,
        target_frames,
        warmup_frames,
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
        println!(
            "construction_definitions={}",
            state.project.construction.definitions().count(),
        );
        assert!(!state.algebra_collapsed, "algebra panel must be visible");
        state.set_right_pane_visible(measurements.two_panes);
        measurements.restored = true;
    }
    measurements.started = Some(Instant::now());
    measurements.started_misses = TOTAL_TYPESET_MISSES.load(std::sync::atomic::Ordering::Relaxed);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy systems require resource parameters by value."
)]
fn finish_frame(
    mut measurements: ResMut<Measurements>,
    mut exit: MessageWriter<AppExit>,
    state: Res<GuiState>,
    mut contexts: bevy_egui::EguiContexts,
) {
    let Some(started) = measurements.started.take() else {
        return;
    };
    measurements.frames += 1;
    if measurements.frames > measurements.warmup_frames {
        measurements.elapsed_ns.push(started.elapsed().as_nanos());
        let misses = TOTAL_TYPESET_MISSES.load(std::sync::atomic::Ordering::Relaxed)
            - measurements.started_misses;
        measurements.typeset_misses.push(misses);
        measurements.algebra_widths.push(state.algebra_width);
        let context = contexts.ctx_mut().expect("primary egui context");
        let panel = bevy_egui::egui::containers::panel::PanelState::load(
            context,
            bevy_egui::egui::Id::new("algebra"),
        )
        .expect("expanded algebra panel");
        measurements.panel_widths.push(panel.outer_rect.width());
    }
    if measurements.elapsed_ns.len() == measurements.target_frames {
        for (((elapsed, misses), width), panel_width) in measurements
            .elapsed_ns
            .iter()
            .zip(&measurements.typeset_misses)
            .zip(&measurements.algebra_widths)
            .zip(&measurements.panel_widths)
        {
            println!("frame_ns={elapsed}");
            println!("frame_typeset_misses={misses}");
            println!("frame_algebra_width={width}");
            println!("frame_panel_width={panel_width}");
        }
        exit.write(AppExit::Success);
    }
}
