use geodesic_core::Label;

use super::{MarkError, MarkRelation, MarkRow, merged_marks};
use crate::{Project, ProjectError};

/// Merged mark rows for one trajectory or one point, in key order.
#[must_use]
pub fn mark_rows(project: &Project, object: &Label) -> Vec<MarkRow> {
    merged_marks(project)
        .into_iter()
        .filter_map(|(relation, origin)| {
            let MarkRelation::Incidence(key) = relation else {
                return None;
            };
            (&key.track == object || &key.point == object).then_some(MarkRow { key, origin })
        })
        .collect()
}

/// Validates that every explicit mark references an existing object.
///
/// Shadowed explicit marks are tolerated: the automatic mark wins in the
/// merged view and the explicit entry can be removed from the panel.
///
/// # Errors
///
/// Returns [`ProjectError::Invalid`] for a dangling track or point label.
pub fn validate_marks(project: &Project) -> Result<(), ProjectError> {
    for relation in project.marks.keys() {
        let labels = match relation {
            MarkRelation::Incidence(key) => [&key.track, &key.point],
            MarkRelation::Tangency { tangent, conic } => [tangent, conic],
        };
        for label in labels {
            project
                .construction
                .contains_label(label)
                .then_some(())
                .ok_or_else(|| MarkError::UnknownLabel(label.clone()))
                .map_err(|error| error.to_string())
                .map_err(ProjectError::Invalid)?;
        }
    }
    Ok(())
}
