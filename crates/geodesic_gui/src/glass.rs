//! Frosted-glass backdrop: offscreen canvas targets, reduced blur passes, and
//! the dirty cache that keeps the blur off idle frames.
//!
//! The canvas cameras render into an offscreen [`Image`] instead of the window.
//! The chrome then samples that image twice: sharply as the canvas itself, and
//! blurred behind every translucent surface. The blur runs at a fraction of the
//! window resolution in two separable passes, and only when the canvas inputs
//! changed, so a static scene costs nothing beyond the sharp pass.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{Material2d, Material2dPlugin};
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiTextureHandle, EguiUserTextures, egui};

use crate::canvas::CanvasCamera;
use crate::presentation::{CanvasPalette, canvas_palette, system_theme};
use crate::state::{GuiState, PaneSlot};

/// Physical pixels per texel in the blurred backdrop.
pub(crate) const BLUR_DIVISOR: u32 = 4;
/// Render layer of the box-downsample pass.
pub(crate) const DOWNSAMPLE_BLUR_LAYER: usize = 2;
/// Render layer of the horizontal blur quad; the vertical pass is one above.
pub(crate) const HORIZONTAL_BLUR_LAYER: usize = 3;
/// Render layer of the vertical blur quad.
pub(crate) const VERTICAL_BLUR_LAYER: usize = 4;
/// Render layer of the egui camera, above every canvas and blur layer.
pub(crate) const EGUI_LAYER: usize = 5;
/// Extra frames the blur stays active after a change. The first render also
/// needs time for the material pipeline and render-target textures to reach
/// the render world before the cameras may be parked.
const BLUR_WARMUP_FRAMES: u8 = 60;

/// Size of the blurred backdrop for a window of `size` physical pixels.
pub(crate) fn blur_size(size: UVec2) -> UVec2 {
    UVec2::new(
        (size.x / BLUR_DIVISOR).max(1),
        (size.y / BLUR_DIVISOR).max(1),
    )
}

/// UV offset of one blur tap, in the reduced target's texels.
///
/// Both Gaussian passes read and write the reduced target, so each tap moves
/// exactly one target texel.
pub(crate) fn blur_step(target_size: UVec2) -> Vec2 {
    let size = target_size.as_vec2().max(Vec2::ONE);
    Vec2::new(1.0 / size.x, 1.0 / size.y)
}

/// UV offset from a target texel centre to one 2x2 source quadrant centre.
///
/// One target texel spans [`BLUR_DIVISOR`] source texels, so a bilinear tap one
/// source texel off-centre averages one 2x2 block; the four quadrant taps then
/// cover the whole footprint with equal weight, and every source texel
/// contributes to the reduced image.
#[allow(
    clippy::cast_precision_loss,
    reason = "Texture sizes are exact in f32 well below 2^24 pixels."
)]
pub(crate) fn downsample_quadrant(target_size: UVec2) -> Vec2 {
    blur_step(target_size) / BLUR_DIVISOR as f32
}

/// Remembers the canvas inputs the blurred backdrop was built from.
#[derive(Default)]
pub(crate) struct BackdropCache {
    stamp: Option<u64>,
}

impl BackdropCache {
    /// Records one frame's stamp, returning whether the blur must rerun.
    pub(crate) fn update(&mut self, stamp: u64) -> bool {
        if self.stamp == Some(stamp) {
            return false;
        }
        self.stamp = Some(stamp);
        true
    }

    /// Forgets the last stamp, forcing a recompute after the images changed.
    pub(crate) fn invalidate(&mut self) {
        self.stamp = None;
    }
}

