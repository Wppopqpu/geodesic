use super::*;
use crate::canvas::snapshot::refresh_preview_snapshots;
use crate::geodesic_core::{GeometricObject, Label};
use crate::path_renderer::PathPainter;
use bevy::app::App;

const PROJECT: &str = "(geodesic 14
  (point point_1 -1.064091682434082 6.204301834106445)
  (point point_2 -1.7527343034744263 3.6624999046325684)
  (point point_3 1.1814379692077637 3.5057578086853027)
  (etc_center_extraversion point_4 1 point_1 point_2 point_3 a)
  (circle_three_points circle_three_points_1 point_1 point_2 point_3)
  (line_through line_1 point_2 point_3)
  (perpendicular_foot perpendicular_foot_1 point_4 line_1)
  (circle_center_point circle_1 point_4 perpendicular_foot_1)
  (intersection_remaining intersection_1 circle_1 circle_three_points_1 1 builtin::I builtin::J)
  (line_through line_2 point_1 intersection_1)
  (line_through line_3 intersection_1 point_4))";

fn pointer_frame(app: &mut App, world: Vec2, primary: ButtonState) {
    let rect = Rect::from_corners(Vec2::ZERO, Vec2::splat(2000.0));
    let view = {
        let state = app.world().resource::<GuiState>();
        state.pane(state.active_slot()).view
    };
    let relative = (world - view.translation) / view.scale;
    let cursor = rect.center() + Vec2::new(relative.x, -relative.y);
    let frame = InputFrame::new(
        &view,
        PointerSnapshot {
            primary,
            secondary: ButtonState::default(),
            two_finger: None,
            long_press: None,
        },
        PointerFocus {
            cursor,
            on_canvas: true,
        },
        rect,
    );
    {
        let mut state = app.world_mut().resource_mut::<GuiState>();
        let mut pointer = std::mem::take(&mut state.active_pane_mut().pointer);
        let mut view = state.active_pane_mut().view;
        update_hover_target(&mut state, &mut pointer, &frame, false);
        handle_primary_button(
            &mut view,
            &mut state,
            &mut pointer,
            &frame,
            InputModifiers::default(),
        );
        state.active_pane_mut().pointer = pointer;
        state.active_pane_mut().view = view;
    }
    app.update();
}

fn press(app: &mut App, world: Vec2) {
    pointer_frame(
        app,
        world,
        ButtonState {
            pressed: true,
            just_pressed: true,
            just_released: false,
        },
    );
}

fn move_pointer(app: &mut App, world: Vec2) {
    pointer_frame(
        app,
        world,
        ButtonState {
            pressed: true,
            just_pressed: false,
            just_released: false,
        },
    );
}

fn release(app: &mut App, world: Vec2) {
    pointer_frame(
        app,
        world,
        ButtonState {
            pressed: false,
            just_pressed: false,
            just_released: true,
        },
    );
}

fn point_line_segment_drag_app() -> App {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 14
              (point P 0 0) (point A 1 0) (point B 0 1)
              (line_through l P A) (segment s P B))",
        )
        .expect("point, line, and segment project"),
    );
    state.active_pane_mut().view.scale = 0.01;
    let mut app = App::new();
    app.insert_resource(state);
    app.add_systems(Update, refresh_preview_snapshots);
    app
}

#[test]
fn point_drag_keeps_hover_and_drag_target_when_crossing_line_and_segment() {
    let mut app = point_line_segment_drag_app();
    app.update();

    let origin = Vec2::ZERO;
    press(&mut app, origin);
    {
        let state = app.world().resource::<GuiState>();
        assert!(matches!(
            state.pointer().dragging.as_ref().map(|gesture| &gesture.target),
            Some(crate::state::DragTarget::Point(label)) if label.as_str() == "P"
        ));
    }

    move_pointer(&mut app, Vec2::new(0.5, 0.0));
    {
        let state = app.world().resource::<GuiState>();
        assert_eq!(
            state.pointer().hovered,
            vec![Label::parse("P").expect("point label")],
            "crossing the supporting line must not replace point hover",
        );
    }

    move_pointer(&mut app, Vec2::new(0.0, 0.5));
    let state = app.world().resource::<GuiState>();
    assert_eq!(
        state.pointer().hovered,
        vec![Label::parse("P").expect("point label")],
        "crossing the segment must not replace point hover",
    );
}

