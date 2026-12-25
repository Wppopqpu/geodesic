use std::fmt::Write;

use geodesic_core::Label;
use geodesic_document::{
    CanvasSettings, MarkKind, MarkRelation, Project, ProjectError, Script, StyleBinding,
};

use super::style::{parse_style, parse_style_category, style_category_name, write_style_binding};
use super::values::{parse_label, string, symbol, unknown_form};

pub(super) fn write_scripts(output: &mut String, project: &Project) {
    for script in &project.scripts {
        let _ = write!(
            output,
            r#" (script "{}" "{}")"#,
            escape(&script.event),
            escape(&script.source),
        );
    }
}

pub(super) fn write_styles(output: &mut String, project: &Project) {
    for (label, binding) in &project.object_styles {
        write_style_binding(output, "style", label, binding);
    }
    for (label, binding) in &project.style_presets {
        write_style_binding(output, "style_preset", label, binding);
    }
    for (category, preset) in &project.category_presets {
        let _ = write!(
            output,
            " (style_category {} {preset})",
            style_category_name(*category),
        );
    }
}

/// Writes captions, marks, hidden labels and canvas settings.
pub(super) fn write_annotations(output: &mut String, project: &Project) {
    for (label, caption) in &project.captions {
        let _ = write!(output, r#" (caption {label} "{}")"#, escape(caption));
    }
    write_marks(output, project);
    write_hidden_labels(output, project);
    write_canvas_settings(output, project);
}

fn write_marks(output: &mut String, project: &Project) {
    let exists = |label: &Label| project.construction.contains_label(label);
    for (relation, kind) in &project.marks {
        match relation {
            MarkRelation::Incidence(key) => {
                if !exists(&key.track) || !exists(&key.point) {
                    continue;
                }
                let _ = write!(
                    output,
                    " (mark {} {}{})",
                    key.track,
                    key.point,
                    mark_kind(*kind),
                );
            }
            MarkRelation::Tangency { tangent, conic } => {
                if !exists(tangent) || !exists(conic) {
                    continue;
                }
                let _ = write!(
                    output,
                    " (mark_tangency {} {}{})",
                    tangent,
                    conic,
                    mark_kind(*kind),
                );
            }
        }
    }
}

fn write_hidden_labels(output: &mut String, project: &Project) {
    let exists = |label: &Label| project.construction.contains_label(label);
    for label in &project.hidden {
        if !exists(label) {
            continue;
        }
        let _ = write!(output, " (hide {label})");
    }
}

fn write_canvas_settings(output: &mut String, project: &Project) {
    if project.canvas != CanvasSettings::default() {
        let state = |shown: bool| if shown { "on" } else { "off" };
        let _ = write!(
            output,
            " (canvas grid {} axes {})",
            state(project.canvas.grid),
            state(project.canvas.axes),
        );
    }
}

fn escape(value: &str) -> String {
    value.replace('\\', r"\\").replace('"', r#"\""#)
}

fn mark_kind(kind: MarkKind) -> &'static str {
    match kind {
        MarkKind::Ordinary => "",
        MarkKind::Trivial => " trivial",
        MarkKind::Ignored => " ignored",
    }
}

/// Loads the forms that mutate project metadata rather than the construction.
pub(super) fn load_project_form(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    match name {
        "script" => load_script(project, form),
        "style" | "style_preset" | "style_use" | "style_preset_use" => {
            load_style_binding(project, name, form)
        }
        "style_category" => load_style_category(project, form),
        "caption" => load_caption(project, form),
        "mark" => load_mark(project, form),
        "mark_tangency" => load_tangency_mark(project, form),
        "hide" => load_hidden(project, form),
        "canvas" => load_canvas(project, form),
        other => Err(unknown_form(other)),
    }
}

fn load_script(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 3 {
        return Err(unknown_form("script"));
    }
    project.scripts.push(Script {
        event: string(&form[1])?.to_owned(),
        source: string(&form[2])?.to_owned(),
    });
    Ok(())
}

fn load_style_binding(
    project: &mut Project,
    name: &str,
    form: &[lexpr::Value],
) -> Result<(), ProjectError> {
    match name {
        "style" if matches!(form.len(), 5..=8) => {
            project.object_styles.insert(
                parse_label(form, 1)?,
                StyleBinding::Concrete(parse_style(form)?),
            );
        }
        "style_preset" if matches!(form.len(), 5..=8) => {
            project.style_presets.insert(
                parse_label(form, 1)?,
                StyleBinding::Concrete(parse_style(form)?),
            );
        }
        "style_use" if form.len() == 3 => {
            project.object_styles.insert(
                parse_label(form, 1)?,
                StyleBinding::Fallback(parse_label(form, 2)?),
            );
        }
        "style_preset_use" if form.len() == 3 => {
            project.style_presets.insert(
                parse_label(form, 1)?,
                StyleBinding::Fallback(parse_label(form, 2)?),
            );
        }
        _ => return Err(unknown_form(name)),
    }
    Ok(())
}

fn load_style_category(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 3 {
        return Err(unknown_form("style_category"));
    }
    let category = parse_style_category(symbol(&form[1])?)?;
    project
        .category_presets
        .insert(category, parse_label(form, 2)?);
    Ok(())
}

fn load_caption(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 3 {
        return Err(unknown_form("caption"));
    }
    project
        .captions
        .insert(parse_label(form, 1)?, string(&form[2])?.to_owned());
    Ok(())
}

fn load_mark(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if !matches!(form.len(), 3..=4) {
        return Err(unknown_form("mark"));
    }
    let kind = if form.len() == 4 {
        parse_mark_kind(symbol(&form[3])?)?
    } else {
        MarkKind::Ordinary
    };
    let relation = MarkRelation::incidence(parse_label(form, 1)?, parse_label(form, 2)?);
    if project.marks.insert(relation, kind).is_some() {
        return Err(ProjectError::Invalid("duplicate mark".into()));
    }
    Ok(())
}

fn load_tangency_mark(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if !matches!(form.len(), 3..=4) {
        return Err(unknown_form("mark_tangency"));
    }
    let kind = if form.len() == 4 {
        parse_mark_kind(symbol(&form[3])?)?
    } else {
        MarkKind::Ordinary
    };
    let relation = MarkRelation::tangency(parse_label(form, 1)?, parse_label(form, 2)?);
    if project.marks.insert(relation, kind).is_some() {
        return Err(ProjectError::Invalid("duplicate tangency mark".into()));
    }
    Ok(())
}

fn parse_mark_kind(name: &str) -> Result<MarkKind, ProjectError> {
    match name {
        "trivial" => Ok(MarkKind::Trivial),
        "ignored" => Ok(MarkKind::Ignored),
        other => Err(ProjectError::Invalid(format!(
            "unknown mark kind `{other}`",
        ))),
    }
}

fn load_hidden(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() != 2 {
        return Err(unknown_form("hide"));
    }
    project.hidden.insert(parse_label(form, 1)?);
    Ok(())
}

fn load_canvas(project: &mut Project, form: &[lexpr::Value]) -> Result<(), ProjectError> {
    if form.len() % 2 != 1 {
        return Err(unknown_form("canvas"));
    }
    for pair in form[1..].chunks(2) {
        let shown = parse_canvas_state(symbol(&pair[1])?)?;
        match symbol(&pair[0])? {
            "grid" => project.canvas.grid = shown,
            "axes" => project.canvas.axes = shown,
            other => {
                return Err(ProjectError::Invalid(format!(
                    "unknown canvas setting `{other}`",
                )));
            }
        }
    }
    Ok(())
}

fn parse_canvas_state(name: &str) -> Result<bool, ProjectError> {
    match name {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(ProjectError::Invalid(format!(
            "unknown canvas setting value `{other}`",
        ))),
    }
}
