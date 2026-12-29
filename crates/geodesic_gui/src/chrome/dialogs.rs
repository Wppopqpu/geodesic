use bevy_egui::egui;

use super::{glass, touch};
use crate::state::{ActiveTool, GuiState, UiPlatform};

const REGULAR_POLYGON_MIN_SIDES: u32 = 3;
const REGULAR_POLYGON_MAX_SIDES: u32 = 10_000;

pub(super) fn show_attribution_window(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    if state.about_dialog.is_none() {
        return;
    }
    let mut open = true;
    let mut close_requested = false;
    let id = egui::Id::new("about_window");
    let mut window = egui::Window::new(state.text("about-geodesic"))
        .id(id)
        .frame(super::glass_window_frame(context))
        .resizable(false);
    if platform.touch {
        // The title-bar close glyph stays text-sized in egui, so touch drops
        // it and gets a full-size Close button inside the window instead.
        window = window.constrain_to(touch::available_rect(context, platform));
    } else {
        window = window.open(&mut open);
    }
    glass::window_backdrop(context, id, window, |ui| {
        ui.heading(state.text("app-name"));
        ui.label(state.text("real-affine-canvas"));
        ui.separator();
        ui.small(state.text("asset-provenance"));
        if platform.touch && ui.button(state.text("close")).clicked() {
            close_requested = true;
        }
    });
    if !open || close_requested {
        state.about_dialog = None;
    }
}

pub(super) fn show_regular_polygon_dialog(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    let Some((first, second)) = regular_polygon_dialog_inputs(state) else {
        return;
    };
    let (mut submit, mut cancel) = (false, false);
    let id = egui::Id::new("regular_polygon_window");
    let mut window = egui::Window::new(state.text("regular-polygon"))
        .id(id)
        .frame(super::glass_window_frame(context))
        .collapsible(false)
        .resizable(false);
    if platform.touch {
        window = window.constrain_to(touch::available_rect(context, platform));
    }
    glass::window_backdrop(context, id, window, |ui| {
        (submit, cancel) = regular_polygon_dialog_controls(ui, state, platform);
    });
    if submit && state.project_is_editable() {
        if let Some(sides) = parse_regular_polygon_sides(&state.regular_polygon_sides_text) {
            state.regular_polygon_sides = sides;
            create_regular_polygon(state, &first, &second);
            state.tool_inputs.clear();
        } else {
            state.set_error(state.text_args(
                "error-prefix",
                &[(
                    "error",
                    format!(
                        "number of vertices must be between {REGULAR_POLYGON_MIN_SIDES} \
                             and {REGULAR_POLYGON_MAX_SIDES}",
                    ),
                )],
            ));
        }
    } else if cancel {
        state.tool_inputs.clear();
    }
}

fn regular_polygon_dialog_inputs(
    state: &GuiState,
) -> Option<(crate::geodesic_core::Label, crate::geodesic_core::Label)> {
    (state.active_tool == ActiveTool::RegularPolygon && state.tool_inputs.len() == 2)
        .then(|| (state.tool_inputs[0].clone(), state.tool_inputs[1].clone()))
}

fn regular_polygon_dialog_controls(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    platform: UiPlatform,
) -> (bool, bool) {
    let slider = ui.add(regular_polygon_slider(&mut state.regular_polygon_sides));
    if slider.changed() {
        state
            .regular_polygon_sides
            .to_string()
            .clone_into(&mut state.regular_polygon_sides_text);
    }
    let text_edit = ui.add(
        egui::TextEdit::singleline(&mut state.regular_polygon_sides_text)
            .id_salt("regular_polygon_sides")
            .desired_width(120.0),
    );
    if text_edit.changed()
        && let Some(sides) = parse_regular_polygon_sides(&state.regular_polygon_sides_text)
    {
        state.regular_polygon_sides = sides;
    }
    crate::soft_keyboard::focused_text_input(
        platform,
        &text_edit,
        &state.regular_polygon_sides_text,
    );
    let mut submit = false;
    let mut cancel = false;
    ui.horizontal(|ui| {
        submit = ui.button(state.text("create")).clicked();
        cancel = ui.button(state.text("cancel")).clicked();
    });
    (submit, cancel)
}

/// Uses logarithmic positioning so low vertex counts get useful drag precision
/// without removing access to large regular polygons.
fn regular_polygon_slider(sides: &mut u32) -> egui::Slider<'_> {
    egui::Slider::new(sides, REGULAR_POLYGON_MIN_SIDES..=REGULAR_POLYGON_MAX_SIDES)
        .logarithmic(true)
        .step_by(1.0)
        .text("Vertices")
}

