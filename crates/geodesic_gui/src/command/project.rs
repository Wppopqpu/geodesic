use crate::geodesic_document::Project;

use crate::state::GuiState;

use super::dispatch::execute_command;
use super::parse::parse_label;
use super::remaining::execute_remaining_intersection;
use super::spec::{ArgKind, COMMANDS};
use super::tokens::command_tokens;

/// Replaces quoted caption references with their object labels.
///
/// Only argument positions that expect an existing object are resolved, so
/// `:caption A "text"` keeps its text argument untouched. The project always
/// stores the resolved label; the caption layer exists only in the command
/// bar.
fn resolve_caption_references(project: &Project, source: &str) -> Result<String, String> {
    let (tokens, _) = command_tokens(source);
    let Some(command_token) = tokens.first() else {
        return Ok(source.to_owned());
    };
    let command = command_token.text.trim_start_matches(':');
    let Some(spec) = COMMANDS.iter().find(|spec| spec.name == command) else {
        return Ok(source.to_owned());
    };
    let mut replacements = Vec::new();
    for (index, token) in tokens.iter().enumerate().skip(1) {
        if !token.quoted
            || !spec
                .argument_kind(index - 1)
                .is_some_and(ArgKind::is_object)
        {
            continue;
        }
        let matches: Vec<_> = project
            .captions
            .iter()
            .filter(|(_, caption)| caption.as_str() == token.text)
            .map(|(label, _)| label)
            .collect();
        let replacement = match matches.as_slice() {
            [label] => label.to_string(),
            [] => return Err(format!(r#"no object has caption "{}""#, token.text)),
            many => {
                return Err(format!(
                    r#"caption "{}" is ambiguous: {}"#,
                    token.text,
                    many.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
            }
        };
        replacements.push((token.start, token.end, replacement));
    }
    let mut resolved = source.to_owned();
    for (start, end, replacement) in replacements.into_iter().rev() {
        resolved.replace_range(start..end, &replacement);
    }
    Ok(resolved)
}

/// Executes a command that may also edit project-level metadata.
///
/// Geometry commands delegate to [`execute_command`]; `:caption` stores a
/// display-only LaTeX caption for one object label.
pub(crate) fn execute_project_command(
    state: &mut GuiState,
    source: &str,
) -> Result<String, String> {
    let resolved = resolve_caption_references(&state.project, source)?;
    let (command, remainder) = split_command(&resolved);
    if let Some(result) = execute_project_level_command(state, command, remainder) {
        return result;
    }
    execute_command(&mut state.project.construction, &resolved)
}

/// Command name and trimmed remainder of a command line.
fn split_command(source: &str) -> (&str, &str) {
    let trimmed = source.trim().trim_start_matches(':');
    trimmed
        .split_once(char::is_whitespace)
        .map_or((trimmed, ""), |(command, remainder)| {
            (command, remainder.trim())
        })
}

/// Project-level commands, or `None` for geometry commands.
fn execute_project_level_command(
    state: &mut GuiState,
    command: &str,
    remainder: &str,
) -> Option<Result<String, String>> {
    match command {
        "hide" | "show" => Some(toggle_object_visibility(state, command, remainder)),
        "remove" => Some(remove_object(state, remainder)),
        "intersection_remaining" => Some(execute_remaining_intersection(state, remainder)),
        "mark" | "unmark" => Some(edit_mark_command(state, command, remainder)),
        "caption" => Some(set_caption(state, remainder)),
        _ => None,
    }
}

/// Removes one object and all objects depending on it.
fn remove_object(state: &mut GuiState, remainder: &str) -> Result<String, String> {
    let usage = "usage: :remove label";
    let mut fields = remainder.split_whitespace();
    let Some(label) = fields.next() else {
        return Err(usage.to_owned());
    };
    ensure_no_more_arguments(&mut fields, usage)?;
    let label = parse_label(label)?;
    state
        .remove_object(label.clone())
        .map_err(|error| error.to_string())?;
    state.clear_selection();
    Ok(format!("deleted {label} and dependents"))
}

/// Shows or hides one existing object.
fn toggle_object_visibility(
    state: &mut GuiState,
    command: &str,
    remainder: &str,
) -> Result<String, String> {
    if remainder.is_empty() {
        return Err(format!("usage: :{command} label"));
    }
    let label = parse_label(remainder)?;
    if !state.project.construction.contains_label(&label) {
        return Err(format!("unknown object `{label}`"));
    }
    state.toggle_visibility(&label);
    Ok(state.message.clone())
}

/// Adds or removes one explicit mark.
fn edit_mark_command(
    state: &mut GuiState,
    command: &str,
    remainder: &str,
) -> Result<String, String> {
    let usage = mark_usage(command);
    let mut fields = remainder.split_whitespace();
    let (Some(track), Some(point)) = (fields.next(), fields.next()) else {
        return Err(usage.to_owned());
    };
    let track = parse_label(track)?;
    let point = parse_label(point)?;
    let mark = if command == "unmark" {
        ensure_no_more_arguments(&mut fields, usage)?;
        crate::geodesic_document::MarkCommand::Remove { track, point }
    } else {
        let kind = parse_mark_kind(fields.next().unwrap_or("ordinary"))?;
        ensure_no_more_arguments(&mut fields, usage)?;
        crate::geodesic_document::MarkCommand::Add { track, point, kind }
    };
    state.edit_mark(mark).map_err(|error| error.to_string())?;
    Ok(format!(
        "{} mark",
        if command == "mark" {
            "added"
        } else {
            "removed"
        },
    ))
}

fn mark_usage(command: &str) -> &'static str {
    if command == "mark" {
        "usage: :mark track point [ordinary|trivial|ignored]"
    } else {
        "usage: :unmark track point"
    }
}

fn parse_mark_kind(name: &str) -> Result<crate::geodesic_document::MarkKind, String> {
    use crate::geodesic_document::MarkKind;
    match name {
        "ordinary" => Ok(MarkKind::Ordinary),
        "trivial" => Ok(MarkKind::Trivial),
        "ignored" => Ok(MarkKind::Ignored),
        other => Err(format!("unknown mark kind `{other}`")),
    }
}

fn ensure_no_more_arguments(
    fields: &mut std::str::SplitWhitespace<'_>,
    usage: &str,
) -> Result<(), String> {
    if fields.next().is_some() {
        Err(usage.to_owned())
    } else {
        Ok(())
    }
}

/// Sets or clears the caption of one object.
fn set_caption(state: &mut GuiState, remainder: &str) -> Result<String, String> {
    let (label, latex) = remainder
        .split_once(char::is_whitespace)
        .map_or((remainder, ""), |(label, latex)| (label, latex.trim()));
    if label.is_empty() {
        return Err("usage: :caption label [latex]".into());
    }
    let label = parse_label(label)?;
    if latex.is_empty() {
        state.project.captions.remove(&label);
        Ok(format!("cleared caption {label}"))
    } else {
        let latex = latex.trim_matches('"');
        state
            .project
            .captions
            .insert(label.clone(), latex.to_owned());
        Ok(format!("set caption {label}"))
    }
}
