use super::{
    algebra_formula_response, algebra_scroll_source, definition_latex, show_algebra_contents,
    show_algebra_list, show_algebra_panel,
};
use crate::geodesic_core::Label;
use crate::math::MathTypesetting;
use crate::state::{GuiState, TOUCH_TARGET, UiPlatform};
use bevy_egui::egui;

const LONG_FORMULA: &str = r"\mathrm{VeryLongAlgebraObjectNameVeryLongAlgebraObjectName}";

struct FormulaFrame {
    content_width: f32,
    viewport: egui::Rect,
    offset: f32,
    row: egui::Rect,
    clicked: bool,
}

fn formula_frame(
    context: &egui::Context,
    math: &MathTypesetting,
    formula: &str,
    platform: UiPlatform,
    events: Vec<egui::Event>,
) -> FormulaFrame {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(200.0, 120.0),
        )),
        events,
        ..Default::default()
    };
    let mut frame = None;
    let mut output = context.run_ui(input, |ui| {
        let scroll = egui::ScrollArea::vertical()
            .id_salt("test_algebra_scroll")
            .auto_shrink([false, false])
            .hscroll(true)
            .scroll_source(algebra_scroll_source(platform))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                algebra_formula_response(
                    ui,
                    math,
                    formula,
                    egui::Color32::WHITE,
                    egui::Sense::click(),
                    false,
                    platform,
                )
            });
        frame = Some(FormulaFrame {
            content_width: scroll.content_size.x,
            viewport: scroll.inner_rect,
            offset: scroll.state.offset.x,
            row: scroll.inner.rect,
            clicked: scroll.inner.clicked(),
        });
    });
    output.textures_delta.clear();
    frame.expect("formula frame")
}

#[test]
fn touch_formula_width_provides_scroll_range_for_typeset_and_fallback() {
    let math = MathTypesetting::load();
    let missing_font = MathTypesetting { font: None };
    let platform = UiPlatform { touch: true };
    assert!(math.font.is_some(), "embedded math font must load");
    let invalid = r"\notarealcommand{VeryLongAlgebraObjectNameVeryLongAlgebraObjectName}";
    assert!(
        crate::math::latex_size(
            math.font.as_ref().expect("font"),
            invalid,
            13,
            egui::Color32::WHITE,
        )
        .is_none(),
        "invalid formula must exercise the fallback",
    );

    for (typesetting, formula) in [
        (&math, LONG_FORMULA),
        (&math, invalid),
        (&missing_font, LONG_FORMULA),
    ] {
        let context = egui::Context::default();
        for _ in 0..3 {
            let frame = formula_frame(&context, typesetting, formula, platform, vec![]);
            assert!(
                frame.content_width > frame.viewport.width() + 30.0,
                "{formula}: content {} viewport {}",
                frame.content_width,
                frame.viewport.width(),
            );
            assert_eq!(frame.row.height(), TOUCH_TARGET);
        }
    }
    let context = egui::Context::default();
    let frame = formula_frame(&context, &math, "A", platform, vec![]);
    assert!(frame.content_width <= frame.viewport.width() + 1.0);
    assert_eq!(frame.row.height(), TOUCH_TARGET);
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn sidebar_toggle_position(platform: UiPlatform) -> egui::Pos2 {
    let margin = crate::state::SIDE_PANEL_MARGIN;
    if platform.touch {
        egui::pos2(margin + 2.0, margin + 2.0)
    } else {
        egui::pos2(
            margin + (platform.side_panel_rail_width() - 2.0 * margin) / 2.0,
            margin + platform.tab_strip_height() / 2.0,
        )
    }
}

fn sidebar_frame(
    context: &egui::Context,
    state: &mut GuiState,
    math: &MathTypesetting,
    platform: UiPlatform,
    screen_width: f32,
    events: Vec<egui::Event>,
) -> (f32, f32, bool) {
    let idle = events.is_empty();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(screen_width, 600.0),
        )),
        events,
        ..Default::default()
    };
    let mut was_collapsed = state.algebra_collapsed;
    let mut canvas_left = 0.0;
    let mut output = context.run_ui(input, |ui| {
        was_collapsed = state.algebra_collapsed;
        show_algebra_panel(ui, state, math, platform);
        canvas_left = ui.available_rect_before_wrap().left();
    });
    output.textures_delta.clear();
    let panel = egui::containers::panel::PanelState::load(
        context,
        egui::Id::new(if was_collapsed {
            "algebra_rail"
        } else {
            "algebra"
        }),
    )
    .expect("sidebar panel");
    if idle {
        assert!(
            (canvas_left - panel.outer_rect.right()).abs() < 1.0,
            "canvas={canvas_left}, panel={:?}, collapsed={was_collapsed}, touch={}",
            panel.outer_rect,
            platform.touch,
        );
    }
    if idle && !was_collapsed {
        assert!((state.algebra_width - panel.outer_rect.width()).abs() < 1.0);
    }
    (canvas_left, state.algebra_width, state.algebra_collapsed)
}

