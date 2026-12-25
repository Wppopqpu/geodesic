use crate::geodesic_core::{GeoCommand, Label};

use crate::state::{ActiveTool, GuiState};

use super::parse::parse_label;

/// Parsed arguments of `:intersection_remaining`.
struct RemainingRequest {
    label: Label,
    first: Label,
    second: Label,
    index: Option<u32>,
    excluded: Vec<Label>,
}

/// Executes `:intersection_remaining label first second [n] [excluded...]`.
///
/// Without explicit excluded labels the marked intersections of the pair are
/// excluded. An omitted index creates every remaining branch; the first uses
/// the supplied label and the others receive generated labels. Each excluded
/// point consumes the nearest unconsumed intersection occurrence.
pub(super) fn execute_remaining_intersection(
    state: &mut GuiState,
    remainder: &str,
) -> Result<String, String> {
    let request = parse_remaining_request(state, remainder)?;
    let remaining = state
        .project
        .construction
        .remaining_intersection_candidates(&request.first, &request.second, &request.excluded)
        .map_err(|error| error.to_string())?;
    if remaining.is_empty() {
        return Ok("all intersections already exist".to_owned());
    }
    match request.index {
        Some(index) => create_remaining_intersection(state, request, index, remaining.len()),
        None => create_all_remaining_intersections(state, request, remaining.len()),
    }
}

fn parse_remaining_request(state: &GuiState, remainder: &str) -> Result<RemainingRequest, String> {
    let mut fields = remainder.split_whitespace();
    let (Some(label), Some(first), Some(second)) = (fields.next(), fields.next(), fields.next())
    else {
        return Err(
            "usage: :intersection_remaining label first second [n] [excluded...]".to_owned(),
        );
    };
    let label = parse_label(label)?;
    let first = parse_label(first)?;
    let second = parse_label(second)?;
    let mut rest = fields.peekable();
    let index = take_optional_index(&mut rest);
    let explicit = rest.map(parse_label).collect::<Result<Vec<_>, _>>()?;
    let excluded = if explicit.is_empty() {
        crate::geodesic_document::marked_intersections(&state.project, &first, &second)
    } else {
        explicit
    };
    Ok(RemainingRequest {
        label,
        first,
        second,
        index,
        excluded,
    })
}

/// Consumes a leading numeric argument, if the next token is one.
fn take_optional_index(
    fields: &mut std::iter::Peekable<std::str::SplitWhitespace<'_>>,
) -> Option<u32> {
    let index = fields.peek()?.parse().ok()?;
    fields.next();
    Some(index)
}

/// Creates one selected remaining branch under the supplied label.
fn create_remaining_intersection(
    state: &mut GuiState,
    request: RemainingRequest,
    index: u32,
    count: usize,
) -> Result<String, String> {
    let limit = usize::try_from(index).unwrap_or(usize::MAX);
    if index == 0 || limit > count {
        return Err(format!("remaining index must be between 1 and {count}"));
    }
    let label = request.label;
    state
        .project
        .construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label.clone(),
            first: request.first,
            second: request.second,
            excluded: request.excluded,
            index,
        })
        .map_err(|error| error.to_string())?;
    Ok(format!("created intersection {label}"))
}

/// Creates every remaining branch with the supplied and generated labels.
fn create_all_remaining_intersections(
    state: &mut GuiState,
    request: RemainingRequest,
    count: usize,
) -> Result<String, String> {
    let label_count = u32::try_from(count).unwrap_or(u32::MAX);
    let generated = crate::canvas::next_tool_labels(
        &state.project.construction,
        ActiveTool::Intersection,
        label_count,
    )
    .ok_or_else(|| "unable to create object labels".to_owned())?;
    let labels = collect_remaining_labels(request.label, generated, count)?;
    state
        .project
        .construction
        .apply(GeoCommand::AddRemainingIntersections {
            labels,
            first: request.first,
            second: request.second,
            excluded: request.excluded,
        })
        .map_err(|error| error.to_string())?;
    Ok(format!("created {count} remaining intersections"))
}

/// The supplied label followed by enough distinct generated ones.
fn collect_remaining_labels(
    label: Label,
    generated: impl IntoIterator<Item = Label>,
    count: usize,
) -> Result<Vec<Label>, String> {
    let mut labels = vec![label];
    for candidate in generated {
        if labels.len() >= count {
            break;
        }
        if !labels.contains(&candidate) {
            labels.push(candidate);
        }
    }
    if labels.len() < count {
        return Err("unable to create enough object labels".to_owned());
    }
    Ok(labels)
}