#[test]
fn point_line_segment_click_keeps_point_selection() {
    let mut app = point_line_segment_drag_app();
    app.update();

    let origin = Vec2::ZERO;
    press(&mut app, origin);
    release(&mut app, origin);

    let state = app.world().resource::<GuiState>();
    assert_eq!(
        state.selected,
        Some(Label::parse("P").expect("point label")),
        "a click at a point/locus intersection keeps point-first selection",
    );
    assert!(state.pointer().dragging.is_none());
}

fn check_snapshot(app: &App, context: &str) {
    let state = app.world().resource::<GuiState>();
    let snapshot = state.preview_snapshot.as_ref().expect("preview snapshot");
    for name in [
        "point_1",
        "point_2",
        "point_3",
        "point_4",
        "perpendicular_foot_1",
        "circle_1",
        "circle_three_points_1",
        "line_1",
        "intersection_1",
        "line_2",
        "line_3",
    ] {
        assert_object_painted(state, snapshot, name, context);
    }
    assert_intersection_marks(state, context);
    assert_drag_snapshot(state, snapshot, context);
}

fn assert_object_painted(
    state: &GuiState,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    name: &str,
    context: &str,
) {
    let scene = state.scene();
    let label = Label::parse(name).expect("label");
    let object = snapshot.object(&label).unwrap_or_else(|| {
        panic!(
            "{context}: {name} undefined: {:?}",
            snapshot.undefined().collect::<Vec<_>>(),
        )
    });
    let mut painter = PathPainter::default();
    match object {
        GeometricObject::Point(point) => super::super::paint::paint_point(
            &mut painter,
            &scene,
            &label,
            point,
            Vec2::splat(50_000.0),
            Vec2::ZERO,
            0.01,
        ),
        GeometricObject::Line(line) => super::super::paint::paint_line(
            &mut painter,
            &scene,
            snapshot,
            &label,
            line,
            Vec2::splat(50_000.0),
            Vec2::ZERO,
            0.01,
        ),
        GeometricObject::Conic(conic) => super::super::paint::paint_conic(
            &mut painter,
            &scene,
            &label,
            conic,
            Vec2::splat(50_000.0),
            Vec2::ZERO,
            0.01,
        ),
        _ => panic!("{context}: unexpected kind for {name}"),
    }
    assert!(
        painter.mesh().count_vertices() > 0,
        "{context}: {name} was not painted",
    );
}

fn assert_intersection_marks(state: &GuiState, context: &str) {
    let marks = crate::geodesic_document::automatic_marks(&state.project.construction);
    for track in ["circle_1", "circle_three_points_1", "line_2", "line_3"] {
        assert!(
            marks.contains(&crate::geodesic_document::MarkRelation::incidence(
                Label::parse(track).expect("track"),
                Label::parse("intersection_1").expect("point"),
            )),
            "{context}: missing mark on {track}",
        );
    }
}

fn assert_drag_snapshot(
    state: &GuiState,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    context: &str,
) {
    if let Some(gesture) = state
        .pointer()
        .dragging
        .as_ref()
        .filter(|gesture| gesture.active)
    {
        let preview = gesture
            .preview_construction
            .as_ref()
            .expect("active drag preview");
        let expected = preview.evaluate().expect("preview evaluation");
        for name in ["intersection_1", "line_2", "line_3"] {
            let label = Label::parse(name).expect("label");
            assert_eq!(
                snapshot.object(&label),
                expected.object(&label),
                "{context}: stale {name}",
            );
        }
    }
}

fn committed_objects(app: &App) -> Vec<GeometricObject> {
    let state = app.world().resource::<GuiState>();
    assert!(matches!(
        state.lisp_draft.state,
        crate::workspace::LispDraftState::Clean
    ));
    let actual = state.project.construction.evaluate().expect("committed");
    let loaded = crate::geodesic_io::load(&state.lisp_draft.source).expect("reload");
    let restored = loaded.construction.evaluate().expect("restored");
    ["intersection_1", "line_2", "line_3"]
        .into_iter()
        .map(|name| {
            let label = Label::parse(name).expect("label");
            let value = actual.object(&label).expect("committed object");
            assert!(
                same_object(&value, &restored.object(&label).expect("restored object")),
                "reload {name}",
            );
            assert!(
                same_object(
                    &value,
                    &state
                        .preview_snapshot
                        .as_ref()
                        .expect("snapshot")
                        .object(&label)
                        .expect("display object")
                ),
                "display {name}",
            );
            value
        })
        .collect()
}

