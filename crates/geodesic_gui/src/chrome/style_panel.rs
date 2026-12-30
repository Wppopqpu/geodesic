use crate::geodesic_core::Label;
use crate::presentation::{egui_color, hex_color};
use crate::state::{GuiState, TOUCH_TARGET, UiPlatform};
use bevy_egui::egui;

use super::glass::GlassSurface;
use super::touch;

fn palette_swatch(ui: &mut egui::Ui, color: &str, platform: UiPlatform) -> egui::Response {
    let size = if platform.touch { TOUCH_TARGET } else { 18.0 };
    ui.add(
        egui::Button::new("")
            .fill(egui_color(color))
            .min_size(egui::vec2(size, size)),
    )
}

pub(super) fn style_length_editor(
    ui: &mut egui::Ui,
    caption: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    pixels: impl Fn(f64) -> f32,
) -> bool {
    ui.label(caption);
    let mut changed = false;
    ui.horizontal(|ui| {
        // No `step_by` here: the slider snaps its bound value to the step on
        // every frame, which would silently rewrite a default style just by
        // selecting an object. Coarse increments belong to the drag value.
        changed |= ui
            .add(egui::Slider::new(value, range.clone()).show_value(false))
            .changed();
        changed |= ui
            .add(
                egui::DragValue::new(value)
                    .range(range)
                    .speed(step)
                    .suffix(" bp"),
            )
            .changed();
    });
    ui.weak(format!("≈ {:.2} px", pixels(*value)));
    changed
}

/// The selected object and the style context shared by the panel sections.
struct StyleEditTarget {
    label: Label,
    category: crate::geodesic_document::StyleCategory,
    selection: Vec<Label>,
    multi: bool,
    /// Preset bound directly on the object, if any.
    bound_preset: Option<Label>,
    /// Preset whose values the controls edit in place.
    edited_preset: Option<Label>,
}

impl StyleEditTarget {
    fn new(state: &GuiState) -> Option<Self> {
        let label = state.selected.clone()?;
        let selection = state.selection();
        let multi = selection.len() > 1;
        let category =
            crate::geodesic_document::StyleCategory::for_label(&state.project.construction, &label)
                .unwrap_or(crate::geodesic_document::StyleCategory::Point);
        let bound_preset = match state.project.object_styles.get(&label) {
            Some(crate::geodesic_document::StyleBinding::Fallback(preset)) => Some(preset.clone()),
            Some(crate::geodesic_document::StyleBinding::Concrete(_)) | None => None,
        };
        let edited_preset = if multi {
            None
        } else {
            crate::geodesic_document::resolved_style_preset(&state.project, &label)
                .or_else(|| bound_preset.clone())
        };
        Some(Self {
            label,
            category,
            selection,
            multi,
            bound_preset,
            edited_preset,
        })
    }

    fn category_name(&self) -> &'static str {
        match self.category {
            crate::geodesic_document::StyleCategory::Point => "point",
            crate::geodesic_document::StyleCategory::Line => "line",
            crate::geodesic_document::StyleCategory::Conic => "conic",
            crate::geodesic_document::StyleCategory::Polygon => "polygon",
        }
    }
}

pub(super) fn show_style_panel(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    if state.style_collapsed {
        show_style_rail(ui, state, platform);
        return;
    }
    let min_width = if platform.touch { 220.0 } else { 160.0 };
    let frame = super::glass_card_frame(ui).outer_margin(super::card_margin());
    let panel = super::glass_panel(
        ui,
        GlassSurface::Sidebar,
        frame,
        egui::Panel::right("style_editor")
            .show_separator_line(false)
            .default_size(state.style_width)
            .min_size(min_width)
            .resizable(true),
        |ui| show_style_contents(ui, state, platform),
    );
    // The response covers the panel's outer card rect, margins included, so
    // the persisted width stays the width the canvas layout subtracts.
    super::sync_panel_width(&mut state.style_width, panel.response.rect.width());
}

