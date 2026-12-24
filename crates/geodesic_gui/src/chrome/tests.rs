use super::style_panel::style_length_editor;
use super::toolbar::{TOOL_STACKS, shifted_toolbar_offset, toolbar_scroll_limit};
use crate::state::ActiveTool;
use bevy_egui::egui;

#[test]
fn split_export_base_tracks_active_pane_and_empty_project_center() {
    use crate::state::{GuiState, PaneSlot, PaneView};
    use bevy::math::{Rect, Vec2};

    let mut state = GuiState::default();
    state.project.canvas.axes = true;
    state.set_right_pane_visible(true);
    for (slot, x, scale) in [(PaneSlot::Left, 2.0, 0.1), (PaneSlot::Right, 9.0, 0.3)] {
        let pane = state.workspace.panes_mut().pane_mut(slot);
        pane.rect = Rect::from_corners(Vec2::ZERO, Vec2::new(200.0, 400.0));
        pane.view = PaneView {
            translation: Vec2::new(x, 0.0),
            scale,
        };
    }
    let left = super::current_pane_view(&state, None);
    state.activate_pane(PaneSlot::Right);
    let right = super::current_pane_view(&state, None);
    assert_eq!(left.center_x, 2.0);
    assert_eq!(right.center_x, 9.0);
    let left_svg = crate::document::export_svg(&state.project, &left).expect("left");
    let right_svg = crate::document::export_svg(&state.project, &right).expect("right");
    assert_ne!(left_svg, right_svg);
    let left_png = crate::document::export_png(&state.project, &left).expect("left");
    let right_png = crate::document::export_png(&state.project, &right).expect("right");
    assert!(
        left_png != right_png,
        "pane centers must change axis placement",
    );
    for (svg, png) in [(left_svg, left_png), (right_svg, right_png)] {
        let raster = crate::geodesic_svg::render_png_with_fonts(
            std::str::from_utf8(&svg).expect("SVG text"),
            2.0,
            &[crate::geodesic_presentation::TEX_GYRE_DEJAVU_MATH],
        )
        .expect("SVG raster");
        assert!(png == raster, "PNG must rasterize its pane's SVG");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(
            u32::from_be_bytes(png[16..20].try_into().expect("width")),
            2064,
        );
        assert_eq!(
            u32::from_be_bytes(png[20..24].try_into().expect("height")),
            2064,
        );
    }
}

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
