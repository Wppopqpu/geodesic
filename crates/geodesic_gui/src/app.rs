use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{
    EguiGlobalSettings, EguiPlugin, EguiPreUpdateSet, EguiPrimaryContextPass, EguiStartupSet,
};

use crate::autosave::{AutosaveState, RecoveryPrompt, drive_autosave, load_recovery};
use crate::canvas::{
    CanvasPointer, TouchPointer, apply_view_requests, canvas_input, draw_canvas,
    refresh_preview_snapshot, track_canvas_pointer, view_shortcuts,
};
use crate::chrome::application_chrome;
use crate::file_service::{FileBackend, FileService, apply_outcome};
use crate::fonts::install_system_fonts;
use crate::lifecycle::handle_platform_requests;
use crate::state::{GuiState, UiPlatform};

pub(crate) fn run(backend: Box<dyn FileBackend>) {
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.97, 0.97, 0.98)))
        .insert_resource(GuiState::default())
        .insert_resource(FileService::new(backend))
        .insert_resource(UiPlatform::from_target())
        .init_resource::<AutosaveState>()
        .init_resource::<RecoveryPrompt>()
        .init_resource::<CanvasPointer>()
        .init_resource::<TouchPointer>()
        .add_plugins(DefaultPlugins.set(AssetPlugin {
            file_path: "../../assets".into(),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_systems(
            PreStartup,
            setup_camera.before(EguiStartupSet::InitContexts),
        )
        .add_systems(
            Startup,
            (
                setup_ui_resources,
                install_system_fonts,
                setup_math_typesetting,
                load_recovery,
            ),
        );
    add_runtime_systems(&mut app);
    app.run();
}

/// Registers the per-frame systems once the application resources exist.
fn add_runtime_systems(app: &mut App) {
    if app.world().resource::<UiPlatform>().touch {
        // The Android command bar drives the IME through its own JNI bridge;
        // bevy_egui's winit path cannot deliver text there and would hide the
        // keyboard whenever egui focus briefly moves.
        app.world_mut()
            .resource_mut::<EguiGlobalSettings>()
            .enable_ime = false;
    }
    app.add_systems(
        Update,
        (poll_file_outcomes, handle_platform_requests, drive_autosave).chain(),
    )
    .add_systems(
        PreUpdate,
        crate::soft_keyboard::forward_command_input
            .before(EguiPreUpdateSet::ProcessInput)
            .run_if(|platform: Res<UiPlatform>| platform.touch),
    )
    .add_systems(
        Update,
        (
            apply_canvas_theme,
            apply_view_requests,
            view_shortcuts,
            track_canvas_pointer,
            canvas_input,
            refresh_preview_snapshot,
            draw_canvas,
        )
            .chain(),
    )
    .add_systems(EguiPrimaryContextPass, application_chrome);
}

/// Delivers completed file interactions and starts any save queued behind
/// them.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource wrappers by value."
)]
fn poll_file_outcomes(mut files: ResMut<FileService>, mut state: ResMut<GuiState>) {
    while let Some(outcome) = files.poll() {
        apply_outcome(&mut state, outcome);
    }
    files.start_queued_save();
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation,
    reason = "Bevy systems receive resource wrappers by value, and the camera projection is f32."
)]
fn setup_camera(mut commands: Commands) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = geodesic_presentation::NORMAL_WORLD_PER_PIXEL as f32;
    commands.spawn((
        Camera2d,
        Msaa::Sample4,
        Projection::Orthographic(projection),
    ));
}

fn setup_math_typesetting(mut commands: Commands) {
    commands.insert_resource(crate::math::MathTypesetting::load());
}

fn apply_canvas_theme(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut clear_color: ResMut<ClearColor>,
) {
    let system_theme = crate::presentation::system_theme(&windows);
    clear_color.0 = crate::presentation::canvas_palette(system_theme).background;
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resource wrappers by value."
)]
fn setup_ui_resources(mut state: ResMut<GuiState>, platform: Res<UiPlatform>) {
    state.algebra_width = platform.side_panel_width();
    state.style_width = platform.side_panel_width();
}
