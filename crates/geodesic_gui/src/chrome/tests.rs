use super::style_panel::style_length_editor;
use super::toolbar::{shifted_toolbar_offset, toolbar_scroll_limit};
use crate::state::{ActiveTool, CanvasContextMenu, GuiState, PaneSlot, UiPlatform};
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
    let mut tools: Vec<_> = crate::tool::toolbar_stacks()
        .into_iter()
        .flatten()
        .collect();
    tools.sort_by_key(|tool| {
        ActiveTool::ALL
            .into_iter()
            .position(|candidate| candidate == *tool)
    });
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

const TEST_VIEWPORT: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(800.0, 600.0));

fn egui_frame(
    context: &egui::Context,
    events: Vec<egui::Event>,
    mut draw: impl FnMut(&egui::Context),
) {
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(TEST_VIEWPORT),
            events,
            ..Default::default()
        },
        |ui| draw(ui.ctx()),
    );
    output.textures_delta.clear();
}

fn click_events(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn draw_test_window(context: &egui::Context) {
    let id = egui::Id::new("layer_test_window");
    let window = egui::Window::new("Layer test")
        .id(id)
        .default_pos(egui::pos2(24.0, 24.0))
        .default_size([220.0, 140.0])
        .resizable(false);
    super::glass::window_backdrop(context, id, window, |ui| {
        ui.set_min_size(egui::vec2(220.0, 140.0));
        ui.label("window");
    });
}

fn draw_test_menu(context: &egui::Context) {
    let id = egui::Id::new("layer_test_menu");
    egui::Area::new(id)
        .order(super::glass::FLOATING_ORDER)
        .fixed_pos(egui::pos2(120.0, 72.0))
        .show(context, |ui| {
            ui.set_min_size(egui::vec2(180.0, 110.0));
            ui.label("menu");
        });
}

#[test]
fn windows_and_menus_share_a_reorderable_layer_and_raise_on_first_input() {
    let context = egui::Context::default();
    let overlap = egui::pos2(160.0, 110.0);

    // The first frame sizes the two areas; the second frame is their first
    // stable interactive frame.
    egui_frame(&context, vec![], |ctx| {
        draw_test_window(ctx);
        draw_test_menu(ctx);
    });
    egui_frame(&context, vec![], |ctx| {
        draw_test_window(ctx);
        draw_test_menu(ctx);
    });
    egui_frame(&context, vec![], |ctx| {
        draw_test_window(ctx);
        draw_test_menu(ctx);
    });
    let window_layer = egui::LayerId::new(
        super::glass::FLOATING_ORDER,
        egui::Id::new("layer_test_window"),
    );
    let menu_layer = egui::LayerId::new(
        super::glass::FLOATING_ORDER,
        egui::Id::new("layer_test_menu"),
    );
    assert_eq!(window_layer.order, menu_layer.order);

    // A newly opened menu is above the already visible window.
    assert_eq!(context.layer_id_at(overlap), Some(menu_layer));

    // Closing the menu outside its rectangle leaves the window interactive.
    egui_frame(&context, vec![], draw_test_window);
    egui_frame(
        &context,
        click_events(egui::pos2(60.0, 80.0), true),
        |ctx| {
            draw_test_window(ctx);
        },
    );
    egui_frame(
        &context,
        click_events(egui::pos2(60.0, 80.0), false),
        |ctx| {
            draw_test_window(ctx);
        },
    );
    assert_eq!(context.layer_id_at(overlap), Some(window_layer));

    // Reopening the menu raises it again, even though the window was drawn
    // earlier in the frame.
    egui_frame(&context, vec![], |ctx| {
        draw_test_window(ctx);
        draw_test_menu(ctx);
    });
    assert_eq!(context.layer_id_at(overlap), Some(menu_layer));
}

#[test]
fn floating_surfaces_cover_view_controls_without_canvas_click_through() {
    let context = egui::Context::default();
    let view_id = egui::Id::new(("canvas_view_controls", 0usize));
    let view_layer = egui::LayerId::new(super::glass::VIEW_CONTROLS_ORDER, view_id);
    let floating_id = egui::Id::new("covering_floating_surface");
    let floating_layer = egui::LayerId::new(super::glass::FLOATING_ORDER, floating_id);
    let view_rect = egui::Rect::from_min_size(egui::pos2(560.0, 470.0), egui::vec2(120.0, 32.0));

    let draw = |ctx: &egui::Context, floating: bool| {
        egui::Area::new(view_id)
            .order(super::glass::VIEW_CONTROLS_ORDER)
            .fixed_pos(view_rect.min)
            .show(ctx, |ui| {
                ui.set_min_size(view_rect.size());
                ui.label("zoom controls");
            });
        if floating {
            egui::Area::new(floating_id)
                .order(super::glass::FLOATING_ORDER)
                .fixed_pos(view_rect.min)
                .show(ctx, |ui| {
                    ui.set_min_size(view_rect.size());
                    ui.label("floating surface");
                });
        }
    };

    egui_frame(&context, vec![], |ctx| draw(ctx, false));
    egui_frame(&context, vec![], |ctx| draw(ctx, true));
    egui_frame(&context, vec![], |ctx| draw(ctx, true));
    assert_eq!(
        context.layer_id_at(view_rect.center()),
        Some(floating_layer),
    );

    egui_frame(&context, vec![], |ctx| draw(ctx, false));
    assert_eq!(context.layer_id_at(view_rect.center()), Some(view_layer));
}

#[test]
fn context_menu_closes_on_an_external_press_after_its_first_size_frame() {
    let context = egui::Context::default();
    let mut state = GuiState::default();
    let target = crate::geodesic_core::Label::parse("A").expect("label");
    state.pointer_mut().context_menu = Some(CanvasContextMenu {
        screen_position: bevy::math::Vec2::new(120.0, 100.0),
        alternatives: Vec::new(),
        target,
    });
    let platform = UiPlatform { touch: false };

    egui_frame(&context, vec![], |ctx| {
        super::context_menu::show_context_menu(ctx, &mut state, platform);
    });
    egui_frame(&context, vec![], |ctx| {
        super::context_menu::show_context_menu(ctx, &mut state, platform);
    });
    assert!(state.pointer().context_menu.is_some());

    egui_frame(
        &context,
        click_events(egui::pos2(700.0, 520.0), true),
        |ctx| super::context_menu::show_context_menu(ctx, &mut state, platform),
    );
    assert!(
        state.pointer().context_menu.is_none(),
        "a press outside the menu must close it in the same frame",
    );
}

#[test]
fn two_pane_view_controls_hit_the_pane_that_owns_the_pressed_button() {
    let context = egui::Context::default();
    let mut state = GuiState::default();
    state.set_right_pane_visible(true);
    let platform = UiPlatform { touch: false };

    egui_frame(&context, vec![], |ctx| {
        draw_two_pane_view_controls(ctx, &mut state, platform);
    });
    egui_frame(&context, vec![], |ctx| {
        draw_two_pane_view_controls(ctx, &mut state, platform);
    });
    let left = view_control_rect(&context, 0);
    let right = view_control_rect(&context, 1);
    let left_button = egui::pos2(left.left() + 12.0, left.center().y);
    let right_button = egui::pos2(right.left() + 12.0, right.center().y);

    egui_frame(&context, click_events(left_button, true), |ctx| {
        draw_two_pane_view_controls(ctx, &mut state, platform);
    });
    egui_frame(&context, click_events(left_button, false), |ctx| {
        draw_two_pane_view_controls(ctx, &mut state, platform);
    });
    assert_eq!(state.active_slot(), PaneSlot::Left);
    assert_eq!(state.view_request, Some(crate::state::ViewRequest::ZoomOut));

    state.view_request = None;
    egui_frame(&context, click_events(right_button, true), |ctx| {
        draw_two_pane_view_controls(ctx, &mut state, platform);
    });
    egui_frame(&context, click_events(right_button, false), |ctx| {
        draw_two_pane_view_controls(ctx, &mut state, platform);
    });
    assert_eq!(state.active_slot(), PaneSlot::Right);
    assert_eq!(state.view_request, Some(crate::state::ViewRequest::ZoomOut));
}

fn draw_two_pane_view_controls(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    let root = egui::Ui::new(
        context.clone(),
        "view-control-test".into(),
        egui::UiBuilder::new().max_rect(TEST_VIEWPORT),
    );
    let panes = [
        (
            PaneSlot::Left,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 600.0)),
        ),
        (
            PaneSlot::Right,
            egui::Rect::from_min_max(egui::pos2(400.0, 0.0), egui::pos2(800.0, 600.0)),
        ),
    ];
    for (slot, rect) in panes {
        super::view_controls::show_view_overlay(&root, state, platform, rect, slot);
    }
}

