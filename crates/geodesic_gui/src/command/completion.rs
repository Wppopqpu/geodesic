use std::fmt::Write as _;

use crate::geodesic_core::{Construction, GeometricObject, GeometrySnapshot, Label};
use crate::geodesic_document::Project;

use crate::state::ActiveTool;

use super::spec::{ArgKind, COMMANDS, CommandSpec, commands_for_tool};
use super::tokens::command_tokens;

/// Whether a completion candidate is a command or an existing object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompletionKind {
    Command,
    Object,
}

/// One candidate in the command-bar completion popup.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CompletionItem {
    /// Text inserted when the candidate is accepted.
    pub(crate) insert: String,
    /// Command name or object label.
    pub(crate) label: String,
    /// Object caption, when one is set.
    pub(crate) caption: Option<String>,
    /// Plain-text summary for the candidate row.
    pub(crate) summary: String,
    /// Object definition as LaTeX, or the command usage.
    pub(crate) definition: String,
    /// Plain help shown beside the list.
    pub(crate) documentation: String,
    pub(crate) kind: CompletionKind,
}

/// Signature help for the argument under the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SignatureHelp {
    pub(crate) usage: &'static str,
    /// One-based argument position.
    pub(crate) argument: Option<usize>,
    pub(crate) argument_hint: &'static str,
}

/// Completion results for the current command-bar text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CompletionState {
    pub(crate) items: Vec<CompletionItem>,
    pub(crate) signature: Option<SignatureHelp>,
}

/// Resolves completions for the command-bar text.
///
/// Command names complete while the first token is typed. Later tokens only
/// offer objects the command can actually accept, or fresh labels when the
/// command defines a new object. A token opened with `"` completes captions.
pub(crate) fn command_completions(project: &Project, source: &str) -> CompletionState {
    let (tokens, trailing_space) = command_tokens(source);
    let position = if trailing_space {
        tokens.len()
    } else {
        tokens.len().saturating_sub(1)
    };
    let (partial, quoted) = if trailing_space {
        ("", false)
    } else {
        tokens
            .last()
            .map_or(("", false), |token| (token.text.as_str(), token.quoted))
    };
    if tokens.is_empty() || position == 0 {
        let partial = partial.trim_start_matches(':');
        let items = COMMANDS
            .iter()
            .filter(|spec| spec.name.starts_with(partial))
            .map(command_item)
            .collect();
        return CompletionState {
            items,
            signature: None,
        };
    }
    let command = tokens[0].text.trim_start_matches(':');
    let Some(spec) = COMMANDS.iter().find(|spec| spec.name == command) else {
        return CompletionState::default();
    };
    let index = position - 1;
    let kind = spec.argument_kind(index);
    let signature = Some(SignatureHelp {
        usage: spec.usage,
        argument: kind.map(|_| index + 1),
        argument_hint: kind.map_or("no more arguments", ArgKind::description),
    });
    let items = kind.map_or_else(Vec::new, |kind| {
        completion_items(project, spec, kind, partial, quoted)
    });
    CompletionState { items, signature }
}

/// Candidates for one argument position.
fn completion_items(
    project: &Project,
    spec: &CommandSpec,
    kind: ArgKind,
    partial: &str,
    quoted: bool,
) -> Vec<CompletionItem> {
    if kind == ArgKind::NewLabel {
        return fresh_labels(&project.construction, spec.name)
            .into_iter()
            .filter(|label| label.starts_with(partial))
            .map(|label| CompletionItem {
                insert: label.clone(),
                label,
                caption: None,
                summary: "unused".to_owned(),
                definition: "unused label".to_owned(),
                documentation: format!("A new unused label for :{}.", spec.name),
                kind: CompletionKind::Object,
            })
            .collect();
    }
    if !kind.is_object() {
        return Vec::new();
    }
    let Ok(snapshot) = project.construction.evaluate() else {
        return Vec::new();
    };
    if quoted {
        return caption_items(project, &snapshot, kind, partial);
    }
    snapshot
        .iter()
        .filter(|(label, _)| kind.accepts(project, &snapshot, label))
        .filter(|(label, _)| label.to_string().starts_with(partial))
        .map(|(label, object)| object_item(project, label, object))
        .collect()
}

/// Next unused labels for a command that defines a new object.
fn fresh_labels(construction: &Construction, prefix: &str) -> Vec<String> {
    (1..=999)
        .filter_map(|index| Label::parse(format!("{prefix}_{index}")).ok())
        .filter(|label| !construction.contains_label(label))
        .take(8)
        .map(|label| label.to_string())
        .collect()
}

