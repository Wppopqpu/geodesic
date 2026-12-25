//! Opt-in GPU regression capture: requires a display and a working GPU adapter.

use crate::canvas::{draw_canvas, refresh_preview_snapshots};
use crate::geodesic_core::{ComplexCoordinate, GeoCommand, Label, ProjectiveLine, ProjectivePoint};
use crate::state::{GuiState, PaneSlot, PaneView};
use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::WindowResolution;
use bevy::winit::WinitPlugin;

#[test]
#[ignore = "requires a display/GPU; saves a reviewable canvas screenshot"]
fn capture_canvas_paths() {
    let scale = capture_scale();
    let mut state = GuiState::default();
    add_styled_points(&mut state, scale);
    add_styled_lines(&mut state, scale);
    add_line_marks(&mut state, scale);
    add_bounded_objects(&mut state);
    state.selected = Some(Label::parse("selected").expect("label"));
    run_capture(state, capture_dpi(), scale);
}

#[test]
#[ignore = "requires a display/GPU; checks two independent canvas viewports"]
fn capture_two_panes_large_coordinates() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Geodesic two-pane regression".to_owned(),
                    resolution: WindowResolution::new(640, 400).with_scale_factor_override(1.0),
                    ..default()
                }),
                ..default()
            })
            .set(WinitPlugin {
                run_on_any_thread: true,
            }),
    )
    .insert_resource(ClearColor(Color::WHITE))
    .insert_resource(two_pane_state())
    .add_systems(Startup, setup_two_pane_cameras)
    .add_systems(
        Update,
        (refresh_preview_snapshots, draw_canvas, capture_two_panes).chain(),
    );
    assert_eq!(app.run(), AppExit::Success);
}

fn two_pane_state() -> GuiState {
    let mut state = GuiState::default();
    state
        .project
        .construction
        .apply(GeoCommand::AddPoint {
            label: Label::parse("A").expect("label"),
            point: ProjectivePoint::real_affine(16_777_217.0, 0.0),
        })
        .expect("point");
    state.sync_lisp_draft();
    state.set_right_pane_visible(true);
    for (slot, min_x, max_x, scale) in [
        (PaneSlot::Left, 0.0, 200.0, 0.1),
        (PaneSlot::Right, 200.0, 640.0, 0.2),
    ] {
        let pane = state.workspace.panes_mut().pane_mut(slot);
        pane.rect = Rect::from_corners(Vec2::new(min_x, 0.0), Vec2::new(max_x, 400.0));
        pane.view = PaneView {
            translation: Vec2::new(16_777_216.0, 0.0),
            scale,
        };
    }
    state
}

fn setup_two_pane_cameras(mut commands: Commands) {
    use bevy::camera::Viewport;
    use bevy::camera::visibility::RenderLayers;

    for (slot, x, width, scale) in [
        (PaneSlot::Left, 0, 200, 0.1),
        (PaneSlot::Right, 200, 440, 0.2),
    ] {
        commands.spawn((
            Camera2d,
            Camera {
                order: isize::try_from(slot.index()).unwrap_or(0),
                viewport: Some(Viewport {
                    physical_position: UVec2::new(x, 0),
                    physical_size: UVec2::new(width, 400),
                    ..default()
                }),
                clear_color: if slot == PaneSlot::Left {
                    ClearColorConfig::Default
                } else {
                    ClearColorConfig::None
                },
                ..default()
            },
            Transform::from_xyz(16_777_216.0, 0.0, 0.0),
            Msaa::Sample4,
            Projection::Orthographic(OrthographicProjection {
                scale,
                ..OrthographicProjection::default_2d()
            }),
            RenderLayers::layer(slot.index()),
        ));
    }
}

fn capture_two_panes(
    mut commands: Commands,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    *frames += 1;
    if *frames == 30 {
        commands.spawn(Screenshot::primary_window()).observe(
            |capture: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                let image = &capture.event().image;
                for (x, name) in [(110, "left"), (425, "right")] {
                    let color = image.get_color_at(x, 200).expect("pixel").to_srgba();
                    assert!(
                        color.red < 0.8 || color.green < 0.8 || color.blue < 0.8,
                        "{name} pane point at x={x}: {color:?}",
                    );
                }
                exit.write(AppExit::Success);
            },
        );
    }
    if *frames == 600 {
        exit.write(AppExit::error());
    }
}

