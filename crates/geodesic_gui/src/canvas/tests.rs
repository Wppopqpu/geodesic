//! Canvas selection, hit-testing, and tool regressions.

use super::drag::{apply_drag, drag_preview, drag_target};
use super::hit::{
    arc_is_hit, line_is_hit, point_is_hit, selection_highlight_radius, selection_highlight_width,
};
use super::input::{
    advance_drag, delete_selection, overlay_owns_pointer, pointer_over_egui, start_marquee,
};
use super::paint::{
    paint_arc, paint_bounded_line, paint_conic, paint_filled_polygon, paint_sector,
};
use super::selection::{canvas_candidates, marquee_captures, select_canvas_object};
use super::tools::apply_tool_click;
use crate::geodesic_core::{GeometricObject, Label, ProjectiveLine, ProjectivePoint};
use crate::path_renderer::PathPainter;
use crate::state::{
    ActiveTool, GuiState, MarkPending, PaneSlot, PaneView, SelectionRadius, SimilaritySourceChoice,
    UiPlatform,
};
use bevy::color::ColorToComponents;
use bevy::prelude::Vec2;
use bevy::render::mesh::{Indices, Mesh, VertexAttributeValues};
use bevy_egui::egui;

fn half_turn_drag_preview(
    construction: &crate::geodesic_core::Construction,
    target: &crate::state::DragTarget,
) -> crate::geodesic_core::Construction {
    let mut preview = None;
    for step in 1_u8..=36 {
        let angle = f32::from(step) * std::f32::consts::PI / 36.0;
        let world = if step == 36 {
            Vec2::new(-1.0, 0.0)
        } else {
            Vec2::new(angle.cos(), angle.sin())
        };
        let frame = drag_preview(construction, target, world).expect("drag preview");
        preview = Some(
            construction
                .preview_construction(frame.command(), preview.as_ref())
                .expect("preview construction"),
        );
    }
    preview.expect("preview")
}

fn assert_equivalent_points(actual: GeometricObject, expected: GeometricObject) {
    let (GeometricObject::Point(actual), GeometricObject::Point(expected)) = (actual, expected)
    else {
        panic!("intersection points");
    };
    assert!(actual.is_equivalent_to(expected));
}

fn assert_construction_point(
    construction: &crate::geodesic_core::Construction,
    name: &str,
    point: ProjectivePoint,
) {
    assert_eq!(
        construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse(name).expect("label")),
        Some(GeometricObject::Point(point)),
    );
}

#[test]
fn a_press_only_becomes_a_drag_after_movement() {
    use crate::state::{DragGesture, DragTarget};
    let mut gesture = DragGesture {
        origin: Vec2::ZERO,
        target: DragTarget::Point(Label::parse("A").expect("label")),
        active: false,
        preview_construction: None,
    };
    advance_drag(&mut gesture, Vec2::new(2.0, 2.0));
    assert!(!gesture.active, "a small jitter stays a click");
    advance_drag(&mut gesture, Vec2::new(5.0, 0.0));
    assert!(gesture.active);
    advance_drag(&mut gesture, Vec2::ZERO);
    assert!(gesture.active, "a drag never becomes a click again");
}

#[test]
fn drag_preview_and_release_keep_the_tracked_intersection() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 13 (point O 0 0) (point B 1 0) (circle_center_radius c O 2) (line_through l O B) (intersection X l c 1))",
    ).expect("project"));
    let construction = &state.project.construction;
    let x = Label::parse("X").expect("label");
    let initial = construction
        .evaluate()
        .expect("snapshot")
        .object(&x)
        .expect("intersection");
    let target = drag_target(
        construction,
        &Label::parse("B").expect("label"),
        Vec2::new(1.0, 0.0),
    )
    .expect("drag target");
    let preview = half_turn_drag_preview(construction, &target);
    let expected = preview
        .evaluate()
        .expect("snapshot")
        .object(&x)
        .expect("intersection");
    assert_ne!(expected, initial);
    apply_drag(
        &mut state.project.construction,
        target,
        Vec2::new(-1.0, 0.0),
        Some(&preview),
    )
    .expect("release");
    let actual = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&x)
        .expect("intersection");
    assert_equivalent_points(actual, expected);
    state.project.construction.undo().expect("undo");
    let restored = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&x)
        .expect("intersection");
    assert_equivalent_points(restored, initial);
}

#[test]
fn starting_a_marquee_consumes_the_latched_modifier() {
    let mut state = GuiState::default();
    state.modifier_latch.marquee = true;
    state.modifier_latch.alt = true;
    let rect = bevy::math::Rect::from_corners(Vec2::ZERO, Vec2::new(800.0, 600.0));

    let marquee = start_marquee(&mut state, Vec2::new(10.0, 20.0), rect);

    assert_eq!(marquee.start, Vec2::new(-390.0, 280.0));
    assert!(
        !state.modifier_latch.marquee,
        "the marquee latch is one-shot",
    );
    assert!(
        state.modifier_latch.alt,
        "other latches survive the marquee",
    );
}

#[test]
fn pane_rectangles_split_the_canvas_area_when_the_right_pane_is_shown() {
    use crate::state::UiPlatform;
    let window = bevy::window::Window::default();
    let desktop = UiPlatform { touch: false };
    let mut state = GuiState {
        algebra_width: 220.0,
        style_width: 220.0,
        bottom_ui_height: 44.0,
        ..GuiState::default()
    };

    let single = super::view::pane_rects(&window, &state, desktop);
    let area = single[0].expect("left pane");
    assert_eq!(single[1], None, "the split is hidden by default");
    assert_eq!(area.min.x, 224.0);
    assert_eq!(area.min.y, 64.0 + 26.0 + 4.0);
    assert_eq!(area.max.x, window.width() - 224.0);
    assert_eq!(area.max.y, window.height() - 48.0);

    state.set_right_pane_visible(true);
    let split = super::view::pane_rects(&window, &state, desktop);
    let left = split[0].expect("left pane");
    let right = split[1].expect("right pane");
    assert_eq!(left.min, area.min);
    assert_eq!(right.max, area.max);
    assert!((left.max.x + super::view::PANE_GAP - right.min.x).abs() < f32::EPSILON);
    assert!((left.width() - right.width()).abs() < 1e-4);
    assert!((left.height() - area.height()).abs() < f32::EPSILON);
}

#[test]
fn each_pane_converts_between_screen_and_world_independently() {
    use super::view::{screen_to_world, world_to_screen};
    let left = bevy::math::Rect::from_corners(Vec2::ZERO, Vec2::new(400.0, 300.0));
    let right = bevy::math::Rect::from_corners(Vec2::new(402.0, 0.0), Vec2::new(802.0, 300.0));
    let views = [
        (
            left,
            PaneView {
                translation: Vec2::new(3.0, -4.0),
                scale: 0.5,
            },
        ),
        (
            right,
            PaneView {
                translation: Vec2::new(-7.0, 2.0),
                scale: 0.25,
            },
        ),
    ];
    for (rect, view) in views {
        for screen in [
            rect.center(),
            rect.min,
            rect.max,
            rect.center() + Vec2::new(17.0, -9.0),
        ] {
            let world = screen_to_world(screen, rect, view.translation, view.scale);
            let recovered = world_to_screen(world, rect, view.translation, view.scale);
            assert!(
                (recovered - screen).length() < 1e-4,
                "{rect:?} {screen:?} -> {world:?} -> {recovered:?}",
            );
        }
    }
    // The same world point lands at a different window position per pane.
    let world = Vec2::new(3.0, -4.0);
    let (left, left_view) = views[0];
    let (right, right_view) = views[1];
    assert_eq!(
        world_to_screen(world, left, left_view.translation, left_view.scale),
        left.center(),
    );
    assert_ne!(
        world_to_screen(world, right, right_view.translation, right_view.scale),
        right.center(),
    );
}

#[test]
fn a_floating_egui_window_owns_the_pointer() {
    let context = egui::Context::default();
    // The first pass registers the window's layer; the second exposes its
    // final rectangle, as in the running application.
    for _ in 0..2 {
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            egui::Window::new("Tools")
                .default_pos(egui::pos2(10.0, 10.0))
                .show(ui.ctx(), |ui| {
                    ui.label("content");
                });
        });
        output.textures_delta.clear();
    }

    assert!(pointer_over_egui(&context, Vec2::new(30.0, 30.0)));
    assert!(!pointer_over_egui(&context, Vec2::new(600.0, 600.0)));
}

#[test]
fn an_overlay_click_does_not_activate_the_other_pane() {
    let mut state = GuiState::default();
    state.set_right_pane_visible(true);
    state.activate_pane(PaneSlot::Left);

    assert!(overlay_owns_pointer(true, None));
    assert_eq!(state.active_slot(), PaneSlot::Left);
}

#[test]
fn a_canvas_click_can_still_activate_the_other_pane() {
    let mut state = GuiState::default();
    state.set_right_pane_visible(true);
    state.activate_pane(PaneSlot::Left);

    assert!(!overlay_owns_pointer(false, None));
    state.activate_pane(PaneSlot::Right);
    assert_eq!(state.active_slot(), PaneSlot::Right);
}

#[test]
fn canvas_and_pane_focus_highlights_use_flandre_emphasis_purple() {
    let expected = crate::presentation::egui_color(crate::geodesic_document::flandre::EMPHASIS);
    let context = egui::Context::default();
    for theme in [
        bevy::window::WindowTheme::Light,
        bevy::window::WindowTheme::Dark,
    ] {
        crate::presentation::apply_theme(&context, Some(theme));
        let selection = context.style_of(context.theme()).visuals.selection;
        assert_eq!(selection.stroke.color, expected);
        assert!((selection.stroke.width - 1.5).abs() < f32::EPSILON);
        assert_eq!(selection.bg_fill.a(), 112);
    }
    let actual =
        super::paint::ring_color_for_test(&crate::geodesic_document::ObjectStyle::default(), 1)
            .to_srgba();
    let expected =
        crate::presentation::bevy_color(crate::geodesic_document::flandre::EMPHASIS).to_srgba();
    assert_eq!(
        (actual.red, actual.green, actual.blue),
        (expected.red, expected.green, expected.blue),
    );
    assert!(actual.alpha >= 0.6, "ring alpha is {}", actual.alpha);
    assert!(
        super::paint::ring_color_for_test(&crate::geodesic_document::ObjectStyle::default(), 2)
            .to_srgba()
            .alpha
            >= 0.3,
    );
}

#[test]
fn emphasis_has_canvas_contrast_in_both_themes() {
    let emphasis =
        crate::presentation::bevy_color(crate::geodesic_document::flandre::EMPHASIS).to_srgba();
    let luminance = |red: f32, green: f32, blue: f32| {
        let linear = |channel: f32| {
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
    };
    let foreground = luminance(emphasis.red, emphasis.green, emphasis.blue);
    for theme in [
        bevy::window::WindowTheme::Light,
        bevy::window::WindowTheme::Dark,
    ] {
        let background = crate::presentation::canvas_palette(Some(theme))
            .background
            .to_srgba();
        let background = luminance(background.red, background.green, background.blue);
        let ratio = (foreground.max(background) + 0.05) / (foreground.min(background) + 0.05);
        assert!(ratio >= 3.0, "{theme:?} contrast ratio: {ratio}");
    }
}

#[test]
fn selected_point_highlight_is_painted_before_its_base_marker() {
    let label = Label::parse("A").expect("label");
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load("(geodesic 5 (point A 0 0))").expect("project"));
    state.select_only(label.clone());
    state.preview_snapshot = state.project.construction.evaluate().ok();

    let mut painter = PathPainter::default();
    super::paint::paint_scene(
        &mut painter,
        &state.scene(),
        Vec2::splat(200.0),
        Vec2::ZERO,
        1.0,
        crate::presentation::canvas_palette(Some(bevy::window::WindowTheme::Light)),
        0.0,
    );
    let mesh = painter.mesh();
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("color attribute");
    };
    let base = crate::presentation::bevy_color(
        &crate::geodesic_document::effective_style(&state.project, &label).color,
    )
    .to_linear()
    .to_f32_array();
    let emphasis = crate::presentation::bevy_color(crate::geodesic_document::flandre::EMPHASIS)
        .to_linear()
        .to_f32_array();
    let Some(Indices::U32(indices)) = mesh.indices() else {
        panic!("indices");
    };
    assert!(
        indices
            .first_chunk::<3>()
            .map(|triangle| triangle.iter())
            .is_some_and(|mut triangle| {
                triangle.all(|index| colors[*index as usize][..3] == emphasis[..3])
            }),
        "the first point primitive must be the emphasis halo",
    );
    assert!(
        colors.iter().any(|color| color[..3] == base[..3]),
        "the base marker must follow the emphasis halo",
    );
}

#[test]
fn tool_highlights_are_painted_before_the_base_stroke_in_the_canvas_mesh() {
    let label = Label::parse("l").expect("label");
    let project = crate::geodesic_io::load(
        "(geodesic 5 (point A 0 -10) (point B 0 10) (line_through l A B))",
    )
    .expect("project");
    let mut state = GuiState::for_project(project);
    state.preview_snapshot = state.project.construction.evaluate().ok();
    let base_mesh = paint_test_scene(&state);
    for (name, tool) in [
        ("confirmed input", ActiveTool::Line),
        ("hover", ActiveTool::Line),
        ("move selection", ActiveTool::Move),
        ("mark pending", ActiveTool::Mark),
    ] {
        let mut highlighted = GuiState::for_project(state.project.clone());
        highlighted.preview_snapshot = highlighted.project.construction.evaluate().ok();
        highlighted.active_tool = tool;
        configure_highlight_case(&mut highlighted, name, &label);
        assert_highlight_mesh(name, &base_mesh, &paint_test_scene(&highlighted));
    }
}

