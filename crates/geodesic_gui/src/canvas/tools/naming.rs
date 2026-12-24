use crate::geodesic_core::{Construction, GeoCommand, Label};

use crate::state::ActiveTool;

pub(crate) fn next_tool_label(construction: &Construction, tool: ActiveTool) -> Option<Label> {
    next_tool_labels(construction, tool, 1)?.first().cloned()
}

/// Reserves `count` fresh labels with the tool's prefix.
pub(crate) fn next_tool_labels(
    construction: &Construction,
    tool: ActiveTool,
    count: u32,
) -> Option<Vec<Label>> {
    next_prefixed_labels(construction, tool.label_prefix(), count)
}

pub(super) fn next_prefixed_labels(
    construction: &Construction,
    prefix: &str,
    count: u32,
) -> Option<Vec<Label>> {
    let mut labels = Vec::new();
    for index in 1_u32.. {
        if u32::try_from(labels.len()).ok()? >= count {
            break;
        }
        let label = Label::parse(format!("{prefix}_{index}")).ok()?;
        if construction.contains_label(&label) {
            continue;
        }
        labels.push(label);
    }
    Some(labels)
}

/// Adds a regular polygon and one dependent point per generated vertex.
///
/// The polygon and its vertex points form one undo unit. Returns the vertex
/// labels, or an error message when a label or command is unavailable.
pub(crate) fn add_regular_polygon(
    construction: &mut Construction,
    label: &Label,
    first: &Label,
    second: &Label,
    sides: u32,
) -> Result<Vec<Label>, String> {
    let count = sides.saturating_sub(2);
    let vertices = next_prefixed_labels(construction, "vertex", count)
        .ok_or_else(|| "unable to create vertex labels".to_owned())?;
    let mut commands = Vec::with_capacity(vertices.len() + 1);
    commands.push(GeoCommand::AddRegularPolygon {
        label: label.clone(),
        first: first.clone(),
        second: second.clone(),
        sides,
    });
    for (offset, vertex) in vertices.iter().enumerate() {
        let index =
            3 + u32::try_from(offset).map_err(|_| "too many polygon vertices".to_owned())?;
        commands.push(GeoCommand::AddRegularPolygonVertex {
            label: vertex.clone(),
            polygon: label.clone(),
            index,
        });
    }
    construction
        .apply_batch(commands)
        .map_err(|error| error.to_string())?;
    Ok(vertices)
}