/// Expanded Style panel: header, pinned actions, and the scrolling editor.
fn show_style_contents(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    ui.horizontal(|ui| {
        ui.heading(state.text("style"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("▶")
                .on_hover_text(state.text("collapse-style"))
                .clicked()
            {
                state.style_collapsed = true;
            }
        });
    });
    ui.separator();
    egui::Panel::bottom("style_actions")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 2)))
        .show(ui, |ui| {
            show_delete_action(ui, state, platform);
        });
    let content_height = ui.available_height();
    egui::ScrollArea::vertical()
        .id_salt("style_scroll")
        .auto_shrink([false, false])
        .hscroll(false)
        .max_height(content_height)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show(ui, |ui| show_style_editor(ui, state, platform));
}

/// One frame of the style editor, or the reason it is unavailable.
fn show_style_editor(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    if !state.project_is_editable() {
        show_draft_warning(ui, state);
    } else if let Some(target) = StyleEditTarget::new(state) {
        show_selection_header(ui, &target);
        show_visibility_toggle(ui, state, &target);
        show_preset_controls(ui, state, &target, platform);
        let mut style = crate::geodesic_document::effective_style(&state.project, &target.label);
        let changed = show_style_controls(ui, state, &mut style, target.category, platform);
        show_reset_button(ui, state, &target);
        show_caption_editor(ui, state, &target, platform);
        show_marks_section(ui, state, &target, platform);
        commit_style_changes(ui, state, &target, style, changed);
        finish_style_interaction(ui, state);
    } else {
        ui.label(state.text("select-object-to-edit-style"));
    }
}

/// Narrow rail left by a collapsed Style panel, with its expand affordance.
fn show_style_rail(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let frame = super::glass_card_frame(ui)
        .inner_margin(egui::Margin::ZERO)
        .outer_margin(super::card_margin());
    super::glass_panel(
        ui,
        GlassSurface::Sidebar,
        frame,
        egui::Panel::right("style_rail")
            .show_separator_line(false)
            .exact_size(platform.side_panel_rail_width())
            .resizable(false),
        |ui| {
            let size = egui::vec2(ui.available_width(), platform.tab_strip_height());
            if ui
                .add_sized(size, egui::Button::new("◀"))
                .on_hover_text(state.text("expand-style"))
                .clicked()
            {
                state.style_collapsed = false;
            }
        },
    );
}

/// Footer action which deletes the selected objects.
fn show_delete_action(ui: &mut egui::Ui, state: &mut GuiState, platform: UiPlatform) {
    let height = if platform.touch {
        TOUCH_TARGET
    } else {
        ui.spacing().interact_size.y
    };
    let button = egui::Button::new(state.text("delete-selected"))
        .min_size(egui::vec2(ui.available_width(), height));
    if ui
        .add_enabled(delete_action_enabled(state), button)
        .clicked()
    {
        crate::canvas::delete_selection(state);
    }
}

/// The delete action needs a selection to act on.
fn delete_action_enabled(state: &GuiState) -> bool {
    state.selected.is_some()
}

/// Explains why style edits are blocked and offers to discard the draft.
fn show_draft_warning(ui: &mut egui::Ui, state: &mut GuiState) {
    ui.colored_label(egui::Color32::RED, state.text("style-draft-warning"));
    if ui.button(state.text("discard-draft-changes")).clicked() {
        state.discard_lisp_draft();
    }
}

fn show_selection_header(ui: &mut egui::Ui, target: &StyleEditTarget) {
    ui.horizontal(|ui| {
        ui.label(target.label.to_string());
        if target.multi {
            ui.weak(format!("+ {} selected", target.selection.len() - 1));
        }
    });
}

fn show_visibility_toggle(ui: &mut egui::Ui, state: &mut GuiState, target: &StyleEditTarget) {
    let mut visible = state.project.is_visible(&target.label);
    if ui.checkbox(&mut visible, state.text("visible")).changed() {
        state.record_style_edit(false);
        state.project.set_visible(&target.label, visible);
        state.sync_lisp_draft();
    }
}

fn show_preset_controls(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    target: &StyleEditTarget,
    platform: UiPlatform,
) {
    ui.add_enabled_ui(!target.multi, |ui| {
        show_preset_picker(ui, state, target);
        show_edited_preset(ui, state, target);
        show_preset_name_editor(ui, state, target, platform);
    });
}