fn paint_test_scene(state: &GuiState) -> Mesh {
    let mut painter = PathPainter::default();
    super::paint::paint_scene(
        &mut painter,
        &state.scene(),
        Vec2::splat(200.0),
        Vec2::ZERO,
        1.0,
        crate::presentation::canvas_palette(Some(bevy::window::WindowTheme::Light)),
        0.0,
    );
    painter.mesh()
}

fn configure_highlight_case(state: &mut GuiState, name: &str, label: &Label) {
    match name {
        "confirmed input" => state.tool_inputs.push(label.clone()),
        "hover" => state.pointer_mut().hovered.push(label.clone()),
        "move selection" => state.select_only(label.clone()),
        "mark pending" => {
            state.mark_pending = Some(MarkPending {
                label: label.clone(),
                is_point: false,
            });
        }
        _ => unreachable!(),
    }
}

fn assert_highlight_mesh(name: &str, base_mesh: &Mesh, highlighted: &Mesh) {
    let Some(VertexAttributeValues::Float32x4(base_colors)) =
        base_mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("base color attribute");
    };
    let Some(VertexAttributeValues::Float32x4(colors)) =
        highlighted.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("{name}: color attribute");
    };
    let emphasis = crate::presentation::bevy_color(crate::geodesic_document::flandre::EMPHASIS)
        .to_linear()
        .to_f32_array();
    let Some(Indices::U32(base_indices)) = base_mesh.indices() else {
        panic!("base indices");
    };
    let Some(Indices::U32(indices)) = highlighted.indices() else {
        panic!("{name}: indices");
    };
    assert_eq!(
        indices
            .first_chunk::<3>()
            .map(|triangle| { triangle.map(|index| colors[index as usize][..3] == emphasis[..3]) }),
        Some([true, true, true]),
        "{name}: first triangle must be the emphasis halo",
    );
    assert!(
        indices
            .as_chunks::<3>()
            .0
            .iter()
            .skip(1)
            .any(|triangle| colors[triangle[0] as usize][..3]
                == base_colors[base_indices[0] as usize][..3]),
        "{name}: base stroke must follow the emphasis halo",
    );
    let Some(VertexAttributeValues::Float32x3(base_positions)) =
        base_mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("base position attribute");
    };
    let Some(VertexAttributeValues::Float32x3(positions)) =
        highlighted.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("{name}: position attribute");
    };
    assert!(
        positions.len() > base_positions.len(),
        "{name}: halo did not add mesh geometry",
    );
}

fn assert_halo_precedes_base(name: &str, mesh: &Mesh, base: [f32; 4]) {
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("{name}: color attribute");
    };
    let Some(Indices::U32(indices)) = mesh.indices() else {
        panic!("{name}: indices");
    };
    let emphasis = crate::presentation::bevy_color(crate::geodesic_document::flandre::EMPHASIS)
        .to_linear()
        .to_f32_array();
    assert!(
        indices
            .first_chunk::<3>()
            .map(|triangle| triangle.iter())
            .is_some_and(|mut triangle| {
                triangle.all(|index| colors[*index as usize][..3] == emphasis[..3])
            }),
        "{name}: first triangle must be the emphasis halo",
    );
    assert!(
        indices
            .as_chunks::<3>()
            .0
            .iter()
            .skip(1)
            .any(|triangle| colors[triangle[0] as usize][..3] == base[..3]),
        "{name}: a base primitive must follow the emphasis halo",
    );
}

fn highlighted_object_state(source: &str, name: &str) -> (GuiState, Label) {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(source).expect("project"));
    state.active_tool = ActiveTool::Move;
    let label = Label::parse(name).expect("label");
    state.select_only(label.clone());
    state.preview_snapshot = state.project.construction.evaluate().ok();
    (state, label)
}

fn object_base_color(state: &GuiState, label: &Label) -> [f32; 4] {
    crate::presentation::bevy_color(
        &crate::geodesic_document::effective_style(&state.project, label).color,
    )
    .to_linear()
    .to_f32_array()
}

#[test]
fn highlighted_point_line_and_conic_primitives_start_with_the_halo() {
    assert_point_halo_order();
    assert_segment_halo_order();
    assert_circle_halo_order();
}

fn assert_point_halo_order() {
    let (point_state, point_label) = highlighted_object_state("(geodesic 1 (point A 0 0))", "A");
    assert_halo_precedes_base(
        "point",
        &paint_test_scene(&point_state),
        object_base_color(&point_state, &point_label),
    );
}

fn assert_segment_halo_order() {
    let (segment_state, segment_label) = highlighted_object_state(
        "(geodesic 1 (point A 0 0) (point B 10 0) (segment s A B))",
        "s",
    );
    let segment = segment_state
        .preview_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.object(&segment_label))
        .and_then(|object| match object {
            GeometricObject::Segment(segment) => Some(segment),
            _ => None,
        })
        .expect("segment");
    let mut painter = PathPainter::default();
    paint_bounded_line(
        &mut painter,
        &segment_state.scene(),
        &segment_label,
        segment.start,
        segment.end,
        Vec2::ZERO,
        1.0,
    );
    assert_halo_precedes_base(
        "bounded line",
        &painter.mesh(),
        object_base_color(&segment_state, &segment_label),
    );
}

fn assert_circle_halo_order() {
    let (circle_state, circle_label) = highlighted_object_state(
        "(geodesic 1 (point O 0 0) (point A 10 0) (circle_center_point c O A))",
        "c",
    );
    let circle = circle_state
        .preview_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.object(&circle_label))
        .and_then(|object| match object {
            GeometricObject::Conic(conic) => Some(conic),
            _ => None,
        })
        .expect("circle");
    let mut painter = PathPainter::default();
    paint_conic(
        &mut painter,
        &circle_state.scene(),
        &circle_label,
        circle,
        Vec2::splat(100.0),
        Vec2::ZERO,
        1.0,
    );
    assert_halo_precedes_base(
        "conic circle",
        &painter.mesh(),
        object_base_color(&circle_state, &circle_label),
    );
}

#[test]
fn highlighted_arc_sector_and_polygon_primitives_start_with_the_halo() {
    assert_arc_halo_order();
    assert_sector_halo_order();
    assert_polygon_halo_order();
}

fn assert_arc_halo_order() {
    let (arc_state, arc_label) = highlighted_object_state(
        "(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circular_arc arc O A B))",
        "arc",
    );
    let arc = arc_state
        .preview_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.object(&arc_label))
        .and_then(|object| match object {
            GeometricObject::CircularArc(arc) => Some(arc),
            _ => None,
        })
        .expect("arc");
    let mut painter = PathPainter::default();
    paint_arc(
        &mut painter,
        &arc_state.scene(),
        &arc_label,
        arc,
        Vec2::ZERO,
        1.0,
    );
    assert_halo_precedes_base(
        "arc",
        &painter.mesh(),
        object_base_color(&arc_state, &arc_label),
    );
}

fn assert_sector_halo_order() {
    let (sector_state, sector_label) = highlighted_object_state(
        "(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circular_sector sector O A B))",
        "sector",
    );
    let sector = sector_state
        .preview_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.object(&sector_label))
        .and_then(|object| match object {
            GeometricObject::CircularSector(sector) => Some(sector),
            _ => None,
        })
        .expect("sector");
    let mut painter = PathPainter::default();
    paint_sector(
        &mut painter,
        &sector_state.scene(),
        &sector_label,
        sector,
        Vec2::ZERO,
        1.0,
    );
    assert_halo_precedes_base(
        "sector",
        &painter.mesh(),
        object_base_color(&sector_state, &sector_label),
    );
}

fn assert_polygon_halo_order() {
    let (polygon_state, polygon_label) = highlighted_object_state(
        "(geodesic 1 (point A 0 0) (point B 10 0) (point C 0 10) (filled_polygon P A B C))",
        "P",
    );
    let polygon = polygon_state
        .preview_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.object(&polygon_label))
        .and_then(|object| match object {
            GeometricObject::FilledPolygon(polygon) => Some(polygon),
            _ => None,
        })
        .expect("polygon");
    let mut painter = PathPainter::default();
    paint_filled_polygon(
        &mut painter,
        &polygon_state.scene(),
        &polygon_label,
        &polygon,
        Vec2::ZERO,
        1.0,
    );
    assert_halo_precedes_base(
        "filled polygon",
        &painter.mesh(),
        object_base_color(&polygon_state, &polygon_label),
    );
}

#[test]
fn selection_highlight_grows_by_a_fixed_amount() {
    assert!((selection_highlight_radius(2.0) - 5.0).abs() < f32::EPSILON);
    assert!((selection_highlight_radius(8.0) - 11.0).abs() < f32::EPSILON);
    assert!((selection_highlight_width(1.5) - 7.5).abs() < f32::EPSILON);
    assert!((selection_highlight_width(4.0) - 10.0).abs() < f32::EPSILON);
}

#[test]
fn marquee_requires_the_whole_object() {
    let point = GeometricObject::Point(ProjectivePoint::real_affine(1.0, 1.0));
    let half = Vec2::splat(100.0);
    let project = crate::geodesic_document::Project::default();
    let snapshot = crate::geodesic_core::GeometrySnapshot::default();
    let label = crate::geodesic_core::Label::parse("P").expect("label");
    assert!(marquee_captures(
        &project,
        &snapshot,
        &label,
        &point,
        Vec2::ZERO,
        Vec2::splat(2.0),
        Vec2::ZERO,
        1.0,
        half
    ));
    assert!(!marquee_captures(
        &project,
        &snapshot,
        &label,
        &point,
        Vec2::ZERO,
        Vec2::splat(0.5),
        Vec2::ZERO,
        1.0,
        half
    ));
    let segment = GeometricObject::Segment(crate::geodesic_core::AffineSegment {
        start: crate::geodesic_core::RealAffinePoint { x: 0.0, y: 0.0 },
        end: crate::geodesic_core::RealAffinePoint { x: 2.0, y: 0.0 },
    });
    assert!(!marquee_captures(
        &project,
        &snapshot,
        &label,
        &segment,
        Vec2::ZERO,
        Vec2::splat(1.0),
        Vec2::ZERO,
        1.0,
        half
    ));
}

#[test]
fn deleting_a_multi_selection_is_one_undo_unit() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 1 (point A 0 0) (point B 1 0) (segment s A B))")
            .expect("project"),
    );
    let point = Label::parse("A").expect("label");
    let segment = Label::parse("s").expect("label");
    state.select_many([segment, point]);
    delete_selection(&mut state);
    assert_eq!(state.project.construction.definitions().count(), 1);
    assert_eq!(state.selection(), Vec::<Label>::new());
    assert!(state.undo_last());
    assert_eq!(state.project.construction.definitions().count(), 3);
}

#[test]
fn deleting_a_single_selection_is_undoable() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 1 (point A 0 0) (point B 1 0))").expect("project"),
    );
    let point = Label::parse("A").expect("label");
    state.select_only(point.clone());
    delete_selection(&mut state);
    assert!(!state.project.construction.contains_label(&point));
    assert_eq!(state.selection(), Vec::<Label>::new());
    assert!(state.undo_last());
    assert!(state.project.construction.contains_label(&point));
}

#[test]
fn polygon_tool_closes_on_first_vertex_and_undoes_as_one_action() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 1 (point A 0 0) (point B 10 0) (point C 0 10))")
            .expect("project"),
    );
    state.active_tool = ActiveTool::FilledPolygon;
    for cursor in [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)] {
        apply_tool_click(&mut state, cursor, 0.01, false);
    }
    assert_eq!(state.tool_inputs.len(), 3);
    apply_tool_click(&mut state, Vec2::ZERO, 0.01, false);
    let label = Label::parse("polygon_1").expect("label");
    assert!(matches!(
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&label),
        Some(GeometricObject::FilledPolygon(_))
    ));
    assert_eq!(state.tool_inputs.len(), 0);
    state.project.construction.undo().expect("undo");
    assert!(
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&label)
            .is_none(),
    );
    state.project.construction.redo().expect("redo");
    assert!(
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&label)
            .is_some(),
    );
}

#[test]
fn point_on_locus_tool_selects_supporting_locus_on_first_click() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 1 (line my_line 0 1 -3))").expect("project"),
    );
    state.active_tool = ActiveTool::PointOnLocus;
    // Clicking the straight locus itself (not a point) must work on the first click.
    apply_tool_click(&mut state, Vec2::new(4.0, 3.0), 0.01, false);
    let label = Label::parse("point_on_locus_1").expect("label");
    assert!(
        matches!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&label),
            Some(GeometricObject::Point(_))
        ),
        "first click on a line should create a constrained point",
    );
}

