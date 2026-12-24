//! Bevy mesh submission for the painted canvas panes.
//!
//! Each pane owns one mesh entity on its render layer and one paint cache. A
//! pane's mesh is rebuilt only when its document, view, size, palette or
//! transient canvas state changes; a document shown in both panes is still
//! evaluated once and painted twice from the same document.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::path_renderer::{CanvasBatch, CanvasMesh};
use crate::state::{
    ActiveTool, CanvasScene, Document, DocumentId, GuiState, PanePointer, PaneSlot, PaneView,
};

use super::paint::paint_scene;

/// Everything outside the document that changes one pane's painted canvas.
#[derive(Clone, Debug, PartialEq)]
struct PaintInputs {
    document: DocumentId,
    document_revision: u64,
    preview_revision: u64,
    scene_hash: u64,
    origin: Vec2,
    view_scale: f32,
    render_size: Vec2,
    pixel_scale: f32,
    palette: crate::presentation::CanvasPalette,
}

impl PaintInputs {
    #[allow(
        clippy::too_many_arguments,
        reason = "The cache key includes each independent pane rendering input."
    )]
    fn new(
        document: &Document,
        pointer: &PanePointer,
        tool: ActiveTool,
        view: PaneView,
        origin: Vec2,
        render_size: Vec2,
        pixel_scale: f32,
        palette: crate::presentation::CanvasPalette,
    ) -> Self {
        Self {
            document: document.id,
            document_revision: document.edit_revision,
            preview_revision: document.preview_revision,
            scene_hash: scene_hash(document, pointer, tool),
            origin,
            view_scale: view.scale,
            render_size,
            pixel_scale,
            palette,
        }
    }
}

/// Hashes the transient canvas state that is not part of the document revision.
fn scene_hash(document: &Document, pointer: &PanePointer, tool: ActiveTool) -> u64 {
    let mut hasher = DefaultHasher::new();
    tool.hash(&mut hasher);
    document.selected.hash(&mut hasher);
    document.extra_selected.hash(&mut hasher);
    document.tool_inputs.hash(&mut hasher);
    document
        .mark_pending
        .as_ref()
        .map(|pending| (&pending.label, pending.is_point))
        .hash(&mut hasher);
    pointer.hovered.hash(&mut hasher);
    hash_option_vec2(pointer.cursor_world, &mut hasher);
    if let Some(marquee) = pointer.marquee {
        hash_vec2(marquee.start, &mut hasher);
        hash_vec2(marquee.current, &mut hasher);
    }
    pointer.dragging.is_some().hash(&mut hasher);
    pointer.preview.is_some().hash(&mut hasher);
    hash_option_vec2(pointer.pan_cursor, &mut hasher);
    hash_option_vec2(pointer.middle_pan_cursor, &mut hasher);
    hasher.finish()
}

fn hash_vec2(value: Vec2, hasher: &mut impl Hasher) {
    value.x.to_bits().hash(hasher);
    value.y.to_bits().hash(hasher);
}

fn hash_option_vec2(value: Option<Vec2>, hasher: &mut impl Hasher) {
    value.is_some().hash(hasher);
    if let Some(value) = value {
        hash_vec2(value, hasher);
    }
}

/// One pane's painted mesh and the inputs it was built from.
#[derive(Default)]
pub(crate) struct PanePaint {
    batch: CanvasBatch,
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
    state: Res<GuiState>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut paints: Local<[PanePaint; 2]>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let palette = crate::presentation::canvas_palette(crate::presentation::system_theme(&windows));
    let render_rects = crate::canvas::render_rects(window, &state);
    for slot in state.workspace.panes().visible_slots() {
        let pane = state.pane(slot);
        let Some(document) = state.workspace.document(pane.document) else {
            continue;
        };
        let Some(render_rect) = render_rects[slot.index()] else {
            continue;
        };
        if render_rect.size().min_element() <= 0.0 {
            continue;
        }
        paint_pane(
            &mut commands,
            &mut meshes,
            &mut materials,
            &mut paints[slot.index()],
            &state,
            document,
            pane,
            slot,
            render_rect,
            palette,
            window.scale_factor(),
            time.elapsed_secs(),
        );
    }
}