fn same_object(first: &GeometricObject, second: &GeometricObject) -> bool {
    match (first, second) {
        (GeometricObject::Point(first), GeometricObject::Point(second)) => {
            first.is_equivalent_to(*second)
        }
        (GeometricObject::Line(first), GeometricObject::Line(second)) => {
            let first = first.coefficients();
            let second = second.coefficients();
            let scale = first.iter().map(|value| value.norm()).fold(0.0, f64::max)
                * second.iter().map(|value| value.norm()).fold(0.0, f64::max);
            [(0, 1), (0, 2), (1, 2)]
                .into_iter()
                .all(|(a, b)| (first[a] * second[b] - first[b] * second[a]).norm() <= 1e-8 * scale)
        }
        _ => false,
    }
}

fn intersection_position(app: &App) -> (f64, f64) {
    let state = app.world().resource::<GuiState>();
    let Some(GeometricObject::Point(point)) = state
        .preview_snapshot
        .as_ref()
        .expect("snapshot")
        .object(&Label::parse("intersection_1").expect("label"))
    else {
        panic!("intersection missing");
    };
    let [x, y, z] = point.coordinates();
    ((x / z).re, (y / z).re)
}

fn drag_excircle_path(app: &mut App, name: &str, start: Vec2) -> (f64, f64) {
    let mut last = intersection_position(app);
    press(app, start);
    let mut previous = start;
    for target in [
        start - Vec2::X * 0.04,
        start + Vec2::X * 0.3,
        start + Vec2::Y * 0.3,
        start - Vec2::X * 0.3,
        start - Vec2::Y * 0.3,
    ] {
        for step in 1_u8..=30 {
            let world = previous.lerp(target, f32::from(step) / 30.0);
            move_pointer(app, world);
            check_snapshot(
                app,
                &format!("{name} target {target:?} step {step} world {world:?}"),
            );
            let current = intersection_position(app);
            assert!(
                (last.0 - current.0).hypot(last.1 - current.1) < 0.2,
                "{name} world {world:?}: intersection jumped {last:?} -> {current:?}",
            );
            last = current;
        }
        previous = target;
    }
    last
}

#[test]
fn reported_excircle_scene_stays_drawable_during_pointer_drags() {
    for (name, start) in [
        ("point_1", Vec2::new(-1.064_091_7, 6.204_302)),
        ("point_2", Vec2::new(-1.752_734_3, 3.662_5)),
        ("point_3", Vec2::new(1.181_438, 3.505_757_8)),
    ] {
        let mut state = GuiState::default();
        state.replace_project(crate::geodesic_io::load(PROJECT).expect("exact user project"));
        state.active_pane_mut().view.scale = 0.01;
        let mut app = App::new();
        app.insert_resource(state);
        app.add_systems(Update, refresh_preview_snapshots);
        app.update();
        check_snapshot(&app, &format!("{name} initial"));
        let mut last = drag_excircle_path(&mut app, name, start);
        release(&mut app, start - Vec2::Y * 0.3);
        check_snapshot(&app, &format!("{name} released"));
        let first = committed_objects(&app);
        let start_again = start - Vec2::Y * 0.3;
        press(&mut app, start_again);
        for step in 1_u8..=20 {
            let world = start_again + Vec2::new(0.01, 0.005) * f32::from(step);
            move_pointer(&mut app, world);
            check_snapshot(&app, &format!("{name} second drag step {step}"));
            let current = intersection_position(&app);
            assert!(
                (last.0 - current.0).hypot(last.1 - current.1) < 0.2,
                "{name} second drag world {world:?}: {last:?} -> {current:?}",
            );
            last = current;
        }
        release(&mut app, start_again + Vec2::new(0.2, 0.1));
        check_snapshot(&app, &format!("{name} released again"));
        let second = committed_objects(&app);
        assert!(app.world_mut().resource_mut::<GuiState>().undo_last());
        app.update();
        assert_eq!(committed_objects(&app), first, "{name} undo");
        assert!(app.world_mut().resource_mut::<GuiState>().redo_last());
        app.update();
        assert_eq!(committed_objects(&app), second, "{name} redo");
    }
}