#[test]
fn point_on_locus_tool_accepts_a_circle() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 1 (point O 0 0) (circle_center_radius c O 2))")
            .expect("project"),
    );
    state.active_tool = ActiveTool::PointOnLocus;
    apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    let label = Label::parse("point_on_locus_1").expect("label");
    assert!(
        matches!(
            state
                .project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&label),
            Some(GeometricObject::Point(_))
        ),
        "clicking a circle should create a constrained point",
    );
}

#[test]
fn regular_polygon_tool_waits_for_side_count_after_two_points() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 1 (point A 0 0) (point B 10 0))").expect("project"),
    );
    state.active_tool = ActiveTool::RegularPolygon;
    apply_tool_click(&mut state, Vec2::ZERO, 0.01, false);
    apply_tool_click(&mut state, Vec2::new(10.0, 0.0), 0.01, false);
    assert_eq!(
        state.tool_inputs,
        vec![
            Label::parse("A").expect("label"),
            Label::parse("B").expect("label")
        ],
    );
    assert_eq!(state.regular_polygon_sides, 4);
    assert_eq!(state.project.construction.definitions().count(), 2);
}

#[test]
fn polygon_drag_previews_and_commits_one_undo_unit() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 1 (point A 0 0) (point B 10 0) (point C 0 10) (filled_polygon P A B C))",
        )
        .expect("project"),
    );
    let label = Label::parse("P").expect("label");
    let target =
        drag_target(&state.project.construction, &label, Vec2::new(2.0, 2.0)).expect("drag target");
    state.pointer_mut().preview =
        drag_preview(&state.project.construction, &target, Vec2::new(4.0, 5.0));
    let preview = super::preview_snapshot(&state).expect("preview");
    assert_eq!(
        preview.object(&Label::parse("A").expect("label")),
        Some(GeometricObject::Point(
            crate::geodesic_core::ProjectivePoint::real_affine(2.0, 3.0)
        )),
    );
    assert_construction_point(
        &state.project.construction,
        "A",
        ProjectivePoint::real_affine(0.0, 0.0),
    );
    apply_drag(
        &mut state.project.construction,
        target,
        Vec2::new(4.0, 5.0),
        None,
    )
    .expect("commit drag");
    assert_eq!(
        state.project.construction.evaluate().expect("snapshot"),
        preview,
    );
    state.project.construction.undo().expect("undo drag");
    assert_construction_point(
        &state.project.construction,
        "A",
        ProjectivePoint::real_affine(0.0, 0.0),
    );
}

fn stroke_area(mesh: &Mesh, opacity: f32) -> f32 {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("position attribute");
    };
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("color attribute");
    };
    let Some(Indices::U32(indices)) = mesh.indices() else {
        panic!("indices");
    };
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|triangle| {
            let indices = [
                triangle[0] as usize,
                triangle[1] as usize,
                triangle[2] as usize,
            ];
            if (colors[indices[0]][3] - opacity).abs() > 0.0001 {
                return None;
            }
            let [a, b, c] =
                indices.map(|index| Vec2::new(positions[index][0], positions[index][1]));
            Some((b - a).perp_dot(c - a).abs() * 0.5)
        })
        .sum()
}

#[test]
fn circular_canvas_strokes_apply_patterns_and_sector_opacity() {
    for object_name in ["circle", "arc", "sector"] {
        let mut areas = Vec::new();
        for pattern in ["solid", "dashed", "dotted"] {
            let mesh = paint_circular_object(object_name, pattern);
            areas.push(stroke_area(&mesh, 0.8));
            if object_name == "sector" {
                assert!(
                    stroke_area(&mesh, 0.2) > 7000.0,
                    "sector fill missing for {pattern}",
                );
            }
        }
        assert!(
            areas[0] > areas[1] && areas[1] > areas[2] && areas[2] > 0.0,
            "{object_name}: {areas:?}",
        );
    }
}

/// Paints one styled circular object and returns its mesh.
fn paint_circular_object(object_name: &str, pattern: &str) -> Mesh {
    let source = format!(
        r##"(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circle_center_point circle O A) (circular_arc arc O A B) (circular_sector sector O A B) (style {object_name} "#ff0000" 0.15 0.8 circle {pattern}))"##,
    );
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(&source).expect("project"));
    let label = Label::parse(object_name).expect("label");
    let object = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
        .expect("object");
    let mut painter = PathPainter::default();
    match object {
        GeometricObject::Conic(conic) => {
            paint_conic(
                &mut painter,
                &state.scene(),
                &label,
                conic,
                Vec2::splat(10.0),
                Vec2::ZERO,
                0.1,
            );
        }
        GeometricObject::CircularArc(arc) => {
            paint_arc(&mut painter, &state.scene(), &label, arc, Vec2::ZERO, 0.1);
        }
        GeometricObject::CircularSector(sector) => {
            paint_sector(
                &mut painter,
                &state.scene(),
                &label,
                sector,
                Vec2::ZERO,
                0.1,
            );
        }
        _ => panic!("unexpected object"),
    }
    assert!(painter.error().is_none(), "{object_name} {pattern}");
    painter.mesh()
}

#[test]
fn circular_toolbar_tools_create_single_undoable_constructions() {
    let cases = [
        (ActiveTool::CircleCenterPoint, "circle_1", 2),
        (ActiveTool::CircleDiameter, "circle_diameter_1", 2),
        (ActiveTool::CircleThreePoints, "circle_three_points_1", 3),
        (ActiveTool::CircularArc, "circular_arc_1", 3),
        (ActiveTool::CircularSector, "circular_sector_1", 3),
        (ActiveTool::Semicircle, "semicircle_1", 2),
    ];
    for (tool, name, count) in cases {
        check_circular_tool(tool, name, count);
    }
}

/// Builds one circular object with `count` clicks and checks its undo unit.
fn check_circular_tool(tool: ActiveTool, name: &str, count: usize) {
    let project =
        crate::geodesic_io::load("(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10))")
            .expect("project");
    let mut state = GuiState::default();
    state.replace_project(project);
    state.active_tool = tool;
    let label = Label::parse(name).expect("label");
    let points = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
    for (index, point) in points[..count].iter().enumerate() {
        apply_tool_click(&mut state, *point, 0.01, false);
        if index + 1 < count {
            assert_eq!(state.tool_inputs.len(), index + 1, "{tool:?}");
            assert!(
                evaluated_object(&state, &label).is_none(),
                "{tool:?} created an object too early",
            );
        }
    }
    assert!(state.tool_inputs.is_empty(), "{tool:?}");
    assert_eq!(
        state.selected.as_ref(),
        Some(&label),
        "{tool:?}: {}",
        state.message,
    );
    let object = evaluated_object(&state, &label).expect("created object");
    assert!(
        tool_object_kind_matches(tool, &object),
        "unexpected object for {tool:?}: {object:?}",
    );
    assert_single_undo(&mut state, tool, &label, object);
}

/// The evaluated object with this label, if the construction defines it.
fn evaluated_object(state: &GuiState, label: &Label) -> Option<GeometricObject> {
    state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(label)
}

/// Whether the created object has the kind a circular tool produces.
fn tool_object_kind_matches(tool: ActiveTool, object: &GeometricObject) -> bool {
    match tool {
        ActiveTool::CircleCenterPoint
        | ActiveTool::CircleDiameter
        | ActiveTool::CircleThreePoints => matches!(object, GeometricObject::Conic(_)),
        ActiveTool::CircularArc | ActiveTool::Semicircle => {
            matches!(object, GeometricObject::CircularArc(_))
        }
        ActiveTool::CircularSector => matches!(object, GeometricObject::CircularSector(_)),
        _ => false,
    }
}

/// Checks that one undo removes the object and its dependents, and redo restores it.
fn assert_single_undo(
    state: &mut GuiState,
    tool: ActiveTool,
    label: &Label,
    object: GeometricObject,
) {
    crate::command::execute_command(&mut state.project.construction, ":undo").expect("undo");
    let undone = state.project.construction.evaluate().expect("snapshot");
    assert!(
        undone.object(label).is_none(),
        "{tool:?} must be removed by one undo",
    );
    for point in ["O", "A", "B"] {
        assert!(
            undone
                .object(&Label::parse(point).expect("point label"))
                .is_some(),
            "{tool:?} removed input {point}",
        );
    }
    crate::command::execute_command(&mut state.project.construction, ":redo").expect("redo");
    let redone = state.project.construction.evaluate().expect("snapshot");
    assert_eq!(redone.object(label), Some(object), "{tool:?}");
}

#[test]
fn sector_interior_and_radial_edges_are_selectable() {
    let project = crate::geodesic_io::load(
        "(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circular_sector sector O A B))",
    )
    .expect("project");
    let sector = Label::parse("sector").expect("label");
    for cursor in [
        Vec2::new(4.0, 4.0),
        Vec2::new(5.0, -0.02),
        Vec2::new(-0.02, 5.0),
    ] {
        assert_eq!(
            select_canvas_object(&project, cursor, 0.01, SelectionRadius::DESKTOP),
            Some(sector.clone()),
            "cursor {cursor:?}",
        );
        assert!(
            canvas_candidates(&project, cursor, 0.01, SelectionRadius::DESKTOP).contains(&sector),
        );
    }
    for cursor in [Vec2::new(-3.0, 3.0), Vec2::new(8.0, 8.0)] {
        assert!(
            !canvas_candidates(&project, cursor, 0.01, SelectionRadius::DESKTOP).contains(&sector),
            "cursor {cursor:?}",
        );
    }
}

#[test]
fn circle_and_arc_selection_respects_stroke_and_sweep() {
    let project = crate::geodesic_io::load("(geodesic 1 (point O 0 0) (point A 10 0) (point B 0 10) (circle_center_point circle O A) (circular_arc arc O A B))").expect("project");
    let circle = Label::parse("circle").expect("label");
    let arc = Label::parse("arc").expect("label");
    for (cursor, circle_hit, arc_hit) in [
        (Vec2::new(6.0, 8.0), true, true),
        (Vec2::new(-6.0, 8.0), true, false),
        (Vec2::new(3.0, 4.0), false, false),
        (Vec2::new(6.06, 8.08), false, false),
    ] {
        let candidates = canvas_candidates(&project, cursor, 0.01, SelectionRadius::DESKTOP);
        assert_eq!(
            candidates.contains(&circle),
            circle_hit,
            "circle at {cursor:?}",
        );
        assert_eq!(candidates.contains(&arc), arc_hit, "arc at {cursor:?}");
    }
}

#[test]
fn arc_hit_tolerance_uses_the_arc_radius() {
    let center = crate::geodesic_core::RealAffinePoint { x: 0.0, y: 0.0 };
    let start = crate::geodesic_core::RealAffinePoint { x: 10.0, y: 0.0 };
    let end = crate::geodesic_core::RealAffinePoint { x: 0.0, y: 10.0 };
    let radius = 10.0_f32;
    let angle = std::f32::consts::FRAC_PI_2 + 0.002;
    let near_end = Vec2::new(angle.cos() * radius, angle.sin() * radius);
    let outside_end = Vec2::new(
        (std::f32::consts::FRAC_PI_2 + 0.02).cos() * radius,
        (std::f32::consts::FRAC_PI_2 + 0.02).sin() * radius,
    );
    let before_start = Vec2::new(radius * 0.0_f32.cos(), -0.002_f32);
    assert!(arc_is_hit(
        center,
        start,
        end,
        near_end,
        0.01,
        SelectionRadius::DESKTOP
    ));
    assert!(!arc_is_hit(
        center,
        start,
        end,
        outside_end,
        0.01,
        SelectionRadius::DESKTOP
    ));
    assert!(arc_is_hit(
        center,
        start,
        end,
        before_start,
        0.01,
        SelectionRadius::DESKTOP
    ));
}

#[test]
fn platform_picking_radii_keep_desktop_and_enlarge_touch() {
    let desktop = UiPlatform { touch: false }.selection_radius();
    let touch = UiPlatform { touch: true }.selection_radius();
    assert_eq!(desktop, SelectionRadius::DESKTOP);
    assert_eq!(touch, SelectionRadius::TOUCH);
    assert!((desktop.point_pixels - 15.0).abs() < f32::EPSILON);
    assert!((desktop.line_pixels - 3.0).abs() < f32::EPSILON);
    assert!(touch.point_pixels > desktop.point_pixels);
    assert!(touch.line_pixels > desktop.line_pixels);
}

#[test]
fn touch_picking_hits_points_and_lines_outside_the_desktop_tolerance() {
    let desktop = UiPlatform { touch: false }.selection_radius();
    let touch = UiPlatform { touch: true }.selection_radius();
    let scale = 0.01;
    let point = Vec2::ZERO;
    let diameter = crate::geodesic_document::flandre::ORDINARY_POINT_DIAMETER_BP;
    // 20 logical pixels from the marker: outside the 15 px desktop radius.
    let cursor = Vec2::new(20.0 * scale, 0.0);
    assert!(!point_is_hit(point, cursor, diameter, scale, desktop));
    assert!(point_is_hit(point, cursor, diameter, scale, touch));
    let Ok(line) = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()) else {
        panic!("horizontal line");
    };
    // 8 logical pixels off the line: outside the 3 px desktop tolerance.
    let cursor = Vec2::new(0.0, 8.0 * scale);
    assert!(!line_is_hit(line, cursor, scale, desktop));
    assert!(line_is_hit(line, cursor, scale, touch));
}