/// Repaints one pane when its cached inputs no longer match.
#[allow(
    clippy::too_many_arguments,
    reason = "One pane needs the render assets, its cache, and the document, pane, and frame state."
)]
fn paint_pane(
    commands: &mut Commands<'_, '_>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    paint: &mut PanePaint,
    state: &GuiState,
    document: &Document,
    pane: &crate::state::Pane,
    slot: PaneSlot,
    render_rect: Rect,
    palette: crate::presentation::CanvasPalette,
    pixel_scale: f32,
    time: f32,
) {
    let origin = crate::canvas::render_origin(pane.rect, render_rect, pane.view);
    let render_size = render_rect.size();
    let inputs = PaintInputs::new(
        document,
        &pane.pointer,
        state.active_tool,
        pane.view,
        origin,
        render_size,
        pixel_scale,
        palette,
    );
    if can_reuse_mesh(
        &paint.batch,
        state.active_tool,
        paint.inputs.as_ref(),
        &inputs,
    ) {
        return;
    }
    paint.inputs = Some(inputs);
    paint.batch.painter.clear();
    paint.batch.painter.set_pixel_scale(pixel_scale);
    let scene = CanvasScene::new(
        document,
        &pane.pointer,
        state.active_tool,
        state.selection_radius,
    );
    paint_scene(
        &mut paint.batch.painter,
        &scene,
        render_size,
        origin,
        pane.view.scale,
        palette,
        time,
    );
    submit_pane_mesh(commands, meshes, materials, paint, pane, slot, origin);
}

/// Reports painter errors and submits the finished mesh, or hides an empty one.
fn submit_pane_mesh(
    commands: &mut Commands<'_, '_>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    paint: &mut PanePaint,
    pane: &crate::state::Pane,
    slot: PaneSlot,
    origin: Vec2,
) {
    report_painter_error(&mut paint.batch);
    if paint.batch.painter.is_empty() {
        hide_mesh(commands, &paint.batch);
        return;
    }
    let mesh = paint.batch.painter.mesh();
    let mesh_transform = Transform::from_xyz(origin.x, origin.y, 0.0).with_scale(Vec3::new(
        pane.view.scale,
        pane.view.scale,
        1.0,
    ));
    submit_mesh(
        commands,
        meshes,
        materials,
        &mut paint.batch,
        mesh_transform,
        mesh,
        RenderLayers::layer(slot.index()),
    );
}