/// One frame's inputs that decide whether the blurred backdrop is stale.
///
/// Everything is hashed from cheap identity and revision values; the project is
/// never cloned or re-evaluated just to decide whether to blur it again.
pub(crate) fn backdrop_stamp(window_size: UVec2, state: &GuiState, palette: CanvasPalette) -> u64 {
    let mut hasher = DefaultHasher::new();
    window_size.hash(&mut hasher);
    hash_color(palette.background, &mut hasher);
    hash_color(palette.grid, &mut hasher);
    hash_color(palette.axes, &mut hasher);
    palette.axis_text.hash(&mut hasher);
    state.active_slot().index().hash(&mut hasher);
    state.right_pane_visible().hash(&mut hasher);
    state.active_tool.hash(&mut hasher);
    for slot in PaneSlot::ALL {
        let pane = state.pane(slot);
        slot.index().hash(&mut hasher);
        pane.document.hash(&mut hasher);
        hash_vec2(pane.view.translation, &mut hasher);
        pane.view.scale.to_bits().hash(&mut hasher);
        hash_rect(pane.rect, &mut hasher);
        if let Some(document) = state.workspace.document(pane.document) {
            document.edit_revision.hash(&mut hasher);
            document.preview_revision.hash(&mut hasher);
            document.selected.hash(&mut hasher);
            document.extra_selected.hash(&mut hasher);
            document.tool_inputs.hash(&mut hasher);
            document
                .mark_pending
                .as_ref()
                .map(|pending| (&pending.label, pending.is_point))
                .hash(&mut hasher);
        }
        let pointer = &pane.pointer;
        pointer.hovered.hash(&mut hasher);
        pointer.cursor_world.is_some().hash(&mut hasher);
        pointer.dragging.is_some().hash(&mut hasher);
        pointer.preview.is_some().hash(&mut hasher);
        pointer.pan_cursor.is_some().hash(&mut hasher);
        pointer.middle_pan_cursor.is_some().hash(&mut hasher);
        if let Some(marquee) = pointer.marquee {
            hash_vec2(marquee.start, &mut hasher);
            hash_vec2(marquee.current, &mut hasher);
        }
    }
    hasher.finish()
}

fn hash_vec2(value: Vec2, hasher: &mut impl Hasher) {
    value.x.to_bits().hash(hasher);
    value.y.to_bits().hash(hasher);
}

fn hash_rect(rect: Rect, hasher: &mut impl Hasher) {
    hash_vec2(rect.min, hasher);
    hash_vec2(rect.max, hasher);
}

fn hash_color(color: Color, hasher: &mut impl Hasher) {
    let color = color.to_srgba();
    for channel in [color.red, color.green, color.blue, color.alpha] {
        channel.to_bits().hash(hasher);
    }
}

/// Uniform of one separable blur pass.
#[derive(Clone, Copy, Debug, ShaderType)]
struct BlurSettings {
    /// `xy`: UV step of one tap. `zw`: unused.
    step: Vec4,
}

/// Uniform of the box-downsample pass.
#[derive(Clone, Copy, Debug, ShaderType)]
struct DownsampleSettings {
    /// `xy`: UV offset of one 2x2 source quadrant. `zw`: unused.
    quadrant: Vec4,
}

/// Full-screen material sampling one texture with a separable Gaussian kernel.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct GlassBlurMaterial {
    #[uniform(0)]
    settings: BlurSettings,
    #[texture(1)]
    #[sampler(2)]
    source: Handle<Image>,
}

/// Full-screen material box-averaging the canvas into the reduced target.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct GlassDownsampleMaterial {
    #[uniform(0)]
    settings: DownsampleSettings,
    #[texture(1)]
    #[sampler(2)]
    source: Handle<Image>,
}

/// Embedded blur shader, registered once by [`glass_plugin`].
///
/// Embedding keeps the material independent of the working directory the
/// application is started from; the `.wesl` source stays in `assets/shaders`.
static BLUR_SHADER: OnceLock<Handle<Shader>> = OnceLock::new();
/// Embedded box-downsample shader.
static DOWNSAMPLE_SHADER: OnceLock<Handle<Shader>> = OnceLock::new();

impl Material2d for GlassBlurMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(BLUR_SHADER.get().cloned().unwrap_or_default())
    }
}

impl Material2d for GlassDownsampleMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(DOWNSAMPLE_SHADER.get().cloned().unwrap_or_default())
    }
}