#[test]
fn line_extent_prefers_marks_and_hides_ignored_only_lines() {
    let automatic =
        crate::geodesic_io::load("(geodesic 5 (point A 0 0) (point B 4 0) (line_through AB A B))")
            .expect("project");
    let snapshot = automatic.construction.evaluate().expect("snapshot");
    let label = Label::parse("AB").expect("label");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected a line");
    };
    assert!(matches!(
        super::extent::line_extent(&automatic, &snapshot, &label, line, 1.0),
        super::extent::LineExtent::Span(..)
    ));

    let ignored =
        crate::geodesic_io::load("(geodesic 5 (point P 2 0) (line l 0 1 0) (mark l P ignored))")
            .expect("project");
    let snapshot = ignored.construction.evaluate().expect("snapshot");
    let label = Label::parse("l").expect("label");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected a line");
    };
    assert_eq!(
        super::extent::line_extent(&ignored, &snapshot, &label, line, 1.0),
        super::extent::LineExtent::Hidden,
    );
}

#[test]
fn marking_candidates_include_automatic_and_numeric_incidences() {
    let project = crate::geodesic_io::load(
        "(geodesic 5 (point A 0 0) (point B 4 0) (point C 2 0) (line_through AB A B))",
    )
    .expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let candidates = super::marking::incidence_candidates(&project, &snapshot);
    let track = Label::parse("AB").expect("label");
    let find = |point: &str| {
        candidates
            .iter()
            .find(|candidate| {
                candidate.key.track == track
                    && candidate.key.point == Label::parse(point).expect("label")
            })
            .map(|candidate| candidate.origin)
    };
    assert_eq!(
        find("A"),
        Some(Some(crate::geodesic_document::MarkOrigin::Automatic)),
    );
    assert_eq!(
        find("B"),
        Some(Some(crate::geodesic_document::MarkOrigin::Automatic)),
    );
    assert_eq!(find("C"), Some(None), "C is incident but not a dependency");
}

#[test]
fn mark_candidates_exclude_polygons_in_either_role() {
    let project = crate::geodesic_io::load(
        "(geodesic 6 (point A 0 0) (point B 4 0) (point C 0 4) (point D 1 1) (point E 9 9) (filled_polygon P A B C) (line_through AB A B) (mark P E ignored) (mark AB P ignored))",
    )
    .expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let polygon = Label::parse("P").expect("label");
    let inside = snapshot
        .object(&Label::parse("D").expect("label"))
        .and_then(|object| object.point_value())
        .expect("point D");
    assert!(
        snapshot
            .object(&polygon)
            .expect("polygon")
            .is_incident_with(inside),
        "D lies inside the polygon, so only the tool exclusion hides the pair",
    );

    let candidates = super::marking::incidence_candidates(&project, &snapshot);

    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.key.track != polygon && candidate.key.point != polygon),
        "polygon candidates: {candidates:?}",
    );
    assert!(
        project.marks.keys().any(|relation| {
            relation
                .incidence_key()
                .is_some_and(|key| key.track == polygon || key.point == polygon)
        }),
        "the document keeps its explicit polygon marks",
    );
}

#[test]
fn mark_overlay_does_not_pulse_a_polygon() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 5 (point A 0 0) (point B 4 0) (point C 0 4) (point D 1 1) (filled_polygon P A B C))",
        )
        .expect("project"),
    );
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let mut painter = PathPainter::default();

    super::marking::paint_overlay(
        &mut painter,
        &state.scene(),
        &snapshot,
        Vec2::splat(200.0),
        Vec2::ZERO,
        20.0,
        0.0,
    );

    assert_eq!(painter.mesh().count_vertices(), 0);
}

#[test]
fn clicking_a_polygon_in_mark_mode_selects_nothing() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 5 (point A 0 0) (point B 4 0) (point C 0 4) (filled_polygon P A B C))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Mark;

    super::marking::handle_click(&mut state, Vec2::new(1.0, 1.0), 0.01, false);

    assert!(state.mark_pending.is_none(), "{}", state.message);
    assert!(state.project.marks.is_empty(), "{}", state.message);
    assert!(state.message.contains("no object"), "{}", state.message);
}

#[test]
fn hidden_points_leave_extent_and_discovery() {
    let project = crate::geodesic_io::load(
        "(geodesic 6 (point A 0 0) (point B 4 0) (line_through AB A B) (hide B))",
    )
    .expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let label = Label::parse("AB").expect("label");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected a line");
    };
    let super::extent::LineExtent::Span(start, end) =
        super::extent::line_extent(&project, &snapshot, &label, line, 0.0)
    else {
        panic!("expected a span");
    };
    assert!((start.x - end.x).abs() < 1e-12, "only A remains visible");
    assert!(start.x.abs() < 1e-12);

    let hidden = Label::parse("B").expect("label");
    let candidates = super::marking::incidence_candidates(&project, &snapshot);
    assert!(
        !candidates
            .iter()
            .any(|candidate| candidate.key.point == hidden),
    );
}

#[test]
fn svg_preview_fits_the_view_aspect() {
    use bevy_egui::egui;
    let size = super::preview::preview_size(4.0, egui::vec2(220.0, 220.0));
    assert!((size.x - 220.0).abs() < 1e-6);
    assert!((size.y - 55.0).abs() < 1e-6);
    let factor =
        super::preview::preview_factor(egui::vec2(1000.0, 500.0), egui::vec2(200.0, 200.0));
    assert!((factor - 0.2).abs() < 1e-6);
}

#[test]
fn preview_canvas_is_not_cropped_at_large_sizes() {
    use bevy_egui::egui;
    let view = crate::geodesic_presentation::ViewSpec {
        half_width: 200.0,
        half_height: 100.0,
        ..crate::geodesic_presentation::ViewSpec::default()
    };
    let canvas = super::preview::preview_canvas(&view);
    assert!((canvas.x - 20_000.0).abs() < 1e-3, "{canvas:?}");
    assert!((canvas.y - 10_000.0).abs() < 1e-3, "{canvas:?}");
    let thumbnail = super::preview::preview_size(canvas.x / canvas.y, egui::vec2(220.0, 220.0));
    assert!((thumbnail.x - 220.0).abs() < 1e-3, "{thumbnail:?}");
    assert!((thumbnail.y - 110.0).abs() < 1e-3, "{thumbnail:?}");
    let render_scale = super::preview::preview_render_scale(canvas);
    assert!((render_scale - 0.2048).abs() < 1e-6, "{render_scale}");
    let factor = super::preview::preview_factor(canvas, thumbnail);
    let mesh_factor = factor / render_scale;
    let painted = canvas * render_scale * mesh_factor;
    assert!((painted.x - thumbnail.x).abs() < 1e-2, "{painted:?}");
    assert!((painted.y - thumbnail.y).abs() < 1e-2, "{painted:?}");
}

#[test]
fn preview_scales_up_small_views() {
    use bevy_egui::egui;
    let view = crate::geodesic_presentation::ViewSpec {
        half_width: 0.5,
        half_height: 0.25,
        ..crate::geodesic_presentation::ViewSpec::default()
    };
    let canvas = super::preview::preview_canvas(&view);
    assert!((canvas.x - 50.0).abs() < 1e-4, "{canvas:?}");
    assert!((canvas.y - 25.0).abs() < 1e-4, "{canvas:?}");
    let thumbnail = super::preview::preview_size(canvas.x / canvas.y, egui::vec2(220.0, 220.0));
    assert!((thumbnail.x - 220.0).abs() < 1e-3, "{thumbnail:?}");
    assert!((thumbnail.y - 110.0).abs() < 1e-3, "{thumbnail:?}");
    let factor = super::preview::preview_factor(canvas, thumbnail);
    assert!(factor > 1.0);
    assert!((factor - 4.4).abs() < 1e-4, "{factor}");
    assert!((super::preview::preview_render_scale(canvas) - 1.0).abs() < f32::EPSILON);
}

#[test]
fn preview_captions_follow_svg_placement() {
    use bevy_egui::egui;
    let view = crate::geodesic_presentation::ViewSpec::default();
    let rect = egui::Rect::from_center_size(egui::pos2(100.0, 100.0), egui::vec2(200.0, 200.0));
    // The viewport center maps to the thumbnail center.
    assert_eq!(
        super::preview::caption_position((0.0, 0.0), &view, 1.0, rect),
        egui::pos2(100.0, 100.0),
    );
    // One world unit right and one up is 50 pixels each way, doubled here.
    assert_eq!(
        super::preview::caption_position((1.0, -1.0), &view, 2.0, rect),
        egui::pos2(200.0, 0.0),
    );
    assert_eq!(super::preview::caption_font_size(1.0), 16);
    assert_eq!(super::preview::caption_font_size(0.5), 8);
    assert_eq!(super::preview::caption_font_size(0.0), 1);

    let project =
        crate::geodesic_io::load(r#"(geodesic 6 (point A 0 0) (caption A "x"))"#).expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    assert_eq!(
        crate::geodesic_svg::caption_placements(&project, &snapshot, &view).len(),
        1,
    );
    let hidden = crate::geodesic_io::load(r#"(geodesic 6 (point A 0 0) (caption A "x") (hide A))"#)
        .expect("project");
    let hidden_snapshot = hidden.construction.evaluate().expect("snapshot");
    assert_eq!(
        crate::geodesic_svg::caption_placements(&hidden, &hidden_snapshot, &view),
        Vec::new(),
    );
}

#[test]
fn svg_preview_mirrors_the_canvas_y_axis() {
    use bevy_egui::egui;
    let vertex = |x, y| egui::epaint::Vertex {
        pos: egui::pos2(x, y),
        uv: egui::epaint::WHITE_UV,
        color: egui::Color32::WHITE,
    };
    let mut mesh = egui::Mesh {
        vertices: vec![vertex(1.0, 2.0), vertex(3.0, 4.0), vertex(5.0, 6.0)],
        indices: vec![0, 1, 2],
        ..egui::Mesh::default()
    };
    super::preview::place_for_egui(&mut mesh, 0.5, egui::vec2(10.0, 10.0));
    assert_eq!(mesh.vertices[0].pos, egui::pos2(10.5, 9.0));
    assert_eq!(
        mesh.indices,
        vec![0, 2, 1],
        "winding is reversed with the mirror",
    );
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    reason = "The test compares viewport-local f32 coordinates."
)]
fn hidden_line_segments_are_the_complement_of_the_trimmed_span() {
    let project =
        crate::geodesic_io::load("(geodesic 6 (point A -1 0) (point B 1 0) (line_through AB A B))")
            .expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let label = Label::parse("AB").expect("label");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected a line");
    };
    let segments = super::extent::hidden_line_segments(
        &project,
        &snapshot,
        &label,
        line,
        Vec2::splat(100.0),
        Vec2::ZERO,
        1.0,
    );
    assert_eq!(segments.len(), 2, "{segments:?}");
    let extension = super::extent::line_extension(1.0) as f32;
    assert!(
        (segments[0].1.x + 1.0 + extension).abs() < 1e-4,
        "{segments:?}",
    );
    assert!(
        (segments[1].0.x - 1.0 - extension).abs() < 1e-4,
        "{segments:?}",
    );
}

#[test]
fn reveal_factor_fades_with_distance() {
    // Two hidden parts with the visible part between them.
    let segments = [
        (Vec2::new(-10.0, 0.0), Vec2::new(-5.0, 0.0)),
        (Vec2::new(5.0, 0.0), Vec2::new(10.0, 0.0)),
    ];
    let on_visible = super::extent::reveal_factor(Some(Vec2::ZERO), Vec2::ZERO, 1.0, &segments);
    assert!(
        (on_visible - 1.0).abs() < 1e-6,
        "the cursor on the visible part still reveals the hidden parts: {on_visible}",
    );
    let along_line =
        super::extent::reveal_factor(Some(Vec2::new(1000.0, 0.0)), Vec2::ZERO, 1.0, &segments);
    assert!(
        (along_line - 1.0).abs() < 1e-6,
        "distance is measured to the line, not to the hidden parts: {along_line}",
    );
    let middle =
        super::extent::reveal_factor(Some(Vec2::new(0.0, 14.0)), Vec2::ZERO, 1.0, &segments);
    assert!(middle > 0.0 && middle < 1.0, "{middle}");
    let far = super::extent::reveal_factor(Some(Vec2::new(0.0, 28.0)), Vec2::ZERO, 1.0, &segments);
    assert_eq!(far, 0.0);
    assert_eq!(
        super::extent::reveal_factor(None, Vec2::ZERO, 1.0, &segments),
        0.0,
    );
}

#[test]
fn trimmed_continuation_stays_hittable_along_the_line() {
    let project =
        crate::geodesic_io::load("(geodesic 6 (point A -1 0) (point B 1 0) (line_through AB A B))")
            .expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let label = Label::parse("AB").expect("label");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected a line");
    };
    for x in [1.5, 2.5, 8.0] {
        assert!(
            super::extent::marked_line_is_hit(
                &project,
                &snapshot,
                &label,
                line,
                Vec2::new(x, 0.0),
                0.02,
                SelectionRadius::DESKTOP,
            ),
            "hidden continuation at {x} must stay selectable",
        );
    }
    assert!(!super::extent::marked_line_is_hit(
        &project,
        &snapshot,
        &label,
        line,
        Vec2::new(2.0, 0.5),
        0.02,
        SelectionRadius::DESKTOP,
    ));
}