fn view_control_rect(context: &egui::Context, index: usize) -> egui::Rect {
    context
        .memory(|memory| memory.area_rect(egui::Id::new(("canvas_view_controls", index))))
        .expect("view controls")
}

#[test]
fn touch_first_press_on_a_view_control_is_not_lost() {
    let context = egui::Context::default();
    let mut state = GuiState::default();
    let platform = UiPlatform { touch: true };
    let canvas = TEST_VIEWPORT;
    let draw = |ctx: &egui::Context, state: &mut GuiState| {
        let root = egui::Ui::new(
            ctx.clone(),
            "touch-view-control-test".into(),
            egui::UiBuilder::new().max_rect(TEST_VIEWPORT),
        );
        super::view_controls::show_view_overlay(&root, state, platform, canvas, PaneSlot::Left);
    };

    egui_frame(&context, vec![], |ctx| draw(ctx, &mut state));
    egui_frame(&context, vec![], |ctx| draw(ctx, &mut state));
    let rect = context
        .memory(|memory| {
            memory.area_rect(egui::Id::new((
                "canvas_view_controls",
                PaneSlot::Left.index(),
            )))
        })
        .expect("touch controls");
    let point = egui::pos2(rect.left() + rect.width() / 6.0, rect.center().y);
    egui_frame(&context, click_events(point, true), |ctx| {
        draw(ctx, &mut state);
    });
    egui_frame(&context, click_events(point, false), |ctx| {
        draw(ctx, &mut state);
    });
    assert_eq!(state.view_request, Some(crate::state::ViewRequest::ZoomOut));
}

#[test]
fn modal_layer_blocks_floating_surface_behind_it() {
    let context = egui::Context::default();
    let modal_id = egui::Id::new("blocking_modal");
    let floating_id = egui::Id::new("behind_modal");
    let point = egui::pos2(240.0, 180.0);
    let draw = |ctx: &egui::Context| {
        egui::Area::new(floating_id)
            .order(super::glass::FLOATING_ORDER)
            .fixed_pos(egui::pos2(180.0, 120.0))
            .show(ctx, |ui| {
                ui.set_min_size(egui::vec2(180.0, 120.0));
                ui.label("floating");
            });
        egui::Modal::new(modal_id).show(ctx, |ui| {
            ui.set_min_size(egui::vec2(220.0, 140.0));
            ui.label("modal");
        });
    };

    egui_frame(&context, vec![], draw);
    egui_frame(&context, vec![], draw);
    assert_eq!(
        context.layer_id_at(point).map(|layer| layer.id),
        Some(modal_id),
        "modal must remain the top interactive layer",
    );
}