#[test]
fn sidebar_width_remains_stable_across_idle_frames() {
    for touch in [false, true] {
        for (screen_width, scale) in [(1000.0, 1.0), (320.0, 1.5)] {
            let context = egui::Context::default();
            context.set_pixels_per_point(scale);
            let mut state = GuiState::default();
            let math = MathTypesetting::load();
            let mut widths = Vec::new();
            for _ in 0..12 {
                widths.push(
                    sidebar_frame(
                        &context,
                        &mut state,
                        &math,
                        UiPlatform { touch },
                        screen_width,
                        vec![],
                    )
                    .0,
                );
            }
            assert!(
                (widths[11] - widths[2]).abs() < 1.0,
                "touch={touch} screen={screen_width} scale={scale}: widths={widths:?}",
            );
        }
    }
}

#[test]
fn sidebar_resize_and_collapse_preserve_width() {
    for touch in [false, true] {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let math = MathTypesetting::load();
        let platform = UiPlatform { touch };
        let mut run = |events| sidebar_frame(&context, &mut state, &math, platform, 1000.0, events);
        let initial = run(vec![]).0;
        run(vec![]);
        let start = egui::pos2(initial, 400.0);
        let resized = drag_pointer(&mut run, start, start + egui::vec2(80.0, 0.0), touch).0;
        assert!(
            resized > initial + 40.0,
            "touch={touch}: {initial} -> {resized}",
        );
        for _ in 0..8 {
            assert!((run(vec![]).0 - resized).abs() < 1.0);
        }
        let pos = sidebar_toggle_position(platform);
        run(vec![
            egui::Event::PointerMoved(pos),
            pointer_button(pos, true),
        ]);
        let (_, saved, collapsed) = run(vec![pointer_button(pos, false)]);
        assert!(collapsed);
        assert!((saved - resized).abs() < 1.0);
        run(vec![]);
        run(vec![
            egui::Event::PointerMoved(pos),
            pointer_button(pos, true),
        ]);
        assert!(!run(vec![pointer_button(pos, false)]).2);
        for _ in 0..8 {
            assert!((run(vec![]).0 - resized).abs() < 1.0);
        }
    }
}

#[test]
fn sidebar_toggle_uses_the_same_top_position_in_both_states() {
    for touch in [true, false] {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let math = MathTypesetting::load();
        let platform = UiPlatform { touch };
        let pos = sidebar_toggle_position(platform);
        let mut run = |events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(500.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                show_algebra_panel(ui, &mut state, &math, platform);
            });
            output.textures_delta.clear();
            state.algebra_collapsed
        };
        run(vec![]);
        run(vec![]);
        run(vec![
            egui::Event::PointerMoved(pos),
            pointer_button(pos, true),
        ]);
        assert!(
            run(vec![pointer_button(pos, false)]),
            "collapse touch={touch}",
        );
        run(vec![]);
        run(vec![
            egui::Event::PointerMoved(pos),
            pointer_button(pos, true),
        ]);
        assert!(
            !run(vec![pointer_button(pos, false)]),
            "expand touch={touch}",
        );
    }
}

fn drag_pointer<T>(
    run: &mut impl FnMut(Vec<egui::Event>) -> T,
    start: egui::Pos2,
    end: egui::Pos2,
    touch: bool,
) -> T {
    let mut press = vec![
        egui::Event::PointerMoved(start),
        pointer_button(start, true),
    ];
    if touch {
        press.insert(0, touch_event(start, egui::TouchPhase::Start));
    }
    run(press);
    let mut drag = vec![egui::Event::PointerMoved(end)];
    if touch {
        drag.insert(0, touch_event(end, egui::TouchPhase::Move));
    }
    run(drag);
    let mut release = vec![pointer_button(end, false)];
    if touch {
        release.insert(0, touch_event(end, egui::TouchPhase::End));
        release.push(egui::Event::PointerGone);
    }
    run(release)
}

fn divider_frame(
    context: &egui::Context,
    state: &mut GuiState,
    math: &MathTypesetting,
    platform: UiPlatform,
    height: f32,
    events: Vec<egui::Event>,
) -> Option<egui::Rect> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(300.0, height),
        )),
        events,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        if state.algebra_collapsed {
            show_algebra_panel(ui, state, math, platform);
        } else {
            show_algebra_contents(ui, state, math, platform);
        }
    });
    output.textures_delta.clear();
    egui::containers::panel::PanelState::load(context, egui::Id::new("lisp_section"))
        .map(|state| state.outer_rect)
}