#[test]
fn intersection_tool_uses_a_line_hidden_extension() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point A -1 0) (point B 1 0) (line_through AB A B) (point C 0 -1) (point D 0 1) (line_through CD C D))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    super::tools::apply_tool_click(&mut state, Vec2::new(1.5, 0.0), 0.02, false);
    assert_eq!(
        state.tool_inputs,
        vec![Label::parse("AB").expect("label")],
        "{}",
        state.message,
    );
    super::tools::apply_tool_click(&mut state, Vec2::new(0.0, 1.5), 0.02, false);
    assert_eq!(
        state.project.construction.definitions().count(),
        7,
        "{}",
        state.message,
    );
}

#[test]
fn intersection_tool_reaches_far_along_an_angle_bisector() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point A -1 -1) (point V 0 0) (point B 1 -1) (angle_bisector bisector A V B) (point C -1 -3) (point D 1 -3) (line_through CD C D))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    super::tools::apply_tool_click(&mut state, Vec2::new(0.5, -3.0), 0.02, false);
    assert_eq!(state.tool_inputs, vec![Label::parse("CD").expect("label")]);
    // The bisector is only marked at V; this click is 2.5 world units away.
    super::tools::apply_tool_click(&mut state, Vec2::new(0.0, -2.5), 0.02, false);
    assert_eq!(
        state.project.construction.definitions().count(),
        8,
        "{}",
        state.message,
    );
}

#[test]
fn intersection_tool_creates_every_circle_branch() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 1 (point O 0 0) (circle_center_radius c O 2) (line l 1 0 -1))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(1.0, 3.0), 0.01, false);
    apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let mut ys = ["intersection_1", "intersection_2"].map(|name| {
        let label = Label::parse(name).expect("label");
        match snapshot.object(&label) {
            Some(GeometricObject::Point(point)) => match point.renderability() {
                crate::geodesic_core::Renderability::Renderable(point) => {
                    assert!((point.x - 1.0).abs() < 1e-9);
                    point.y
                }
                other => panic!("expected a renderable point, got {other:?}"),
            },
            other => panic!("expected point {name}, got {other:?}"),
        }
    });
    ys.sort_by(f64::total_cmp);
    assert!((ys[0] + 3.0_f64.sqrt()).abs() < 1e-9);
    assert!((ys[1] - 3.0_f64.sqrt()).abs() < 1e-9);
    assert_eq!(state.selection().len(), 2, "both branches are selected");
}

#[test]
fn intersection_tool_on_a_crossing_defines_the_closest_branch() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 1 (point O 0 0) (circle_center_radius c O 2) (line l 1 0 0))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(0.0, 2.0), 0.01, false);
    assert_eq!(
        state.project.construction.definitions().count(),
        4,
        "a direct click defines one branch: {}",
        state.message,
    );
    let label = Label::parse("intersection_1").expect("label");
    let Some(GeometricObject::Point(point)) = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
    else {
        panic!("expected an intersection point");
    };
    let crate::geodesic_core::Renderability::Renderable(point) = point.renderability() else {
        panic!("expected a renderable point");
    };
    assert!(point.x.abs() < 1e-9 && (point.y - 2.0).abs() < 1e-9);
}

#[test]
fn unmarked_lines_are_fully_hidden_but_revealable() {
    let project = crate::geodesic_io::load("(geodesic 6 (line l 0 1 0))").expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let label = Label::parse("l").expect("label");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected a line");
    };
    let half = Vec2::splat(100.0);
    assert!(
        super::extent::rendered_line(&project, &snapshot, &label, line, half, Vec2::ZERO, 1.0)
            .is_none(),
        "an unmarked project line has no visible extent",
    );
    let segments = super::extent::hidden_line_segments(
        &project,
        &snapshot,
        &label,
        line,
        half,
        Vec2::ZERO,
        1.0,
    );
    assert_eq!(segments.len(), 1);
    let (start, end) = segments[0];
    assert!((f32::min(start.x, end.x) + 100.0).abs() < 1e-4);
    assert!((f32::max(start.x, end.x) - 100.0).abs() < 1e-4);
}

fn tangency_line_extent(suffix: &str) -> super::extent::LineExtent {
    let project = crate::geodesic_io::load(&format!(
        "(geodesic 16 \
         (point O 0 0) (point A 1 0) \
         (circle_center_point circle O A) \
         (line tangent 0 1 -1) {suffix})",
    ))
    .expect("project");
    let label = Label::parse("tangent").expect("label");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label) else {
        panic!("expected tangent line");
    };
    super::extent::line_extent(
        &project,
        &snapshot,
        &label,
        line,
        super::extent::line_extension(1.0),
    )
}

#[test]
fn tangency_marks_trim_lines_at_implicit_contacts_only_for_visible_conics() {
    let extent = tangency_line_extent("(mark_tangency tangent circle)");
    let super::extent::LineExtent::Span(start, end) = extent else {
        panic!("tangency mark must provide an implicit contact point");
    };
    assert_eq!(start.y, end.y);
    assert!((start.y - 1.0).abs() < 1e-9);

    assert_eq!(
        tangency_line_extent(""),
        super::extent::LineExtent::Unmarked,
    );

    assert_eq!(
        tangency_line_extent("(hide circle) (mark_tangency tangent circle)"),
        super::extent::LineExtent::Unmarked,
    );
}

#[test]
fn reveal_opacity_fades_between_fixed_limits() {
    assert!((super::extent::reveal_opacity(0.0) - 0.1).abs() < 1e-6);
    assert!((super::extent::reveal_opacity(1.0) - super::extent::LINE_REVEAL_OPACITY).abs() < 1e-6);
    assert!(super::extent::reveal_opacity(0.5) > 0.1);
}

#[test]
fn hidden_reveal_keeps_the_tool_baseline_as_a_floor() {
    let mut state = GuiState::default();
    assert!((state.hidden_ghost_opacity() - 0.0).abs() < 1e-6);

    state.active_tool = ActiveTool::Point;
    assert!(
        (state.hidden_ghost_opacity() - 0.0).abs() < 1e-6,
        "a construction tool keeps hidden objects invisible",
    );
    let far = super::extent::hidden_reveal_opacity(0.0, Some(0.0));
    let near = super::extent::hidden_reveal_opacity(0.0, Some(1.0));
    assert!((far - super::extent::reveal_opacity(0.0)).abs() < 1e-6);
    assert!(near > far, "a near pointer still reveals a hidden object");
    assert!((near - super::extent::reveal_opacity(1.0)).abs() < 1e-6);

    state.active_tool = ActiveTool::Move;
    assert!((state.hidden_ghost_opacity() - 0.0).abs() < 1e-6);
    state.pointer_mut().cursor_world = Some(Vec2::ZERO);
    assert!((state.hidden_ghost_opacity() - crate::state::HIDDEN_OBJECT_OPACITY).abs() < 1e-6);

    state.active_tool = ActiveTool::Visibility;
    state.pointer_mut().cursor_world = None;
    assert!((state.hidden_ghost_opacity() - crate::state::HIDDEN_OBJECT_TOOL_OPACITY).abs() < 1e-6);
}

#[test]
fn hidden_objects_ghost_only_inside_the_canvas() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point P -2 0) (point O 0 0) (point A 1 0) (circle_center_point c O A) (hide P) (hide c))",
        )
        .expect("project"),
    );
    state.preview_snapshot = state.project.construction.evaluate().ok();
    let palette = crate::presentation::canvas_palette(Some(bevy::window::WindowTheme::Light));
    let label = Label::parse("P").expect("label");
    let base = crate::geodesic_document::effective_style(&state.project, &label).opacity;
    let hidden = base * f64::from(crate::state::HIDDEN_OBJECT_OPACITY);
    let hidden_tool = base * f64::from(crate::state::HIDDEN_OBJECT_TOOL_OPACITY);

    state.pointer_mut().cursor_world = Some(Vec2::ZERO);
    let in_canvas = painted_alphas(&state, palette);
    assert_alpha(&in_canvas, hidden, true);
    assert_alpha(&in_canvas, hidden_tool, false);

    state.active_tool = ActiveTool::Visibility;
    let tool = painted_alphas(&state, palette);
    assert_alpha(&tool, hidden_tool, true);

    // A construction tool keeps no ghost: hidden objects vanish.
    state.active_tool = ActiveTool::Point;
    state.pointer_mut().cursor_world = None;
    let tool_outside = painted_alphas(&state, palette);
    assert_alpha(&tool_outside, hidden, false);

    state.active_tool = ActiveTool::Move;
    let outside = painted_alphas(&state, palette);
    assert!(
        outside.iter().all(|alpha| *alpha > 0.5),
        "hidden objects must vanish outside the canvas with the Move tool: {outside:?}",
    );

    let mut preview = GuiState::for_project(state.project.clone());
    preview.preview_snapshot = state.preview_snapshot.clone();
    let preview_alphas = painted_alphas(&preview, palette);
    assert!(
        preview_alphas.iter().all(|alpha| *alpha > 0.5),
        "the SVG preview must not paint hidden objects",
    );
}

#[test]
fn trimmed_line_reveal_follows_the_pointer_only_for_move() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point A -2 0) (point B 2 0) (line_through AB A B) (mark AB A) (mark AB B))",
        )
        .expect("project"),
    );
    state.preview_snapshot = state.project.construction.evaluate().ok();
    let palette = crate::presentation::canvas_palette(Some(bevy::window::WindowTheme::Light));
    let line_opacity = crate::geodesic_document::effective_style(
        &state.project,
        &Label::parse("AB").expect("label"),
    )
    .opacity;
    let floor = line_opacity * f64::from(super::extent::LINE_REVEAL_MIN_OPACITY);

    state.active_tool = ActiveTool::Move;
    state.pointer_mut().cursor_world = None;
    assert_alpha(&painted_alphas(&state, palette), floor, false);

    state.pointer_mut().cursor_world = Some(Vec2::new(0.0, 10_000.0));
    assert_alpha(&painted_alphas(&state, palette), floor, true);

    state.active_tool = ActiveTool::Point;
    state.pointer_mut().cursor_world = None;
    assert_alpha(&painted_alphas(&state, palette), floor, true);
}

/// Alpha channel of every vertex one painted scene produces.
fn painted_alphas(state: &GuiState, palette: crate::presentation::CanvasPalette) -> Vec<f32> {
    let mut painter = PathPainter::default();
    super::paint::paint_scene(
        &mut painter,
        &state.scene(),
        Vec2::splat(200.0),
        Vec2::ZERO,
        20.0,
        palette,
        0.0,
    );
    let mesh = painter.mesh();
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("color attribute");
    };
    colors.iter().map(|color| color[3]).collect()
}

/// Whether any vertex has the expected alpha, or none does.
fn assert_alpha(alphas: &[f32], expected: f64, present: bool) {
    let found = alphas
        .iter()
        .any(|alpha| (f64::from(*alpha) - expected).abs() < 0.0001);
    assert_eq!(found, present, "alpha {expected} in {alphas:?}");
}

#[test]
fn mark_hint_color_jitters_within_a_range() {
    let base = bevy::color::Color::srgb(0.3, 0.2, 0.6);
    let low = super::marking::jittered_color(base, 0.0);
    let high = super::marking::jittered_color(base, 1.0);
    assert_ne!(low, high);
    let base_hue = bevy::color::Hsla::from(base).hue;
    for color in [low, high] {
        let hue = bevy::color::Hsla::from(color).hue;
        let delta = (hue - base_hue).abs();
        assert!(delta < 20.0, "{hue} vs {base_hue}");
    }
}

#[test]
fn intersection_tool_selects_an_existing_crossing_instead_of_duplicating_it() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point A -1 0) (point B 1 0) (line_through AB A B) (point C 0 -1) (point D 0 1) (line_through CD C D) (intersection X AB CD 1))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(0.0, 0.0), 0.01, false);
    assert_eq!(
        state.project.construction.definitions().count(),
        7,
        "{}",
        state.message,
    );
    assert_eq!(state.selection(), vec![Label::parse("X").expect("label")]);
    assert!(
        state.message.contains("selected intersection"),
        "{}",
        state.message,
    );
}

#[test]
fn intersection_tool_completes_only_the_remaining_branch() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point O 0 0) (circle_center_radius c O 2) (line l 1 0 0) (intersection x1 l c 1))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(0.0, 5.0), 0.01, false);
    apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    assert_eq!(
        state.project.construction.definitions().count(),
        5,
        "{}",
        state.message,
    );
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let created = Label::parse("intersection_1").expect("label");
    assert!(matches!(
        state.project.construction.definition(&created),
        Some(crate::geodesic_core::ObjectDefinition::RemainingIntersection { excluded, .. })
            if excluded == &vec![Label::parse("x1").expect("label")]
    ));
    let Some(GeometricObject::Point(point)) = snapshot.object(&created) else {
        panic!("expected a new intersection point: {}", state.message);
    };
    let crate::geodesic_core::Renderability::Renderable(point) = point.renderability() else {
        panic!("expected a renderable point");
    };
    assert!(point.x.abs() < 1e-9 && (point.y + 2.0).abs() < 1e-9);
}

