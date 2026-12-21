//! Explicit point–trajectory marks and the incidence marks implied by a
//! construction.
//!
//! Only explicit marks are persisted. Automatic marks are derived from
//! [`ObjectDefinition`]s each time they are needed and always shadow an
//! explicit mark for the same track and point.

use std::collections::{BTreeMap, BTreeSet};

use geodesic_core::{Construction, Label, ObjectDefinition};

use crate::{Project, ProjectError};

/// How a mark participates in line extent and audits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarkKind {
    /// An ordinary incidence; it participates in the visible extent.
    #[default]
    Ordinary,
    /// A recorded but obvious incidence; it still participates in the extent.
    Trivial,
    /// A recorded incidence excluded from the visible extent and audits.
    Ignored,
}

/// The point–trajectory pair a mark records.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MarkKey {
    /// The trajectory object.
    pub track: Label,
    /// The point object.
    pub point: Label,
}

/// Where a mark in the merged view comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkOrigin {
    /// Implied by a construction definition; never persisted.
    Automatic,
    /// Authored by the user with the given kind.
    Explicit(MarkKind),
}

impl MarkOrigin {
    /// Returns whether this mark participates in the visible extent.
    #[must_use]
    pub const fn participates_in_extent(self) -> bool {
        match self {
            Self::Automatic | Self::Explicit(MarkKind::Ordinary | MarkKind::Trivial) => true,
            Self::Explicit(MarkKind::Ignored) => false,
        }
    }
}

/// One row of the merged automatic and explicit mark view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkRow {
    /// The marked pair.
    pub key: MarkKey,
    /// The source shadowing any other source for this pair.
    pub origin: MarkOrigin,
}

impl MarkRow {
    /// Returns whether this mark participates in the visible extent.
    #[must_use]
    pub const fn participates_in_extent(&self) -> bool {
        self.origin.participates_in_extent()
    }
}

/// A document-level mark edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkCommand {
    /// Records a new explicit mark.
    Add {
        track: Label,
        point: Label,
        kind: MarkKind,
    },
    /// Changes the kind of an existing explicit mark.
    SetKind {
        track: Label,
        point: Label,
        kind: MarkKind,
    },
    /// Removes an explicit mark.
    Remove { track: Label, point: Label },
}

/// Failure while editing explicit marks.
#[derive(Debug, thiserror::Error)]
pub enum MarkError {
    /// A referenced object label does not exist.
    #[error("object label `{0}` does not exist")]
    UnknownLabel(Label),
    /// The incidence is already implied by the construction and cannot be
    /// marked again.
    #[error("incidence of `{}` on `{}` is already implied by the construction", .0.point, .0.track)]
    Automatic(MarkKey),
    /// An explicit mark for the pair already exists.
    #[error("mark of `{}` on `{}` already exists", .0.point, .0.track)]
    Duplicate(MarkKey),
    /// No explicit mark exists for the pair.
    #[error("mark of `{}` on `{}` does not exist", .0.point, .0.track)]
    Missing(MarkKey),
}

/// Returns every point–trajectory incidence guaranteed by a construction
/// definition.
///
/// These are syntactic guarantees, not numeric checks: a definition may
/// reference a point that currently fails to evaluate.
#[must_use]
pub fn automatic_marks(construction: &Construction) -> BTreeSet<MarkKey> {
    let mut marks = BTreeSet::new();
    for (label, definition) in construction.definitions() {
        collect_definition_marks(label, definition, &mut marks);
    }
    marks
}

fn push(marks: &mut BTreeSet<MarkKey>, track: &Label, point: &Label) {
    marks.insert(MarkKey {
        track: track.clone(),
        point: point.clone(),
    });
}