/// Offscreen canvas and blur targets, their egui texture ids, and the blur
/// cameras driven by the dirty cache.
#[derive(Resource)]
pub(crate) struct GlassBackdrop {
    size: UVec2,
    scale_factor: f32,
    canvas: Handle<Image>,
    downsampled: Handle<Image>,
    scratch: Handle<Image>,
    blurred: Handle<Image>,
    canvas_texture: egui::TextureId,
    blurred_texture: egui::TextureId,
    passes: BlurPasses,
    cache: BackdropCache,
    warmup: u8,
}

impl GlassBackdrop {
    /// egui texture of the sharp canvas image.
    pub(crate) fn canvas_texture(&self) -> egui::TextureId {
        self.canvas_texture
    }

    /// egui texture of the blurred canvas backdrop.
    pub(crate) fn blurred_texture(&self) -> egui::TextureId {
        self.blurred_texture
    }
}

/// Registers the blur shaders and materials with the 2D renderer.
pub(crate) fn glass_plugin(app: &mut App) {
    let (blur, downsample) = {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        (
            shaders.add(Shader::from_wesl(
                include_str!("../../../assets/shaders/glass_blur.wesl"),
                "glass_blur.wesl",
            )),
            shaders.add(Shader::from_wesl(
                include_str!("../../../assets/shaders/glass_downsample.wesl"),
                "glass_downsample.wesl",
            )),
        )
    };
    let _ = BLUR_SHADER.set(blur);
    let _ = DOWNSAMPLE_SHADER.set(downsample);
    app.add_plugins((
        Material2dPlugin::<GlassBlurMaterial>::default(),
        Material2dPlugin::<GlassDownsampleMaterial>::default(),
    ));
}

/// The offscreen images of one backdrop size.
struct BackdropImages {
    canvas: Handle<Image>,
    downsampled: Handle<Image>,
    scratch: Handle<Image>,
    blurred: Handle<Image>,
}

/// Cameras, quads, and materials of the three backdrop passes.
struct BlurPasses {
    downsample_camera: Entity,
    horizontal_camera: Entity,
    vertical_camera: Entity,
    downsample_quad: Entity,
    horizontal_quad: Entity,
    vertical_quad: Entity,
    downsample_material: Handle<GlassDownsampleMaterial>,
    horizontal_material: Handle<GlassBlurMaterial>,
    vertical_material: Handle<GlassBlurMaterial>,
}

/// Creates the offscreen targets, retargets the canvas cameras, and starts the
/// blur passes.
#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "One render-target setup needs every asset store it feeds, and Bevy systems receive resources by value."
)]
pub(crate) fn setup_glass_backdrop(
    mut commands: Commands,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GlassBlurMaterial>>,
    mut downsample_materials: ResMut<Assets<GlassDownsampleMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut user_textures: ResMut<EguiUserTextures>,
    mut canvas_targets: Query<&mut RenderTarget, With<CanvasCamera>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let size = window.physical_size().max(UVec2::ONE);
    let scale_factor = window.scale_factor();
    let reduced = blur_size(size);
    let images = backdrop_images(&mut images, size);
    retarget_canvas_cameras(&mut canvas_targets, &images.canvas, scale_factor);
    let passes = spawn_blur_passes(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut downsample_materials,
        &images,
        reduced,
    );
    let canvas_texture = user_textures.add_image(EguiTextureHandle::Weak(images.canvas.id()));
    let blurred_texture = user_textures.add_image(EguiTextureHandle::Weak(images.blurred.id()));

    commands.insert_resource(GlassBackdrop {
        size,
        scale_factor,
        canvas: images.canvas,
        downsampled: images.downsampled,
        scratch: images.scratch,
        blurred: images.blurred,
        canvas_texture,
        blurred_texture,
        passes,
        cache: BackdropCache::default(),
        warmup: BLUR_WARMUP_FRAMES,
    });
}

/// Full-size canvas image and the reduced blur chain.
fn backdrop_images(images: &mut Assets<Image>, size: UVec2) -> BackdropImages {
    let reduced = blur_size(size);
    BackdropImages {
        canvas: images.add(canvas_image(size)),
        downsampled: images.add(canvas_image(reduced)),
        scratch: images.add(canvas_image(reduced)),
        blurred: images.add(canvas_image(reduced)),
    }
}