/// Keeps the tested line portions visible under mark-based line trimming.
fn add_line_marks(state: &mut GuiState, scale: f32) {
    for (name, y) in [("line_mark_top", 100.0), ("line_mark_bottom", -100.0)] {
        state
            .project
            .construction
            .apply(GeoCommand::AddPoint {
                label: Label::parse(name).expect("label"),
                point: ProjectivePoint::real_affine(150.0 * f64::from(scale), y * f64::from(scale)),
            })
            .expect("line mark point");
    }
    for (track, point) in [
        ("horizontal", "selected"),
        ("horizontal", "red"),
        ("phase_real", "line_mark_top"),
        ("phase_real", "line_mark_bottom"),
    ] {
        state.project.marks.insert(
            crate::geodesic_document::MarkRelation::incidence(
                Label::parse(track).expect("track"),
                Label::parse(point).expect("point"),
            ),
            crate::geodesic_document::MarkKind::Ordinary,
        );
    }
}

/// Numeric environment override, or `default` when unset or unparsable.
fn capture_setting(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .map(|value| value.parse::<f32>())
        .and_then(Result::ok)
        .unwrap_or(default)
}

fn capture_dpi() -> f32 {
    capture_setting("GEODESIC_TEST_DPI", 1.0)
}

fn capture_scale() -> f32 {
    capture_setting("GEODESIC_TEST_ZOOM", 0.02)
}

/// Points with distinct sizes, colors, and opacities, one of them selected.
fn add_styled_points(state: &mut GuiState, scale: f32) {
    for (name, x, y, size, color, opacity) in [
        ("selected", -100.0, 50.0, 0.15, "#1565c0", 1.0),
        ("red", 100.0, 50.0, 0.27, "#ff0000", 0.5),
        ("dependent_size", 0.0, -80.0, 0.12, "#00aa00", 1.0),
    ] {
        let label = Label::parse(name).expect("label");
        state
            .project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label.clone(),
                point: ProjectivePoint::real_affine(x * f64::from(scale), y * f64::from(scale)),
            })
            .expect("point");
        state.project.object_styles.insert(
            label,
            crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle {
                    point_diameter: size * 50.0,
                    color: color.to_owned(),
                    opacity,
                    ..crate::geodesic_document::ObjectStyle::default()
                },
            ),
        );
    }
}

/// Real, complex-scaled real, and genuinely complex lines.
fn add_styled_lines(state: &mut GuiState, scale: f32) {
    let scaled = f64::from(scale);
    for (name, coefficients, color, opacity, size) in [
        (
            "diagonal",
            [1.0.into(), (-1.0).into(), 0.0.into()],
            "#1565c0",
            1.0,
            0.15,
        ),
        (
            "horizontal",
            [0.0.into(), 1.0.into(), (-50.0 * scaled).into()],
            "#ff0000",
            0.5,
            0.39,
        ),
        (
            "phase_real",
            [
                ComplexCoordinate::new(0.0, 1.0),
                0.0.into(),
                ComplexCoordinate::new(0.0, -150.0 * scaled),
            ],
            "#00aa00",
            1.0,
            0.06,
        ),
        (
            "hidden_complex",
            [1.0.into(), ComplexCoordinate::new(0.0, 1.0), 0.0.into()],
            "#ff00ff",
            1.0,
            0.39,
        ),
    ] {
        add_styled_line(state, name, coefficients, color, opacity, size);
    }
}

fn add_styled_line(
    state: &mut GuiState,
    name: &str,
    coefficients: [ComplexCoordinate; 3],
    color: &str,
    opacity: f64,
    size: f64,
) {
    let label = Label::parse(name).expect("label");
    let [a, b, c] = coefficients;
    state
        .project
        .construction
        .apply(GeoCommand::AddLine {
            label: label.clone(),
            line: ProjectiveLine::new(a, b, c).expect("line"),
        })
        .expect("add line");
    state.project.object_styles.insert(
        label,
        crate::geodesic_document::StyleBinding::Concrete(crate::geodesic_document::ObjectStyle {
            line_width: size * 12.5,
            color: color.to_owned(),
            opacity,
            ..crate::geodesic_document::ObjectStyle::default()
        }),
    );
}