fn show_preset_picker(ui: &mut egui::Ui, state: &mut GuiState, target: &StyleEditTarget) {
    ui.horizontal(|ui| {
        ui.label(state.text("preset"));
        if let Some(chosen) = preset_choices(ui, state, target) {
            state.record_style_edit(false);
            apply_preset_choice(state, target, chosen);
        }
    });
}

/// What the preset picker selected.
enum PresetChoice {
    /// The object stops following a preset.
    Unbind,
    /// The object follows this preset.
    Bind(Label),
}

/// The preset picked from the combo box, if the user chose one.
fn preset_choices(
    ui: &mut egui::Ui,
    state: &GuiState,
    target: &StyleEditTarget,
) -> Option<PresetChoice> {
    let selected_text = target
        .bound_preset
        .as_ref()
        .map_or_else(|| state.text("none"), ToString::to_string);
    let mut chosen = None;
    egui::ComboBox::from_id_salt("style_preset_picker")
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(target.bound_preset.is_none(), state.text("none"))
                .clicked()
            {
                chosen = Some(PresetChoice::Unbind);
            }
            for preset in state.project.style_presets.keys() {
                if ui
                    .selectable_label(
                        target.bound_preset.as_ref() == Some(preset),
                        preset.to_string(),
                    )
                    .clicked()
                {
                    chosen = Some(PresetChoice::Bind(preset.clone()));
                }
            }
        });
    chosen
}

/// Binds or unbinds the picked preset.
fn apply_preset_choice(state: &mut GuiState, target: &StyleEditTarget, chosen: PresetChoice) {
    match chosen {
        PresetChoice::Bind(preset) => {
            state.project.object_styles.insert(
                target.label.clone(),
                crate::geodesic_document::StyleBinding::Fallback(preset),
            );
        }
        PresetChoice::Unbind => {
            state.project.object_styles.remove(&target.label);
        }
    }
    state.sync_lisp_draft();
}

fn show_edited_preset(ui: &mut egui::Ui, state: &mut GuiState, target: &StyleEditTarget) {
    let Some(preset) = &target.edited_preset else {
        return;
    };
    let origin = if target.bound_preset.is_some() {
        "this object"
    } else {
        "category default"
    };
    ui.weak(format!(
        "Editing preset {preset} ({origin}): every user changes together.",
    ));
    ui.horizontal(|ui| {
        if ui
            .button(format!(
                "{} {}",
                state.text("make-default"),
                target.category_name(),
            ))
            .clicked()
        {
            state.record_style_edit(false);
            state
                .project
                .category_presets
                .insert(target.category, preset.clone());
            state.sync_lisp_draft();
        }
        if ui.button(state.text("detach")).clicked() {
            let style = crate::geodesic_document::effective_style(&state.project, &target.label);
            state.record_style_edit(false);
            state.project.object_styles.insert(
                target.label.clone(),
                crate::geodesic_document::StyleBinding::Concrete(style),
            );
            state.sync_lisp_draft();
        }
    });
}

/// Lays out a control row, wrapping it on touch where the panel is narrow.
fn responsive_row(ui: &mut egui::Ui, platform: UiPlatform, contents: impl FnOnce(&mut egui::Ui)) {
    if platform.touch {
        ui.horizontal_wrapped(contents);
    } else {
        ui.horizontal(contents);
    }
}

fn show_preset_name_editor(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    target: &StyleEditTarget,
    platform: UiPlatform,
) {
    let draft_name = Label::parse(state.style_preset_name.trim()).ok();
    let preset_name_hint = state.text("preset-name");
    responsive_row(ui, platform, |ui| {
        let response = super::dimmed_hint_input(
            ui,
            egui::TextEdit::singleline(&mut state.style_preset_name)
                .min_size(touch::text_edit_min_size(platform))
                .desired_width(90.0)
                .hint_text(preset_name_hint),
        );
        crate::soft_keyboard::focused_text_input(platform, &response, &state.style_preset_name);
        if ui.button(state.text("create")).clicked()
            && let Some(name) = draft_name.clone()
        {
            create_preset(state, &target.label, name);
        }
        if ui.button(state.text("rename")).clicked()
            && let Some(preset) = &target.edited_preset
            && let Some(name) = draft_name
        {
            state.record_style_edit(false);
            if crate::geodesic_document::rename_style_preset(&mut state.project, preset, &name) {
                state.style_preset_name.clear();
                state.sync_lisp_draft();
            }
        }
        if ui
            .add_enabled(
                target.edited_preset.is_some(),
                egui::Button::new(state.text("delete")),
            )
            .clicked()
            && let Some(preset) = &target.edited_preset
        {
            state.record_style_edit(false);
            crate::geodesic_document::delete_style_preset(&mut state.project, preset);
            state.style_preset_name.clear();
            state.sync_lisp_draft();
        }
    });
}