fn collect_definition_marks(
    label: &Label,
    definition: &ObjectDefinition,
    marks: &mut BTreeSet<MarkKey>,
) {
    match definition {
        ObjectDefinition::FreePoint(_)
        | ObjectDefinition::FreeLine(_)
        | ObjectDefinition::PolygonArea { .. }
        | ObjectDefinition::TranslatedPolygon { .. }
        | ObjectDefinition::Midpoint { .. }
        | ObjectDefinition::PerpendicularBisector { .. }
        | ObjectDefinition::LineAngleBisector { .. } => {}
        ObjectDefinition::LineThrough { first, second }
        | ObjectDefinition::RegularPolygon { first, second, .. } => {
            push(marks, label, first);
            push(marks, label, second);
        }
        ObjectDefinition::Intersection { first, second, .. } => {
            push(marks, first, label);
            push(marks, second, label);
        }
        ObjectDefinition::ParallelThrough { point, .. }
        | ObjectDefinition::PerpendicularThrough { point, .. } => push(marks, label, point),
        ObjectDefinition::Segment { start, end }
        | ObjectDefinition::Vector { start, end }
        | ObjectDefinition::CircularArc { start, end, .. }
        | ObjectDefinition::Semicircle { start, end } => {
            push(marks, label, start);
            push(marks, label, end);
        }
        ObjectDefinition::Ray { origin, through } => {
            push(marks, label, origin);
            push(marks, label, through);
        }
        ObjectDefinition::CircleCenterPoint { center, point } => {
            push(marks, label, center);
            push(marks, label, point);
        }
        ObjectDefinition::CircleCenterRadius { center, .. } => push(marks, label, center),
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => {
            push(marks, label, first);
            push(marks, label, second);
            push(marks, label, third);
        }
        ObjectDefinition::CircularSector { center, start, end } => {
            push(marks, label, center);
            push(marks, label, start);
            push(marks, label, end);
        }
        ObjectDefinition::FilledPolygon { vertices } => {
            for vertex in vertices {
                push(marks, label, vertex);
            }
        }
        ObjectDefinition::AngleBisector { vertex, .. } => push(marks, label, vertex),
        ObjectDefinition::PointOnLocus { locus, .. } => push(marks, locus, label),
    }
}

/// Merges automatic marks with explicit marks; automatic marks shadow
/// explicit ones for the same pair.
#[must_use]
pub fn merged_marks(project: &Project) -> BTreeMap<MarkKey, MarkOrigin> {
    let mut merged: BTreeMap<MarkKey, MarkOrigin> = automatic_marks(&project.construction)
        .into_iter()
        .map(|key| (key, MarkOrigin::Automatic))
        .collect();
    for (key, kind) in &project.marks {
        if !label_exists(project, &key.track) || !label_exists(project, &key.point) {
            continue;
        }
        merged
            .entry(key.clone())
            .or_insert(MarkOrigin::Explicit(*kind));
    }
    merged
}

fn label_exists(project: &Project, label: &Label) -> bool {
    project
        .construction
        .definitions()
        .any(|(candidate, _)| candidate == label)
}

/// Merged mark rows for one trajectory or one point, in key order.
#[must_use]
pub fn mark_rows(project: &Project, object: &Label) -> Vec<MarkRow> {
    merged_marks(project)
        .into_iter()
        .filter(|(key, _)| &key.track == object || &key.point == object)
        .map(|(key, origin)| MarkRow { key, origin })
        .collect()
}

/// Applies one mark edit while preserving the automatic-mark invariant.
///
/// # Errors
///
/// Returns [`MarkError`] for unknown labels, an incidence already implied by
/// the construction, or a missing/duplicate explicit mark.
pub fn apply_mark_command(project: &mut Project, command: MarkCommand) -> Result<(), MarkError> {
    match command {
        MarkCommand::Add { track, point, kind } => {
            require_label(project, &track)?;
            require_label(project, &point)?;
            let key = MarkKey { track, point };
            if automatic_marks(&project.construction).contains(&key) {
                return Err(MarkError::Automatic(key));
            }
            if project.marks.contains_key(&key) {
                return Err(MarkError::Duplicate(key));
            }
            project.marks.insert(key, kind);
        }
        MarkCommand::SetKind { track, point, kind } => {
            let key = MarkKey { track, point };
            if automatic_marks(&project.construction).contains(&key) {
                return Err(MarkError::Automatic(key));
            }
            let entry = project.marks.get_mut(&key).ok_or(MarkError::Missing(key))?;
            *entry = kind;
        }
        MarkCommand::Remove { track, point } => {
            let key = MarkKey { track, point };
            if automatic_marks(&project.construction).contains(&key) {
                return Err(MarkError::Automatic(key));
            }
            project.marks.remove(&key).ok_or(MarkError::Missing(key))?;
        }
    }
    Ok(())
}