/// Points every canvas camera at the offscreen canvas image.
fn retarget_canvas_cameras(
    targets: &mut Query<&mut RenderTarget, With<CanvasCamera>>,
    canvas: &Handle<Image>,
    scale_factor: f32,
) {
    for mut target in targets {
        *target = RenderTarget::Image(bevy::camera::ImageRenderTarget {
            handle: canvas.clone(),
            scale_factor,
        });
    }
}

/// Spawns the three backdrop passes: box downsample, then two Gaussian passes.
#[allow(
    clippy::too_many_arguments,
    reason = "One blur chain needs its command queue, mesh, materials, images, and target size."
)]
fn spawn_blur_passes(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<GlassBlurMaterial>,
    downsample_materials: &mut Assets<GlassDownsampleMaterial>,
    images: &BackdropImages,
    reduced: UVec2,
) -> BlurPasses {
    let (downsample_material, horizontal_material, vertical_material) =
        backdrop_materials(materials, downsample_materials, images, reduced);
    let quad = meshes.add(unit_quad());
    let [downsample_quad, horizontal_quad, vertical_quad] = spawn_blur_quads(
        commands,
        &quad,
        &downsample_material,
        &horizontal_material,
        &vertical_material,
        reduced,
    );
    let [downsample_camera, horizontal_camera, vertical_camera] =
        spawn_blur_cameras(commands, images);
    BlurPasses {
        downsample_camera,
        horizontal_camera,
        vertical_camera,
        downsample_quad,
        horizontal_quad,
        vertical_quad,
        downsample_material,
        horizontal_material,
        vertical_material,
    }
}

/// Downsample and Gaussian materials of one reduced size.
fn backdrop_materials(
    materials: &mut Assets<GlassBlurMaterial>,
    downsample_materials: &mut Assets<GlassDownsampleMaterial>,
    images: &BackdropImages,
    reduced: UVec2,
) -> (
    Handle<GlassDownsampleMaterial>,
    Handle<GlassBlurMaterial>,
    Handle<GlassBlurMaterial>,
) {
    let step = blur_step(reduced);
    let quadrant = downsample_quadrant(reduced);
    let downsample = downsample_materials.add(GlassDownsampleMaterial {
        settings: DownsampleSettings {
            quadrant: quadrant.extend(0.0).extend(0.0),
        },
        source: images.canvas.clone(),
    });
    let horizontal = materials.add(GlassBlurMaterial {
        settings: BlurSettings {
            step: step.extend(0.0).extend(0.0),
        },
        source: images.downsampled.clone(),
    });
    let vertical = materials.add(GlassBlurMaterial {
        settings: BlurSettings {
            step: Vec4::new(0.0, step.y, 0.0, 0.0),
        },
        source: images.scratch.clone(),
    });
    (downsample, horizontal, vertical)
}

/// One full-window quad per pass, in pass order.
fn spawn_blur_quads(
    commands: &mut Commands,
    quad: &Handle<Mesh>,
    downsample_material: &Handle<GlassDownsampleMaterial>,
    horizontal_material: &Handle<GlassBlurMaterial>,
    vertical_material: &Handle<GlassBlurMaterial>,
    reduced: UVec2,
) -> [Entity; 3] {
    [
        spawn_blur_quad(
            commands,
            quad,
            downsample_material,
            DOWNSAMPLE_BLUR_LAYER,
            reduced,
        ),
        spawn_blur_quad(
            commands,
            quad,
            horizontal_material,
            HORIZONTAL_BLUR_LAYER,
            reduced,
        ),
        spawn_blur_quad(
            commands,
            quad,
            vertical_material,
            VERTICAL_BLUR_LAYER,
            reduced,
        ),
    ]
}