fn create_preset(state: &mut GuiState, label: &Label, name: Label) {
    use crate::geodesic_document::{StyleBinding, effective_style};

    let style = effective_style(&state.project, label);
    state.record_style_edit(false);
    state
        .project
        .style_presets
        .insert(name.clone(), StyleBinding::Concrete(style));
    state
        .project
        .object_styles
        .insert(label.clone(), StyleBinding::Fallback(name));
    state.style_preset_name.clear();
    state.sync_lisp_draft();
}

/// Draws every style control and returns whether the style changed.
fn show_style_controls(
    ui: &mut egui::Ui,
    state: &GuiState,
    style: &mut crate::geodesic_document::ObjectStyle,
    category: crate::geodesic_document::StyleCategory,
    platform: UiPlatform,
) -> bool {
    let mut changed = show_color_controls(ui, style, platform);
    changed |= show_metric_controls(ui, state, style, category);
    changed |= show_shape_controls(ui, state, style, category);
    changed
}

fn show_color_controls(
    ui: &mut egui::Ui,
    style: &mut crate::geodesic_document::ObjectStyle,
    platform: UiPlatform,
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let mut color = egui_color(&style.color);
        if ui.color_edit_button_srgba(&mut color).changed() {
            style.color = hex_color(color);
            changed = true;
        }
        for palette in [
            crate::geodesic_document::flandre::PLUM,
            crate::geodesic_document::flandre::VIOLET,
            crate::geodesic_document::flandre::ORCHID,
            crate::geodesic_document::flandre::ROSE,
            crate::geodesic_document::flandre::INK,
            crate::geodesic_document::flandre::MATHROSE,
            crate::geodesic_document::flandre::EMPHASIS,
        ] {
            if palette_swatch(ui, palette, platform).clicked() {
                palette.clone_into(&mut style.color);
                changed = true;
            }
        }
    });
    changed
}

fn show_metric_controls(
    ui: &mut egui::Ui,
    state: &GuiState,
    style: &mut crate::geodesic_document::ObjectStyle,
    category: crate::geodesic_document::StyleCategory,
) -> bool {
    let mut changed = false;
    match category {
        crate::geodesic_document::StyleCategory::Point => {
            changed |= style_length_editor(
                ui,
                &state.text("diameter"),
                &mut style.point_diameter,
                1.5..=13.5,
                0.5,
                crate::canvas::point_radius_pixels_from_diameter,
            );
        }
        crate::geodesic_document::StyleCategory::Line
        | crate::geodesic_document::StyleCategory::Conic => {
            changed |= style_length_editor(
                ui,
                &state.text("line-width"),
                &mut style.line_width,
                0.25..=5.0,
                0.25,
                crate::canvas::line_width_pixels,
            );
        }
        crate::geodesic_document::StyleCategory::Polygon => {}
    }
    changed |= ui
        .add(egui::Slider::new(&mut style.opacity, 0.0..=1.0).text(state.text("opacity")))
        .changed();
    changed
}

fn show_shape_controls(
    ui: &mut egui::Ui,
    state: &GuiState,
    style: &mut crate::geodesic_document::ObjectStyle,
    category: crate::geodesic_document::StyleCategory,
) -> bool {
    match category {
        crate::geodesic_document::StyleCategory::Point => show_point_shape(ui, state, style),
        crate::geodesic_document::StyleCategory::Line
        | crate::geodesic_document::StyleCategory::Conic => show_line_pattern(ui, state, style),
        crate::geodesic_document::StyleCategory::Polygon => false,
    }
}