fn require_label(project: &Project, label: &Label) -> Result<(), MarkError> {
    project
        .construction
        .definitions()
        .any(|(candidate, _)| candidate == label)
        .then_some(())
        .ok_or_else(|| MarkError::UnknownLabel(label.clone()))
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
    for key in project.marks.keys() {
        require_label(project, &key.track)
            .map_err(|error| ProjectError::Invalid(error.to_string()))?;
        require_label(project, &key.point)
            .map_err(|error| ProjectError::Invalid(error.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use geodesic_core::{Construction, GeoCommand, Label, ProjectivePoint};

    use super::{
        MarkCommand, MarkError, MarkKind, MarkOrigin, apply_mark_command, automatic_marks,
        merged_marks, validate_marks,
    };
    use crate::Project;

    fn label(value: &str) -> Label {
        Label::parse(value).expect("label")
    }

    fn project() -> Project {
        let mut project = Project::default();
        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label("A"),
                point: ProjectivePoint::real_affine(0.0, 0.0),
            })
            .expect("point");
        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label("B"),
                point: ProjectivePoint::real_affine(4.0, 0.0),
            })
            .expect("point");
        project
            .construction
            .apply(GeoCommand::AddLineThrough {
                label: label("AB"),
                first: label("A"),
                second: label("B"),
            })
            .expect("line");
        project
    }

    #[test]
    fn dependencies_produce_automatic_marks_without_document_data() {
        let project = project();
        assert!(project.marks.is_empty());
        let marks = automatic_marks(&project.construction);
        assert_eq!(marks.len(), 2);
        assert_eq!(
            merged_marks(&project),
            marks
                .into_iter()
                .map(|key| (key, MarkOrigin::Automatic))
                .collect()
        );
    }

    #[test]
    fn explicit_marks_are_shadowed_by_automatic_ones() {
        let mut project = project();
        project.marks.insert(
            super::MarkKey {
                track: label("AB"),
                point: label("A"),
            },
            MarkKind::Ignored,
        );
        let merged = merged_marks(&project);
        assert_eq!(
            merged.get(&super::MarkKey {
                track: label("AB"),
                point: label("A")
            }),
            Some(&MarkOrigin::Automatic)
        );
    }

    #[test]
    fn commands_reject_repeated_automatic_and_duplicate_marks() {
        let mut project = project();
        let automatic = apply_mark_command(
            &mut project,
            MarkCommand::Add {
                track: label("AB"),
                point: label("A"),
                kind: MarkKind::Ordinary,
            },
        );
        assert!(matches!(automatic, Err(MarkError::Automatic(_))));

        let mut construction = Construction::new();
        construction
            .apply(GeoCommand::AddPoint {
                label: label("P"),
                point: ProjectivePoint::real_affine(1.0, 1.0),
            })
            .expect("point");
        construction
            .apply(GeoCommand::AddLine {
                label: label("l"),
                line: geodesic_core::ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into())
                    .expect("line"),
            })
            .expect("line");
        let mut project = Project {
            construction,
            ..Project::default()
        };
        apply_mark_command(
            &mut project,
            MarkCommand::Add {
                track: label("l"),
                point: label("P"),
                kind: MarkKind::Ordinary,
            },
        )
        .expect("first mark");
        let duplicate = apply_mark_command(
            &mut project,
            MarkCommand::Add {
                track: label("l"),
                point: label("P"),
                kind: MarkKind::Trivial,
            },
        );
        assert!(matches!(duplicate, Err(MarkError::Duplicate(_))));
        validate_marks(&project).expect("valid marks");
    }
}
