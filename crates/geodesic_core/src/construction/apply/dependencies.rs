use crate::Label;

use super::super::ObjectDefinition;

impl ObjectDefinition {
    /// Returns the construction objects this definition reads.
    ///
    /// Labels may be repeated and their order is not guaranteed. Group and
    /// peer metadata do not represent evaluation dependencies.
    #[must_use]
    pub fn dependencies(&self) -> Vec<&Label> {
        definition_dependencies(self)
    }
}

pub(super) fn definition_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_) => Vec::new(),
        ObjectDefinition::FilledPolygon { .. }
        | ObjectDefinition::PolygonArea { .. }
        | ObjectDefinition::TranslatedPolygon { .. }
        | ObjectDefinition::RegularPolygon { .. }
        | ObjectDefinition::RegularPolygonVertex { .. } => polygon_dependencies(definition),
        ObjectDefinition::LineThrough { .. }
        | ObjectDefinition::Intersection { .. }
        | ObjectDefinition::Segment { .. }
        | ObjectDefinition::Vector { .. }
        | ObjectDefinition::Midpoint { .. }
        | ObjectDefinition::TriangleCenter { .. }
        | ObjectDefinition::EtcCenter { .. }
        | ObjectDefinition::PerpendicularBisector { .. }
        | ObjectDefinition::AngleBisector { .. }
        | ObjectDefinition::LineAngleBisector { .. }
        | ObjectDefinition::ParallelThrough { .. }
        | ObjectDefinition::PerpendicularThrough { .. }
        | ObjectDefinition::PerpendicularFoot { .. }
        | ObjectDefinition::Ray { .. }
        | ObjectDefinition::PointOnLocus { .. } => straight_dependencies(definition),
        ObjectDefinition::CircleCenterPoint { .. }
        | ObjectDefinition::CircleDiameter { .. }
        | ObjectDefinition::CircleCenterRadius { .. }
        | ObjectDefinition::CircleThreePoints { .. }
        | ObjectDefinition::ConicFivePoints { .. }
        | ObjectDefinition::EllipseFociPoint { .. }
        | ObjectDefinition::HyperbolaFociPoint { .. }
        | ObjectDefinition::ParabolaFocusDirectrix { .. }
        | ObjectDefinition::ConicCenter { .. }
        | ObjectDefinition::PoleFromLine { .. }
        | ObjectDefinition::PolarFromPoint { .. }
        | ObjectDefinition::PolarConic { .. }
        | ObjectDefinition::TangentAtPoint { .. }
        | ObjectDefinition::TangentPoint { .. }
        | ObjectDefinition::TangentFromPoint { .. }
        | ObjectDefinition::CommonTangent { .. } => conic_dependencies(definition),
        ObjectDefinition::CircularArc { .. }
        | ObjectDefinition::CircularSector { .. }
        | ObjectDefinition::Semicircle { .. } => curve_dependencies(definition),
        ObjectDefinition::RemainingIntersection { .. }
        | ObjectDefinition::RemainingTangentFromPoint { .. }
        | ObjectDefinition::RemainingCommonTangent { .. }
        | ObjectDefinition::Transformed { .. } => compound_dependencies(definition),
    }
}

fn polygon_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::FilledPolygon { vertices } => vertices.iter().collect(),
        ObjectDefinition::PolygonArea { polygon }
        | ObjectDefinition::TranslatedPolygon { polygon, .. }
        | ObjectDefinition::RegularPolygonVertex { polygon, .. } => vec![polygon],
        ObjectDefinition::RegularPolygon { first, second, .. } => vec![first, second],
        _ => unreachable!("definition_dependencies routes only polygons here"),
    }
}

fn straight_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::LineThrough { first, second }
        | ObjectDefinition::Intersection { first, second, .. }
        | ObjectDefinition::Segment {
            start: first,
            end: second,
        }
        | ObjectDefinition::Vector {
            start: first,
            end: second,
        }
        | ObjectDefinition::Midpoint { first, second }
        | ObjectDefinition::PerpendicularBisector { first, second }
        | ObjectDefinition::LineAngleBisector { first, second, .. } => vec![first, second],
        ObjectDefinition::TriangleCenter {
            first,
            second,
            third,
            ..
        }
        | ObjectDefinition::EtcCenter {
            first,
            second,
            third,
            ..
        } => vec![first, second, third],
        ObjectDefinition::ParallelThrough { point, line }
        | ObjectDefinition::PerpendicularThrough { point, line }
        | ObjectDefinition::PerpendicularFoot { point, line } => vec![point, line],
        ObjectDefinition::Ray { origin, through } => vec![origin, through],
        ObjectDefinition::PointOnLocus { locus, .. } => vec![locus],
        ObjectDefinition::AngleBisector {
            first,
            vertex,
            second,
        } => vec![first, vertex, second],
        _ => unreachable!("definition_dependencies routes only straight objects here"),
    }
}

