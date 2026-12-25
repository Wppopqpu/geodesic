//! Explicit point-trajectory marks and the incidence marks implied by a
//! construction.
//!
//! Only explicit marks are persisted. Automatic marks are derived from
//! [`ObjectDefinition`]s each time they are needed and always shadow an
//! explicit mark for the same track and point.

use std::collections::{BTreeMap, BTreeSet};

use geodesic_core::{
    CIRCULAR_POINT_I, CIRCULAR_POINT_J, Construction, GeometricObject, LINE_AT_INFINITY, Label,
    ObjectDefinition, Renderability,
};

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

/// The point-trajectory pair a mark records.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MarkKey {
    /// The trajectory object.
    pub track: Label,
    /// The point object.
    pub point: Label,
}

/// The geometric relation recorded by a mark.
///
/// Incidence keeps the historical point-on-trajectory shape. Tangency records
/// a verified tangent line and conic; its contact point is derived from the
/// conic pole of the line rather than stored as a second, parallel mark.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarkRelation {
    /// A point lies on a trajectory.
    Incidence(MarkKey),
    /// A line is tangent to a conic.
    Tangency { tangent: Label, conic: Label },
}

impl MarkRelation {
    /// Builds the historical incidence relation.
    #[must_use]
    pub fn incidence(track: Label, point: Label) -> Self {
        Self::Incidence(MarkKey { track, point })
    }

    /// Builds a tangency relation.
    #[must_use]
    pub fn tangency(tangent: Label, conic: Label) -> Self {
        Self::Tangency { tangent, conic }
    }

    /// Returns the incidence key, if this is an incidence relation.
    #[must_use]
    pub const fn incidence_key(&self) -> Option<&MarkKey> {
        match self {
            Self::Incidence(key) => Some(key),
            Self::Tangency { .. } => None,
        }
    }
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
    /// The marked incidence pair.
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
    /// Records an explicit tangent-line/conic mark.
    AddTangency {
        tangent: Label,
        conic: Label,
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
    /// Changes the kind of an explicit tangency mark.
    SetTangencyKind {
        tangent: Label,
        conic: Label,
        kind: MarkKind,
    },
    /// Removes an explicit tangency mark.
    RemoveTangency { tangent: Label, conic: Label },
}

/// Failure while editing explicit marks.
#[derive(Debug, thiserror::Error)]
pub enum MarkError {
    /// A referenced object label does not exist.
    #[error("object label `{0}` does not exist")]
    UnknownLabel(Label),
    /// The incidence is already implied by the construction and cannot be
    /// marked again.
    #[error("mark relation `{0:?}` is already implied by the construction")]
    Automatic(MarkRelation),
    /// An explicit mark for the pair already exists.
    #[error("mark relation `{0:?}` already exists")]
    Duplicate(MarkRelation),
    /// No explicit mark exists for the pair.
    #[error("mark relation `{0:?}` does not exist")]
    Missing(MarkRelation),
}

/// Returns every point-trajectory incidence guaranteed by a construction
/// definition.
///
/// These are syntactic guarantees, not numeric checks: a definition may
/// reference a point that currently fails to evaluate.
#[must_use]
pub fn automatic_marks(construction: &Construction) -> BTreeSet<MarkRelation> {
    let mut marks = BTreeSet::new();
    let circular_i = builtin_label(CIRCULAR_POINT_I);
    let circular_j = builtin_label(CIRCULAR_POINT_J);
    let infinity_line = builtin_label(LINE_AT_INFINITY);
    push(&mut marks, &infinity_line, &circular_i);
    push(&mut marks, &infinity_line, &circular_j);
    for (label, definition) in construction.definitions() {
        collect_definition_marks(label, definition, &mut marks);
        if is_circle(definition) {
            push(&mut marks, label, &circular_i);
            push(&mut marks, label, &circular_j);
        }
    }
    // Polygons never participate in the Mark tool, so they contribute no
    // automatic marks even when another definition would imply one.
    marks.retain(|key| {
        key.incidence_key().is_none_or(|key| {
            construction
                .definition(&key.track)
                .is_none_or(|definition| !is_polygon(definition))
        })
    });
    marks.extend(automatic_tangency_marks(construction));
    marks
}

/// Returns automatic tangency relations that are currently geometrically
/// verified and renderable in the real affine chart.
#[must_use]
pub fn automatic_tangency_marks(construction: &Construction) -> BTreeSet<MarkRelation> {
    let Ok(snapshot) = construction.evaluate() else {
        return BTreeSet::new();
    };
    let mut marks = BTreeSet::new();
    for (label, definition) in construction.definitions() {
        let pairs = match definition {
            ObjectDefinition::TangentFromPoint { conic, .. } => {
                vec![(label, conic)]
            }
            ObjectDefinition::CommonTangent { first, second, .. } => {
                vec![(label, first), (label, second)]
            }
            _ => continue,
        };
        for (tangent, conic) in pairs {
            if verified_tangency(&snapshot, tangent, conic) {
                marks.insert(MarkRelation::tangency(tangent.clone(), conic.clone()));
            }
        }
    }
    marks
}

fn verified_tangency(
    snapshot: &geodesic_core::GeometrySnapshot,
    tangent: &Label,
    conic: &Label,
) -> bool {
    let (Some(GeometricObject::Line(line)), Some(GeometricObject::Conic(conic))) =
        (snapshot.object(tangent), snapshot.object(conic))
    else {
        return false;
    };
    let Renderability::Renderable(_) = line.renderability() else {
        return false;
    };
    let geodesic_core::ConicRenderability::Renderable(_) = conic.renderability() else {
        return false;
    };
    let Ok(contact) = conic.tangent_point(line) else {
        return false;
    };
    matches!(contact.renderability(), Renderability::Renderable(_))
}

#[allow(
    clippy::expect_used,
    reason = "built-in labels are fixed valid ASCII identifiers"
)]
fn builtin_label(value: &str) -> Label {
    Label::parse(value).expect("built-in labels are valid ASCII identifiers")
}

