use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{
    EguiGlobalSettings, EguiPlugin, EguiPreUpdateSet, EguiPrimaryContextPass, EguiStartupSet,
    PrimaryEguiContext,
};
use std::path::PathBuf;

use crate::autosave::{AutosaveState, RecoveryPrompt, drive_autosave, load_recovery};
use crate::canvas::{
    CanvasCamera, CanvasPointer, TouchPointer, apply_view_requests, canvas_input, draw_canvas,
    layout_panes, refresh_preview_snapshots, track_canvas_pointer, view_shortcuts,
};
use crate::chrome::application_chrome;
use crate::chrome::etc_browser::{EtcArchiveAsset, EtcArchiveLoader};
use crate::file_service::{FileBackend, FileService, apply_outcome};
use crate::fonts::install_system_fonts;
use crate::glass::{
    EGUI_LAYER, glass_plugin, resize_glass_backdrop, setup_glass_backdrop, update_glass_backdrop,
};
use crate::lifecycle::handle_platform_requests;
use crate::state::{GuiState, PaneSlot, UiPlatform};

pub(crate) fn run(backend: Box<dyn FileBackend>) {
    build_app(backend).run();
}

/// Builds the desktop application without running its event loop.
///
/// Tests drive the same systems the binary runs, so a capture sees the real
/// chrome instead of a hand-built imitation.
pub(crate) fn build_app(backend: Box<dyn FileBackend>) -> App {
    build_app_with_winit(backend, false)
}

/// Builds the application, optionally allowing the winit event loop off the
/// main thread, which headless capture tests need.
pub(crate) fn build_app_with_winit(backend: Box<dyn FileBackend>, run_on_any_thread: bool) -> App {
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.97, 0.97, 0.98)))
        .insert_resource(EguiGlobalSettings {
            auto_create_primary_context: false,
            ..default()
        })
        .insert_resource(GuiState::default())
        .insert_resource(FileService::new(backend))
        .insert_resource(UiPlatform::from_target())
        .init_resource::<AutosaveState>()
        .init_resource::<RecoveryPrompt>()
        .init_resource::<CanvasPointer>()
        .init_resource::<TouchPointer>();
    add_app_plugins(&mut app, run_on_any_thread);
    app.add_systems(
        PreStartup,
        (setup_camera, setup_glass_backdrop)
            .chain()
            .before(EguiStartupSet::InitContexts),
    )
    .add_systems(
        Startup,
        (
            setup_ui_resources,
            install_system_fonts,
            setup_math_typesetting,
            load_recovery,
            crate::localization::request_assets,
            crate::chrome::etc_browser::request_assets,
        ),
    );
    app.add_systems(
        Update,
        (
            crate::localization::install_assets,
            crate::chrome::etc_browser::install_assets,
        )
            .before(poll_file_outcomes),
    );
    add_runtime_systems(&mut app);
    app
}

fn add_app_plugins(app: &mut App, run_on_any_thread: bool) {
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: asset_directory(),
                ..default()
            })
            .set(bevy::winit::WinitPlugin { run_on_any_thread }),
    )
    .init_asset::<crate::localization::FluentText>()
    .init_asset_loader::<crate::localization::FluentTextLoader>()
    .init_asset::<EtcArchiveAsset>()
    .init_asset_loader::<EtcArchiveLoader>()
    .add_plugins(EguiPlugin::default());
    glass_plugin(app);
}

fn asset_directory() -> String {
    if let Some(path) = std::env::var_os("GEODESIC_ASSET_DIR") {
        return path.to_string_lossy().into_owned();
    }

    let mut candidates = Vec::new();
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        candidates.push(directory.join("assets"));
        if let Some(prefix) = directory.parent() {
            candidates.push(prefix.join("share/geodesic/assets"));
        }
    }
    candidates.push(PathBuf::from("assets"));
    candidates.push(PathBuf::from("../../assets"));

    candidates
        .into_iter()
        .find(|path| path.is_dir())
        .unwrap_or_else(|| PathBuf::from("../../assets"))
        .to_string_lossy()
        .into_owned()
}