fn conic_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::CircleCenterPoint { center, point } => vec![center, point],
        ObjectDefinition::CircleDiameter { first, second }
        | ObjectDefinition::CommonTangent { first, second, .. } => vec![first, second],
        ObjectDefinition::CircleCenterRadius { center, .. } => vec![center],
        ObjectDefinition::CircleThreePoints {
            first,
            second,
            third,
        } => vec![first, second, third],
        ObjectDefinition::ConicFivePoints {
            first,
            second,
            third,
            fourth,
            fifth,
        } => vec![first, second, third, fourth, fifth],
        ObjectDefinition::EllipseFociPoint {
            first_focus,
            second_focus,
            point,
        }
        | ObjectDefinition::HyperbolaFociPoint {
            first_focus,
            second_focus,
            point,
        } => vec![first_focus, second_focus, point],
        ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => vec![focus, directrix],
        ObjectDefinition::ConicCenter { conic } => vec![conic],
        ObjectDefinition::PoleFromLine { line, conic }
        | ObjectDefinition::TangentPoint {
            tangent: line,
            conic,
        } => vec![line, conic],
        ObjectDefinition::PolarFromPoint { point, conic }
        | ObjectDefinition::TangentAtPoint { point, conic }
        | ObjectDefinition::TangentFromPoint { point, conic, .. } => vec![point, conic],
        ObjectDefinition::PolarConic {
            reference, target, ..
        } => vec![reference, target],
        _ => unreachable!("definition_dependencies routes only conics here"),
    }
}

fn curve_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::CircularArc { center, start, end }
        | ObjectDefinition::CircularSector { center, start, end } => {
            vec![center, start, end]
        }
        ObjectDefinition::Semicircle { start, end } => vec![start, end],
        _ => unreachable!("definition_dependencies routes only curves here"),
    }
}

fn compound_dependencies(definition: &ObjectDefinition) -> Vec<&Label> {
    match definition {
        ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            ..
        }
        | ObjectDefinition::RemainingCommonTangent {
            first,
            second,
            excluded,
            ..
        } => {
            let mut dependencies = vec![first, second];
            dependencies.extend(excluded);
            dependencies
        }
        ObjectDefinition::RemainingTangentFromPoint {
            point,
            conic,
            excluded,
            ..
        } => {
            let mut dependencies = vec![point, conic];
            dependencies.extend(excluded);
            dependencies
        }
        ObjectDefinition::Transformed { object, transform } => {
            let mut dependencies = vec![object];
            dependencies.extend(transform.dependencies());
            dependencies
        }
        _ => unreachable!("definition_dependencies routes only compound objects here"),
    }
}

/// Geometric kind of an object accepted by intersection commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IntersectableKind {
    /// A line, segment, or ray.
    Straight,
    /// A conic.
    Conic,
}

pub(super) fn is_supporting_line(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::FreeLine(_)
            | ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::AngleBisector { .. }
            | ObjectDefinition::LineAngleBisector { .. }
            | ObjectDefinition::PolarFromPoint { .. }
            | ObjectDefinition::TangentAtPoint { .. }
            | ObjectDefinition::TangentFromPoint { .. }
            | ObjectDefinition::CommonTangent { .. }
            | ObjectDefinition::RemainingTangentFromPoint { .. }
            | ObjectDefinition::RemainingCommonTangent { .. }
            | ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. },
    )
}

pub(super) fn is_conic(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleDiameter { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. }
            | ObjectDefinition::ConicFivePoints { .. }
            | ObjectDefinition::EllipseFociPoint { .. }
            | ObjectDefinition::HyperbolaFociPoint { .. }
            | ObjectDefinition::ParabolaFocusDirectrix { .. }
            | ObjectDefinition::PolarConic { .. },
    )
}

/// Whether a definition always evaluates to a point.
pub(super) fn is_point_definition(definition: &ObjectDefinition) -> bool {
    matches!(
        definition,
        ObjectDefinition::FreePoint(_)
            | ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::TriangleCenter { .. }
            | ObjectDefinition::EtcCenter { .. }
            | ObjectDefinition::PerpendicularFoot { .. }
            | ObjectDefinition::PointOnLocus { .. }
            | ObjectDefinition::ConicCenter { .. }
            | ObjectDefinition::PoleFromLine { .. }
            | ObjectDefinition::TangentPoint { .. }
            | ObjectDefinition::RegularPolygonVertex { .. },
    )
}

/// Whether a definition evaluates to an object with a straight direction that
/// can stand for its point at infinity.
pub(super) fn is_directional_definition(definition: &ObjectDefinition) -> bool {
    is_supporting_line(definition) || matches!(definition, ObjectDefinition::Vector { .. })
}