fn is_circle(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleDiameter { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. },
    )
}

/// Whether a definition evaluates to a filled polygon.
fn is_polygon(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::FilledPolygon { .. }
            | ObjectDefinition::TranslatedPolygon { .. }
            | ObjectDefinition::RegularPolygon { .. },
    )
}

fn push(marks: &mut BTreeSet<MarkRelation>, track: &Label, point: &Label) {
    marks.insert(MarkRelation::incidence(track.clone(), point.clone()));
}

fn push_points<'a>(
    marks: &mut BTreeSet<MarkRelation>,
    track: &Label,
    points: impl IntoIterator<Item = &'a Label>,
) {
    for point in points {
        push(marks, track, point);
    }
}

fn push_tracks<const N: usize>(
    marks: &mut BTreeSet<MarkRelation>,
    tracks: [&Label; N],
    point: &Label,
) {
    for track in tracks {
        push(marks, track, point);
    }
}

fn collect_definition_marks(
    label: &Label,
    definition: &ObjectDefinition,
    marks: &mut BTreeSet<MarkRelation>,
) {
    use ObjectDefinition as Def;

    match definition {
        Def::LineThrough { first, second } => {
            push_points(marks, label, [first, second]);
        }
        Def::Intersection { first, second, .. }
        | Def::RemainingIntersection { first, second, .. } => {
            push_tracks(marks, [first, second], label);
        }
        Def::ParallelThrough { point, .. }
        | Def::PerpendicularThrough { point, .. }
        | Def::EllipseFociPoint { point, .. }
        | Def::HyperbolaFociPoint { point, .. } => push(marks, label, point),
        Def::Segment { start, end }
        | Def::Vector { start, end }
        | Def::CircularArc { start, end, .. }
        | Def::Semicircle { start, end } => push_points(marks, label, [start, end]),
        Def::Ray { origin, through } => push_points(marks, label, [origin, through]),
        Def::CircleCenterPoint { center, point } => push_points(marks, label, [center, point]),
        Def::CircleDiameter { first, second } => push_points(marks, label, [first, second]),
        Def::CircleCenterRadius { center, .. } => push(marks, label, center),
        Def::CircleThreePoints {
            first,
            second,
            third,
        } => push_points(marks, label, [first, second, third]),
        Def::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => push_points(marks, label, [first, second, third, fourth, fifth]),
        Def::CircularSector { center, start, end } => {
            push_points(marks, label, [center, start, end]);
        }
        Def::AngleBisector { vertex, .. } => push(marks, label, vertex),
        Def::PointOnLocus { locus, .. } => push(marks, locus, label),
        Def::PerpendicularFoot { line, .. } => push(marks, line, label),
        Def::TangentPoint { conic, .. } => push(marks, conic, label),
        // Definitions without incidence marks; new variants default to none.
        _ => {}
    }
}