/// A segment, a ray, and a vector over the styled points.
fn add_bounded_objects(state: &mut GuiState) {
    for (label, command, color) in [
        (
            "segment_demo",
            GeoCommand::AddSegment {
                label: Label::parse("segment_demo").expect("label"),
                start: Label::parse("selected").expect("label"),
                end: Label::parse("dependent_size").expect("label"),
            },
            "#ff9800",
        ),
        (
            "ray_demo",
            GeoCommand::AddRay {
                label: Label::parse("ray_demo").expect("label"),
                origin: Label::parse("dependent_size").expect("label"),
                through: Label::parse("selected").expect("label"),
            },
            "#00695c",
        ),
        (
            "vector_demo",
            GeoCommand::AddVector {
                label: Label::parse("vector_demo").expect("label"),
                start: Label::parse("red").expect("label"),
                end: Label::parse("dependent_size").expect("label"),
            },
            "#6a1b9a",
        ),
    ] {
        state
            .project
            .construction
            .apply(command)
            .expect("bounded object");
        state.project.object_styles.insert(
            Label::parse(label).expect("label"),
            crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle {
                    color: color.to_owned(),
                    point_diameter: 6.0,
                    line_width: 2.0,
                    opacity: 1.0,
                    ..crate::geodesic_document::ObjectStyle::default()
                },
            ),
        );
    }
}

fn run_capture(mut state: GuiState, dpi: f32, scale: f32) {
    // The capture has no egui chrome, so the single pane covers the window.
    state.workspace.panes_mut().set_rect(
        PaneSlot::Left,
        bevy::math::Rect::from_corners(Vec2::ZERO, Vec2::new(640.0, 400.0)),
    );
    state.workspace.panes_mut().pane_mut(PaneSlot::Left).view = PaneView {
        translation: Vec2::ZERO,
        scale,
    };
    let mut app = App::new();
    let winit = WinitPlugin {
        run_on_any_thread: true,
    };
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Geodesic path regression".to_owned(),
                    resolution: WindowResolution::new(640, 400).with_scale_factor_override(dpi),
                    ..default()
                }),
                ..default()
            })
            .set(winit),
    )
    .insert_resource(ClearColor(Color::WHITE))
    .insert_resource(state)
    .add_systems(Startup, move |mut commands: Commands| {
        commands.spawn((
            Camera2d,
            Msaa::Sample4,
            Projection::Orthographic(OrthographicProjection {
                scale,
                ..OrthographicProjection::default_2d()
            }),
        ));
    })
    .add_systems(
        Update,
        (refresh_preview_snapshots, draw_canvas, capture_after_warmup).chain(),
    );
    assert_eq!(app.run(), AppExit::Success);
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are owned wrappers."
)]
fn capture_after_warmup(
    mut commands: Commands,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    *frames += 1;
    if *frames == 30 {
        let path = std::env::var("GEODESIC_TEST_SCREENSHOT")
            .unwrap_or_else(|_| "/tmp/opencode/geodesic-paths.png".to_owned());
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(
                |capture: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    assert!(capture.event().width() >= 640);
                    assert!(capture.event().height() >= 400);
                    verify_pixels(&capture.event().image);
                    exit.write(AppExit::Success);
                },
            );
    }
    if *frames == 600 {
        exit.write(AppExit::error());
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "Test positions are bounded positive screenshot coordinates."
)]
fn verify_pixels(image: &Image) {
    let dpi = std::env::var("GEODESIC_TEST_DPI")
        .ok()
        .map(|v| v.parse::<f32>())
        .and_then(Result::ok)
        .unwrap_or(1.0);
    let pixel = |x: f32, y: f32| {
        image
            .get_color_at(
                (image.width() as f32 / 2.0 + x * dpi) as u32,
                (image.height() as f32 / 2.0 - y * dpi) as u32,
            )
            .expect("pixel")
            .to_srgba()
    };
    let is_blue = |color: Srgba| {
        color.red < 0.1
            && (color.green - 101.0 / 255.0).abs() < 0.01
            && (color.blue - 192.0 / 255.0).abs() < 0.01
    };
    // Filled disk covers the red line, and retains its five-logical-pixel radius.
    assert!(is_blue(pixel(-100.0, 50.0)));
    assert!(is_blue(pixel(-100.0, 53.0)));
    assert!(!is_blue(pixel(-100.0, 57.0)));
    // One translucent stroke and its overlap with one translucent disk.
    let line = pixel(25.0, 50.0);
    let overlap = pixel(100.0, 50.0);
    assert!(line.red > 0.9 && line.green > 0.6 && line.green < 0.85);
    assert!(overlap.green < line.green - 0.1);
    // Complex-scaled real line is present; the genuinely complex line is absent.
    let green = pixel(150.0, 20.0);
    assert!(green.green > green.red + 0.05);
    for y in 0..image.height() {
        for x in 0..image.width() {
            let color = image.get_color_at(x, y).expect("pixel").to_srgba();
            assert!(!(color.red > 0.9 && color.blue > 0.9 && color.green < 0.3));
        }
    }
}

