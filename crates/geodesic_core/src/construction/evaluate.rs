#![cfg_attr(
    dylint_lib = "perfectionist",
    expect(
        perfectionist::overly_long_file,
        reason = "Evaluation routing and shared helpers form one construction boundary."
    )
)]

use crate::projective::{
    angle_bisector, line_angle_bisector, line_through, midpoint, parallel_through,
    perpendicular_bisector, perpendicular_foot, perpendicular_through, real_affine_point,
    triangle_center,
};
use crate::{
    ComplexCoordinate, EvaluationError, Label, ProjectiveError, ProjectiveLine, ProjectivePoint,
    STANDARD_PRECISION,
};
use std::collections::BTreeMap;

mod basic;
mod cache;
mod centers;
mod common_tangent;
mod errors;
mod intersections;
mod point_tangent;
mod polar_conic;
mod snapshot;

use super::supporting_locus::SupportingLocus;
use super::transform::{ComplexAffineTransform, TransformDefinition, TransformError};
use super::{
    AffineCircularArc, AffineCircularSector, AffineRay, AffineSegment, AffineVector, BranchMemory,
    ComplexProjectiveConic, Construction, GeometricObject, GeometrySnapshot, ObjectDefinition,
};
use errors::{is_recoverably_undefined, projective_error};

/// Uses the finite contact's polar as a continuous representative of a tangent.
fn orient_tangent(conic: &ComplexProjectiveConic, line: ProjectiveLine) -> ProjectiveLine {
    let Some(contact) = conic
        .tangent_point(line)
        .ok()
        .map(real_affine_point)
        .and_then(Result::ok)
    else {
        return line;
    };
    conic.polar_line(contact.projective()).unwrap_or(line)
}

/// State shared by one evaluation pass.
///
/// Besides the evaluated objects it memoizes work that several dependent
/// objects reuse: a polygon's vertex table and the intersection solutions of
/// one ordered object pair.
#[derive(Default)]
struct EvaluationContext {
    /// Evaluated objects by label.
    objects: BTreeMap<Label, GeometricObject>,
    /// Recoverable failures by label.
    undefined: BTreeMap<Label, EvaluationError>,
    /// Intermediate results shared by all dependent definitions in this pass.
    cache: cache::ComputationCache,
    branches: BranchMemory,
}
impl Construction {
    fn evaluation_context(&self) -> EvaluationContext {
        EvaluationContext {
            branches: self.branches.clone(),
            ..EvaluationContext::default()
        }
    }

    /// Evaluates all construction definitions into an immutable snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] for structurally invalid construction data.
    /// Recoverable geometric degeneracies are recorded per object and omitted
    /// from [`GeometrySnapshot::iter`].
    pub fn evaluate(&self) -> Result<GeometrySnapshot, EvaluationError> {
        let (snapshot, _) = self.evaluate_with_branches()?;
        Ok(snapshot)
    }

    fn evaluate_with_branches(&self) -> Result<(GeometrySnapshot, BranchMemory), EvaluationError> {
        let mut context = self.evaluation_context();
        for label in self.builtins.keys().chain(self.definitions.keys()) {
            if context.objects.contains_key(label) || context.undefined.contains_key(label) {
                continue;
            }
            match self.evaluate_label(label, &mut context) {
                Ok(object) => {
                    context.objects.insert(label.clone(), object);
                }
                Err(error) if is_recoverably_undefined(&error) => {
                    context.undefined.insert(label.clone(), error);
                }
                Err(error) => return Err(error),
            }
        }
        Ok((
            GeometrySnapshot {
                objects: context.objects,
                undefined: context.undefined,
            },
            context.branches,
        ))
    }