fn canvas_positions<const N: usize>(app: &App, names: [&str; N]) -> [(f64, f64); N] {
    let state = app.world().resource::<GuiState>();
    let snapshot = state.preview_snapshot.as_ref().expect("snapshot");
    names.map(|name| {
        let Some(GeometricObject::Point(point)) =
            snapshot.object(&Label::parse(name).expect("label"))
        else {
            panic!(
                "missing {name}: {:?}",
                snapshot.undefined().collect::<Vec<_>>(),
            );
        };
        let [x, y, z] = point.coordinates();
        ((x / z).re, (y / z).re)
    })
}

fn translated_positions(app: &App) -> [(f64, f64); 2] {
    canvas_positions(app, ["X", "Y"])
}

fn radius_positions(app: &App) -> [(f64, f64); 4] {
    canvas_positions(app, ["X", "Y", "R", "S"])
}

fn drag_translated(app: &mut App, from: Vec2, to: Vec2, steps: u8, tolerance: f64) {
    let before = translated_positions(app);
    press(app, from);
    assert!(matches!(
        app.world().resource::<GuiState>().pointer().dragging.as_ref().map(|gesture| &gesture.target),
        Some(crate::state::DragTarget::Point(label)) if label.as_str() == "B"
    ));
    for step in 1..=steps {
        move_pointer(app, from.lerp(to, f32::from(step) / f32::from(steps)));
        for (old, current) in before.into_iter().zip(translated_positions(app)) {
            assert!(
                (old.0 - current.0).hypot(old.1 - current.1) < tolerance,
                "{old:?} -> {current:?}",
            );
        }
    }
    release(app, to);
}

#[test]
fn translated_circle_branches_follow_real_pointer_frames_and_history() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 14 (point A 10000 0) (point B 10000 2) \
         (circle_center_radius c A 2) (circle_center_radius d B 2) \
         (intersection X c d 1) (intersection Y d c 2))",
        )
        .expect("project"),
    );
    state.active_pane_mut().view.translation = Vec2::new(10_000.0, 2.0);
    state.active_pane_mut().view.scale = 0.0001;
    let mut app = App::new();
    app.insert_resource(state);
    app.add_systems(Update, refresh_preview_snapshots);
    app.update();
    let start = Vec2::new(10_000.0, 2.0);
    let end = Vec2::new(9_999.996, 1.999_996_9);
    assert_eq!(f64::from(end.x).to_bits(), 9_999.996_093_75_f64.to_bits());
    drag_translated(&mut app, start, end, 4, 0.01);
    let first = translated_positions(&app);
    let next = Vec2::new(9_999.991, 1.999_99);
    drag_translated(&mut app, end, next, 5, 0.02);
    let second = translated_positions(&app);
    assert!(app.world_mut().resource_mut::<GuiState>().undo_last());
    app.update();
    assert_eq!(translated_positions(&app), first);
    assert!(app.world_mut().resource_mut::<GuiState>().redo_last());
    app.update();
    assert_eq!(translated_positions(&app), second);
}

#[test]
fn radius_control_point_drag_preserves_both_shared_intersections() {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 14 (point A 0 0) (point P 2 0) (point B 2 0.2) (point Q 4 0.2) \
         (circle_center_point c A P) (circle_center_point d B Q) \
         (intersection X c d 1) (intersection Y d c 2) \
         (intersection_remaining R c d 1 builtin::I builtin::J) \
         (intersection_remaining S d c 2 builtin::I builtin::J))",
        )
        .expect("project"),
    );
    state.active_pane_mut().view.translation = Vec2::new(2.0, 0.0);
    state.active_pane_mut().view.scale = 0.01;
    let mut app = App::new();
    app.insert_resource(state);
    app.add_systems(Update, refresh_preview_snapshots);
    app.update();
    let before = radius_positions(&app);
    let start = Vec2::new(2.0, 0.0);
    let end = Vec2::new(2.3, -0.2);
    press(&mut app, start);
    assert!(matches!(
        app.world().resource::<GuiState>().pointer().dragging.as_ref().map(|gesture| &gesture.target),
        Some(crate::state::DragTarget::Point(label)) if label.as_str() == "P"
    ));
    let mut previous = before;
    for step in 1_u8..=30 {
        move_pointer(&mut app, start.lerp(end, f32::from(step) / 30.0));
        let current = radius_positions(&app);
        for (old, next) in previous.into_iter().zip(current) {
            assert!(
                (old.0 - next.0).hypot(old.1 - next.1) < 0.1,
                "{old:?} -> {next:?}",
            );
        }
        previous = current;
    }
    release(&mut app, end);
    let after = radius_positions(&app);
    assert!(app.world_mut().resource_mut::<GuiState>().undo_last());
    app.update();
    assert_eq!(radius_positions(&app), before);
    assert!(app.world_mut().resource_mut::<GuiState>().redo_last());
    app.update();
    assert_eq!(radius_positions(&app), after);
}