#[test]
#[ignore = "requires a display/GPU; saves a reviewable frosted-chrome screenshot"]
fn capture_frosted_chrome() {
    use crate::glass::{
        glass_plugin, resize_glass_backdrop, setup_glass_backdrop, update_glass_backdrop,
    };
    use bevy_egui::{EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass};

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: "../../assets".into(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Geodesic frosted chrome regression".to_owned(),
                    resolution: WindowResolution::new(800, 500).with_scale_factor_override(1.0),
                    ..default()
                }),
                ..default()
            })
            .set(WinitPlugin {
                run_on_any_thread: true,
            }),
    )
    .add_plugins(EguiPlugin::default());
    glass_plugin(&mut app);
    app.insert_resource(EguiGlobalSettings {
        auto_create_primary_context: false,
        ..default()
    })
    .insert_resource(ClearColor(Color::srgb(0.97, 0.97, 0.98)))
    .insert_resource(GuiState::default())
    .add_systems(Startup, spawn_frosted_test_scene)
    .add_systems(PostStartup, setup_glass_backdrop)
    .add_systems(
        Update,
        (
            resize_glass_backdrop,
            update_glass_backdrop,
            capture_frosted_after_warmup,
        )
            .chain(),
    )
    .add_systems(EguiPrimaryContextPass, paint_frosted_test_chrome);
    assert_eq!(app.run(), AppExit::Success);
}

fn spawn_frosted_test_scene(mut commands: Commands) {
    use crate::canvas::CanvasCamera;
    use crate::state::PaneSlot;
    use bevy::camera::visibility::RenderLayers;
    use bevy_egui::PrimaryEguiContext;

    commands.spawn((
        Camera2d,
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Default,
            ..default()
        },
        Msaa::Sample4,
        Projection::Orthographic(OrthographicProjection::default_2d()),
        RenderLayers::layer(0),
        CanvasCamera(PaneSlot::Left),
    ));
    commands.spawn((
        Camera2d,
        Camera {
            order: isize::try_from(crate::glass::EGUI_LAYER).unwrap_or(0),
            clear_color: ClearColorConfig::Default,
            ..default()
        },
        RenderLayers::layer(crate::glass::EGUI_LAYER),
        PrimaryEguiContext,
    ));
    for (index, color) in [
        Color::srgb(0.85, 0.2, 0.2),
        Color::srgb(0.2, 0.6, 0.3),
        Color::srgb(0.2, 0.35, 0.85),
        Color::srgb(0.9, 0.7, 0.15),
    ]
    .into_iter()
    .enumerate()
    {
        #[allow(
            clippy::cast_precision_loss,
            reason = "Four test bands are exact in f32."
        )]
        let x = -300.0 + index as f32 * 100.0;
        commands.spawn((
            Sprite {
                color,
                custom_size: Some(Vec2::new(70.0, 400.0)),
                ..default()
            },
            Transform::from_xyz(x, 0.0, 0.0),
            RenderLayers::layer(0),
        ));
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy systems receive resources by value."
)]
fn paint_frosted_test_chrome(
    mut contexts: bevy_egui::EguiContexts,
    backdrop: Res<crate::glass::GlassBackdrop>,
) -> bevy::ecs::error::Result {
    use crate::chrome::glass::{GlassSurface, GlassTextures};
    use bevy_egui::egui;

    let context = contexts.ctx_mut()?;
    crate::presentation::apply_theme(context, Some(bevy::window::WindowTheme::Light));
    let style = context.style_of(context.theme());
    crate::chrome::glass::publish(
        context,
        GlassTextures {
            canvas: Some(backdrop.canvas_texture()),
            backdrop: Some(backdrop.blurred_texture()),
        },
    );
    let painter = context.layer_painter(egui::LayerId::background());
    crate::chrome::glass::paint_canvas(&painter, context.viewport_rect());
    for (index, surface) in [
        GlassSurface::Window,
        GlassSurface::Menu,
        GlassSurface::Sidebar,
        GlassSurface::Bar,
    ]
    .into_iter()
    .enumerate()
    {
        #[allow(
            clippy::cast_precision_loss,
            reason = "Four test cards are exact in f32."
        )]
        let left = 560.0 + index as f32 * 180.0;
        let rect = egui::Rect::from_min_size(egui::pos2(left, 800.0), egui::vec2(150.0, 110.0));
        crate::chrome::glass::paint(
            &painter,
            &style.visuals,
            rect,
            egui::CornerRadius::same(8),
            surface,
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{surface:?}"),
            egui::FontId::proportional(14.0),
            egui::Color32::BLACK,
        );
    }
    Ok(())
}

