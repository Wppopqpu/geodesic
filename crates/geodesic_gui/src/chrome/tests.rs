use super::style_panel::style_length_editor;
use super::toolbar::{TOOL_STACKS, shifted_toolbar_offset, toolbar_scroll_limit};
use crate::state::ActiveTool;
use bevy_egui::egui;

#[test]
fn tool_stacks_cover_each_available_tool_once() {
    let mut tools: Vec<_> = TOOL_STACKS.into_iter().flatten().copied().collect();
    tools.sort_by_key(|tool| *tool as u8);
    assert_eq!(tools, ActiveTool::ALL);
}

#[test]
fn showing_the_length_editor_does_not_snap_a_default_style() {
    let context = egui::Context::default();
    let mut value = 2.1;
    let mut changed = false;
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        changed = style_length_editor(ui, "Line width", &mut value, 0.25..=5.0, 0.25, |_| 0.0);
    });
    output.textures_delta.clear();
    assert!(
        !changed,
        "merely showing the editor must not report a change",
    );
    assert!(
        (value - 2.1).abs() < f64::EPSILON,
        "value was snapped to {value}",
    );
}

#[test]
fn toolbar_scroll_stays_inside_the_overflow_range() {
    assert_eq!(toolbar_scroll_limit(200.0, 240.0), 0.0);
    let limit = toolbar_scroll_limit(640.0, 240.0);
    assert_eq!(limit, 400.0);
    assert_eq!(shifted_toolbar_offset(0.0, -180.0, limit), 0.0);
    assert_eq!(shifted_toolbar_offset(320.0, 180.0, limit), limit);
    assert_eq!(shifted_toolbar_offset(100.0, 180.0, limit), 280.0);
}