fn show_point_shape(
    ui: &mut egui::Ui,
    state: &GuiState,
    style: &mut crate::geodesic_document::ObjectStyle,
) -> bool {
    use crate::geodesic_document::PointShape;
    let previous = style.point_shape;
    egui::ComboBox::from_label(state.text("point-shape"))
        .selected_text(point_shape_name(state, style.point_shape))
        .show_ui(ui, |ui| {
            for (shape, name) in [
                (PointShape::Circle, state.text("circle")),
                (PointShape::Square, state.text("square")),
                (PointShape::Diamond, state.text("diamond")),
                (PointShape::Triangle, state.text("triangle")),
            ] {
                ui.selectable_value(&mut style.point_shape, shape, name);
            }
        });
    style.point_shape != previous
}

fn point_shape_name(state: &GuiState, shape: crate::geodesic_document::PointShape) -> String {
    use crate::geodesic_document::PointShape;
    match shape {
        PointShape::Circle => state.text("circle"),
        PointShape::Square => state.text("square"),
        PointShape::Diamond => state.text("diamond"),
        PointShape::Triangle => state.text("triangle"),
    }
}

fn show_line_pattern(
    ui: &mut egui::Ui,
    state: &GuiState,
    style: &mut crate::geodesic_document::ObjectStyle,
) -> bool {
    use crate::geodesic_document::LinePattern;
    let previous = style.line_pattern;
    egui::ComboBox::from_label(state.text("line-pattern"))
        .selected_text(line_pattern_name(state, style.line_pattern))
        .show_ui(ui, |ui| {
            for (pattern, name) in [
                (LinePattern::Solid, state.text("solid")),
                (LinePattern::Dashed, state.text("dashed")),
                (LinePattern::Dotted, state.text("dotted")),
            ] {
                ui.selectable_value(&mut style.line_pattern, pattern, name);
            }
        });
    style.line_pattern != previous
}

fn line_pattern_name(state: &GuiState, pattern: crate::geodesic_document::LinePattern) -> String {
    use crate::geodesic_document::LinePattern;
    match pattern {
        LinePattern::Solid => state.text("solid"),
        LinePattern::Dashed => state.text("dashed"),
        LinePattern::Dotted => state.text("dotted"),
    }
}

fn show_reset_button(ui: &mut egui::Ui, state: &mut GuiState, target: &StyleEditTarget) {
    if !ui
        .add_enabled(
            target.edited_preset.is_some()
                || state.project.object_styles.contains_key(&target.label),
            egui::Button::new(state.text("reset-to-default")),
        )
        .clicked()
    {
        return;
    }
    state.record_style_edit(false);
    if target.multi {
        for selection in &target.selection {
            state.project.object_styles.remove(selection);
        }
    } else if let Some(preset) = &target.edited_preset {
        state.project.style_presets.insert(
            preset.clone(),
            crate::geodesic_document::StyleBinding::Concrete(
                crate::geodesic_document::ObjectStyle::default_for(target.category),
            ),
        );
    } else {
        state.project.object_styles.remove(&target.label);
    }
    state.sync_lisp_draft();
}

fn show_caption_editor(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    target: &StyleEditTarget,
    platform: UiPlatform,
) {
    if target.multi {
        return;
    }
    ui.separator();
    ui.label(state.text("caption-latex"));
    let mut caption = state
        .project
        .captions
        .get(&target.label)
        .cloned()
        .unwrap_or_default();
    let response = super::dimmed_hint_input(
        ui,
        egui::TextEdit::singleline(&mut caption)
            .min_size(touch::text_edit_min_size(platform))
            .hint_text(state.text("caption-latex-placeholder"))
            .desired_width(f32::INFINITY),
    );
    crate::soft_keyboard::focused_text_input(platform, &response, &caption);
    if response.changed() {
        state.record_style_edit(true);
        if caption.trim().is_empty() {
            state.project.captions.remove(&target.label);
        } else {
            state.project.captions.insert(target.label.clone(), caption);
        }
        state.sync_lisp_draft();
    }
}