/// Registers the per-frame systems once the application resources exist.
fn add_runtime_systems(app: &mut App) {
    if cfg!(target_os = "android") {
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
            .run_if(|| cfg!(target_os = "android")),
    )
    .add_systems(
        Update,
        (
            layout_canvas_panes,
            apply_canvas_theme,
            apply_view_requests,
            view_shortcuts,
            track_canvas_pointer,
            canvas_input,
            sync_canvas_cameras,
            refresh_preview_snapshots,
            draw_canvas,
            resize_glass_backdrop,
            update_glass_backdrop,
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

/// Spawns the two canvas cameras and the full-window egui camera.
///
/// Each canvas camera renders one pane's render layer into its viewport; only
/// the first one clears the window. The egui camera has the highest order and no
/// canvas layer, so the overlay stays on top of both panes.
#[allow(
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation,
    reason = "Bevy systems receive resource wrappers by value, and the camera projection is f32."
)]
fn setup_camera(mut commands: Commands) {
    for slot in PaneSlot::ALL {
        let mut projection = OrthographicProjection::default_2d();
        projection.scale = crate::geodesic_presentation::NORMAL_WORLD_PER_PIXEL as f32;
        let clear_color = if slot == PaneSlot::Left {
            ClearColorConfig::Default
        } else {
            ClearColorConfig::None
        };
        commands.spawn((
            Camera2d,
            Camera {
                order: isize::try_from(slot.index()).unwrap_or(0),
                clear_color,
                ..default()
            },
            Msaa::Sample4,
            Projection::Orthographic(projection),
            RenderLayers::layer(slot.index()),
            CanvasCamera(slot),
        ));
    }
    // The egui overlay is drawn by this camera over the whole window, not
    // inside one pane's viewport. It owns the window clear now that the canvas
    // cameras render offscreen.
    commands.spawn((
        Camera2d,
        Camera {
            order: isize::try_from(EGUI_LAYER).unwrap_or(0),
            clear_color: ClearColorConfig::Default,
            ..default()
        },
        RenderLayers::layer(EGUI_LAYER),
        PrimaryEguiContext,
    ));
}

/// Lays the pane rectangles out before input and painting read them.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system resources are passed through ECS wrappers."
)]
fn layout_canvas_panes(
    windows: Query<&Window, With<PrimaryWindow>>,
    platform: Res<UiPlatform>,
    mut state: ResMut<GuiState>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    layout_panes(window, &mut state, *platform);
}

/// Copies each pane's view into its camera after input changed it.
#[allow(
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Bevy system resources are passed through ECS wrappers; logical pane rectangles are rounded into physical viewport pixels."
)]
fn sync_canvas_cameras(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&CanvasCamera, &mut Camera, &mut Transform, &mut Projection)>,
    state: Res<GuiState>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let scale_factor = window.scale_factor();
    let render_rects = crate::canvas::render_rects(window, &state);
    for (marker, mut camera, mut transform, mut projection) in &mut cameras {
        let slot = marker.0;
        let Some(rect) = render_rects[slot.index()] else {
            camera.is_active = false;
            continue;
        };
        let pane_rect = state.pane(slot).rect;
        let view = state.pane(slot).view;
        camera.is_active = true;
        let position = (rect.min * scale_factor).round().max(Vec2::ZERO);
        let size = (rect.size() * scale_factor).round().max(Vec2::ONE);
        camera.viewport = Some(bevy::camera::Viewport {
            physical_position: UVec2::new(position.x as u32, position.y as u32),
            physical_size: UVec2::new(size.x as u32, size.y as u32),
            depth: 0.0..1.0,
        });
        let origin = crate::canvas::render_origin(pane_rect, rect, view);
        transform.translation.x = origin.x;
        transform.translation.y = origin.y;
        if let Projection::Orthographic(orthographic) = &mut *projection {
            orthographic.scale = view.scale;
        }
    }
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
    state.selection_radius = platform.selection_radius();
}