#[test]
fn intersection_tool_click_on_two_circles_excludes_automatic_circular_marks() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 13 (point A 0 0) (point B 2 0) (circle_center_radius c A 2) (circle_center_radius d B 2))",
    ).expect("project"));
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(1.0, 3.0_f32.sqrt()), 0.01, false);
    let label = Label::parse("intersection_1").expect("label");
    assert!(
        matches!(
            state.project.construction.definition(&label),
            Some(crate::geodesic_core::ObjectDefinition::RemainingIntersection { excluded, .. })
                if excluded == &vec![Label::parse("builtin::I").expect("label"), Label::parse("builtin::J").expect("label")]
        ),
        "{}",
        state.message,
    );
}

#[test]
fn two_circle_intersections_keep_builtin_marks_and_a_valid_draft() {
    for select_tracks in [false, true] {
        let mut state = GuiState::default();
        state.replace_project(crate::geodesic_io::load(
            "(geodesic 14 (point A 0 0) (point B 2 0) (circle_center_radius c A 2) (circle_center_radius d B 2))",
        ).expect("project"));
        state.active_tool = ActiveTool::Intersection;
        if select_tracks {
            super::tools::apply_tool_label(&mut state, Label::parse("c").expect("label"), false);
            super::tools::apply_tool_label(&mut state, Label::parse("d").expect("label"), false);
        } else {
            apply_tool_click(&mut state, Vec2::new(1.0, 3.0_f32.sqrt()), 0.01, false);
        }
        let created = Label::parse("intersection_1").expect("label");
        let excluded = vec![
            Label::parse("builtin::I").expect("label"),
            Label::parse("builtin::J").expect("label"),
        ];
        let marks = crate::geodesic_document::automatic_marks(&state.project.construction);
        for track in ["c", "d"] {
            for point in &excluded {
                assert!(
                    marks.contains(&crate::geodesic_document::MarkRelation::incidence(
                        Label::parse(track).expect("label"),
                        point.clone(),
                    ),),
                );
            }
        }
        assert!(
            matches!(
                state.project.construction.definition(&created),
                Some(crate::geodesic_core::ObjectDefinition::RemainingIntersection { excluded: actual, .. })
                    if actual == &excluded
            ),
            "select_tracks={select_tracks}: {}",
            state.message,
        );
        assert!(
            matches!(
                state.lisp_draft.state,
                crate::workspace::LispDraftState::Clean
            ),
            "select_tracks={select_tracks}: {:?}",
            state.lisp_draft.state,
        );
        assert_draft_round_trip_and_history(&mut state, &created);
    }
}

fn assert_draft_round_trip_and_history(state: &mut GuiState, created: &Label) {
    let saved = state.lisp_draft.source.clone();
    let restored = crate::geodesic_io::load(&saved).expect("reload synced draft");
    assert_eq!(
        restored
            .construction
            .evaluate()
            .expect("snapshot")
            .object(created),
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(created),
    );
    assert!(state.undo_last());
    assert!(state.project.construction.definition(created).is_none());
    assert!(matches!(
        state.lisp_draft.state,
        crate::workspace::LispDraftState::Clean
    ));
    assert!(state.redo_last());
    assert!(state.project.construction.definition(created).is_some());
    assert!(matches!(
        state.lisp_draft.state,
        crate::workspace::LispDraftState::Clean
    ));
    assert_eq!(state.lisp_draft.source, saved);
}

fn circle_intersection_side(construction: &crate::geodesic_core::Construction, label: &str) -> f64 {
    let snapshot = construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&Label::parse(label).expect("label"))
    else {
        panic!(
            "missing {label}: {:?}",
            snapshot.undefined().collect::<Vec<_>>(),
        );
    };
    let Some(GeometricObject::Point(center)) = snapshot.object(&Label::parse("B").expect("label"))
    else {
        panic!("missing center");
    };
    let [x, y, z] = point.coordinates();
    let [cx, cy, cz] = center.coordinates();
    (cx / cz).re * (y / z).re - (cy / cz).re * (x / z).re
}

#[test]
fn tool_created_circle_intersections_keep_sides_during_center_drag() {
    let mut state = GuiState::default();
    let angle = 14.0_f64.to_radians();
    state.replace_project(
        crate::geodesic_io::load(&format!(
            "(geodesic 14 (point A 0 0) (point B {} {}) \
         (circle_center_radius c A 2) (circle_center_radius d B 2))",
            2.0 * angle.cos(),
            2.0 * angle.sin(),
        ))
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    super::tools::apply_tool_label(&mut state, Label::parse("c").expect("label"), false);
    super::tools::apply_tool_label(&mut state, Label::parse("d").expect("label"), false);
    let construction = &state.project.construction;
    let before = [
        circle_intersection_side(construction, "intersection_1"),
        circle_intersection_side(construction, "intersection_2"),
    ];
    let target =
        drag_target(construction, &Label::parse("B").expect("label"), Vec2::ZERO).expect("target");
    let angle = 16.0_f32.to_radians();
    let world = Vec2::new(2.0 * angle.cos(), 2.0 * angle.sin());
    let preview = drag_preview(construction, &target, world).expect("preview");
    let preview = construction
        .preview_construction(preview.command(), None)
        .expect("state");
    for (index, label) in ["intersection_1", "intersection_2"].into_iter().enumerate() {
        let after = circle_intersection_side(&preview, label);
        assert!(
            before[index] * after > 0.0,
            "{label}: {} -> {after}",
            before[index],
        );
    }
}

#[test]
fn intersection_tool_click_selects_existing_and_excludes_it_from_the_other() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 13 (point O 0 0) (circle_center_radius c O 2) (line l 1 0 0) (intersection E l c 1))",
    ).expect("project"));
    state.active_tool = ActiveTool::Intersection;
    let count = state.project.construction.definitions().count();
    apply_tool_click(&mut state, Vec2::new(0.0, 2.0), 0.01, false);
    assert_eq!(
        state.project.construction.definitions().count(),
        count,
        "{}",
        state.message,
    );
    assert_eq!(state.selection(), vec![Label::parse("E").expect("label")]);
    apply_tool_click(&mut state, Vec2::new(0.0, -2.0), 0.01, false);
    let label = Label::parse("intersection_1").expect("label");
    assert!(
        matches!(
            state.project.construction.definition(&label),
            Some(crate::geodesic_core::ObjectDefinition::RemainingIntersection { excluded, .. })
                if excluded == &vec![Label::parse("E").expect("label")]
        ),
        "{}",
        state.message,
    );
}

#[test]
fn undefined_old_intersection_is_not_excluded_from_a_new_one() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 14 (point A 0 0) (point B 2 0) (segment s A B) (circle_center_radius c A 1) (intersection E s c 1) (intersection_remaining R s c 1 E))",
    ).expect("project"));
    state
        .project
        .construction
        .apply(crate::geodesic_core::GeoCommand::MovePoint {
            label: Label::parse("B").expect("label"),
            point: ProjectivePoint::real_affine(-2.0, 0.0),
        })
        .expect("reverse segment");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    for name in ["E", "R"] {
        assert!(
            snapshot
                .object(&Label::parse(name).expect("label"))
                .is_none(),
            "{name}",
        );
    }
    assert_eq!(
        crate::geodesic_document::marked_intersections(
            &state.project,
            &Label::parse("s").expect("label"),
            &Label::parse("c").expect("label"),
        ),
        Vec::<Label>::new(),
    );
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(-1.0, 0.0), 0.01, false);
    let new_label = Label::parse("intersection_1").expect("label");
    assert!(
        matches!(
            state.project.construction.definition(&new_label),
            Some(crate::geodesic_core::ObjectDefinition::Intersection { .. })
        ),
        "{}",
        state.message,
    );
    assert!(
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&new_label)
            .is_some(),
    );
}

#[test]
fn intersection_tool_does_not_exclude_a_point_marked_on_only_one_track() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 13 (point O 0 0) (point E 0 2) (point F 0 3) (circle_center_radius c O 2) (line_through l E F))",
    ).expect("project"));
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(0.0, -2.0), 0.01, false);
    let label = Label::parse("intersection_1").expect("label");
    assert!(
        matches!(
            state.project.construction.definition(&label),
            Some(crate::geodesic_core::ObjectDefinition::Intersection { .. })
        ),
        "{}",
        state.message,
    );
}

#[test]
fn intersection_tool_excludes_a_doubly_marked_point_with_an_ignored_mark() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 13 (point O 0 0) (point E -2 0) (circle_center_radius c O 2) (line l 0 1 0))",
        )
        .expect("project"),
    );
    for (track, kind) in [
        ("l", crate::geodesic_document::MarkKind::Ignored),
        ("c", crate::geodesic_document::MarkKind::Ordinary),
    ] {
        crate::geodesic_document::apply_mark_command(
            &mut state.project,
            crate::geodesic_document::MarkCommand::Add {
                track: Label::parse(track).expect("label"),
                point: Label::parse("E").expect("label"),
                kind,
            },
        )
        .expect("mark");
    }
    state.active_tool = ActiveTool::Intersection;
    apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    let label = Label::parse("intersection_1").expect("label");
    assert!(
        matches!(
            state.project.construction.definition(&label),
            Some(crate::geodesic_core::ObjectDefinition::RemainingIntersection { excluded, .. })
                if excluded == &vec![Label::parse("E").expect("label")]
        ),
        "{}",
        state.message,
    );
}

#[test]
fn intersection_tool_keeps_a_tangent_root_after_one_doubly_marked_point() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 13 (point O 0 0) (point E 0 2) (point F 1 2) (circle_center_radius c O 2) (line_through l E F))",
    ).expect("project"));
    crate::geodesic_document::apply_mark_command(
        &mut state.project,
        crate::geodesic_document::MarkCommand::Add {
            track: Label::parse("c").expect("label"),
            point: Label::parse("E").expect("label"),
            kind: crate::geodesic_document::MarkKind::Ordinary,
        },
    )
    .expect("mark E on circle");
    state.active_tool = ActiveTool::Intersection;
    super::tools::apply_tool_label(&mut state, Label::parse("l").expect("label"), false);
    super::tools::apply_tool_label(&mut state, Label::parse("c").expect("label"), false);
    let label = Label::parse("intersection_1").expect("label");
    assert!(
        matches!(
            state.project.construction.definition(&label),
            Some(crate::geodesic_core::ObjectDefinition::RemainingIntersection { excluded, .. })
                if excluded == &vec![Label::parse("E").expect("label")]
        ),
        "{}",
        state.message,
    );
    let Some(GeometricObject::Point(point)) = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
    else {
        panic!("missing remaining tangent: {}", state.message);
    };
    assert!(point.is_equivalent_to(ProjectivePoint::real_affine(0.0, 2.0)));
}

#[test]
fn alt_click_marks_a_line_as_its_point_at_infinity() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point A 0 0) (point B 1 0) (line_through l1 A B) (point C 0 1) (point D 1 1) (line_through l2 C D))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Mark;
    super::marking::handle_click(&mut state, Vec2::new(0.5, 0.0), 0.01, true);
    assert!(
        state
            .mark_pending
            .as_ref()
            .is_some_and(|pending| pending.is_point),
        "{}",
        state.message,
    );
    super::marking::handle_click(&mut state, Vec2::new(0.5, 1.0), 0.01, false);
    let key = crate::geodesic_document::MarkRelation::incidence(
        Label::parse("l2").expect("label"),
        Label::parse("l1").expect("label"),
    );
    assert_eq!(
        state.project.marks.get(&key),
        Some(&crate::geodesic_document::MarkKind::Ordinary),
        "{}",
        state.message,
    );
}

#[test]
fn alt_click_feeds_a_line_as_a_point_to_a_tool() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 6 (point A 0 0) (point B 2 0) (line_through l A B) (point C 0 3))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Line;
    apply_tool_click(&mut state, Vec2::new(1.0, 0.0), 0.01, true);
    assert_eq!(state.tool_inputs, vec![Label::parse("l").expect("label")]);
    apply_tool_click(&mut state, Vec2::new(0.0, 3.0), 0.01, false);
    assert!(state.tool_inputs.is_empty(), "{}", state.message);
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let created = snapshot
        .iter()
        .find_map(|(label, object)| match object {
            GeometricObject::Line(line) if label.as_str().starts_with("line") => Some(*line),
            _ => None,
        })
        .expect("created line");
    assert!(created.is_incident_with(ProjectivePoint::real_affine(5.0, 3.0)));
}

#[test]
fn midpoint_tool_creates_a_conic_center() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (point O 0 0) (circle_center_radius c O 2))")
            .expect("project"),
    );
    state.active_tool = ActiveTool::Midpoint;
    apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    let label = Label::parse("center_1").expect("label");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected a center point: {}", state.message);
    };
    assert!(point.is_equivalent_to(ProjectivePoint::real_affine(0.0, 0.0)));
}

#[test]
fn midpoint_tool_still_creates_a_point_midpoint() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (point A 0 0) (point B 4 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Midpoint;
    apply_tool_click(&mut state, Vec2::new(0.0, 0.0), 0.01, false);
    apply_tool_click(&mut state, Vec2::new(4.0, 0.0), 0.01, false);
    let label = Label::parse("midpoint_1").expect("label");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected a midpoint: {}", state.message);
    };
    assert!(point.is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)));
}