    #[cfg_attr(
        dylint_lib = "perfectionist",
        expect(
            perfectionist::overly_long_function,
            reason = "Branch cache invalidation keeps all construction families synchronized."
        )
    )]
    pub(super) fn refresh_branches(&mut self) {
        if self.definitions.values().any(|definition| {
            matches!(
                definition,
                ObjectDefinition::Intersection { .. }
                    | ObjectDefinition::RemainingIntersection { .. }
                    | ObjectDefinition::TangentFromPoint { .. }
                    | ObjectDefinition::CommonTangent { .. }
                    | ObjectDefinition::RemainingTangentFromPoint { .. }
                    | ObjectDefinition::RemainingCommonTangent { .. },
            )
        }) && let Ok((_, branches)) = self.evaluate_with_branches()
        {
            self.branches = branches;
        }
        self.branches.pairs.retain(|(first, second), _| {
            self.definitions.values().any(|definition| {
                matches!(
                    definition,
                    ObjectDefinition::Intersection { first: a, second: b, .. }
                        | ObjectDefinition::RemainingIntersection { first: a, second: b, .. }
                        if (a == first && b == second) || (a == second && b == first),
                )
            })
        });
        self.branches.common_tangents.retain(|(first, second), _| {
            self.definitions.values().any(|definition| {
                matches!(
                    definition,
                    ObjectDefinition::CommonTangent {
                        first: a,
                        second: b,
                        ..
                    }
                    | ObjectDefinition::RemainingCommonTangent {
                        first: a,
                        second: b,
                        ..
                    } if (a == first && b == second) || (a == second && b == first),
                )
            })
        });
        self.branches.point_tangents.retain(|(point, conic), _| {
            self.definitions.values().any(|definition| {
                matches!(
                    definition,
                    ObjectDefinition::TangentFromPoint {
                        point: saved_point,
                        conic: saved_conic,
                        ..
                    }
                    | ObjectDefinition::RemainingTangentFromPoint {
                        point: saved_point,
                        conic: saved_conic,
                        ..
                    } if saved_point == point && saved_conic == conic,
                )
            })
        });
    }

    fn evaluate_label(
        &self,
        label: &Label,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        if let Some(object) = context.objects.get(label) {
            return Ok(object.clone());
        }
        if let Some(error) = context.undefined.get(label) {
            return Err(error.clone());
        }
        let definition =
            self.definition(label)
                .ok_or_else(|| EvaluationError::MissingDependency {
                    label: label.clone(),
                    dependency: label.clone(),
                })?;
        let object = self.evaluate_definition(label, definition, context)?;
        context.objects.insert(label.clone(), object.clone());
        Ok(object)
    }

    /// Evaluates one definition by routing it to its family.
    fn evaluate_definition(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::FreePoint(point) => Ok(GeometricObject::Point(*point)),
            ObjectDefinition::FreeLine(line) => Ok(GeometricObject::Line(*line)),
            _ => self.evaluate_dependent_definition(label, definition, context),
        }
    }

    #[cfg_attr(
        dylint_lib = "perfectionist",
        expect(
            perfectionist::overly_long_function,
            reason = "The exhaustive definition router preserves one evaluation entry point."
        )
    )]
    fn evaluate_dependent_definition(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. }
            | ObjectDefinition::AngleBisector { .. }
            | ObjectDefinition::LineAngleBisector { .. }
            | ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. }
            | ObjectDefinition::Vector { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::EtcCenter { .. }
            | ObjectDefinition::TriangleCenter { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::PerpendicularFoot { .. }
            | ObjectDefinition::PointOnLocus { .. }
            | ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleDiameter { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. } => {
                self.evaluate_basic_dependent(label, definition, context)
            }
            ObjectDefinition::ConicFivePoints { .. }
            | ObjectDefinition::EllipseFociPoint { .. }
            | ObjectDefinition::HyperbolaFociPoint { .. }
            | ObjectDefinition::ParabolaFocusDirectrix { .. }
            | ObjectDefinition::ConicCenter { .. }
            | ObjectDefinition::PoleFromLine { .. }
            | ObjectDefinition::PolarFromPoint { .. }
            | ObjectDefinition::PolarConic { .. }
            | ObjectDefinition::TangentPoint { .. }
            | ObjectDefinition::TangentFromPoint { .. }
            | ObjectDefinition::TangentAtPoint { .. }
            | ObjectDefinition::CommonTangent { .. }
            | ObjectDefinition::RemainingTangentFromPoint { .. }
            | ObjectDefinition::RemainingCommonTangent { .. } => {
                self.evaluate_conic_or_tangent(label, definition, context)
            }
            ObjectDefinition::CircularArc { .. }
            | ObjectDefinition::CircularSector { .. }
            | ObjectDefinition::Semicircle { .. } => self.evaluate_arcs(label, definition, context),
            ObjectDefinition::FilledPolygon { .. }
            | ObjectDefinition::TranslatedPolygon { .. }
            | ObjectDefinition::PolygonArea { .. }
            | ObjectDefinition::RegularPolygon { .. }
            | ObjectDefinition::RegularPolygonVertex { .. }
            | ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. }
            | ObjectDefinition::Transformed { .. } => {
                self.evaluate_complex_dependent(label, definition, context)
            }
            _ => unreachable!("only dependent objects are routed here"),
        }
    }

    /// Evaluates definitions derived from other construction objects.
    fn evaluate_derived(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. } => {
                self.evaluate_intersection(label, definition, context)
            }
            ObjectDefinition::Transformed { .. } => {
                self.evaluate_transformed(label, definition, context)
            }
            _ => unreachable!("evaluate_derived routes only derived definitions here"),
        }
    }

    /// Evaluates lines defined by points or other loci.
    fn evaluate_straight_lines(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::LineThrough { first, second } => Ok(GeometricObject::Line(
                line_through(
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::ParallelThrough { point, line } => Ok(GeometricObject::Line(
                parallel_through(
                    self.point_dependency(label, point, context)?,
                    self.supporting_locus_dependency(label, line, context)?
                        .line()
                        .map_err(|source| projective_error(label, source))?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::PerpendicularThrough { point, line } => Ok(GeometricObject::Line(
                perpendicular_through(
                    self.point_dependency(label, point, context)?,
                    self.supporting_locus_dependency(label, line, context)?
                        .line()
                        .map_err(|source| projective_error(label, source))?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            _ => unreachable!("evaluate_straight_lines routes only straight lines here"),
        }
    }

    /// Evaluates the angle bisectors of points or supporting lines.
    fn evaluate_angle_bisectors(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::AngleBisector {
                first,
                vertex,
                second,
            } => Ok(GeometricObject::Line(
                angle_bisector(
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, vertex, context)?,
                    self.point_dependency(label, second, context)?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::LineAngleBisector {
                first,
                second,
                branch,
                ..
            } => Ok(GeometricObject::Line(
                line_angle_bisector(
                    self.supporting_locus_dependency(label, first, context)?
                        .line()
                        .map_err(|source| projective_error(label, source))?,
                    self.supporting_locus_dependency(label, second, context)?
                        .line()
                        .map_err(|source| projective_error(label, source))?,
                    matches!(branch, super::LineAngleBisectorBranch::Difference),
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            _ => unreachable!("evaluate_angle_bisectors routes only angle bisectors here"),
        }
    }

    /// Evaluates bounded or directional loci.
    fn evaluate_bounded(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::Segment { start, end } => {
                let (start, end) = self.affine_pair(label, start, end, context)?;
                Ok(GeometricObject::Segment(AffineSegment { start, end }))
            }
            ObjectDefinition::Ray { origin, through } => {
                let (origin, through) = self.affine_pair(label, origin, through, context)?;
                Ok(GeometricObject::Ray(AffineRay { origin, through }))
            }
            ObjectDefinition::Vector { start, end } => {
                let (start, end) = self.affine_pair(label, start, end, context)?;
                Ok(GeometricObject::Vector(AffineVector { start, end }))
            }
            ObjectDefinition::Midpoint { first, second } => Ok(GeometricObject::Point(
                self.midpoint_dependency(label, first, second, context)?,
            )),
            ObjectDefinition::TriangleCenter { .. } | ObjectDefinition::EtcCenter { .. } => {
                self.evaluate_triangle_center(label, definition, context)
            }
            ObjectDefinition::PerpendicularBisector { first, second } => Ok(GeometricObject::Line(
                perpendicular_bisector(
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::PerpendicularFoot { point, line } => Ok(GeometricObject::Point(
                perpendicular_foot(
                    self.point_dependency(label, point, context)?,
                    self.supporting_locus_dependency(label, line, context)?
                        .line()
                        .map_err(|source| projective_error(label, source))?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::PointOnLocus { locus, parameter } => Ok(GeometricObject::Point(
                self.supporting_locus_dependency(label, locus, context)?
                    .point_at(*parameter)
                    .map_err(|source| projective_error(label, source))?,
            )),
            _ => unreachable!("evaluate_bounded routes only bounded loci here"),
        }
    }

    /// Evaluates circles defined by a center and a point, radius, or three
    /// points.
    fn evaluate_circles(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::CircleCenterPoint { center, point } => Ok(GeometricObject::Conic(
                ComplexProjectiveConic::circle_center_point(
                    self.point_dependency(label, center, context)?,
                    self.point_dependency(label, point, context)?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::CircleDiameter { first, second } => Ok(GeometricObject::Conic(
                ComplexProjectiveConic::circle_diameter(
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::CircleCenterRadius { center, radius } => Ok(GeometricObject::Conic(
                ComplexProjectiveConic::circle_center_radius(
                    self.point_dependency(label, center, context)?,
                    *radius,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::CircleThreePoints {
                first,
                second,
                third,
            } => Ok(GeometricObject::Conic(
                ComplexProjectiveConic::circle_three_points(
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
                    self.point_dependency(label, third, context)?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            _ => unreachable!("evaluate_circles routes only circles here"),
        }
    }

    /// Evaluates conics defined by points, foci, or a focus and directrix.
    fn evaluate_conic_points(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::ConicFivePoints {
                first,
                second,
                third,
                fourth,
                fifth,
            } => Ok(GeometricObject::Conic(
                ComplexProjectiveConic::through_five_points([
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
                    self.point_dependency(label, third, context)?,
                    self.point_dependency(label, fourth, context)?,
                    self.point_dependency(label, fifth, context)?,
                ])
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::EllipseFociPoint {
                first_focus,
                second_focus,
                point,
            } => {
                self.foci_conic_dependency(label, first_focus, second_focus, point, context, false)
            }
            ObjectDefinition::HyperbolaFociPoint {
                first_focus,
                second_focus,
                point,
            } => self.foci_conic_dependency(label, first_focus, second_focus, point, context, true),
            ObjectDefinition::ParabolaFocusDirectrix { focus, directrix } => {
                Ok(GeometricObject::Conic(
                    ComplexProjectiveConic::parabola_focus_directrix(
                        self.point_dependency(label, focus, context)?,
                        self.supporting_locus_dependency(label, directrix, context)?
                            .line()
                            .map_err(|source| projective_error(label, source))?,
                    )
                    .map_err(|source| projective_error(label, source))?,
                ))
            }
            ObjectDefinition::ConicCenter { .. } => {
                self.evaluate_conic_center(label, definition, context)
            }
            ObjectDefinition::PoleFromLine { .. }
            | ObjectDefinition::PolarFromPoint { .. }
            | ObjectDefinition::TangentPoint { .. } => {
                self.evaluate_dual_conic_point(label, definition, context)
            }
            _ => unreachable!("evaluate_conic_points routes only point-defined conics here"),
        }
    }

    fn evaluate_dual_conic_point(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::PoleFromLine { line, conic } => {
                let line = self
                    .supporting_locus_dependency(label, line, context)?
                    .line()
                    .map_err(|source| projective_error(label, source))?;
                let conic = self.conic_dependency(label, conic, context)?;
                Ok(GeometricObject::Point(
                    conic
                        .pole_point(line)
                        .map_err(|source| projective_error(label, source))?,
                ))
            }
            ObjectDefinition::PolarFromPoint { point, conic } => {
                let point = self.point_dependency(label, point, context)?;
                let conic = self.conic_dependency(label, conic, context)?;
                Ok(GeometricObject::Line(
                    conic
                        .polar_line(point)
                        .map_err(|source| projective_error(label, source))?,
                ))
            }
            ObjectDefinition::TangentAtPoint { point, conic } => {
                let point = self.point_dependency(label, point, context)?;
                let conic = self.conic_dependency(label, conic, context)?;
                Ok(GeometricObject::Line(
                    conic
                        .polar_line(point)
                        .map_err(|source| projective_error(label, source))?,
                ))
            }
            ObjectDefinition::TangentPoint { tangent, conic } => {
                let tangent = self
                    .supporting_locus_dependency(label, tangent, context)?
                    .line()
                    .map_err(|source| projective_error(label, source))?;
                let conic = self.conic_dependency(label, conic, context)?;
                Ok(GeometricObject::Point(
                    conic
                        .tangent_point(tangent)
                        .map_err(|source| projective_error(label, source))?,
                ))
            }
            _ => unreachable!("evaluate_dual_conic_point routes only dual definitions here"),
        }
    }

    /// Evaluates a canonical tangent candidate as a line.
    #[cfg_attr(
        dylint_lib = "perfectionist",
        expect(
            perfectionist::overly_long_function,
            reason = "Ordinary and remaining tangent definitions share one stable-slot evaluator."
        )
    )]
    fn evaluate_tangent(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        let (candidates, index) = match definition {
            ObjectDefinition::TangentFromPoint {
                point,
                conic,
                index,
            } => {
                let point_label = point;
                let conic_label = conic;
                let point = self.point_dependency(label, point_label, context)?;
                let conic = self.conic_dependency(label, conic_label, context)?;
                (
                    point_tangent::stable_point_tangent_candidates(
                        label,
                        point_label,
                        conic_label,
                        point,
                        &conic,
                        context,
                    )?,
                    *index,
                )
            }
            ObjectDefinition::CommonTangent {
                first: first_label,
                second: second_label,
                index,
            } => {
                let first = self.conic_dependency(label, first_label, context)?;
                let second = self.conic_dependency(label, second_label, context)?;
                (
                    common_tangent::stable_common_tangent_candidates(
                        label,
                        first_label,
                        second_label,
                        &first,
                        &second,
                        context,
                    )?,
                    *index,
                )
            }
            ObjectDefinition::RemainingTangentFromPoint {
                point,
                conic,
                excluded,
                index,
            } => {
                let point_label = point;
                let conic_label = conic;
                let point = self.point_dependency(label, point_label, context)?;
                let conic = self.conic_dependency(label, conic_label, context)?;
                let candidates = point_tangent::stable_point_tangent_candidates(
                    label,
                    point_label,
                    conic_label,
                    point,
                    &conic,
                    context,
                )?;
                (
                    self.remaining_tangent_slots(label, candidates, excluded, context)?
                        .into_iter()
                        .map(Some)
                        .collect(),
                    *index,
                )
            }
            ObjectDefinition::RemainingCommonTangent {
                first: first_label,
                second: second_label,
                excluded,
                index,
            } => {
                let first = self.conic_dependency(label, first_label, context)?;
                let second = self.conic_dependency(label, second_label, context)?;
                let candidates = common_tangent::stable_common_tangent_candidates(
                    label,
                    first_label,
                    second_label,
                    &first,
                    &second,
                    context,
                )?;
                (
                    self.remaining_tangent_slots(label, candidates, excluded, context)?
                        .into_iter()
                        .map(Some)
                        .collect(),
                    *index,
                )
            }
            _ => unreachable!("evaluate_tangent receives only tangent definitions"),
        };
        select_tangent_candidate(label, &candidates, index).map(GeometricObject::Line)
    }

    /// Returns point/conic tangent slots after consuming excluded tangent
    /// lines by nearest stable candidate occurrence.
    ///
    /// The returned indices are one-based positions in the remaining view.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] when a dependency is undefined, is not a
    /// supporting line, or an exclusion has no remaining candidate.
    pub fn remaining_tangent_candidates(
        &self,
        point: &Label,
        conic: &Label,
        excluded: &[Label],
    ) -> Result<Vec<(u32, ProjectiveLine)>, EvaluationError> {
        let mut context = self.evaluation_context();
        let point_value = self.point_dependency(point, point, &mut context)?;
        let conic_value = self.conic_dependency(point, conic, &mut context)?;
        let candidates = point_tangent::stable_point_tangent_candidates(
            point,
            point,
            conic,
            point_value,
            &conic_value,
            &mut context,
        )?;
        self.remaining_tangent_slots(point, candidates, excluded, &mut context)
            .map(|slots| {
                slots
                    .into_iter()
                    .enumerate()
                    .map(|(index, line)| (u32::try_from(index + 1).unwrap_or(u32::MAX), line))
                    .collect()
            })
    }

    /// Returns common-tangent slots after consuming excluded tangent lines by
    /// nearest stable candidate occurrence.
    ///
    /// The returned indices are one-based positions in the remaining view.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] when a dependency is undefined, is not a
    /// supporting line, or an exclusion has no remaining candidate.
    pub fn remaining_common_tangent_candidates(
        &self,
        first: &Label,
        second: &Label,
        excluded: &[Label],
    ) -> Result<Vec<(u32, ProjectiveLine)>, EvaluationError> {
        let mut context = self.evaluation_context();
        let first_value = self.conic_dependency(first, first, &mut context)?;
        let second_value = self.conic_dependency(first, second, &mut context)?;
        let candidates = common_tangent::stable_common_tangent_candidates(
            first,
            first,
            second,
            &first_value,
            &second_value,
            &mut context,
        )?;
        self.remaining_tangent_slots(first, candidates, excluded, &mut context)
            .map(|slots| {
                slots
                    .into_iter()
                    .enumerate()
                    .map(|(index, line)| (u32::try_from(index + 1).unwrap_or(u32::MAX), line))
                    .collect()
            })
    }

    /// Removes the nearest stable tangent occurrence for each excluded line.
    fn remaining_tangent_slots(
        &self,
        label: &Label,
        candidates: Vec<Option<ProjectiveLine>>,
        excluded: &[Label],
        context: &mut EvaluationContext,
    ) -> Result<Vec<ProjectiveLine>, EvaluationError> {
        let mut remaining: Vec<_> = candidates.into_iter().flatten().collect();
        for dependency in excluded {
            let line = self
                .supporting_locus_dependency(label, dependency, context)?
                .line()
                .map_err(|source| projective_error(label, source))?;
            let Some(index) = remaining
                .iter()
                .enumerate()
                .min_by(|(left_index, left), (right_index, right)| {
                    tangent_distance(line, **left)
                        .total_cmp(&tangent_distance(line, **right))
                        .then_with(|| left_index.cmp(right_index))
                })
                .map(|(index, _)| index)
            else {
                return Err(projective_error(
                    label,
                    ProjectiveError::IntersectionBranchMissing,
                ));
            };
            remaining.remove(index);
        }
        Ok(remaining)
    }

    /// Evaluates the conic through two foci and a point.
    fn foci_conic_dependency(
        &self,
        label: &Label,
        first_focus: &Label,
        second_focus: &Label,
        point: &Label,
        context: &mut EvaluationContext,
        hyperbolic: bool,
    ) -> Result<GeometricObject, EvaluationError> {
        let first_focus = self.point_dependency(label, first_focus, context)?;
        let second_focus = self.point_dependency(label, second_focus, context)?;
        let point = self.point_dependency(label, point, context)?;
        let conic = if hyperbolic {
            ComplexProjectiveConic::hyperbola_foci_point(first_focus, second_focus, point)
        } else {
            ComplexProjectiveConic::ellipse_foci_point(first_focus, second_focus, point)
        }
        .map_err(|source| projective_error(label, source))?;
        Ok(GeometricObject::Conic(conic))
    }

    /// Evaluates the center of a conic.
    fn evaluate_conic_center(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        let ObjectDefinition::ConicCenter { conic } = definition else {
            unreachable!("evaluate_conic_center receives only conic centers");
        };
        match self
            .evaluate_label(conic, context)
            .map_err(|error| dependency_error(label, conic, error))?
        {
            GeometricObject::Conic(conic) => Ok(GeometricObject::Point(
                conic
                    .center()
                    .map_err(|source| projective_error(label, source))?,
            )),
            _ => Err(EvaluationError::WrongDependencyKind {
                label: label.clone(),
                dependency: conic.clone(),
                expected: "conic",
            }),
        }
    }

    /// Evaluates circular arcs, sectors, and semicircles.
    fn evaluate_arcs(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::CircularArc { center, start, end } => {
                let (center, start, end) =
                    self.affine_triple(label, center, start, end, context)?;
                Ok(GeometricObject::CircularArc(AffineCircularArc {
                    center,
                    start,
                    end,
                }))
            }
            ObjectDefinition::CircularSector { center, start, end } => {
                let (center, start, end) =
                    self.affine_triple(label, center, start, end, context)?;
                Ok(GeometricObject::CircularSector(AffineCircularSector {
                    center,
                    start,
                    end,
                }))
            }
            ObjectDefinition::Semicircle { start, end } => {
                let (start, end) = self.affine_pair(label, start, end, context)?;
                Ok(GeometricObject::CircularArc(AffineCircularArc {
                    center: crate::RealAffinePoint {
                        x: start.x.midpoint(end.x),
                        y: start.y.midpoint(end.y),
                    },
                    start,
                    end,
                }))
            }
            _ => unreachable!("evaluate_arcs routes only arcs here"),
        }
    }

    /// Evaluates polygons, polygon areas, and polygon vertices.
    fn evaluate_polygon(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::FilledPolygon { vertices } => Ok(GeometricObject::FilledPolygon(
                self.filled_polygon_from_vertices(label, vertices, context)?,
            )),
            ObjectDefinition::TranslatedPolygon { polygon, dx, dy } => {
                let source = self.filled_polygon_dependency(label, polygon, context)?;
                Ok(GeometricObject::FilledPolygon(
                    source
                        .translated(*dx, *dy)
                        .map_err(|source| EvaluationError::Polygon {
                            label: label.clone(),
                            source,
                        })?,
                ))
            }
            ObjectDefinition::PolygonArea { polygon } => {
                let polygon = self.filled_polygon_dependency(label, polygon, context)?;
                Ok(GeometricObject::Measurement(polygon.area().map_err(
                    |source| EvaluationError::Polygon {
                        label: label.clone(),
                        source,
                    },
                )?))
            }
            ObjectDefinition::RegularPolygon {
                first,
                second,
                sides,
            } => {
                let first = self.point_dependency(label, first, context)?;
                let second = self.point_dependency(label, second, context)?;
                Ok(GeometricObject::FilledPolygon(
                    crate::FilledPolygon::regular(first, second, *sides).map_err(|source| {
                        EvaluationError::Polygon {
                            label: label.clone(),
                            source,
                        }
                    })?,
                ))
            }
            ObjectDefinition::RegularPolygonVertex { polygon, index } => Ok(
                GeometricObject::Point(self.polygon_vertex(label, polygon, *index, context)?),
            ),
            _ => unreachable!("evaluate_polygon routes only polygons here"),
        }
    }

    fn filled_polygon_from_vertices(
        &self,
        label: &Label,
        vertices: &[Label],
        context: &mut EvaluationContext,
    ) -> Result<crate::FilledPolygon, EvaluationError> {
        let points = vertices
            .iter()
            .map(|vertex| self.point_dependency(label, vertex, context))
            .collect::<Result<Vec<_>, _>>()?;
        crate::FilledPolygon::new(&points).map_err(|source| EvaluationError::Polygon {
            label: label.clone(),
            source,
        })
    }

    fn filled_polygon_dependency(
        &self,
        label: &Label,
        polygon: &Label,
        context: &mut EvaluationContext,
    ) -> Result<crate::FilledPolygon, EvaluationError> {
        match self
            .evaluate_label(polygon, context)
            .map_err(|error| dependency_error(label, polygon, error))?
        {
            GeometricObject::FilledPolygon(polygon) => Ok(polygon),
            _ => Err(EvaluationError::WrongDependencyKind {
                label: label.clone(),
                dependency: polygon.clone(),
                expected: "filled polygon",
            }),
        }
    }

    /// Evaluates a transformed image of another object.
    fn evaluate_transformed(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        let ObjectDefinition::Transformed { object, transform } = definition else {
            unreachable!("evaluate_transformed receives only transformed objects");
        };
        let source = self
            .evaluate_label(object, context)
            .map_err(|error| dependency_error(label, object, error))?;
        let matrix = self.transform_matrix(label, transform, context)?;
        matrix.apply(&source).map_err(|error| match error {
            TransformError::UnsupportedObject => EvaluationError::WrongDependencyKind {
                label: label.clone(),
                dependency: object.clone(),
                expected: "point, line, segment, ray, vector, conic, or filled polygon",
            },
            TransformError::Projective(source) => projective_error(label, source),
            TransformError::Polygon(source) => EvaluationError::Polygon {
                label: label.clone(),
                source,
            },
        })
    }

    /// One vertex of a regular polygon.
    ///
    /// The polygon's vertex table is computed once per evaluation and shared
    /// by every vertex point, so `n` derived points cost `O(n)` in total.
    fn polygon_vertex(
        &self,
        label: &Label,
        polygon: &Label,
        index: u32,
        context: &mut EvaluationContext,
    ) -> Result<ProjectivePoint, EvaluationError> {
        if !context.cache.polygon_vertices.contains_key(polygon) {
            let result = match self
                .evaluate_label(polygon, context)
                .map_err(|error| dependency_error(label, polygon, error))?
            {
                GeometricObject::FilledPolygon(filled) => Ok(filled.vertices().to_vec()),
                _ => Err(EvaluationError::WrongDependencyKind {
                    label: label.clone(),
                    dependency: polygon.clone(),
                    expected: "filled polygon",
                }),
            };
            context
                .cache
                .polygon_vertices
                .insert(polygon.clone(), result);
        }
        let Some(vertices) = context.cache.polygon_vertices.get(polygon) else {
            return Err(EvaluationError::MissingDependency {
                label: label.clone(),
                dependency: polygon.clone(),
            });
        };
        match vertices {
            Ok(vertices) => usize::try_from(index)
                .ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| vertices.get(index))
                .map(|vertex| ProjectivePoint::real_affine(vertex.x, vertex.y))
                .ok_or_else(|| EvaluationError::MissingPolygonVertex {
                    label: label.clone(),
                    polygon: polygon.clone(),
                    index,
                }),
            Err(error) => Err(error.clone()),
        }
    }

    fn point_dependency(
        &self,
        label: &Label,
        dependency: &Label,
        context: &mut EvaluationContext,
    ) -> Result<ProjectivePoint, EvaluationError> {
        let object = self
            .evaluate_label(dependency, context)
            .map_err(|error| dependency_error(label, dependency, error))?;
        match object.point_value() {
            Some(point) => Ok(point),
            None if matches!(object, GeometricObject::Line(_)) => {
                Err(EvaluationError::Projective {
                    label: label.clone(),
                    source: ProjectiveError::UndefinedInfinityPoint,
                })
            }
            None => Err(EvaluationError::WrongDependencyKind {
                label: label.clone(),
                dependency: dependency.clone(),
                expected: "point or directed straight object",
            }),
        }
    }

    fn midpoint_dependency(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        context: &mut EvaluationContext,
    ) -> Result<ProjectivePoint, EvaluationError> {
        midpoint(
            self.point_dependency(label, first, context)?,
            self.point_dependency(label, second, context)?,
        )
        .map_err(|source| projective_error(label, source))
    }

    fn triangle_center_dependency(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        third: &Label,
        weights: [f64; 3],
        context: &mut EvaluationContext,
    ) -> Result<ProjectivePoint, EvaluationError> {
        triangle_center(
            self.point_dependency(label, first, context)?,
            self.point_dependency(label, second, context)?,
            self.point_dependency(label, third, context)?,
            weights,
        )
        .map_err(|source| projective_error(label, source))
    }

    fn supporting_locus_dependency(
        &self,
        label: &Label,
        dependency: &Label,
        context: &mut EvaluationContext,
    ) -> Result<SupportingLocus, EvaluationError> {
        let object = self
            .evaluate_label(dependency, context)
            .map_err(|error| dependency_error(label, dependency, error))?;
        SupportingLocus::from_object(&object).ok_or_else(|| EvaluationError::WrongDependencyKind {
            label: label.clone(),
            dependency: dependency.clone(),
            expected: "line, segment, or ray",
        })
    }

    fn conic_dependency(
        &self,
        label: &Label,
        dependency: &Label,
        context: &mut EvaluationContext,
    ) -> Result<ComplexProjectiveConic, EvaluationError> {
        match self
            .evaluate_label(dependency, context)
            .map_err(|error| dependency_error(label, dependency, error))?
        {
            GeometricObject::Conic(conic) => Ok(conic),
            _ => Err(EvaluationError::WrongDependencyKind {
                label: label.clone(),
                dependency: dependency.clone(),
                expected: "conic",
            }),
        }
    }

    /// Resolves a transform definition against the current construction.
    #[allow(
        clippy::too_many_lines,
        reason = "One exhaustive match keeps every transform kind's dependencies explicit."
    )]
    fn transform_matrix(
        &self,
        label: &Label,
        transform: &TransformDefinition,
        context: &mut EvaluationContext,
    ) -> Result<ComplexAffineTransform, EvaluationError> {
        let matrix = |result: Result<ComplexAffineTransform, ProjectiveError>| {
            result.map_err(|source| projective_error(label, source))
        };
        match transform {
            TransformDefinition::ReflectLine { axis } => {
                let line = self
                    .supporting_locus_dependency(label, axis, context)?
                    .line()
                    .map_err(|source| projective_error(label, source))?;
                matrix(ComplexAffineTransform::reflection(line))
            }
            TransformDefinition::ReflectPoint { center } => {
                let center = self.point_dependency(label, center, context)?;
                matrix(ComplexAffineTransform::half_turn(center))
            }
            TransformDefinition::Translate { from, to } => {
                let from = self.point_dependency(label, from, context)?;
                let to = self.point_dependency(label, to, context)?;
                matrix(ComplexAffineTransform::translation(from, to))
            }
            TransformDefinition::Rotate { center, from, to } => {
                let center = self.point_dependency(label, center, context)?;
                let from = self.point_dependency(label, from, context)?;
                let to = self.point_dependency(label, to, context)?;
                matrix(ComplexAffineTransform::from_center_pair(center, from, to))
            }
            TransformDefinition::Dilate { center, from, to } => {
                let center = self.point_dependency(label, center, context)?;
                let from = self.point_dependency(label, from, context)?;
                let to = self.point_dependency(label, to, context)?;
                matrix(ComplexAffineTransform::dilate(center, from, to))
            }
            TransformDefinition::RotatePairs {
                first,
                first_image,
                second,
                second_image,
            } => {
                let first = self.point_dependency(label, first, context)?;
                let first_image = self.point_dependency(label, first_image, context)?;
                let second = self.point_dependency(label, second, context)?;
                let second_image = self.point_dependency(label, second_image, context)?;
                matrix(ComplexAffineTransform::from_pairs(
                    first,
                    first_image,
                    second,
                    second_image,
                ))
            }
        }
    }

    fn affine_pair(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        context: &mut EvaluationContext,
    ) -> Result<(crate::RealAffinePoint, crate::RealAffinePoint), EvaluationError> {
        let first = real_affine_point(self.point_dependency(label, first, context)?)
            .map_err(|source| projective_error(label, source))?;
        let second = real_affine_point(self.point_dependency(label, second, context)?)
            .map_err(|source| projective_error(label, source))?;
        if first.distance_to(second) <= STANDARD_PRECISION {
            return Err(projective_error(
                label,
                ProjectiveError::CoincidentAffinePoints,
            ));
        }
        Ok((first, second))
    }

    fn affine_triple(
        &self,
        label: &Label,
        center: &Label,
        start: &Label,
        end: &Label,
        context: &mut EvaluationContext,
    ) -> Result<
        (
            crate::RealAffinePoint,
            crate::RealAffinePoint,
            crate::RealAffinePoint,
        ),
        EvaluationError,
    > {
        let center = real_affine_point(self.point_dependency(label, center, context)?)
            .map_err(|source| projective_error(label, source))?;
        let start = real_affine_point(self.point_dependency(label, start, context)?)
            .map_err(|source| projective_error(label, source))?;
        let end = real_affine_point(self.point_dependency(label, end, context)?)
            .map_err(|source| projective_error(label, source))?;
        let start_radius = center.distance_to(start);
        let end_radius = center.distance_to(end);
        if start_radius <= STANDARD_PRECISION
            || (start_radius - end_radius).abs() > STANDARD_PRECISION
            || start.distance_to(end) <= STANDARD_PRECISION
        {
            return Err(projective_error(label, ProjectiveError::InvalidCircularArc));
        }
        Ok((center, start, end))
    }
}

fn select_tangent_candidate(
    label: &Label,
    candidates: &[Option<crate::ProjectiveLine>],
    index: u32,
) -> Result<crate::ProjectiveLine, EvaluationError> {
    let slot = usize::try_from(index)
        .ok()
        .and_then(|index| index.checked_sub(1));
    if let Some(line) = slot
        .and_then(|slot| candidates.get(slot))
        .copied()
        .flatten()
    {
        return Ok(line);
    }
    Err(projective_error(
        label,
        ProjectiveError::IntersectionBranchMissing,
    ))
}

/// Returns the phase-invariant distance between two projective dual lines.
fn tangent_distance(first: ProjectiveLine, second: ProjectiveLine) -> f64 {
    let Some(first) = normalized_line_coordinates(first) else {
        return f64::INFINITY;
    };
    let Some(second) = normalized_line_coordinates(second) else {
        return f64::INFINITY;
    };
    let first_norm: f64 = first.iter().map(ComplexCoordinate::norm_sqr).sum();
    let second_norm: f64 = second.iter().map(ComplexCoordinate::norm_sqr).sum();
    let minors = [
        first[0] * second[1] - first[1] * second[0],
        first[0] * second[2] - first[2] * second[0],
        first[1] * second[2] - first[2] * second[1],
    ];
    (minors.iter().map(ComplexCoordinate::norm_sqr).sum::<f64>() / (first_norm * second_norm))
        .clamp(0.0, 1.0)
}

fn normalized_line_coordinates(line: ProjectiveLine) -> Option<[ComplexCoordinate; 3]> {
    let [a, b, c] = line.coefficients();
    ProjectivePoint::new(a, b, c).ok()?.normalized_coordinates()
}

fn dependency_error(label: &Label, dependency: &Label, error: EvaluationError) -> EvaluationError {
    if is_recoverably_undefined(&error) {
        EvaluationError::UndefinedDependency {
            label: label.clone(),
            dependency: dependency.clone(),
        }
    } else {
        error
    }
}