/// Parses the dialog's decimal side count without accepting out-of-range values.
fn parse_regular_polygon_sides(input: &str) -> Option<u32> {
    input
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|sides| (REGULAR_POLYGON_MIN_SIDES..=REGULAR_POLYGON_MAX_SIDES).contains(sides))
}

/// Builds the requested polygon and reports the outcome in the message bar.
fn create_regular_polygon(
    state: &mut GuiState,
    first: &crate::geodesic_core::Label,
    second: &crate::geodesic_core::Label,
) {
    let Some(label) =
        crate::canvas::next_tool_label(&state.project.construction, ActiveTool::RegularPolygon)
    else {
        return;
    };
    let sides = state.regular_polygon_sides;
    match crate::canvas::add_regular_polygon(
        &mut state.project.construction,
        &label,
        first,
        second,
        sides,
    ) {
        Ok(vertices) => {
            state.select_only(label.clone());
            state.set_info(state.text_args(
                "created-regular-polygon",
                &[
                    ("label", label.to_string()),
                    ("count", vertices.len().to_string()),
                ],
            ));
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.text_args("error-prefix", &[("error", error)])),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_regular_polygon_sides, regular_polygon_dialog_inputs, regular_polygon_slider,
    };
    use crate::geodesic_core::Label;
    use crate::state::{ActiveTool, GuiState};
    use bevy_egui::egui;

    fn label(name: &str) -> Label {
        Label::parse(name).expect("label")
    }

    #[test]
    fn regular_polygon_dialog_requires_exactly_two_inputs_for_the_active_tool() {
        let mut state = GuiState {
            active_tool: ActiveTool::RegularPolygon,
            ..GuiState::default()
        };
        state.workspace.active_mut().tool_inputs = vec![label("A"), label("B")];
        assert_eq!(
            regular_polygon_dialog_inputs(&state),
            Some((label("A"), label("B"))),
        );

        state.tool_inputs.push(label("C"));
        assert_eq!(regular_polygon_dialog_inputs(&state), None);

        state.tool_inputs = vec![label("A"), label("B")];
        state.active_tool = ActiveTool::CircleThreePoints;
        assert_eq!(regular_polygon_dialog_inputs(&state), None);
    }

    #[test]
    fn regular_polygon_side_count_parser_enforces_decimal_range() {
        assert_eq!(parse_regular_polygon_sides("3"), Some(3));
        assert_eq!(parse_regular_polygon_sides("750"), Some(750));
        assert_eq!(parse_regular_polygon_sides(" 10000 "), Some(10_000));
        assert_eq!(parse_regular_polygon_sides("2"), None);
        assert_eq!(parse_regular_polygon_sides("10001"), None);
        assert_eq!(parse_regular_polygon_sides("4.0"), None);
        assert_eq!(parse_regular_polygon_sides(""), None);
    }

    fn run_slider_frame(
        context: &egui::Context,
        sides: &mut u32,
        events: Vec<egui::Event>,
    ) -> Option<egui::Rect> {
        let mut rect = None;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 100.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                rect = Some(ui.add(regular_polygon_slider(sides)).rect);
            },
        );
        output.textures_delta.clear();
        rect
    }

    #[test]
    fn logarithmic_slider_keeps_low_values_fine_grained() {
        let context = egui::Context::default();
        let mut sides = 3;
        let rect = run_slider_frame(&context, &mut sides, Vec::new()).expect("slider rect");
        let start = egui::pos2(rect.left() + 1.0, rect.center().y);
        let end = egui::pos2(rect.left() + 24.0, rect.center().y);

        run_slider_frame(
            &context,
            &mut sides,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_slider_frame(&context, &mut sides, vec![egui::Event::PointerMoved(end)]);

        assert!(sides >= 3);
        assert!(
            sides < 100,
            "a short low-end drag should not jump by hundreds: {sides}",
        );
    }

    #[test]
    fn logarithmic_slider_range_keeps_boundaries_and_large_values() {
        for sides in [3, 750, 10_000] {
            let context = egui::Context::default();
            let mut selected = sides;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 100.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.add(regular_polygon_slider(&mut selected));
                },
            );
            output.textures_delta.clear();
            assert_eq!(selected, sides);
        }
    }
}