#[test]
fn perpendicular_foot_tool_projects_a_point_onto_a_track() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 1 (point O 0 0) (point A 10 0) (point P 5 5) (line_through base O A))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::PerpendicularFoot;
    apply_tool_click(&mut state, Vec2::new(5.0, 5.0), 0.01, false);
    assert_eq!(state.tool_inputs.len(), 1, "{}", state.message);
    let preview = super::tools::tool_point_preview(&state.scene(), Vec2::new(5.0, 0.0), 0.01);
    assert_eq!(preview.len(), 1, "the pending foot is previewed");
    assert!(
        preview[0].is_equivalent_to(ProjectivePoint::real_affine(5.0, 0.0)),
        "preview: {preview:?}",
    );
    apply_tool_click(&mut state, Vec2::new(5.0, 0.0), 0.01, false);
    let label = Label::parse("perpendicular_foot_1").expect("label");
    assert_eq!(state.selected.as_ref(), Some(&label), "{}", state.message);
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected a foot point: {}", state.message);
    };
    assert!(point.is_equivalent_to(ProjectivePoint::real_affine(5.0, 0.0)));
}

#[test]
fn ellipse_tool_creates_a_conic() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (point F1 -1 0) (point F2 1 0) (point P 0 2))")
            .expect("project"),
    );
    state.active_tool = ActiveTool::Ellipse;
    for point in [
        Vec2::new(-1.0, 0.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(0.0, 2.0),
    ] {
        apply_tool_click(&mut state, point, 0.01, false);
    }
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Conic(conic)) =
        snapshot.object(&Label::parse("ellipse_1").expect("label"))
    else {
        panic!("expected an ellipse: {}", state.message);
    };
    assert!(matches!(
        conic.renderability(),
        crate::geodesic_core::ConicRenderability::Renderable(
            crate::geodesic_core::AffineConic::Ellipse(_)
        )
    ));
}

#[test]
fn parabola_tool_takes_a_focus_and_a_directrix() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 8 (point F 0 1) (point A -1 -1) (point B 1 -1) (line_through d A B))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Parabola;
    apply_tool_click(&mut state, Vec2::new(0.0, 1.0), 0.01, false);
    apply_tool_click(&mut state, Vec2::new(0.0, -1.0), 0.01, false);
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Conic(conic)) =
        snapshot.object(&Label::parse("parabola_1").expect("label"))
    else {
        panic!("expected a parabola: {}", state.message);
    };
    assert!(matches!(
        conic.renderability(),
        crate::geodesic_core::ConicRenderability::Renderable(
            crate::geodesic_core::AffineConic::Parabola(_)
        )
    ));
}

#[test]
fn conic_five_points_tool_creates_a_conic() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 8 (point A 0.9 0) (point B 0.28 0.57) (point C -0.73 0.35) (point D -0.73 -0.35) (point E 0.28 -0.57))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::ConicFivePoints;
    for point in [
        Vec2::new(0.9, 0.0),
        Vec2::new(0.28, 0.57),
        Vec2::new(-0.73, 0.35),
        Vec2::new(-0.73, -0.35),
        Vec2::new(0.28, -0.57),
    ] {
        apply_tool_click(&mut state, point, 0.01, false);
    }
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    assert!(
        matches!(
            snapshot.object(&Label::parse("conic_1").expect("label")),
            Some(GeometricObject::Conic(_))
        ),
        "{}",
        state.message,
    );
}

#[test]
fn point_on_locus_tool_accepts_a_non_circle_conic() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 8 (point F1 -1 0) (point F2 1 0) (point P 0 2) (ellipse E F1 F2 P))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::PointOnLocus;
    apply_tool_click(&mut state, Vec2::new(5.0_f32.sqrt(), 0.0), 0.01, false);
    let label = Label::parse("point_on_locus_1").expect("label");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected a point on the ellipse: {}", state.message);
    };
    let Some(GeometricObject::Conic(ellipse)) = snapshot.object(&Label::parse("E").expect("label"))
    else {
        panic!("ellipse");
    };
    assert!(ellipse.is_incident_with(point));
}

#[test]
fn point_tool_creates_a_free_point_on_empty_canvas() {
    let mut state = GuiState {
        active_tool: ActiveTool::Point,
        ..GuiState::default()
    };
    apply_tool_click(&mut state, Vec2::new(1.0, 1.0), 0.01, false);
    let label = Label::parse("point_1").expect("label");
    assert!(matches!(
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&label),
        Some(GeometricObject::Point(_))
    ));
}

#[test]
fn point_tool_on_a_line_creates_a_constrained_point() {
    let mut state = GuiState::default();
    state
        .replace_project(crate::geodesic_io::load("(geodesic 8 (line l 0 1 0))").expect("project"));
    state.active_tool = ActiveTool::Point;
    apply_tool_click(&mut state, Vec2::new(3.0, 0.0), 0.01, false);
    let label = Label::parse("point_on_locus_1").expect("label");
    assert!(matches!(
        state.project.construction.definition(&label),
        Some(crate::geodesic_core::ObjectDefinition::PointOnLocus { .. })
    ));
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected a constrained point: {}", state.message);
    };
    let Some(GeometricObject::Line(line)) = snapshot.object(&Label::parse("l").expect("label"))
    else {
        panic!("line");
    };
    assert!(line.is_incident_with(point));
}

#[test]
fn point_tool_at_a_crossing_creates_an_intersection() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (line l1 1 0 0) (line l2 0 1 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Point;
    apply_tool_click(&mut state, Vec2::ZERO, 0.01, false);
    let label = Label::parse("intersection_1").expect("label");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected an intersection: {}", state.message);
    };
    for name in ["l1", "l2"] {
        let Some(object) = snapshot.object(&Label::parse(name).expect("label")) else {
            panic!("{name}");
        };
        assert!(object.is_incident_with(point));
    }
}

#[test]
fn point_tool_uses_tangent_point_for_a_marked_tangent() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 19 \
             (point O 0 0) (point A 1 0) \
             (circle_center_point c O A) (line tangent 0 1 -1) \
             (mark_tangency tangent c))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Point;
    apply_tool_click(&mut state, Vec2::new(0.0, 1.0), 0.01, false);
    let label = Label::parse("point_1").expect("label");
    assert!(matches!(
        state.project.construction.definition(&label),
        Some(crate::geodesic_core::ObjectDefinition::TangentPoint { .. })
    ),);
    assert!(
        crate::geodesic_document::merged_marks(&state.project).contains_key(
            &crate::geodesic_document::MarkRelation::incidence(
                Label::parse("c").expect("conic"),
                label,
            )
        ),
    );
}

#[test]
fn tangent_definition_marks_external_point_and_conic_separately() {
    let project = crate::geodesic_io::load(
        "(geodesic 19 \
         (point O 0 0) (point A 1 0) (point P 2 0) \
         (circle_center_point c O A) (tangent tangent P c 1))",
    )
    .expect("project");
    let marks = crate::geodesic_document::merged_marks(&project);
    let tangent = Label::parse("tangent").expect("tangent");
    let point_relation = crate::geodesic_document::MarkRelation::incidence(
        tangent.clone(),
        Label::parse("P").expect("point"),
    );
    let conic_relation = crate::geodesic_document::MarkRelation::tangency(
        tangent,
        Label::parse("c").expect("conic"),
    );
    assert!(marks.contains_key(&point_relation));
    assert!(marks.contains_key(&conic_relation));
}

#[test]
fn point_tool_ignores_an_existing_point() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load("(geodesic 8 (point A 1 1))").expect("project"));
    state.active_tool = ActiveTool::Point;
    apply_tool_click(&mut state, Vec2::new(1.0, 1.0), 0.01, false);
    assert_eq!(state.project.construction.definitions().count(), 1);
    assert_eq!(state.selection(), Vec::new());
    assert!(
        state.message.contains("already exists"),
        "{}",
        state.message,
    );
}

#[test]
fn point_tool_hover_highlights_only_loci() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (point A 5 5) (line l 0 1 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Point;
    assert_eq!(
        super::tools::tool_hover_target(&state, Vec2::new(5.0, 5.0), 0.01, false),
        Vec::new(),
    );
    assert_eq!(
        super::tools::tool_hover_target(&state, Vec2::ZERO, 0.01, false),
        vec![Label::parse("l").expect("label")],
    );
}

#[test]
fn alt_makes_a_line_a_point_candidate_only_for_point_parameters() {
    let mut state = GuiState::default();
    state
        .replace_project(crate::geodesic_io::load("(geodesic 8 (line l 0 1 0))").expect("project"));
    let line = vec![Label::parse("l").expect("label")];
    state.active_tool = ActiveTool::Line;
    assert_eq!(
        super::tools::tool_hover_target(&state, Vec2::ZERO, 0.01, false),
        Vec::new(),
    );
    assert_eq!(
        super::tools::tool_hover_target(&state, Vec2::ZERO, 0.01, true),
        line,
    );
    state.active_tool = ActiveTool::Segment;
    assert_eq!(
        super::tools::tool_hover_target(&state, Vec2::ZERO, 0.01, true),
        Vec::new(),
    );
}

#[test]
fn midpoint_tool_hover_switches_from_conic_to_point() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 8 (point O 0 0) (circle_center_radius c O 2) (point P 5 0))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Midpoint;
    assert_eq!(
        super::tools::tool_hover_target(&state, Vec2::new(2.0, 0.0), 0.01, false),
        vec![Label::parse("c").expect("label")],
    );
    state.tool_inputs.push(Label::parse("P").expect("label"));
    assert_eq!(
        super::tools::tool_hover_target(&state, Vec2::new(2.0, 0.0), 0.01, false),
        Vec::new(),
    );
}

#[test]
fn point_preview_snaps_to_the_actual_definition() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (line l 0 1 0) (line m 1 0 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Point;
    let preview = super::tools::tool_point_preview(&state.scene(), Vec2::new(3.0, 0.0), 0.01);
    assert_eq!(preview.len(), 1);
    let Some(GeometricObject::Line(line)) = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&Label::parse("l").expect("label"))
    else {
        panic!("line");
    };
    assert!(line.is_incident_with(preview[0]));
    let preview = super::tools::tool_point_preview(&state.scene(), Vec2::ZERO, 0.01);
    assert_eq!(preview.len(), 1);
    assert!(preview[0].is_equivalent_to(ProjectivePoint::real_affine(0.0, 0.0)));
}

#[test]
fn point_preview_on_a_negative_direction_line_matches_the_clicked_point() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (line l 0 -1 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Point;
    let cursor = Vec2::new(3.0, 0.0);
    let preview = super::tools::tool_point_preview(&state.scene(), cursor, 0.01);
    assert_eq!(preview, [ProjectivePoint::real_affine(3.0, 0.0)]);

    apply_tool_click(&mut state, cursor, 0.01, false);
    let label = Label::parse("point_on_locus_1").expect("label");
    let Some(GeometricObject::Point(actual)) = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
    else {
        panic!("expected a constrained point: {}", state.message);
    };
    assert_eq!(actual, preview[0]);
}

#[test]
fn point_on_locus_preview_on_a_negative_direction_line_matches_the_clicked_point() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (line l 0 -1 0))").expect("project"),
    );
    state.active_tool = ActiveTool::PointOnLocus;
    let cursor = Vec2::new(3.0, 0.0);
    let preview = super::tools::tool_point_preview(&state.scene(), cursor, 0.01);
    assert_eq!(preview, [ProjectivePoint::real_affine(3.0, 0.0)]);

    apply_tool_click(&mut state, cursor, 0.01, false);
    let label = Label::parse("point_on_locus_1").expect("label");
    let Some(GeometricObject::Point(actual)) = state
        .project
        .construction
        .evaluate()
        .expect("snapshot")
        .object(&label)
    else {
        panic!("expected a constrained point: {}", state.message);
    };
    assert_eq!(actual, preview[0]);
}

#[test]
fn point_preview_is_empty_on_an_existing_point() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load("(geodesic 8 (point A 1 1))").expect("project"));
    state.active_tool = ActiveTool::Point;
    assert_eq!(
        super::tools::tool_point_preview(&state.scene(), Vec2::new(1.0, 1.0), 0.01),
        Vec::new(),
    );
}

#[test]
fn intersection_preview_lists_remaining_branches() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 8 (point O 0 0) (circle_center_radius c O 2) (line l 1 0 0) (intersection x1 l c 1))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    state.tool_inputs.push(Label::parse("l").expect("label"));
    let preview = super::tools::tool_point_preview(&state.scene(), Vec2::new(2.0, 0.0), 0.01);
    assert_eq!(preview.len(), 1, "one branch remains");
    assert!(preview[0].is_equivalent_to(ProjectivePoint::real_affine(0.0, -2.0)));
}