/// Merges automatic marks with explicit marks; automatic marks shadow
/// explicit ones for the same pair.
#[must_use]
pub fn merged_marks(project: &Project) -> BTreeMap<MarkRelation, MarkOrigin> {
    let mut merged: BTreeMap<MarkRelation, MarkOrigin> = automatic_marks(&project.construction)
        .into_iter()
        .map(|key| (key, MarkOrigin::Automatic))
        .collect();
    for (relation, kind) in &project.marks {
        if !relation_labels_exist(project, relation) {
            continue;
        }
        merged
            .entry(relation.clone())
            .or_insert(MarkOrigin::Explicit(*kind));
    }
    merged
}

fn label_exists(project: &Project, label: &Label) -> bool {
    project.construction.contains_label(label)
}

fn relation_labels_exist(project: &Project, relation: &MarkRelation) -> bool {
    match relation {
        MarkRelation::Incidence(key) => {
            label_exists(project, &key.track) && label_exists(project, &key.point)
        }
        MarkRelation::Tangency { tangent, conic } => {
            label_exists(project, tangent) && label_exists(project, conic)
        }
    }
}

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

/// Returns marked points that are currently intersection branches of a pair.
///
/// A point qualifies when both tracks mark the same label and it currently
/// evaluates to an intersection of the two loci. A label marked on both
/// tracks is returned once. Ignored explicit marks count as known incidences.
#[must_use]
pub fn marked_intersections(project: &Project, first: &Label, second: &Label) -> Vec<Label> {
    let Ok(candidates) = project
        .construction
        .remaining_intersection_candidates(first, second, &[])
    else {
        return Vec::new();
    };
    let Ok(snapshot) = project.construction.evaluate() else {
        return Vec::new();
    };
    let (Some(first_locus), Some(second_locus)) = (snapshot.object(first), snapshot.object(second))
    else {
        return Vec::new();
    };
    let marks = merged_marks(project);
    marks
        .keys()
        .filter_map(MarkRelation::incidence_key)
        .filter(|key| &key.track == first)
        .filter(|key| {
            marks.contains_key(&MarkRelation::incidence(second.clone(), key.point.clone()))
        })
        .filter(|key| {
            snapshot
                .object(&key.point)
                .and_then(|object| object.point_value())
                .is_some_and(|point| {
                    first_locus.is_incident_with(point)
                        && second_locus.is_incident_with(point)
                        && candidates
                            .iter()
                            .any(|(_, candidate)| point.is_equivalent_to(*candidate))
                })
        })
        .map(|key| key.point.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Returns marked tangent lines from `point` to `conic`.
///
/// Automatic and explicit tangency marks participate. A tangent is selected
/// only when its current line passes through the supplied point and its
/// contact is currently defined for the supplied conic.
#[must_use]
pub fn marked_tangents(project: &Project, point: &Label, conic: &Label) -> Vec<Label> {
    let Ok(snapshot) = project.construction.evaluate() else {
        return Vec::new();
    };
    let Some(point) = snapshot
        .object(point)
        .and_then(|object| object.point_value())
    else {
        return Vec::new();
    };
    let Some(GeometricObject::Conic(conic_value)) = snapshot.object(conic) else {
        return Vec::new();
    };
    merged_marks(project)
        .keys()
        .filter_map(|relation| {
            let MarkRelation::Tangency {
                tangent,
                conic: marked_conic,
            } = relation
            else {
                return None;
            };
            (marked_conic == conic).then_some(tangent)
        })
        .filter(|tangent| {
            let Some(GeometricObject::Line(line)) = snapshot.object(tangent) else {
                return false;
            };
            line.is_incident_with(point) && conic_value.tangent_point(line).is_ok()
        })
        .cloned()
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
            let relation = MarkRelation::Incidence(key);
            if automatic_marks(&project.construction).contains(&relation) {
                return Err(MarkError::Automatic(relation));
            }
            if project.marks.contains_key(&relation) {
                return Err(MarkError::Duplicate(relation));
            }
            project.marks.insert(relation, kind);
        }
        MarkCommand::AddTangency {
            tangent,
            conic,
            kind,
        } => {
            require_label(project, &tangent)?;
            require_label(project, &conic)?;
            let relation = MarkRelation::tangency(tangent, conic);
            if automatic_marks(&project.construction).contains(&relation) {
                return Err(MarkError::Automatic(relation));
            }
            if project.marks.contains_key(&relation) {
                return Err(MarkError::Duplicate(relation));
            }
            project.marks.insert(relation, kind);
        }
        MarkCommand::SetKind { track, point, kind } => {
            let key = MarkKey { track, point };
            let relation = MarkRelation::Incidence(key);
            if automatic_marks(&project.construction).contains(&relation) {
                return Err(MarkError::Automatic(relation));
            }
            let entry = project
                .marks
                .get_mut(&relation)
                .ok_or(MarkError::Missing(relation))?;
            *entry = kind;
        }
        MarkCommand::Remove { track, point } => {
            let key = MarkKey { track, point };
            let relation = MarkRelation::Incidence(key);
            if automatic_marks(&project.construction).contains(&relation) {
                return Err(MarkError::Automatic(relation));
            }
            project
                .marks
                .remove(&relation)
                .ok_or(MarkError::Missing(relation))?;
        }
        MarkCommand::SetTangencyKind {
            tangent,
            conic,
            kind,
        } => {
            let relation = MarkRelation::tangency(tangent, conic);
            let entry = project
                .marks
                .get_mut(&relation)
                .ok_or(MarkError::Missing(relation))?;
            *entry = kind;
        }
        MarkCommand::RemoveTangency { tangent, conic } => {
            let relation = MarkRelation::tangency(tangent, conic);
            project
                .marks
                .remove(&relation)
                .ok_or(MarkError::Missing(relation))?;
        }
    }
    Ok(())
}