fn tangent_line(
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    name: &str,
) -> crate::geodesic_core::ProjectiveLine {
    let Some(GeometricObject::Line(line)) = snapshot.object(&Label::parse(name).expect("label"))
    else {
        panic!(
            "{name} tangent missing: {:?}",
            snapshot.undefined().collect::<Vec<_>>(),
        );
    };
    line
}

fn dual_line_distance(
    first: crate::geodesic_core::ProjectiveLine,
    second: crate::geodesic_core::ProjectiveLine,
) -> f64 {
    let [first_a, first_b, first_c] = first.coefficients();
    let [second_a, second_b, second_c] = second.coefficients();
    let first_norm = first_a.norm_sqr() + first_b.norm_sqr() + first_c.norm_sqr();
    let second_norm = second_a.norm_sqr() + second_b.norm_sqr() + second_c.norm_sqr();
    let minors = [
        first_a * second_b - first_b * second_a,
        first_a * second_c - first_c * second_a,
        first_b * second_c - first_c * second_b,
    ];
    (minors
        .iter()
        .map(crate::geodesic_core::ComplexCoordinate::norm_sqr)
        .sum::<f64>()
        / (first_norm * second_norm))
        .sqrt()
}

fn point_tangent_drag_app() -> App {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 19 \
             (point O 0 0) (point A 1 0) (point P 2 0) \
             (circle_center_point circle O A) \
             (tangent tangent_1 P circle 1) \
             (tangent tangent_2 P circle 2))",
        )
        .expect("point tangent project"),
    );
    state.set_right_pane_visible(true);
    state.active_pane_mut().view.scale = 0.01;
    let mut app = App::new();
    app.insert_resource(state);
    app.add_systems(Update, refresh_preview_snapshots);
    app
}

fn gui_created_point_tangent_drag_app() -> App {
    let mut state = GuiState::default();
    state.replace_project(
        crate::geodesic_io::load(
            "(geodesic 19 \
             (point O 0 0) (point A 1 0) (point P 2 0) \
             (circle_center_point circle O A))",
        )
        .expect("point tangent project"),
    );
    state.active_tool = crate::state::ActiveTool::Tangent;
    super::super::tools::apply_tool_click(&mut state, Vec2::new(2.0, 0.0), 0.01, false);
    super::super::tools::apply_tool_click(&mut state, Vec2::new(0.0, 1.0), 0.01, false);
    assert_eq!(
        state.tool_inputs.len(),
        0,
        "GUI tangent tool did not finish",
    );
    assert_eq!(
        state
            .project
            .construction
            .definitions()
            .filter(|(_, definition)| matches!(
                definition,
                crate::geodesic_core::ObjectDefinition::TangentFromPoint { .. }
            ))
            .count(),
        2,
    );
    state.active_tool = crate::state::ActiveTool::Move;
    state.active_pane_mut().view.scale = 0.01;
    let mut app = App::new();
    app.insert_resource(state);
    app.add_systems(Update, refresh_preview_snapshots);
    app
}

fn assert_point_tangent_drag_target(app: &App) {
    assert!(matches!(
        app.world()
            .resource::<GuiState>()
            .pointer()
            .dragging
            .as_ref()
            .map(|gesture| &gesture.target),
        Some(crate::state::DragTarget::Point(label)) if label.as_str() == "P"
    ));
}

fn snapshot_tangent_lines(app: &App) -> [crate::geodesic_core::ProjectiveLine; 2] {
    let state = app.world().resource::<GuiState>();
    ["tangent_1", "tangent_2"].map(|name| {
        tangent_line(
            state.preview_snapshot.as_ref().expect("initial snapshot"),
            name,
        )
    })
}

fn point_tangent_preview_revision(app: &App) -> u64 {
    let state = app.world().resource::<GuiState>();
    state
        .workspace
        .document(state.workspace.active_id())
        .expect("active document")
        .preview_revision
}