const fn mark_kind_name(kind: crate::geodesic_document::MarkKind) -> &'static str {
    match kind {
        crate::geodesic_document::MarkKind::Ordinary => "ordinary",
        crate::geodesic_document::MarkKind::Trivial => "trivial",
        crate::geodesic_document::MarkKind::Ignored => "ignored",
    }
}

/// Lists marks involving the selected object and edits explicit ones.
fn show_marks_section(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    target: &StyleEditTarget,
    platform: UiPlatform,
) {
    ui.separator();
    ui.label(state.text("marks"));
    let rows = crate::geodesic_document::mark_rows(&state.project, &target.label);
    if rows.is_empty() {
        ui.weak(state.text("no-marks"));
        return;
    }
    let (_, pending) = show_marks_rows(ui, &target.label, &rows, platform);
    if let Some(command) = pending {
        match state.edit_mark(command) {
            Ok(()) => state.set_info(state.text("updated-marks")),
            Err(error) => {
                state.set_error(state.text_args("error-prefix", &[("error", error.to_string())]));
            }
        }
    }
}

/// Scrolls mark rows horizontally without affecting the editor's outer
/// vertical scroll area.
fn show_marks_rows(
    ui: &mut egui::Ui,
    target: &Label,
    rows: &[crate::geodesic_document::MarkRow],
    platform: UiPlatform,
) -> (
    egui::scroll_area::ScrollAreaOutput<()>,
    Option<crate::geodesic_document::MarkCommand>,
) {
    let mut pending = None;
    let scroll = egui::ScrollArea::horizontal()
        .id_salt("style_marks_scroll")
        .auto_shrink([false, false])
        .vscroll(false)
        .max_width(ui.available_width())
        .show(ui, |ui| {
            for row in rows {
                if let Some(command) = show_mark_row(ui, target, row, platform) {
                    pending = Some(command);
                }
            }
        });
    (scroll, pending)
}

/// One mark row: the relation and its origin controls.
fn show_mark_row(
    ui: &mut egui::Ui,
    target: &Label,
    row: &crate::geodesic_document::MarkRow,
    platform: UiPlatform,
) -> Option<crate::geodesic_document::MarkCommand> {
    let mut command = None;
    ui.horizontal(|ui| {
        ui.label(mark_relation_text(&row.relation, target));
        command = match row.origin {
            crate::geodesic_document::MarkOrigin::Automatic => {
                ui.weak("construction");
                None
            }
            crate::geodesic_document::MarkOrigin::Explicit(kind) => {
                show_explicit_mark_controls(ui, row, kind, platform)
            }
        };
    });
    command
}

fn mark_relation_text(relation: &crate::geodesic_document::MarkRelation, target: &Label) -> String {
    match relation {
        crate::geodesic_document::MarkRelation::Incidence(key) => {
            if &key.track == target {
                key.point.to_string()
            } else {
                key.track.to_string()
            }
        }
        crate::geodesic_document::MarkRelation::Tangency { tangent, conic } => {
            if tangent == target {
                format!("tangent to {conic}")
            } else {
                format!("tangent {tangent}")
            }
        }
    }
}

/// Kind picker and remove button for a user-authored mark.
fn show_explicit_mark_controls(
    ui: &mut egui::Ui,
    row: &crate::geodesic_document::MarkRow,
    kind: crate::geodesic_document::MarkKind,
    platform: UiPlatform,
) -> Option<crate::geodesic_document::MarkCommand> {
    use crate::geodesic_document::MarkKind;
    let mut chosen = kind;
    let combo_id = match &row.relation {
        crate::geodesic_document::MarkRelation::Incidence(key) => {
            ("mark_kind_incidence", &key.track, &key.point)
        }
        crate::geodesic_document::MarkRelation::Tangency { tangent, conic } => {
            ("mark_kind_tangency", tangent, conic)
        }
    };
    egui::ComboBox::from_id_salt(combo_id)
        .selected_text(mark_kind_name(chosen))
        .show_ui(ui, |ui| {
            for candidate in [MarkKind::Ordinary, MarkKind::Trivial, MarkKind::Ignored] {
                ui.selectable_value(&mut chosen, candidate, mark_kind_name(candidate));
            }
        });
    let mut pending = (chosen != kind).then(|| mark_kind_command(&row.relation, chosen));
    // `small_button` skips egui's interact size, so touch uses a full button.
    let remove = if platform.touch {
        ui.button("Remove")
    } else {
        ui.small_button("Remove")
    };
    if remove.clicked() {
        pending = Some(remove_mark_command(&row.relation));
    }
    pending
}