fn capture_frosted_after_warmup(
    mut commands: Commands,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    *frames += 1;
    if *frames == 30 {
        let path = std::env::var("GEODESIC_TEST_SCREENSHOT")
            .unwrap_or_else(|_| "/tmp/opencode/geodesic-frosted.png".to_owned());
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(
                |capture: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    assert!(capture.event().width() >= 800);
                    assert!(capture.event().height() >= 500);
                    exit.write(AppExit::Success);
                },
            );
    }
    if *frames == 600 {
        exit.write(AppExit::error());
    }
}

/// Backend for captures: no file interaction ever completes.
struct NoopFileBackend;

impl crate::file_service::FileBackend for NoopFileBackend {
    fn start(&self, _request: crate::file_service::FileRequest) {}

    fn poll(&self) -> Option<crate::file_service::FileOutcome> {
        None
    }
}

#[test]
#[ignore = "requires a display/GPU; saves a reviewable application screenshot"]
fn capture_application_chrome() {
    let mut app = crate::app::build_app_with_winit(Box::new(NoopFileBackend), true);
    {
        let mut state = app.world_mut().resource_mut::<GuiState>();
        // Large markers behind the chrome: the frosted surfaces must show
        // them blurred, not sharp and not missing.
        for (name, x, y, color) in [
            ("glass_red", -5.36, 8.02, "#d32f2f"),
            ("glass_green", -5.36, 4.02, "#388e3c"),
            ("glass_blue", 4.64, 4.02, "#1976d2"),
            ("glass_center", 0.0, 0.0, "#8e24aa"),
        ] {
            let label = Label::parse(name).expect("label");
            state
                .project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: label.clone(),
                    point: ProjectivePoint::real_affine(x, y),
                })
                .expect("point");
            state.project.object_styles.insert(
                label,
                crate::geodesic_document::StyleBinding::Concrete(
                    crate::geodesic_document::ObjectStyle {
                        point_diameter: 200.0,
                        color: color.to_owned(),
                        opacity: 1.0,
                        ..crate::geodesic_document::ObjectStyle::default()
                    },
                ),
            );
        }
        state.project.captions.insert(
            Label::parse("glass_green").expect("caption label"),
            "x^2".to_owned(),
        );
        state.sync_lisp_draft();
        state.command_bar_visible = true;
        state.command_bar_focus_requested = true;
        state.command = ":po".to_owned();
        state.message = "A message bar above the command bar.".to_owned();
        state.about_dialog = Some(crate::state::AboutDialog);
    }
    app.add_systems(Update, capture_frosted_after_warmup);
    assert_eq!(app.run(), AppExit::Success);
}