/// Whether the previous mesh still matches the document and pane state.
fn can_reuse_mesh(
    batch: &CanvasBatch,
    tool: ActiveTool,
    cached: Option<&PaintInputs>,
    inputs: &PaintInputs,
) -> bool {
    // The mark overlay pulses with time, so it is never cached.
    batch.mesh.is_some() && tool != ActiveTool::Mark && cached == Some(inputs)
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
    layers: RenderLayers,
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
                    layers,
                ))
                .id(),
        );
        batch.mesh = Some(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::{PaintInputs, can_reuse_mesh};
    use crate::geodesic_core::Label;
    use crate::path_renderer::CanvasBatch;
    use crate::presentation::canvas_palette;
    use crate::state::{ActiveTool, GuiState, PaneView};
    use bevy::prelude::Vec2;
    use bevy::window::WindowTheme;

    fn inputs(state: &GuiState, view: PaneView, size: Vec2) -> PaintInputs {
        let pane = state.pane(crate::state::PaneSlot::Left);
        PaintInputs::new(
            state.workspace.active(),
            &pane.pointer,
            state.active_tool,
            view,
            view.translation,
            size,
            1.0,
            canvas_palette(Some(WindowTheme::Light)),
        )
    }

    #[test]
    fn identical_pane_inputs_reuse_the_mesh() {
        let state = GuiState::default();
        let view = PaneView::default();
        let size = Vec2::new(640.0, 480.0);
        let first = inputs(&state, view, size);
        let second = inputs(&state, view, size);
        assert_eq!(first, second);
        assert!(can_reuse_mesh(
            &painted(),
            ActiveTool::Move,
            Some(&first),
            &second
        ));
    }

    #[test]
    fn view_document_and_pointer_changes_invalidate_the_mesh() {
        let mut state = GuiState::default();
        let view = PaneView::default();
        let size = Vec2::new(640.0, 480.0);
        let base = inputs(&state, view, size);

        let zoomed = PaintInputs::new(
            state.workspace.active(),
            &state.pane(crate::state::PaneSlot::Left).pointer,
            state.active_tool,
            PaneView {
                scale: view.scale * 2.0,
                ..view
            },
            view.translation,
            size,
            1.0,
            canvas_palette(Some(WindowTheme::Light)),
        );
        assert_ne!(base, zoomed, "a view change repaints");

        let resized = inputs(&state, view, size + Vec2::X);
        assert_ne!(base, resized, "a pane resize repaints");

        let dark = PaintInputs::new(
            state.workspace.active(),
            &state.pane(crate::state::PaneSlot::Left).pointer,
            state.active_tool,
            view,
            view.translation,
            size,
            1.0,
            canvas_palette(Some(WindowTheme::Dark)),
        );
        assert_ne!(base, dark, "a palette change repaints");

        state.select_only(Label::parse("A").expect("label"));
        let selected = inputs(&state, view, size);
        assert_ne!(base, selected, "a selection change repaints");

        state.sync_lisp_draft();
        let edited = inputs(&state, view, size);
        assert_ne!(selected, edited, "a document edit repaints");

        state.active_pane_mut().pointer.cursor_world = Some(Vec2::ONE);
        let hovered = inputs(&state, view, size);
        assert_ne!(edited, hovered, "pointer movement repaints");
    }

    #[test]
    fn pixel_scale_change_invalidates_the_mesh() {
        let state = GuiState::default();
        let view = PaneView::default();
        let size = Vec2::new(640.0, 480.0);
        let base = inputs(&state, view, size);
        let scaled = PaintInputs::new(
            state.workspace.active(),
            &state.pane(crate::state::PaneSlot::Left).pointer,
            state.active_tool,
            view,
            view.translation,
            size,
            2.0,
            canvas_palette(Some(WindowTheme::Light)),
        );
        assert_ne!(base, scaled);
    }

    #[test]
    #[ignore = "manual CPU baseline for two-pane canvas tessellation"]
    fn benchmark_two_pane_tessellation() {
        let mut state = GuiState::default();
        for index in 0..500 {
            state
                .project
                .construction
                .apply(crate::geodesic_core::GeoCommand::AddPoint {
                    label: Label::parse(format!("P{index}")).expect("label"),
                    point: crate::geodesic_core::ProjectivePoint::real_affine(
                        f64::from(index % 20 - 10),
                        f64::from(index / 20 - 12),
                    ),
                })
                .expect("point");
        }
        state.preview_snapshot = state.project.construction.evaluate().ok();
        let scene = state.scene();
        let palette = canvas_palette(Some(WindowTheme::Light));
        let mut painter = crate::path_renderer::PathPainter::default();
        painter.set_pixel_scale(1.0);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            for (size, scale) in [
                (Vec2::new(200.0, 400.0), 0.1),
                (Vec2::new(440.0, 400.0), 0.2),
            ] {
                painter.clear();
                super::super::paint::paint_scene(
                    &mut painter,
                    &scene,
                    size,
                    Vec2::ZERO,
                    scale,
                    palette,
                    0.0,
                );
                std::hint::black_box(painter.mesh());
            }
        }
        eprintln!(
            "two-pane baseline: 500 points, 100 pairs, {:?}",
            start.elapsed(),
        );
    }

    /// A batch that already owns a mesh handle, as after one paint.
    fn painted() -> CanvasBatch {
        CanvasBatch {
            mesh: Some(bevy::prelude::Handle::default()),
            ..CanvasBatch::default()
        }
    }
}