#[test]
fn divider_drag_works_on_first_touch_and_with_mouse() {
    for touch in [true, false] {
        let context = egui::Context::default();
        let mut state = GuiState::default();
        let project = crate::geodesic_io::load("(geodesic 6 (point A 0 0))").expect("project");
        state.workspace.active_mut().replace_project(project);
        let math = MathTypesetting::load();
        let platform = UiPlatform { touch };
        let original_source = state.lisp_draft.source.clone();
        let mut run = |events| {
            divider_frame(&context, &mut state, &math, platform, 600.0, events)
                .expect("expanded editor panel")
        };
        let initial = run(vec![]);
        run(vec![]);
        let start = egui::pos2(150.0, initial.bottom() + if touch { 12.0 } else { 0.0 });
        let end = start + egui::vec2(0.0, 70.0);
        let resized = drag_pointer(&mut run, start, end, touch);
        assert!(
            resized.height() > initial.height() + 40.0,
            "touch={touch}: {initial:?} -> {resized:?}",
        );
        assert_eq!(state.lisp_draft.source, original_source);
        assert_eq!(state.selection(), [] as [Label; 0]);
    }
}

#[test]
fn divider_keeps_room_for_algebra_on_small_screens_and_disappears_when_collapsed() {
    let context = egui::Context::default();
    let mut state = GuiState::default();
    let math = MathTypesetting::load();
    let platform = UiPlatform { touch: true };
    let mut run = |events| {
        divider_frame(&context, &mut state, &math, platform, 250.0, events)
            .expect("expanded editor panel")
    };
    let initial = run(vec![]);
    run(vec![]);
    let start = egui::pos2(150.0, initial.bottom());
    let end = egui::pos2(150.0, 245.0);
    let resized = drag_pointer(&mut run, start, end, true);
    assert!(resized.bottom() <= 172.0, "{resized:?}");
    let maximum_height = resized.height();
    let start = egui::pos2(150.0, resized.bottom());
    let end = egui::pos2(150.0, 1.0);
    let resized = drag_pointer(&mut run, start, end, true);
    assert!(
        resized.height() >= 90.0 && resized.height() < maximum_height - 3.0,
        "{resized:?}",
    );

    let collapsed_context = egui::Context::default();
    let mut collapsed = GuiState {
        algebra_collapsed: true,
        ..GuiState::default()
    };
    assert!(
        divider_frame(
            &collapsed_context,
            &mut collapsed,
            &math,
            platform,
            220.0,
            vec![],
        )
        .is_none(),
        "collapsed panel must not create a divider",
    );
}

#[test]
fn divider_remains_draggable_at_220_points() {
    let small_context = egui::Context::default();
    let mut small = GuiState::default();
    let math = MathTypesetting::load();
    let platform = UiPlatform { touch: true };
    let mut small_run = |events| {
        divider_frame(&small_context, &mut small, &math, platform, 220.0, events)
            .expect("small editor panel")
    };
    let small_editor = small_run(vec![]);
    small_run(vec![]);
    let start = egui::pos2(150.0, small_editor.bottom());
    let maximum = drag_pointer(&mut small_run, start, egui::pos2(150.0, 215.0), true);
    assert!(maximum.bottom() <= 142.0, "{maximum:?}");
    let start = egui::pos2(150.0, maximum.bottom());
    let minimum = drag_pointer(&mut small_run, start, egui::pos2(150.0, 1.0), true);
    assert!(
        minimum.height() < maximum.height() - 3.0,
        "220-point divider did not move: {maximum:?} -> {minimum:?}",
    );
}

fn touch_event(pos: egui::Pos2, phase: egui::TouchPhase) -> egui::Event {
    egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    }
}

#[test]
fn touch_drag_scrolls_without_clicking_and_row_remains_clickable() {
    let context = egui::Context::default();
    let math = MathTypesetting::load();
    let platform = UiPlatform { touch: true };
    let run = |events| formula_frame(&context, &math, LONG_FORMULA, platform, events);
    for _ in 0..3 {
        run(vec![]);
    }
    let start = egui::pos2(150.0, 18.0);
    let end = egui::pos2(65.0, 18.0);
    run(vec![
        touch_event(start, egui::TouchPhase::Start),
        egui::Event::PointerMoved(start),
        pointer_button(start, true),
    ]);
    let dragged = run(vec![
        touch_event(end, egui::TouchPhase::Move),
        egui::Event::PointerMoved(end),
    ]);
    let released = run(vec![
        touch_event(end, egui::TouchPhase::End),
        pointer_button(end, false),
        egui::Event::PointerGone,
    ]);
    assert!(
        dragged.offset > 0.0 || released.offset > 0.0,
        "drag did not scroll",
    );
    assert!(
        !dragged.clicked && !released.clicked,
        "drag selected the row",
    );

    let click = egui::pos2(100.0, 18.0);
    run(vec![
        touch_event(click, egui::TouchPhase::Start),
        egui::Event::PointerMoved(click),
        pointer_button(click, true),
    ]);
    let clicked = run(vec![
        touch_event(click, egui::TouchPhase::End),
        pointer_button(click, false),
        egui::Event::PointerGone,
    ]);
    assert!(clicked.offset > 0.0, "click lost the scroll position");
    assert!(clicked.clicked, "row must remain clickable after scrolling");
}