fn mark_kind_command(
    relation: &crate::geodesic_document::MarkRelation,
    kind: crate::geodesic_document::MarkKind,
) -> crate::geodesic_document::MarkCommand {
    match relation {
        crate::geodesic_document::MarkRelation::Incidence(key) => {
            crate::geodesic_document::MarkCommand::SetKind {
                track: key.track.clone(),
                point: key.point.clone(),
                kind,
            }
        }
        crate::geodesic_document::MarkRelation::Tangency { tangent, conic } => {
            crate::geodesic_document::MarkCommand::SetTangencyKind {
                tangent: tangent.clone(),
                conic: conic.clone(),
                kind,
            }
        }
    }
}

fn remove_mark_command(
    relation: &crate::geodesic_document::MarkRelation,
) -> crate::geodesic_document::MarkCommand {
    match relation {
        crate::geodesic_document::MarkRelation::Incidence(key) => {
            crate::geodesic_document::MarkCommand::Remove {
                track: key.track.clone(),
                point: key.point.clone(),
            }
        }
        crate::geodesic_document::MarkRelation::Tangency { tangent, conic } => {
            crate::geodesic_document::MarkCommand::RemoveTangency {
                tangent: tangent.clone(),
                conic: conic.clone(),
            }
        }
    }
}

fn commit_style_changes(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    target: &StyleEditTarget,
    style: crate::geodesic_document::ObjectStyle,
    changed: bool,
) {
    if !changed {
        return;
    }
    let coalesce = ui.input(|input| input.pointer.any_down())
        || ui.memory(|memory| memory.focused().is_some());
    state.record_style_edit(coalesce);
    if target.multi {
        for selection in &target.selection {
            state.project.object_styles.insert(
                selection.clone(),
                crate::geodesic_document::StyleBinding::Concrete(style.clone()),
            );
        }
    } else if let Some(preset) = &target.edited_preset {
        state.project.style_presets.insert(
            preset.clone(),
            crate::geodesic_document::StyleBinding::Concrete(style),
        );
    } else {
        state.project.object_styles.insert(
            target.label.clone(),
            crate::geodesic_document::StyleBinding::Concrete(style),
        );
    }
    state.sync_lisp_draft();
}