fn require_label(project: &Project, label: &Label) -> Result<(), MarkError> {
    project
        .construction
        .contains_label(label)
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
    for relation in project.marks.keys() {
        let labels = match relation {
            MarkRelation::Incidence(key) => [&key.track, &key.point],
            MarkRelation::Tangency { tangent, conic } => [tangent, conic],
        };
        for label in labels {
            require_label(project, label)
                .map_err(|error| error.to_string())
                .map_err(ProjectError::Invalid)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use geodesic_core::{
        CIRCULAR_POINT_I, CIRCULAR_POINT_J, Construction, GeoCommand, LINE_AT_INFINITY, Label,
        ProjectivePoint,
    };

    use super::{
        MarkCommand, MarkError, MarkKind, MarkOrigin, MarkRelation, apply_mark_command,
        automatic_marks, automatic_tangency_marks, marked_intersections, merged_marks,
        validate_marks,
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
    fn tangent_point_automatically_marks_its_conic_incidence() {
        let mut project = Project::default();
        add_point(&mut project, "O", 0.0, 0.0);
        add_point(&mut project, "A", 1.0, 0.0);
        add_point(&mut project, "P", 2.0, 0.0);
        project
            .construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: label("circle"),
                center: label("O"),
                point: label("A"),
            })
            .expect("circle");
        project
            .construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label("tangent"),
                point: label("P"),
                conic: label("circle"),
                index: 1,
            })
            .expect("tangent");
        project
            .construction
            .apply(GeoCommand::AddTangentPoint {
                label: label("contact"),
                tangent: label("tangent"),
                conic: label("circle"),
            })
            .expect("contact");
        assert!(
            automatic_marks(&project.construction)
                .contains(&MarkRelation::incidence(label("circle"), label("contact"),))
        );
    }

    fn add_mark(project: &mut Project, track: &str, point: &str, kind: MarkKind) {
        apply_mark_command(
            project,
            MarkCommand::Add {
                track: label(track),
                point: label(point),
                kind,
            },
        )
        .expect("mark");
    }

    fn add_point(project: &mut Project, name: &str, x: f64, y: f64) {
        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }

    #[test]
    fn dependencies_produce_automatic_marks_without_document_data() {
        let project = project();
        assert!(project.marks.is_empty());
        let marks = automatic_marks(&project.construction);
        for (track, point) in [
            ("AB", "A"),
            ("AB", "B"),
            (
                geodesic_core::LINE_AT_INFINITY,
                geodesic_core::CIRCULAR_POINT_I,
            ),
            (
                geodesic_core::LINE_AT_INFINITY,
                geodesic_core::CIRCULAR_POINT_J,
            ),
        ] {
            assert!(
                marks.contains(&MarkRelation::incidence(label(track), label(point))),
                "expected mark of {point} on {track}",
            );
        }
        assert_eq!(marks.len(), 4);
        assert_eq!(
            merged_marks(&project),
            marks
                .into_iter()
                .map(|key| (key, MarkOrigin::Automatic))
                .collect(),
        );
    }

    #[test]
    fn polygons_contribute_no_automatic_marks() {
        let mut project = project();
        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label("C"),
                point: ProjectivePoint::real_affine(0.0, 4.0),
            })
            .expect("point");
        project
            .construction
            .apply(GeoCommand::AddFilledPolygon {
                label: label("polygon"),
                vertices: vec![label("A"), label("B"), label("C")],
            })
            .expect("polygon");
        project
            .construction
            .apply(GeoCommand::AddRegularPolygon {
                label: label("regular"),
                first: label("A"),
                second: label("B"),
                sides: 4,
            })
            .expect("regular polygon");

        let marks = automatic_marks(&project.construction);
        for track in ["polygon", "regular"] {
            assert!(
                marks.iter().all(|relation| {
                    relation
                        .incidence_key()
                        .is_none_or(|key| key.track != label(track))
                }),
                "expected no automatic marks on {track}",
            );
        }
        assert!(
            marks.iter().any(|relation| {
                relation
                    .incidence_key()
                    .is_some_and(|key| key.track == label("AB"))
            }),
            "non-polygon automatic marks remain",
        );
    }

    #[test]
    fn explicit_marks_are_shadowed_by_automatic_ones() {
        let mut project = project();
        project.marks.insert(
            MarkRelation::incidence(label("AB"), label("A")),
            MarkKind::Ignored,
        );
        let merged = merged_marks(&project);
        assert_eq!(
            merged.get(&MarkRelation::incidence(label("AB"), label("A"))),
            Some(&MarkOrigin::Automatic),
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

    #[test]
    fn feet_and_diameter_circles_contribute_automatic_marks() {
        let mut project = project();
        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label("P"),
                point: ProjectivePoint::real_affine(1.0, 3.0),
            })
            .expect("point");
        project
            .construction
            .apply(GeoCommand::AddPerpendicularFoot {
                label: label("foot"),
                point: label("P"),
                line: label("AB"),
            })
            .expect("foot");
        project
            .construction
            .apply(GeoCommand::AddCircleDiameter {
                label: label("circle"),
                first: label("A"),
                second: label("B"),
            })
            .expect("circle");
        let marks = automatic_marks(&project.construction);
        for (track, point) in [("AB", "foot"), ("circle", "A"), ("circle", "B")] {
            assert!(
                marks.contains(&MarkRelation::incidence(label(track), label(point))),
                "missing {point} on {track}",
            );
        }
    }

    #[test]
    fn circles_and_the_line_at_infinity_mark_the_circular_points() {
        let mut project = Project::default();
        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label("center"),
                point: ProjectivePoint::real_affine(0.0, 0.0),
            })
            .expect("center");
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("center"),
                radius: 2.0,
            })
            .expect("circle");
        let marks = automatic_marks(&project.construction);
        for point in [CIRCULAR_POINT_I, CIRCULAR_POINT_J] {
            for track in ["circle", LINE_AT_INFINITY] {
                assert!(
                    marks.contains(&MarkRelation::incidence(label(track), label(point))),
                    "missing {point} on {track}",
                );
            }
        }
    }

    #[test]
    fn marked_intersections_only_counts_actual_intersection_marks() {
        let mut project = Project::default();
        for (name, x, y) in [("A", -1.0, 0.0), ("B", 1.0, 0.0), ("center", 0.0, 0.0)] {
            project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: ProjectivePoint::real_affine(x, y),
                })
                .expect("point");
        }
        project
            .construction
            .apply(GeoCommand::AddLineThrough {
                label: label("line"),
                first: label("A"),
                second: label("B"),
            })
            .expect("line");
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("center"),
                radius: 2.0,
            })
            .expect("circle");
        assert_eq!(
            marked_intersections(&project, &label("line"), &label("circle")),
            Vec::new(),
        );
        assert_eq!(
            marked_intersections(&project, &label("circle"), &label(LINE_AT_INFINITY)),
            vec![label(CIRCULAR_POINT_I), label(CIRCULAR_POINT_J)],
        );
    }

    #[test]
    fn distant_circle_intersection_remains_a_known_mark_on_both_tracks() {
        let mut project = Project::default();
        for (name, x) in [("A", 1e9), ("B", 1e9 + 2.0)] {
            project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: ProjectivePoint::real_affine(x, 0.0),
                })
                .expect("point");
        }
        for (name, center) in [("c", "A"), ("d", "B")] {
            project
                .construction
                .apply(GeoCommand::AddCircleCenterRadius {
                    label: label(name),
                    center: label(center),
                    radius: 2.0,
                })
                .expect("circle");
        }
        project
            .construction
            .apply(GeoCommand::AddIntersection {
                label: label("E"),
                first: label("c"),
                second: label("d"),
                branch: 1,
            })
            .expect("intersection");
        assert_eq!(
            marked_intersections(&project, &label("c"), &label("d")),
            vec![label("E"), label(CIRCULAR_POINT_I), label(CIRCULAR_POINT_J)],
        );
    }

    #[test]
    fn marked_intersections_require_both_tracks_and_count_one_label_once() {
        let mut project = Project::default();
        for (name, x) in [("O", 0.0), ("A", 2.0), ("B", 4.0), ("X", -2.0)] {
            add_point(&mut project, name, x, 0.0);
        }
        project
            .construction
            .apply(GeoCommand::AddLineThrough {
                label: label("line"),
                first: label("A"),
                second: label("B"),
            })
            .expect("line");
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("O"),
                radius: 2.0,
            })
            .expect("circle");
        add_mark(&mut project, "circle", "X", MarkKind::Ignored);
        assert_eq!(
            marked_intersections(&project, &label("line"), &label("circle")),
            Vec::new(),
        );
        add_mark(&mut project, "line", "X", MarkKind::Ordinary);
        assert_eq!(
            marked_intersections(&project, &label("line"), &label("circle")),
            vec![label("X")],
        );
        add_mark(&mut project, "circle", "A", MarkKind::Ordinary);
        assert_eq!(
            marked_intersections(&project, &label("line"), &label("circle")),
            vec![label("A"), label("X")],
        );
    }

    #[test]
    fn marked_intersections_excludes_points_on_a_segment_extension() {
        let mut project = Project::default();
        for (name, x) in [("A", 0.0), ("B", 2.0), ("outside", -1.0)] {
            project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: ProjectivePoint::real_affine(x, 0.0),
                })
                .expect("point");
        }
        project
            .construction
            .apply(GeoCommand::AddSegment {
                label: label("segment"),
                start: label("A"),
                end: label("B"),
            })
            .expect("segment");
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("A"),
                radius: 1.0,
            })
            .expect("circle");
        apply_mark_command(
            &mut project,
            MarkCommand::Add {
                track: label("circle"),
                point: label("outside"),
                kind: MarkKind::Ordinary,
            },
        )
        .expect("mark");
        assert_eq!(
            marked_intersections(&project, &label("segment"), &label("circle")),
            Vec::new(),
        );
    }

    #[test]
    fn intersection_definition_automatically_marks_both_inputs_once() {
        let mut project = project();
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("A"),
                radius: 2.0,
            })
            .expect("circle");
        project
            .construction
            .apply(GeoCommand::AddIntersection {
                label: label("E"),
                first: label("AB"),
                second: label("circle"),
                branch: 1,
            })
            .expect("intersection");
        let marks = automatic_marks(&project.construction);
        for track in ["AB", "circle"] {
            assert!(marks.contains(&MarkRelation::incidence(label(track), label("E"))));
        }
        assert_eq!(
            marked_intersections(&project, &label("AB"), &label("circle")),
            vec![label("E")],
        );
    }

    #[test]
    fn undefined_intersection_definition_is_not_a_current_exclusion() {
        let mut project = project();
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("A"),
                radius: 2.0,
            })
            .expect("circle");
        project
            .construction
            .apply(GeoCommand::AddIntersection {
                label: label("E"),
                first: label("AB"),
                second: label("circle"),
                branch: 1,
            })
            .expect("intersection");
        assert_eq!(
            marked_intersections(&project, &label("AB"), &label("circle")),
            vec![label("E")],
        );
        project
            .construction
            .apply(GeoCommand::MovePoint {
                label: label("A"),
                point: ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into())
                    .expect("infinite point"),
            })
            .expect("make circle undefined");
        let snapshot = project.construction.evaluate().expect("snapshot");
        assert!(snapshot.object(&label("E")).is_none());
        assert_eq!(
            marked_intersections(&project, &label("AB"), &label("circle")),
            Vec::new(),
        );
        project
            .construction
            .apply(GeoCommand::MovePoint {
                label: label("A"),
                point: ProjectivePoint::real_affine(0.0, 0.0),
            })
            .expect("restore circle");
        assert_eq!(
            marked_intersections(&project, &label("AB"), &label("circle")),
            vec![label("E")],
        );
    }

    #[test]
    fn stale_manual_marks_rebind_the_remaining_intersection() {
        let mut project = project();
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("A"),
                radius: 2.0,
            })
            .expect("circle");
        add_point(&mut project, "X", 2.0, 0.0);
        for track in ["AB", "circle"] {
            add_mark(&mut project, track, "X", MarkKind::Ordinary);
        }
        assert_eq!(
            marked_intersections(&project, &label("AB"), &label("circle")),
            vec![label("X")],
        );
        project
            .construction
            .apply(GeoCommand::AddRemainingIntersection {
                label: label("R"),
                first: label("AB"),
                second: label("circle"),
                excluded: vec![label("X")],
                index: 1,
            })
            .expect("remaining intersection");
        project
            .construction
            .apply(GeoCommand::MovePoint {
                label: label("X"),
                point: ProjectivePoint::real_affine(2.0, 1.0),
            })
            .expect("move point off both loci");
        assert_eq!(
            marked_intersections(&project, &label("AB"), &label("circle")),
            vec![label("R")],
        );
        assert!(
            project
                .construction
                .evaluate()
                .expect("snapshot")
                .object(&label("R"))
                .is_some(),
        );
    }

    #[test]
    fn two_circles_share_only_their_actual_automatic_circular_marks() {
        let mut project = Project::default();
        for (name, x) in [("A", 0.0), ("B", 2.0)] {
            project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: ProjectivePoint::real_affine(x, 0.0),
                })
                .expect("point");
        }
        for (name, center) in [("c", "A"), ("d", "B")] {
            project
                .construction
                .apply(GeoCommand::AddCircleCenterRadius {
                    label: label(name),
                    center: label(center),
                    radius: 2.0,
                })
                .expect("circle");
        }
        assert_eq!(
            marked_intersections(&project, &label("c"), &label("d")),
            vec![label(CIRCULAR_POINT_I), label(CIRCULAR_POINT_J)],
        );
    }

    #[test]
    fn tangent_definitions_produce_verified_tangency_marks() {
        let mut project = Project::default();
        add_point(&mut project, "O", 0.0, 0.0);
        add_point(&mut project, "P", 2.0, 0.0);
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("O"),
                radius: 1.0,
            })
            .expect("circle");
        project
            .construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label("tangent"),
                point: label("P"),
                conic: label("circle"),
                index: 1,
            })
            .expect("tangent");

        assert!(
            automatic_tangency_marks(&project.construction)
                .contains(&MarkRelation::tangency(label("tangent"), label("circle"))),
        );
        assert!(
            automatic_marks(&project.construction)
                .contains(&MarkRelation::tangency(label("tangent"), label("circle"))),
        );
    }

    #[test]
    fn non_tangent_complex_and_undefined_geometry_produce_no_tangency_mark() {
        let mut project = Project::default();
        add_point(&mut project, "O", 0.0, 0.0);
        add_point(&mut project, "P", 2.0, 0.0);
        project
            .construction
            .apply(GeoCommand::AddCircleCenterRadius {
                label: label("circle"),
                center: label("O"),
                radius: 1.0,
            })
            .expect("circle");
        project
            .construction
            .apply(GeoCommand::AddLine {
                label: label("secant"),
                line: geodesic_core::ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into())
                    .expect("line"),
            })
            .expect("line");
        assert!(
            automatic_tangency_marks(&project.construction).is_empty(),
            "a secant must not be marked tangent",
        );

        project
            .construction
            .apply(GeoCommand::AddPoint {
                label: label("complex_p"),
                point: ProjectivePoint::new(
                    geodesic_core::ComplexCoordinate::new(2.0, 1.0),
                    geodesic_core::ComplexCoordinate::new(0.0, 0.0),
                    geodesic_core::ComplexCoordinate::new(1.0, 0.0),
                )
                .expect("complex point"),
            })
            .expect("complex point");
        project
            .construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label("complex_tangent"),
                point: label("complex_p"),
                conic: label("circle"),
                index: 1,
            })
            .expect("complex tangent");
        assert!(
            !automatic_tangency_marks(&project.construction).contains(&MarkRelation::tangency(
                label("complex_tangent"),
                label("circle")
            )),
            "complex tangent candidates are not automatic real marks",
        );

        project
            .construction
            .apply(GeoCommand::MovePoint {
                label: label("O"),
                point: ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into())
                    .expect("infinite center"),
            })
            .expect("undefined circle");
        assert!(
            !automatic_tangency_marks(&project.construction)
                .contains(&MarkRelation::tangency(label("tangent"), label("circle"))),
            "undefined conics must recover without an automatic mark",
        );
    }
}