/// One camera per pass, in pass order: downsample, horizontal, vertical.
fn spawn_blur_cameras(commands: &mut Commands, images: &BackdropImages) -> [Entity; 3] {
    [
        spawn_blur_camera(
            commands,
            DOWNSAMPLE_BLUR_LAYER,
            2,
            images.downsampled.clone(),
        ),
        spawn_blur_camera(commands, HORIZONTAL_BLUR_LAYER, 3, images.scratch.clone()),
        spawn_blur_camera(commands, VERTICAL_BLUR_LAYER, 4, images.blurred.clone()),
    ]
}

/// One full-window quad on its own render layer.
#[allow(
    clippy::cast_precision_loss,
    reason = "Texture sizes are exact in f32 well below 2^24 pixels."
)]
fn spawn_blur_quad<M: Material2d>(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    material: &Handle<M>,
    layer: usize,
    size: UVec2,
) -> Entity {
    commands
        .spawn((
            Mesh2d(mesh.clone()),
            MeshMaterial2d(material.clone()),
            Transform::from_scale(Vec3::new(size.x as f32, size.y as f32, 1.0)),
            RenderLayers::layer(layer),
        ))
        .id()
}

/// One blur camera rendering its layer into an image target.
fn spawn_blur_camera(
    commands: &mut Commands,
    layer: usize,
    order: isize,
    target: Handle<Image>,
) -> Entity {
    commands
        .spawn((
            Camera2d,
            Camera {
                order,
                clear_color: ClearColorConfig::Default,
                // The dirty cache activates the pass only when the canvas moved.
                is_active: false,
                ..default()
            },
            RenderTarget::Image(bevy::camera::ImageRenderTarget {
                handle: target,
                scale_factor: 1.0,
            }),
            Msaa::Off,
            Projection::Orthographic(OrthographicProjection::default_2d()),
            RenderLayers::layer(layer),
        ))
        .id()
}

/// A render target image the egui pass samples with linear filtering.
fn canvas_image(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.sampler = bevy::image::ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        ..default()
    });
    image
}

/// Unit quad with top-left UV origin, scaled by each blur quad's transform.
fn unit_quad() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::mesh::{Indices, PrimitiveTopology};

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.5, 0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
        ],
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
    );
    mesh.insert_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3]));
    mesh
}

/// Rebuilds the offscreen images after the window changed size or scale.
#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    clippy::cast_precision_loss,
    reason = "Bevy systems receive resources by value, and texture sizes are exact in f32 well below 2^24 pixels."
)]
pub(crate) fn resize_glass_backdrop(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut backdrop: ResMut<GlassBackdrop>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GlassBlurMaterial>>,
    mut downsample_materials: ResMut<Assets<GlassDownsampleMaterial>>,
    mut transforms: Query<&mut Transform>,
    mut targets: Query<&mut RenderTarget, With<CanvasCamera>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let size = window.physical_size().max(UVec2::ONE);
    let scale_factor = window.scale_factor();
    if size == backdrop.size && (scale_factor - backdrop.scale_factor).abs() < f32::EPSILON {
        return;
    }
    let reduced = blur_size(size);
    replace_image(&mut images, &backdrop.canvas, canvas_image(size));
    replace_image(&mut images, &backdrop.downsampled, canvas_image(reduced));
    replace_image(&mut images, &backdrop.scratch, canvas_image(reduced));
    replace_image(&mut images, &backdrop.blurred, canvas_image(reduced));
    backdrop.size = size;
    backdrop.scale_factor = scale_factor;
    let step = blur_step(reduced);
    if let Some(mut material) = materials.get_mut(&backdrop.passes.horizontal_material) {
        material.settings.step = step.extend(0.0).extend(0.0);
    }
    if let Some(mut material) = materials.get_mut(&backdrop.passes.vertical_material) {
        material.settings.step = Vec4::new(0.0, step.y, 0.0, 0.0);
    }
    if let Some(mut material) = downsample_materials.get_mut(&backdrop.passes.downsample_material) {
        material.settings.quadrant = downsample_quadrant(reduced).extend(0.0).extend(0.0);
    }
    for entity in [
        backdrop.passes.downsample_quad,
        backdrop.passes.horizontal_quad,
        backdrop.passes.vertical_quad,
    ] {
        if let Ok(mut transform) = transforms.get_mut(entity) {
            transform.scale = Vec3::new(reduced.x as f32, reduced.y as f32, 1.0);
        }
    }
    for mut target in &mut targets {
        if let RenderTarget::Image(image) = &mut *target {
            image.scale_factor = scale_factor;
        }
    }
    backdrop.cache.invalidate();
}