#[test]
fn intersection_preview_respects_marks_and_tangent_multiplicity() {
    let mut state = GuiState::default();
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 13 (point O 0 0) (point E 0 2) (point F 0 3) (circle_center_radius c O 2) (line_through l E F))",
    ).expect("secant"));
    crate::geodesic_document::apply_mark_command(
        &mut state.project,
        crate::geodesic_document::MarkCommand::Add {
            track: Label::parse("c").expect("label"),
            point: Label::parse("E").expect("label"),
            kind: crate::geodesic_document::MarkKind::Ordinary,
        },
    )
    .expect("mark E on circle");
    state.active_tool = ActiveTool::Intersection;
    assert_eq!(
        super::tools::tool_point_preview(&state.scene(), Vec2::new(0.0, 2.0), 0.01),
        Vec::new(),
    );
    state.replace_project(crate::geodesic_io::load(
        "(geodesic 13 (point O 0 0) (point E 0 2) (point F 1 2) (circle_center_radius c O 2) (line_through l E F))",
    ).expect("tangent"));
    crate::geodesic_document::apply_mark_command(
        &mut state.project,
        crate::geodesic_document::MarkCommand::Add {
            track: Label::parse("c").expect("label"),
            point: Label::parse("E").expect("label"),
            kind: crate::geodesic_document::MarkKind::Ordinary,
        },
    )
    .expect("mark E on circle");
    let preview = super::tools::tool_point_preview(&state.scene(), Vec2::new(0.0, 2.0), 0.01);
    assert_eq!(preview.len(), 1);
    assert!(preview[0].is_equivalent_to(ProjectivePoint::real_affine(0.0, 2.0)));
}

#[test]
fn intersection_tool_hover_highlights_both_crossing_objects() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (line l1 1 0 0) (line l2 0 1 0))").expect("project"),
    );
    for tool in [ActiveTool::Intersection, ActiveTool::Point] {
        state.active_tool = tool;
        let hovered = super::tools::tool_hover_target(&state, Vec2::ZERO, 0.01, false);
        assert_eq!(hovered.len(), 2, "{tool:?}: {hovered:?}");
        assert!(hovered.contains(&Label::parse("l1").expect("label")));
        assert!(hovered.contains(&Label::parse("l2").expect("label")));
    }
}

#[test]
fn tool_mode_highlights_only_confirmed_inputs_and_hover() {
    let mut state = GuiState::default();
    let label = Label::parse("A").expect("label");
    state.active_tool = ActiveTool::Line;
    state.select_only(label.clone());
    assert!(!super::paint::is_highlighted(&state.scene(), &label));
    state.tool_inputs.push(label.clone());
    assert!(super::paint::is_highlighted(&state.scene(), &label));
    state.tool_inputs.clear();
    state.pointer_mut().hovered.push(label.clone());
    assert!(super::paint::is_highlighted(&state.scene(), &label));
    state.pointer_mut().hovered.clear();
    state.active_tool = ActiveTool::Move;
    assert!(super::paint::is_highlighted(&state.scene(), &label));
}

#[test]
fn algebra_click_becomes_a_tool_input() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (point A 0 0) (point B 4 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Line;
    super::tools::apply_tool_label(&mut state, Label::parse("A").expect("label"), false);
    assert_eq!(state.tool_inputs.len(), 1);
    super::tools::apply_tool_label(&mut state, Label::parse("B").expect("label"), false);
    assert_eq!(state.tool_inputs, Vec::new());
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    assert!(
        snapshot
            .object(&Label::parse("line_1").expect("label"))
            .is_some(),
    );
}

#[test]
fn algebra_click_on_a_conic_creates_its_center() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (point O 0 0) (circle_center_radius c O 2))")
            .expect("project"),
    );
    state.active_tool = ActiveTool::Midpoint;
    super::tools::apply_tool_label(&mut state, Label::parse("c").expect("label"), false);
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) =
        snapshot.object(&Label::parse("center_1").expect("label"))
    else {
        panic!("expected a center: {}", state.message);
    };
    assert!(point.is_equivalent_to(ProjectivePoint::real_affine(0.0, 0.0)));
}

#[test]
fn algebra_click_uses_alt_for_point_parameters() {
    let mut state = GuiState::default();
    state
        .replace_project(crate::geodesic_io::load("(geodesic 8 (line l 0 1 0))").expect("project"));
    state.active_tool = ActiveTool::Line;
    let line = Label::parse("l").expect("label");
    super::tools::apply_tool_label(&mut state, line.clone(), false);
    assert_eq!(state.tool_inputs, Vec::new());
    super::tools::apply_tool_label(&mut state, line.clone(), true);
    assert_eq!(state.tool_inputs, vec![line]);
}

#[test]
fn algebra_clicks_feed_the_intersection_tool() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 8 (line l1 1 0 0) (line l2 0 1 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Intersection;
    super::tools::apply_tool_label(&mut state, Label::parse("l1").expect("label"), false);
    assert_eq!(state.tool_inputs.len(), 1);
    super::tools::apply_tool_label(&mut state, Label::parse("l2").expect("label"), false);
    assert_eq!(state.tool_inputs, Vec::new());
    assert!(
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("intersection_1").expect("label"))
            .is_some(),
    );
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    reason = "The probe deliberately uses the canvas's f32 world coordinates."
)]
fn conic_locus_parameter_is_refined_between_samples() {
    let project = crate::geodesic_io::load(
        "(geodesic 8 (point F1 -1 0) (point F2 1 0) (point P 0 2) (ellipse E F1 F2 P))",
    )
    .expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let label = Label::parse("E").expect("label");
    let Some(GeometricObject::Conic(conic)) = snapshot.object(&label) else {
        panic!("expected a conic");
    };
    for value in [0.3, 2.0, 10.0, -7.0] {
        let Ok(target) =
            conic.point_at_locus_parameter(crate::geodesic_core::LocusParameter::real(value))
        else {
            panic!("target at {value}");
        };
        let crate::geodesic_core::Renderability::Renderable(target) = target.renderability() else {
            continue;
        };
        let world = Vec2::new(target.x as f32, target.y as f32);
        let recovered =
            super::tools::locus_parameter(&project.construction, &label, world).expect("parameter");
        let point = conic
            .point_at_locus_parameter(crate::geodesic_core::LocusParameter::real(recovered))
            .expect("point");
        let crate::geodesic_core::Renderability::Renderable(point) = point.renderability() else {
            panic!("expected a renderable point at {value}");
        };
        let distance = point.distance_to(target);
        assert!(
            distance < 1e-5,
            "parameter {value} recovered {distance} away",
        );
    }
}

#[test]
fn transform_tools_create_dependent_images() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 10 (point A -2 0) (point B 2 0) (line_through axis A B) (point P 1 1))",
        )
        .expect("project"),
    );
    state.active_tool = ActiveTool::ReflectLine;
    apply_tool_click(&mut state, Vec2::new(1.0, 1.0), 0.01, false);
    apply_tool_click(&mut state, Vec2::new(0.5, 0.0), 0.01, false);
    let label = Label::parse("reflected_line_1").expect("label");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected the reflected point: {}", state.message);
    };
    assert!(point.is_equivalent_to(ProjectivePoint::real_affine(1.0, -1.0)));
}

#[test]
fn rotation_tool_follows_the_selected_point_sequence() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 10 (point O 0 0) (point A 1 0) (point B 0 1) (point P 1 1) (point C 0 2) (point D -2 0))")
            .expect("project"),
    );
    state.active_tool = ActiveTool::Rotate;
    state.similarity_source = SimilaritySourceChoice::CenterPair;
    for position in [(1.0, 1.0), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
        apply_tool_click(&mut state, Vec2::new(position.0, position.1), 0.01, false);
    }
    let label = Label::parse("rotated_1").expect("label");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected the rotated point: {}", state.message);
    };
    assert!(point.is_equivalent_to(ProjectivePoint::real_affine(-1.0, 1.0)));

    state.active_tool = ActiveTool::Rotate;
    state.similarity_source = SimilaritySourceChoice::TwoPairs;
    for position in [(1.0, 1.0), (1.0, 0.0), (0.0, 2.0), (0.0, 1.0), (-2.0, 0.0)] {
        apply_tool_click(&mut state, Vec2::new(position.0, position.1), 0.01, false);
    }
    let label = Label::parse("rotated_2").expect("label");
    let snapshot = state.project.construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Point(point)) = snapshot.object(&label) else {
        panic!("expected the second rotated point: {}", state.message);
    };
    assert!(
        point.is_equivalent_to(ProjectivePoint::real_affine(-2.0, 2.0)),
        "{point:?}",
    );
}

#[test]
fn transform_tool_hints_name_the_next_input() {
    let mut state = GuiState {
        active_tool: ActiveTool::Rotate,
        ..GuiState::default()
    };
    assert_eq!(state.tool_hint(), "select an object to rotate");
    state.tool_inputs.push(Label::parse("P").expect("label"));
    assert_eq!(state.tool_hint(), "select the center of rotation");
    state.similarity_source = SimilaritySourceChoice::TwoPairs;
    assert_eq!(state.tool_hint(), "select the first source point");
    state.active_tool = ActiveTool::ReflectLine;
    assert_eq!(state.tool_hint(), "select the mirror line");
}

#[test]
fn every_tool_step_has_a_specific_hint() {
    for tool in ActiveTool::ALL {
        let steps = match tool {
            ActiveTool::Rotate => 5,
            _ => tool.input_count().max(1),
        };
        for step in 0..steps {
            for similarity in [
                SimilaritySourceChoice::CenterPair,
                SimilaritySourceChoice::TwoPairs,
            ] {
                let hint = tool.input_hint(step, similarity);
                assert!(!hint.is_empty(), "{tool:?} step {step}");
                assert!(
                    !hint.contains("point(s)"),
                    "{tool:?} step {step} kept a generic hint: {hint}",
                );
            }
        }
    }
}

#[test]
fn repeated_tool_inputs_are_accepted() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load("(geodesic 1 (point A 0 0) (point B 2 0))").expect("project"),
    );
    state.active_tool = ActiveTool::Translate;
    apply_tool_click(&mut state, Vec2::new(0.0, 0.0), 0.01, false);
    apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    assert!(state.tool_inputs.is_empty(), "{}", state.message);
    assert!(!state.message.starts_with("error:"), "{}", state.message);
}

#[test]
fn repeated_tool_inputs_earn_extra_highlight_rings() {
    let mut state = GuiState::default();
    let a = Label::parse("A").expect("label");
    let b = Label::parse("B").expect("label");
    state.tool_inputs = vec![a.clone(), b.clone(), a.clone()];
    assert_eq!(state.input_ring_count(&a), 2);
    assert_eq!(state.input_ring_count(&b), 1);
    assert_eq!(super::paint::highlight_rings(&state.scene(), &a), 2);
    assert_eq!(super::paint::highlight_rings(&state.scene(), &b), 1);
    let c = Label::parse("C").expect("label");
    assert_eq!(super::paint::highlight_rings(&state.scene(), &c), 0);
}

#[test]
fn hints_describe_the_actual_input_kind() {
    let similarity = SimilaritySourceChoice::CenterPair;
    assert_eq!(
        ActiveTool::Parallel.input_hint(0, similarity),
        "select a point",
    );
    assert_eq!(
        ActiveTool::Parallel.input_hint(1, similarity),
        "select a line, segment, or ray",
    );
    assert_eq!(
        ActiveTool::Parabola.input_hint(1, similarity),
        "select the directrix line",
    );
    assert_eq!(
        ActiveTool::AngleBisector.input_hint(1, similarity),
        "select the vertex",
    );
    assert_eq!(
        ActiveTool::PointOnLocus.input_hint(0, similarity),
        "select a line, segment, ray, or circle",
    );
}

#[test]
fn the_canvas_renders_under_the_chrome_while_panes_stay_visible() {
    use super::view::{render_origin, render_rects};
    use crate::state::PaneSlot;
    use bevy::math::Rect;
    use bevy::window::{Window, WindowResolution};

    let window = Window {
        resolution: WindowResolution::new(1000, 600).with_scale_factor_override(1.0),
        ..Window::default()
    };
    let mut state = GuiState::default();

    let full = Rect::from_corners(Vec2::ZERO, Vec2::new(1000.0, 600.0));
    assert_eq!(render_rects(&window, &state), [Some(full), None]);

    state.workspace.panes_mut().set_right_visible(true);
    state.workspace.panes_mut().set_rect(
        PaneSlot::Left,
        Rect::from_corners(Vec2::new(100.0, 80.0), Vec2::new(900.0, 520.0)),
    );
    state.workspace.panes_mut().set_rect(
        PaneSlot::Right,
        Rect::from_corners(Vec2::new(902.0, 80.0), Vec2::new(1000.0, 520.0)),
    );
    let rects = render_rects(&window, &state);
    // The split sits in the middle of the gap between the visible panes.
    assert_eq!(
        rects[0],
        Some(Rect::from_corners(Vec2::ZERO, Vec2::new(901.0, 600.0))),
    );
    assert_eq!(
        rects[1],
        Some(Rect::from_corners(
            Vec2::new(901.0, 0.0),
            Vec2::new(1000.0, 600.0),
        )),
    );

    // A larger render rectangle keeps the visible pane centre fixed.
    let pane = state.pane(PaneSlot::Left).rect;
    let view = PaneView {
        translation: Vec2::new(5.0, -3.0),
        scale: 2.0,
    };
    let origin = render_origin(pane, rects[0].expect("left render"), view);
    let world_at = |point: Vec2| {
        Vec2::new(
            origin.x + (point.x - rects[0].expect("left render").center().x) * view.scale,
            origin.y - (point.y - rects[0].expect("left render").center().y) * view.scale,
        )
    };
    assert!((world_at(pane.center()) - view.translation).length() < 1e-4);
    // Without an expanded rectangle the origin is the view itself.
    assert_eq!(render_origin(pane, pane, view), view.translation);
}