/// Items for a quoted token: captions of objects the argument accepts.
fn caption_items(
    project: &Project,
    snapshot: &GeometrySnapshot,
    kind: ArgKind,
    partial: &str,
) -> Vec<CompletionItem> {
    project
        .captions
        .iter()
        .filter(|(label, caption)| {
            snapshot.object(label).is_some()
                && kind.accepts(project, snapshot, label)
                && caption.starts_with(partial)
        })
        .map(|(label, caption)| {
            let shared = project
                .captions
                .values()
                .filter(|other| *other == caption)
                .count()
                > 1;
            let escaped = caption.replace('\\', r"\\").replace('"', r#"\""#);
            CompletionItem {
                insert: format!(r#""{escaped}""#),
                label: label.to_string(),
                caption: Some(caption.clone()),
                summary: "caption".to_owned(),
                definition: format!(r#"caption "{caption}""#),
                documentation: if shared {
                    format!(
                        r#"Caption "{caption}" is shared by several objects; a quoted reference would be ambiguous."#,
                    )
                } else {
                    format!(r#"Quoted caption reference "{caption}" resolves to object {label}."#)
                },
                kind: CompletionKind::Object,
            }
        })
        .collect()
}

/// One existing object as a completion candidate.
fn object_item(project: &Project, label: &Label, object: &GeometricObject) -> CompletionItem {
    let definition = project
        .construction
        .definitions()
        .find_map(|(candidate, definition)| (candidate == label).then_some(definition));
    let latex = definition.map_or_else(
        || {
            format!(
                r"{} = \mathrm{{{}}}",
                crate::math::label_latex(label),
                object_kind(object),
            )
        },
        |definition| crate::math::algebra_latex(label, definition),
    );
    let caption = project.captions.get(label).cloned();
    let caption_text = caption
        .as_ref()
        .map_or_else(String::new, |caption| format!(r#" caption: "{caption}""#));
    CompletionItem {
        insert: label.to_string(),
        label: label.to_string(),
        caption,
        summary: object_kind(object).to_owned(),
        definition: latex,
        documentation: format!("{} ({}){caption_text}", label, object_kind(object)),
        kind: CompletionKind::Object,
    }
}

/// Short name of an evaluated object kind.
fn object_kind(object: &GeometricObject) -> &'static str {
    match object {
        GeometricObject::Point(_) => "point",
        GeometricObject::Line(_) => "line",
        GeometricObject::Segment(_) => "segment",
        GeometricObject::Ray(_) => "ray",
        GeometricObject::Vector(_) => "vector",
        GeometricObject::Conic(_) => "conic",
        GeometricObject::CircularArc(_) => "arc",
        GeometricObject::CircularSector(_) => "sector",
        GeometricObject::FilledPolygon(_) => "polygon",
        GeometricObject::Measurement(_) => "measurement",
    }
}

/// One command as a completion candidate.
fn command_item(spec: &CommandSpec) -> CompletionItem {
    CompletionItem {
        insert: spec.name.to_owned(),
        label: spec.name.to_owned(),
        caption: None,
        summary: String::new(),
        definition: spec.usage.to_owned(),
        documentation: command_documentation(spec),
        kind: CompletionKind::Command,
    }
}

/// Tool description plus argument summary for one command.
fn command_documentation(spec: &CommandSpec) -> String {
    let tool = ActiveTool::ALL
        .into_iter()
        .find(|tool| commands_for_tool(*tool).contains(&spec.name));
    let mut documentation = String::new();
    if let Some(tool) = tool {
        documentation.push_str(tool.documentation());
        documentation.push('\n');
    }
    documentation.push_str(&argument_summary(spec));
    documentation
}

/// Argument kinds of one command, for the documentation pane.
fn argument_summary(spec: &CommandSpec) -> String {
    if spec.arguments.is_empty() {
        return "No arguments.".to_owned();
    }
    let mut summary = String::from("Arguments:");
    for (index, kind) in spec.arguments.iter().enumerate() {
        let _ = write!(summary, "\n  {}: {}", index + 1, kind.description());
    }
    if spec.variadic {
        summary.push_str("\n  …: the last kind repeats");
    }
    summary
}

/// Moves the completion highlight one row down, wrapping at the end.
///
/// An empty list keeps the index at zero so callers never index out of bounds.
pub(crate) fn next_completion_index(index: usize, len: usize) -> usize {
    if len == 0 { 0 } else { (index + 1) % len }
}

/// Moves the completion highlight one row up, wrapping at the start.
pub(crate) fn previous_completion_index(index: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        index.checked_sub(1).unwrap_or(len - 1)
    }
}

/// Replaces the token under the caret with an accepted completion.
pub(crate) fn replace_completion(source: &str, completion: &str) -> String {
    let (tokens, trailing_space) = command_tokens(source);
    let Some(last) = tokens.last() else {
        return format!("{source}{completion}");
    };
    if trailing_space {
        return format!("{source}{completion}");
    }
    // A leading colon belongs to the command syntax, not to the token.
    let start = if tokens.len() == 1 && source.starts_with(':') {
        1
    } else {
        last.start
    };
    let mut replaced = source.to_owned();
    replaced.replace_range(start..last.end, completion);
    replaced
}

#[cfg(test)]
mod tests {
    use super::{next_completion_index, previous_completion_index, replace_completion};

    #[test]
    fn completion_navigation_wraps_in_both_directions() {
        assert_eq!(next_completion_index(0, 3), 1);
        assert_eq!(next_completion_index(2, 3), 0);
        assert_eq!(previous_completion_index(2, 3), 1);
        assert_eq!(previous_completion_index(0, 3), 2);
    }

    #[test]
    fn completion_navigation_stays_at_zero_for_an_empty_list() {
        assert_eq!(next_completion_index(0, 0), 0);
        assert_eq!(previous_completion_index(0, 0), 0);
        assert_eq!(next_completion_index(7, 0), 0);
    }

    #[test]
    fn accepting_a_completion_keeps_the_leading_colon() {
        assert_eq!(replace_completion(":po", "point"), ":point");
        assert_eq!(replace_completion(":point a", "a"), ":point a");
        assert_eq!(replace_completion(":point ", "a"), ":point a");
        assert_eq!(replace_completion("", "save"), "save");
    }
}