/// Overwrites an image asset in place, keeping its handle and egui texture id.
fn replace_image(images: &mut Assets<Image>, handle: &Handle<Image>, image: Image) {
    if let Some(mut current) = images.get_mut(handle) {
        *current = image;
    }
}

/// Recomputes the blurred backdrop only when the canvas inputs changed.
#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resources by value."
)]
pub(crate) fn update_glass_backdrop(
    windows: Query<&Window, With<PrimaryWindow>>,
    state: Res<GuiState>,
    mut backdrop: ResMut<GlassBackdrop>,
    mut cameras: Query<&mut Camera>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let palette = canvas_palette(system_theme(&windows));
    let stamp = backdrop_stamp(window.physical_size(), &state, palette);
    if backdrop.cache.update(stamp) {
        backdrop.warmup = BLUR_WARMUP_FRAMES;
    }
    let active = backdrop.warmup > 0;
    backdrop.warmup = backdrop.warmup.saturating_sub(1);
    for entity in [
        backdrop.passes.downsample_camera,
        backdrop.passes.horizontal_camera,
        backdrop.passes.vertical_camera,
    ] {
        if let Ok(mut camera) = cameras.get_mut(entity) {
            camera.is_active = active;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BackdropCache, blur_size, blur_step, downsample_quadrant};
    use bevy::prelude::{UVec2, Vec2};

    #[test]
    fn the_blur_target_is_a_quarter_of_the_window() {
        assert_eq!(blur_size(UVec2::new(1280, 720)), UVec2::new(320, 180));
        assert_eq!(blur_size(UVec2::new(3, 3)), UVec2::new(1, 1));
        assert_eq!(blur_size(UVec2::new(0, 0)), UVec2::new(1, 1));
    }

    #[test]
    fn one_tap_moves_one_target_texel() {
        let target = UVec2::new(320, 180);
        let step = blur_step(target);
        assert!((step.x - 1.0 / 320.0).abs() < f32::EPSILON);
        assert!((step.y - 1.0 / 180.0).abs() < f32::EPSILON);
        assert_eq!(blur_step(UVec2::ZERO), Vec2::new(1.0, 1.0));
    }

    #[test]
    fn the_downsample_quadrants_cover_each_source_block() {
        let source = UVec2::new(1280, 720);
        let target = blur_size(source);
        let quadrant = downsample_quadrant(target);
        let source = source.as_vec2();
        let target = target.as_vec2();
        // One quadrant offset is exactly one source texel in UV space.
        assert!((quadrant.x * source.x - 1.0).abs() < 1e-5);
        assert!((quadrant.y * source.y - 1.0).abs() < 1e-5);
        // Target texel 0 is centred on source coordinate 2; its taps land on
        // coordinates 1 and 3, the centres of the two 2x2 halves of the 4x4
        // footprint, so no source texel can fall between samples.
        let centre = 0.5 * source / target;
        let tap = quadrant * source;
        assert!(((centre - tap).x - 1.0).abs() < 1e-5);
        assert!(((centre + tap).x - 3.0).abs() < 1e-5);
        assert!(((centre - tap).y - 1.0).abs() < 1e-5);
        assert!(((centre + tap).y - 3.0).abs() < 1e-5);
    }

    #[test]
    fn the_dirty_cache_recomputes_only_when_the_stamp_changes() {
        let mut cache = BackdropCache::default();
        assert!(cache.update(7), "the first stamp always computes");
        assert!(!cache.update(7), "an identical stamp reuses the backdrop");
        assert!(cache.update(8), "a changed stamp recomputes");
        assert!(!cache.update(8));
        cache.invalidate();
        assert!(cache.update(8), "invalidation forces the next compute");
    }
}