fn finish_style_interaction(ui: &egui::Ui, state: &mut GuiState) {
    let interacting = ui.input(|input| input.pointer.any_down())
        || ui.memory(|memory| memory.focused().is_some());
    if !interacting {
        state.finish_style_edit();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        create_preset, delete_action_enabled, mark_kind_command, mark_relation_text,
        remove_mark_command, show_marks_rows,
    };
    use crate::geodesic_core::Label;
    use crate::geodesic_document::{MarkCommand, MarkKind, MarkOrigin, MarkRelation, MarkRow};
    use crate::state::{GuiState, UiPlatform};
    use bevy_egui::egui;

    #[test]
    fn creating_a_preset_binds_the_object_and_undoes_as_one_edit() {
        use crate::geodesic_document::{ObjectStyle, StyleBinding, effective_style};

        let mut state = GuiState::default();
        let object = label("A");
        let preset = label("new_preset");
        let style = ObjectStyle {
            opacity: 0.5,
            ..ObjectStyle::default()
        };
        state
            .project
            .object_styles
            .insert(object.clone(), StyleBinding::Concrete(style.clone()));
        let before = effective_style(&state.project, &object);
        create_preset(&mut state, &object, preset.clone());
        assert_eq!(
            state.project.object_styles.get(&object),
            Some(&StyleBinding::Fallback(preset.clone())),
        );
        assert_eq!(effective_style(&state.project, &object), before);
        assert!(state.undo_last());
        assert!(!state.project.style_presets.contains_key(&preset));
        assert_eq!(
            state.project.object_styles.get(&object),
            Some(&StyleBinding::Concrete(style)),
        );
        assert!(state.redo_last());
        assert_eq!(
            state.project.object_styles.get(&object),
            Some(&StyleBinding::Fallback(preset)),
        );
        assert_eq!(effective_style(&state.project, &object), before);
    }

    #[test]
    fn delete_action_follows_the_selection() {
        let mut state = GuiState::default();
        assert!(!delete_action_enabled(&state), "nothing is selected");
        state.select_only(Label::parse("A").expect("label"));
        assert!(delete_action_enabled(&state));
        state.clear_selection();
        assert!(!delete_action_enabled(&state));
    }

    #[test]
    fn tangency_rows_use_tangency_commands() {
        let relation = MarkRelation::tangency(label("tangent"), label("circle"));
        assert_eq!(
            mark_relation_text(&relation, &label("tangent")),
            "tangent to circle",
        );
        assert_eq!(
            mark_relation_text(&relation, &label("circle")),
            "tangent tangent",
        );
        assert_eq!(
            mark_kind_command(&relation, MarkKind::Ignored),
            MarkCommand::SetTangencyKind {
                tangent: label("tangent"),
                conic: label("circle"),
                kind: MarkKind::Ignored,
            },
        );
        assert_eq!(
            remove_mark_command(&relation),
            MarkCommand::RemoveTangency {
                tangent: label("tangent"),
                conic: label("circle"),
            },
        );
    }

    #[test]
    fn incidence_rows_show_the_counterpart_label() {
        let relation = MarkRelation::incidence(label("line"), label("point"));
        assert_eq!(mark_relation_text(&relation, &label("line")), "point");
        assert_eq!(mark_relation_text(&relation, &label("point")), "line");
    }

    #[test]
    fn tangency_mark_edits_join_history() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 6 (point O 0 0) (point A 1 0) (circle_center_point circle O A) (line tangent 0 1 -1))",
            )
            .expect("project"),
        );
        let tangent = label("tangent");
        let conic = label("circle");
        state
            .edit_mark(MarkCommand::AddTangency {
                tangent: tangent.clone(),
                conic: conic.clone(),
                kind: MarkKind::Trivial,
            })
            .expect("add tangency");
        state
            .edit_mark(MarkCommand::SetTangencyKind {
                tangent: tangent.clone(),
                conic: conic.clone(),
                kind: MarkKind::Ignored,
            })
            .expect("set tangency kind");
        state
            .edit_mark(MarkCommand::RemoveTangency { tangent, conic })
            .expect("remove tangency");
        assert!(state.project.marks.is_empty());
        assert!(state.undo_last());
        assert_eq!(
            state.project.marks.values().next(),
            Some(&MarkKind::Ignored),
        );
        assert!(state.undo_last());
        assert_eq!(
            state.project.marks.values().next(),
            Some(&MarkKind::Trivial),
        );
        assert!(state.undo_last());
        assert!(state.project.marks.is_empty());
    }

    #[test]
    fn marks_rows_keep_a_horizontal_scroll_range_in_a_narrow_panel() {
        let context = egui::Context::default();
        let target = label("VeryLongTangentLabelVeryLongTangentLabel");
        let rows = [MarkRow {
            relation: MarkRelation::tangency(
                target.clone(),
                label("VeryLongConicLabelVeryLongConicLabel"),
            ),
            origin: MarkOrigin::Automatic,
        }];
        let mut content_width = 0.0;
        let mut viewport_width = 0.0;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(140.0, 120.0),
                )),
                ..Default::default()
            },
            |ui| {
                let (scroll, pending) =
                    show_marks_rows(ui, &target, &rows, UiPlatform { touch: false });
                assert!(pending.is_none(), "automatic marks must remain read-only");
                content_width = scroll.content_size.x;
                viewport_width = scroll.inner_rect.width();
            },
        );
        output.textures_delta.clear();
        assert!(
            content_width > viewport_width + 1.0,
            "marks content must overflow horizontally: content={content_width}, viewport={viewport_width}",
        );
    }

    fn label(value: &str) -> Label {
        Label::parse(value).expect("label")
    }
}
