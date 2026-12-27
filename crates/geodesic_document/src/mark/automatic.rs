use std::collections::{BTreeMap, BTreeSet};

use geodesic_core::{
    CIRCULAR_POINT_I, CIRCULAR_POINT_J, Construction, GeometricObject, LINE_AT_INFINITY, Label,
    ObjectDefinition, Renderability,
};

use super::{MarkOrigin, MarkRelation};
use crate::Project;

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
            ObjectDefinition::TangentAtPoint { conic, .. }
            | ObjectDefinition::TangentFromPoint { conic, .. }
            | ObjectDefinition::RemainingTangentFromPoint { conic, .. } => {
                vec![(label, conic)]
            }
            ObjectDefinition::CommonTangent { first, second, .. } => {
                vec![(label, first), (label, second)]
            }
            ObjectDefinition::RemainingCommonTangent { first, second, .. } => {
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
        | Def::HyperbolaFociPoint { point, .. }
        | Def::TangentAtPoint { point, .. }
        | Def::TangentFromPoint { point, .. }
        | Def::RemainingTangentFromPoint { point, .. } => push(marks, label, point),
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

#[cfg(test)]
mod tests {
    use super::automatic_marks;
    use crate::Project;
    use crate::mark::MarkRelation;
    use geodesic_core::{GeoCommand, Label, ProjectivePoint};

    fn label(value: &str) -> Label {
        Label::parse(value).expect("label")
    }

    #[test]
    fn point_tangent_definition_marks_external_point_and_conic_separately() {
        let mut project = Project::default();
        for (name, x, y) in [("O", 0.0, 0.0), ("A", 1.0, 0.0), ("P", 2.0, 0.0)] {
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
        let marks = automatic_marks(&project.construction);
        assert!(marks.contains(&MarkRelation::incidence(label("tangent"), label("P"))));
        assert!(marks.contains(&MarkRelation::tangency(label("tangent"), label("circle"))));
    }
}