#[cfg(test)]
mod tests {
    use super::{layout_canvas_panes, sync_canvas_cameras};
    use crate::canvas::CanvasCamera;
    use crate::state::{GuiState, PaneSlot, PaneView, UiPlatform};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use bevy::window::{PrimaryWindow, WindowResolution};

    /// A world with a 1000 x 600 logical window at scale factor two and one
    /// camera per pane.
    fn camera_world() -> (World, Entity, Entity) {
        let mut world = World::new();
        world.insert_resource(GuiState {
            algebra_width: 100.0,
            style_width: 100.0,
            bottom_ui_height: 50.0,
            ..GuiState::default()
        });
        world.insert_resource(UiPlatform { touch: false });
        world.spawn((
            Window {
                resolution: WindowResolution::new(2000, 1200).with_scale_factor_override(2.0),
                ..default()
            },
            PrimaryWindow,
        ));
        let left = camera_entity(&mut world, PaneSlot::Left);
        let right = camera_entity(&mut world, PaneSlot::Right);
        (world, left, right)
    }

    /// One camera entity with the components the sync system updates.
    fn camera_entity(world: &mut World, slot: PaneSlot) -> Entity {
        world
            .spawn((
                CanvasCamera(slot),
                Camera::default(),
                Transform::default(),
                Projection::Orthographic(OrthographicProjection::default_2d()),
            ))
            .id()
    }

    /// Runs the layout and camera sync in their application order.
    fn sync(world: &mut World) {
        world
            .run_system_once(layout_canvas_panes)
            .expect("pane layout");
        world
            .run_system_once(sync_canvas_cameras)
            .expect("camera sync");
    }

    #[test]
    fn canvas_cameras_follow_pane_rectangles_and_scale_factor() {
        let (mut world, left, right) = camera_world();
        world
            .resource_mut::<GuiState>()
            .workspace
            .panes_mut()
            .pane_mut(PaneSlot::Left)
            .view = PaneView {
            translation: Vec2::new(3.0, -4.0),
            scale: 0.5,
        };

        sync(&mut world);

        let left_camera = world.get::<Camera>(left).expect("left camera");
        let viewport = left_camera.viewport.as_ref().expect("left viewport");
        assert!(left_camera.is_active);
        // The canvas spans the whole window under the chrome, so the camera
        // renders the full window instead of only the visible pane.
        assert_eq!(viewport.physical_position, UVec2::new(0, 0));
        assert_eq!(viewport.physical_size, UVec2::new(2000, 1200));
        assert!(
            !world.get::<Camera>(right).expect("right camera").is_active,
            "the right pane is hidden by default",
        );
        // The origin compensates for the render rectangle's centre being
        // 20 logical pixels above the visible pane's centre.
        assert_eq!(
            world.get::<Transform>(left).expect("transform").translation,
            Vec3::new(3.0, 6.0, 0.0),
        );
        let Projection::Orthographic(projection) =
            world.get::<Projection>(left).expect("projection")
        else {
            panic!("expected an orthographic projection");
        };
        assert!((projection.scale - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn opening_the_split_activates_the_right_camera_in_its_half() {
        let (mut world, _left, right) = camera_world();
        sync(&mut world);
        world
            .resource_mut::<GuiState>()
            .set_right_pane_visible(true);
        sync(&mut world);

        let right_camera = world.get::<Camera>(right).expect("right camera");
        let viewport = right_camera.viewport.as_ref().expect("right viewport");
        assert!(right_camera.is_active);
        // Each pane renders its half of the whole window, split in the middle
        // of the two-pixel gap between the visible panes.
        assert_eq!(viewport.physical_position, UVec2::new(1000, 0));
        assert_eq!(viewport.physical_size, UVec2::new(1000, 1200));
    }
}