fn assert_point_tangent_frame(
    app: &mut App,
    world: Vec2,
    previous_lines: [crate::geodesic_core::ProjectiveLine; 2],
    previous_revision: u64,
) -> ([crate::geodesic_core::ProjectiveLine; 2], u64) {
    move_pointer(app, world);
    let state = app.world().resource::<GuiState>();
    let revision = state
        .workspace
        .document(state.workspace.active_id())
        .expect("active document")
        .preview_revision;
    assert_ne!(
        revision, previous_revision,
        "drag snapshot cache did not advance for a preview construction",
    );
    let snapshot = state.preview_snapshot.as_ref().expect("drag snapshot");
    let lines = ["tangent_1", "tangent_2"].map(|name| tangent_line(snapshot, name));
    let preview = state
        .pointer()
        .dragging
        .as_ref()
        .expect("drag gesture")
        .preview_construction
        .as_ref()
        .expect("preview construction");
    let preview_snapshot = preview.evaluate().expect("preview construction snapshot");
    assert_eq!(
        snapshot.object(&Label::parse("tangent_1").expect("label")),
        preview_snapshot.object(&Label::parse("tangent_1").expect("label")),
        "pane snapshot fell back from the preview construction",
    );
    assert!(
        dual_line_distance(lines[0], previous_lines[0])
            <= dual_line_distance(lines[0], previous_lines[1]) + 1e-10,
        "tangent_1 branch changed at {world:?}: same={} other={} current={:?} previous={:?}",
        dual_line_distance(lines[0], previous_lines[0]),
        dual_line_distance(lines[0], previous_lines[1]),
        lines[0],
        previous_lines,
    );
    assert!(
        dual_line_distance(lines[1], previous_lines[1])
            <= dual_line_distance(lines[1], previous_lines[0]) + 1e-10,
        "tangent_2 branch changed at {world:?}",
    );
    (lines, revision)
}

fn run_point_tangent_drag_path(app: &mut App) {
    let mut previous_lines = snapshot_tangent_lines(app);
    let mut previous_revision = point_tangent_preview_revision(app);
    for world in [
        Vec2::new(1.8, 0.0),
        Vec2::new(1.2, 0.0),
        Vec2::new(0.8, 0.0),
        Vec2::new(0.0, 0.0),
        Vec2::new(-0.8, 0.0),
        Vec2::new(-1.2, 0.0),
        Vec2::new(-1.8, 0.0),
        Vec2::new(1.2, 0.0),
    ] {
        let (lines, revision) =
            assert_point_tangent_frame(app, world, previous_lines, previous_revision);
        previous_lines = lines;
        previous_revision = revision;
    }
}

#[test]
fn point_tangent_drag_keeps_pane_snapshot_on_the_preview_branch_chain() {
    let mut app = point_tangent_drag_app();
    app.update();
    press(&mut app, Vec2::new(2.0, 0.0));
    assert_point_tangent_drag_target(&app);
    run_point_tangent_drag_path(&mut app);
    release(&mut app, Vec2::new(-1.8, 0.0));
    let state = app.world().resource::<GuiState>();
    let committed = state
        .project
        .construction
        .evaluate()
        .expect("committed snapshot");
    assert!(
        committed
            .object(&Label::parse("tangent_1").expect("label"))
            .is_some(),
    );
    assert!(
        committed
            .object(&Label::parse("tangent_2").expect("label"))
            .is_some(),
    );
}

#[test]
fn gui_created_point_tangents_follow_the_real_drag_preview_and_commit() {
    let mut app = gui_created_point_tangent_drag_app();
    app.update();
    let mut previous_lines = snapshot_tangent_lines(&app);
    let mut previous_revision = point_tangent_preview_revision(&app);
    press(&mut app, Vec2::new(2.0, 0.0));
    assert_point_tangent_drag_target(&app);

    for step in 1_u16..=72 {
        let angle = f32::from(step) * std::f32::consts::TAU / 72.0;
        let world = Vec2::new(2.0 * angle.cos(), 2.0 * angle.sin());
        let (lines, revision) =
            assert_point_tangent_frame(&mut app, world, previous_lines, previous_revision);
        previous_lines = lines;
        previous_revision = revision;
    }
    release(&mut app, Vec2::new(2.0, 0.0));

    let state = app.world().resource::<GuiState>();
    let snapshot = state
        .project
        .construction
        .evaluate()
        .expect("committed snapshot");
    for name in ["tangent_1", "tangent_2"] {
        assert!(
            snapshot
                .object(&Label::parse(name).expect("tangent label"))
                .is_some(),
            "{name} missing after GUI drag commit",
        );
    }
    assert!(
        state.pointer().dragging.is_none(),
        "release must finish the GUI drag",
    );
}
