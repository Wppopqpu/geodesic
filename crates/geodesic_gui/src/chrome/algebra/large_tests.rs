use std::fmt::Write;

use bevy_egui::egui;

use super::show_algebra_list;
use crate::geodesic_core::{GeoCommand, ProjectivePoint};
use crate::math::{MathTypesetting, TYPESET_MISSES};
use crate::state::{GuiState, UiPlatform};

fn large_project() -> GuiState {
    let mut source = String::from("(geodesic 9\n");
    source.push_str(
        "(point A 0 0)\n(point B 1 0)\n(point C 2 0)\n(circle_three_points broken A B C)\n",
    );
    for index in 0..2_100 {
        writeln!(source, "(point P{index} {index} 0)").expect("write point");
    }
    source.push_str(")\n");
    let project = crate::geodesic_io::load(&source).expect("large project");
    let mut state = GuiState::default();
    state.replace_project(project);
    state
}

fn frame(
    context: &egui::Context,
    state: &mut GuiState,
    math: &MathTypesetting,
    platform: UiPlatform,
    offset: Option<f32>,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(300.0, 200.0),
        )),
        events,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        let id = ui.make_persistent_id(egui::IdSalt::new("algebra_scroll"));
        if let Some(offset) = offset {
            let mut scroll = egui::scroll_area::State::load(ui.ctx(), id).unwrap_or_default();
            scroll.offset.y = offset;
            scroll.store(ui.ctx(), id);
        }
        show_algebra_list(ui, state, math, platform);
    });
    output.textures_delta.clear();
    output
}

fn button(position: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: position,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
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

fn tap_scrolled_row(
    context: &egui::Context,
    state: &mut GuiState,
    math: &MathTypesetting,
    platform: UiPlatform,
) {
    let pos = egui::pos2(40.0, 30.0);
    let mut press = vec![egui::Event::PointerMoved(pos), button(pos, true)];
    let mut release = vec![button(pos, false)];
    if platform.touch {
        press.insert(0, touch_event(pos, egui::TouchPhase::Start));
        release.insert(0, touch_event(pos, egui::TouchPhase::End));
        release.push(egui::Event::PointerGone);
    }
    frame(context, state, math, platform, None, press);
    frame(context, state, math, platform, None, release);
}

#[test]
fn large_list_skips_offscreen_typesetting_and_keeps_scrolled_rows_clickable() {
    for touch in [false, true] {
        exercise_large_list(UiPlatform { touch });
    }
}

fn assert_undefined_visible(
    context: &egui::Context,
    state: &mut GuiState,
    math: &MathTypesetting,
    platform: UiPlatform,
) {
    frame(context, state, math, platform, Some(200_000.0), vec![]);
    let output = frame(context, state, math, platform, None, vec![]);
    assert!(
        output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == "undefined" => shape
                .clip_rect
                .intersects(text.galley.rect.translate(text.pos.to_vec2())),
            _ => false,
        }),
        "undefined label must remain visible",
    );
}

fn exercise_large_list(platform: UiPlatform) {
    let context = egui::Context::default();
    let math = MathTypesetting::load();
    let mut state = large_project();
    assert!(
        state
            .project
            .construction
            .evaluate()
            .expect("snapshot")
            .undefined()
            .any(|(label, _)| label.as_str() == "broken"),
    );
    TYPESET_MISSES.with(|count| count.set(0));
    frame(&context, &mut state, &math, platform, None, vec![]);
    let initial = TYPESET_MISSES.with(std::cell::Cell::get);
    assert!(initial > 2_048, "fixture must exceed the shape cache");
    frame(&context, &mut state, &math, platform, None, vec![]);
    let hot_misses = TYPESET_MISSES.with(std::cell::Cell::get) - initial;
    assert!(hot_misses < 100, "offscreen typesets: {hot_misses}");
    frame(&context, &mut state, &math, platform, Some(5_000.0), vec![]);
    tap_scrolled_row(&context, &mut state, &math, platform);
    let selected = state.selection().first().expect("scrolled row").clone();
    assert_ne!(selected.as_str(), "P0");
    state
        .project
        .construction
        .apply(GeoCommand::MovePoint {
            label: selected.clone(),
            point: ProjectivePoint::real_affine(99.0, 99.0),
        })
        .expect("edit selected point");
    state.sync_lisp_draft();
    let before_edit = TYPESET_MISSES.with(std::cell::Cell::get);
    frame(&context, &mut state, &math, platform, None, vec![]);
    assert!(TYPESET_MISSES.with(std::cell::Cell::get) > before_edit);
    let latex = super::definition_latex(&state.project, &selected);
    assert!(latex.contains("99"), "edited formula: {latex}");
    assert_undefined_visible(&context, &mut state, &math, platform);
}