fn list_frame(
    context: &egui::Context,
    state: &mut GuiState,
    math: &MathTypesetting,
    label: &Label,
    events: Vec<egui::Event>,
) -> (f32, bool) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(200.0, 120.0),
        )),
        events,
        ..Default::default()
    };
    let mut offset = None;
    let mut output = context.run_ui(input, |ui| {
        let id = ui.make_persistent_id(egui::IdSalt::new("algebra_scroll"));
        show_algebra_list(ui, state, math, UiPlatform { touch: true });
        offset = egui::scroll_area::State::load(ui.ctx(), id).map(|state| state.offset.x);
    });
    output.textures_delta.clear();
    (
        offset.expect("algebra scroll state"),
        state.is_selected(label),
    )
}

#[test]
fn touch_drag_then_tap_selects_the_scrolled_object() {
    let context = egui::Context::default();
    let math = MathTypesetting::load();
    let label = Label::parse("VeryLongAlgebraObjectNameVeryLongAlgebraObjectName").expect("label");
    let project = crate::geodesic_io::load(
        "(geodesic 6 (point VeryLongAlgebraObjectNameVeryLongAlgebraObjectName 0 0))",
    )
    .expect("project");
    let mut state = GuiState::default();
    state.workspace.active_mut().replace_project(project);
    let mut run = |events| list_frame(&context, &mut state, &math, &label, events);
    for _ in 0..3 {
        run(vec![]);
    }
    let start = egui::pos2(150.0, 18.0);
    let end = egui::pos2(65.0, 18.0);
    let (offset, selected) = drag_pointer(&mut run, start, end, true);
    assert!(offset > 0.0, "the algebra list did not scroll");
    assert!(!selected, "dragging must not select an object");
    let pos = egui::pos2(100.0, 18.0);
    run(vec![
        touch_event(pos, egui::TouchPhase::Start),
        egui::Event::PointerMoved(pos),
        pointer_button(pos, true),
    ]);
    let (offset, selected) = run(vec![
        touch_event(pos, egui::TouchPhase::End),
        pointer_button(pos, false),
        egui::Event::PointerGone,
    ]);
    assert!(offset > 0.0, "tap lost the scroll position");
    assert!(selected, "tap must select the scrolled object");
}

#[test]
fn desktop_formula_scrolls_with_horizontal_wheel_and_scrollbar() {
    let context = egui::Context::default();
    let math = MathTypesetting::load();
    let platform = UiPlatform { touch: false };
    let run = |events| formula_frame(&context, &math, LONG_FORMULA, platform, events);
    for _ in 0..3 {
        run(vec![]);
    }
    let frame = run(vec![
        egui::Event::PointerMoved(egui::pos2(80.0, 20.0)),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(-80.0, 0.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    assert!(frame.content_width > frame.viewport.width());
    assert!(frame.offset > 0.0, "horizontal wheel did not scroll");

    let bar = egui::pos2(frame.viewport.right() - 5.0, frame.viewport.bottom() - 3.0);
    run(vec![
        egui::Event::PointerMoved(bar),
        pointer_button(bar, true),
    ]);
    let released = run(vec![pointer_button(bar, false)]);
    assert!(
        released.offset > frame.offset,
        "scrollbar did not advance: {} -> {}",
        frame.offset,
        released.offset,
    );
}

#[test]
fn undefined_objects_keep_their_definition() {
    // A circle through three collinear points has no value.
    let project = crate::geodesic_io::load(
        "(geodesic 6 (point A 0 0) (point B 1 0) (point C 2 0) (circle_three_points k A B C))",
    )
    .expect("project");
    let snapshot = project.construction.evaluate().expect("snapshot");
    let label = Label::parse("k").expect("label");
    assert!(
        snapshot
            .undefined()
            .any(|(undefined, _)| undefined == &label),
        "expected k to be undefined",
    );
    let latex = definition_latex(&project, &label);
    assert!(latex.contains('k'), "{latex}");
    assert!(latex.contains("Circle"), "{latex}");
}
