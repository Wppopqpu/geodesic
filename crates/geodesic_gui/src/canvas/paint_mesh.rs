//! Bevy mesh submission for the painted canvas.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::path_renderer::{CanvasBatch, CanvasMesh};
use crate::state::{ActiveTool, GuiState};

use super::paint::paint_scene;

/// Everything outside [`GuiState`] that changes the painted canvas.
#[derive(Clone, PartialEq)]
struct PaintInputs {
    window_size: Vec2,
    camera_translation: Vec3,
    camera_scale: f32,
    palette: crate::presentation::CanvasPalette,
}

/// Remembers the inputs of the last painted frame.
#[derive(Default)]
pub(crate) struct PaintCache {
    inputs: Option<PaintInputs>,
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "Bevy system resources are passed through ECS wrappers."
)]
pub(crate) fn draw_canvas(
    mut commands: Commands,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Transform, &Projection), With<Camera2d>>,
    state: Res<GuiState>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut batch: Local<CanvasBatch>,
    mut cache: Local<PaintCache>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((transform, Projection::Orthographic(projection))) = camera.single() else {
        return;
    };
    let palette = crate::presentation::canvas_palette(crate::presentation::system_theme(&windows));
    let inputs = PaintInputs {
        window_size: window.size(),
        camera_translation: transform.translation,
        camera_scale: projection.scale,
        palette,
    };
    if can_reuse_mesh(&batch, &state, state.is_changed(), &cache, &inputs) {
        return;
    }
    cache.inputs = Some(inputs);
    batch.painter.clear();
    batch.painter.set_pixel_scale(window.scale_factor());
    paint_scene(
        &mut batch.painter,
        state.as_ref(),
        window.size(),
        transform.translation.truncate(),
        projection.scale,
        palette,
        time.elapsed_secs(),
    );
    report_painter_error(&mut batch);
    if batch.painter.is_empty() {
        hide_mesh(&mut commands, &batch);
        return;
    }
    let mesh = batch.painter.mesh();
    let mesh_transform = Transform::from_xyz(transform.translation.x, transform.translation.y, 0.0)
        .with_scale(Vec3::new(projection.scale, projection.scale, 1.0));
    submit_mesh(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut batch,
        mesh_transform,
        mesh,
    );
}

/// Whether the previous frame's mesh still matches the state and camera.
fn can_reuse_mesh(
    batch: &CanvasBatch,
    state: &GuiState,
    state_changed: bool,
    cache: &PaintCache,
    inputs: &PaintInputs,
) -> bool {
    batch.mesh.is_some()
        && state.active_tool != ActiveTool::Mark
        && !state_changed
        && cache.inputs.as_ref() == Some(inputs)
}

/// Warns once per distinct painter error.
fn report_painter_error(batch: &mut CanvasBatch) {
    let error = batch.painter.error().map(str::to_owned);
    if error != batch.last_error {
        if let Some(error) = &error {
            warn!("{error}");
        }
        batch.last_error = error;
    }
}

/// Hides the previous mesh when the painter produced nothing.
///
/// Hiding the previous mesh avoids handing Bevy an empty asset, which would
/// log an allocator warning on every frame.
fn hide_mesh(commands: &mut Commands<'_, '_>, batch: &CanvasBatch) {
    if let Some(entity) = batch.entity {
        commands.entity(entity).insert(Visibility::Hidden);
    }
}

/// Uploads the painted mesh, reusing the entity and handle once they exist.
fn submit_mesh(
    commands: &mut Commands<'_, '_>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    batch: &mut CanvasBatch,
    mesh_transform: Transform,
    mesh: Mesh,
) {
    if let Some(handle) = &batch.mesh {
        if let Some(mut asset) = meshes.get_mut(handle) {
            *asset = mesh;
        }
        if let Some(entity) = batch.entity {
            commands
                .entity(entity)
                .insert((mesh_transform, Visibility::Visible));
        }
    } else {
        let handle = meshes.add(mesh);
        let material = materials.add(ColorMaterial {
            color: Color::WHITE,
            alpha_mode: bevy::sprite_render::AlphaMode2d::Blend,
            ..default()
        });
        batch.entity = Some(
            commands
                .spawn((
                    CanvasMesh,
                    Mesh2d(handle.clone()),
                    MeshMaterial2d(material),
                    mesh_transform,
                ))
                .id(),
        );
        batch.mesh = Some(handle);
    }
}
