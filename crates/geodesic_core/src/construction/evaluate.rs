use std::collections::BTreeMap;

use crate::projective::{
    angle_bisector, line_angle_bisector, line_through, midpoint, parallel_through,
    perpendicular_bisector, perpendicular_through, real_affine_point,
};
use crate::{
    EvaluationError, Label, LocusParameter, ProjectiveError, ProjectiveLine, ProjectivePoint,
    RealAffinePoint, STANDARD_PRECISION,
};

use super::intersection::{conic_conic, line_conic};
use super::transform::{ComplexAffineTransform, TransformDefinition, TransformError};
use super::{
    AffineCircularArc, AffineCircularSector, AffineRay, AffineSegment, AffineVector,
    ComplexProjectiveConic, Construction, GeometricObject, GeometrySnapshot, ObjectDefinition,
};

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
    /// Vertex tables shared by all points derived from one polygon.
    polygon_vertices: BTreeMap<Label, Result<Vec<RealAffinePoint>, EvaluationError>>,
    /// Intersection solutions shared by all branches of one ordered pair.
    intersections: BTreeMap<(Label, Label), Result<Vec<ProjectivePoint>, ProjectiveError>>,
}

impl Construction {
    /// Evaluates all construction definitions into an immutable snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] for structurally invalid construction data.
    /// Recoverable geometric degeneracies are recorded per object and omitted
    /// from [`GeometrySnapshot::iter`].
    pub fn evaluate(&self) -> Result<GeometrySnapshot, EvaluationError> {
        let mut context = EvaluationContext::default();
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
        Ok(GeometrySnapshot {
            objects: context.objects,
            undefined: context.undefined,
        })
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
            ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. } => {
                self.evaluate_straight_lines(label, definition, context)
            }
            ObjectDefinition::AngleBisector { .. } | ObjectDefinition::LineAngleBisector { .. } => {
                self.evaluate_angle_bisectors(label, definition, context)
            }
            ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. }
            | ObjectDefinition::Vector { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::PointOnLocus { .. } => {
                self.evaluate_bounded(label, definition, context)
            }
            ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. } => {
                self.evaluate_circles(label, definition, context)
            }
            ObjectDefinition::ConicFivePoints { .. }
            | ObjectDefinition::EllipseFociPoint { .. }
            | ObjectDefinition::HyperbolaFociPoint { .. }
            | ObjectDefinition::ParabolaFocusDirectrix { .. }
            | ObjectDefinition::ConicCenter { .. } => {
                self.evaluate_conic_points(label, definition, context)
            }
            ObjectDefinition::CircularArc { .. }
            | ObjectDefinition::CircularSector { .. }
            | ObjectDefinition::Semicircle { .. } => self.evaluate_arcs(label, definition, context),
            ObjectDefinition::FilledPolygon { .. }
            | ObjectDefinition::TranslatedPolygon { .. }
            | ObjectDefinition::PolygonArea { .. }
            | ObjectDefinition::RegularPolygon { .. }
            | ObjectDefinition::RegularPolygonVertex { .. } => {
                self.evaluate_polygon(label, definition, context)
            }
            ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. } => {
                self.evaluate_intersection(label, definition, context)
            }
            ObjectDefinition::Transformed { .. } => {
                self.evaluate_transformed(label, definition, context)
            }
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
                midpoint(
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
                )
                .map_err(|source| projective_error(label, source))?,
            )),
            ObjectDefinition::PerpendicularBisector { first, second } => Ok(GeometricObject::Line(
                perpendicular_bisector(
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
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
            _ => unreachable!("evaluate_conic_points routes only point-defined conics here"),
        }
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

    /// Evaluates an intersection definition.
    fn evaluate_intersection(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::Intersection {
                first,
                second,
                branch,
            } => {
                let (first_locus, second_locus, solutions) =
                    self.intersection_solutions(label, first, second, context)?;
                if solutions.is_empty() {
                    return Err(projective_error(label, ProjectiveError::NoIntersection));
                }
                let index = usize::try_from(*branch)
                    .ok()
                    .and_then(|branch| branch.checked_sub(1));
                let Some(point) = index.and_then(|index| solutions.get(index)).copied() else {
                    return Err(projective_error(
                        label,
                        ProjectiveError::IntersectionBranchMissing,
                    ));
                };
                if !first_locus.contains(point) || !second_locus.contains(point) {
                    return Err(projective_error(
                        label,
                        ProjectiveError::IntersectionOutsideLocus,
                    ));
                }
                Ok(GeometricObject::Point(point))
            }
            ObjectDefinition::RemainingIntersection { .. } => {
                self.evaluate_remaining_intersection(label, definition, context)
            }
            _ => unreachable!("evaluate_intersection routes only intersections here"),
        }
    }

    /// Evaluates one intersection branch after excluding points.
    fn evaluate_remaining_intersection(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        let ObjectDefinition::RemainingIntersection {
            first,
            second,
            excluded,
            index,
        } = definition
        else {
            unreachable!("evaluate_remaining_intersection receives only remaining intersections");
        };
        let points = self.intersection_branches(label, first, second, context)?;
        if points.is_empty() {
            return Err(projective_error(label, ProjectiveError::NoIntersection));
        }
        let excluded = self.excluded_point_values(excluded, context);
        let remaining: Vec<_> = points
            .into_iter()
            .map(|(_, point)| point)
            .filter(|point| {
                !excluded
                    .iter()
                    .any(|excluded| point.is_equivalent_to(*excluded))
            })
            .collect();
        let index = usize::try_from(*index)
            .ok()
            .and_then(|index| index.checked_sub(1));
        let Some(point) = index.and_then(|index| remaining.get(index)).copied() else {
            return Err(projective_error(
                label,
                ProjectiveError::IntersectionBranchMissing,
            ));
        };
        Ok(GeometricObject::Point(point))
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

    /// Returns the canonical intersection branches of two objects.
    ///
    /// Branches are numbered from one in canonical order, matching
    /// [`GeoCommand::AddIntersection`](super::GeoCommand::AddIntersection).
    /// Points contained in both loci come first; points outside a bounded
    /// locus are still listed, but last.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] when either object cannot be evaluated as an
    /// intersectable locus.
    pub fn intersection_candidates(
        &self,
        first: &Label,
        second: &Label,
    ) -> Result<Vec<(u32, ProjectivePoint)>, EvaluationError> {
        let mut context = EvaluationContext::default();
        self.intersection_branches(first, first, second, &mut context)
    }

    /// Returns the canonical intersection branches of two objects that remain
    /// after excluding the listed points.
    ///
    /// Branch numbers are positions in the same ordered list used by
    /// [`GeoCommand::AddIntersection`](super::GeoCommand::AddIntersection),
    /// so excluding a branch leaves a gap instead of renumbering the rest.
    /// Excluded labels that are undefined or have no point value are ignored.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] when either object cannot be evaluated as an
    /// intersectable locus.
    pub fn remaining_intersection_candidates(
        &self,
        first: &Label,
        second: &Label,
        excluded: &[Label],
    ) -> Result<Vec<(u32, ProjectivePoint)>, EvaluationError> {
        let mut context = EvaluationContext::default();
        let branches = self.intersection_branches(first, first, second, &mut context)?;
        let excluded = self.excluded_point_values(excluded, &mut context);
        Ok(branches
            .into_iter()
            .filter(|(_, point)| {
                !excluded
                    .iter()
                    .any(|excluded| point.is_equivalent_to(*excluded))
            })
            .collect())
    }

    /// Returns the actual intersection branches of two loci in canonical order.
    ///
    /// The solutions are already ordered with points contained in both loci
    /// first, so a stored branch selects the same point this listing shows.
    fn intersection_branches(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        context: &mut EvaluationContext,
    ) -> Result<Vec<(u32, ProjectivePoint)>, EvaluationError> {
        let (_, _, solutions) = self.intersection_solutions(label, first, second, context)?;
        Ok(solutions
            .into_iter()
            .enumerate()
            .filter_map(|(index, point)| {
                u32::try_from(index + 1).ok().map(|branch| (branch, point))
            })
            .collect())
    }

    /// The intersection solutions of an ordered locus pair.
    ///
    /// The pair is solved once per evaluation pass, so every branch object on
    /// the same two objects reuses one (potentially quartic) solve. Solutions
    /// are stably partitioned with points contained in both loci first and
    /// points outside a bounded locus last; the canonical order is preserved
    /// within each group.
    fn intersection_solutions(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        context: &mut EvaluationContext,
    ) -> Result<(SupportingLocus, SupportingLocus, Vec<ProjectivePoint>), EvaluationError> {
        let first_locus = self.supporting_locus_dependency(label, first, context)?;
        let second_locus = self.supporting_locus_dependency(label, second, context)?;
        let key = (first.clone(), second.clone());
        let solutions = match context.intersections.get(&key) {
            Some(Ok(solutions)) => solutions.clone(),
            Some(Err(error)) => return Err(projective_error(label, *error)),
            None => match first_locus.intersections(second_locus) {
                Ok(mut solutions) => {
                    // Stable partition: points contained in both loci first.
                    solutions.sort_by_key(|point| {
                        !(first_locus.contains(*point) && second_locus.contains(*point))
                    });
                    context.intersections.insert(key, Ok(solutions.clone()));
                    solutions
                }
                Err(error) => {
                    context.intersections.insert(key, Err(error));
                    return Err(projective_error(label, error));
                }
            },
        };
        Ok((first_locus, second_locus, solutions))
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
        if !context.polygon_vertices.contains_key(polygon) {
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
            context.polygon_vertices.insert(polygon.clone(), result);
        }
        let Some(vertices) = context.polygon_vertices.get(polygon) else {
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

    /// Evaluates excluded labels to point values, ignoring failures.
    fn excluded_point_values(
        &self,
        excluded: &[Label],
        context: &mut EvaluationContext,
    ) -> Vec<ProjectivePoint> {
        excluded
            .iter()
            .filter_map(|dependency| self.evaluate_label(dependency, context).ok()?.point_value())
            .collect()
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

#[derive(Clone, Copy)]
enum SupportingLocus {
    Line(ProjectiveLine),
    Segment(AffineSegment),
    Ray(AffineRay),
    Conic(ComplexProjectiveConic),
}

impl SupportingLocus {
    fn from_object(object: &GeometricObject) -> Option<Self> {
        match object {
            GeometricObject::Line(line) => Some(Self::Line(*line)),
            GeometricObject::Segment(segment) => Some(Self::Segment(*segment)),
            GeometricObject::Ray(ray) => Some(Self::Ray(*ray)),
            GeometricObject::Conic(conic) => Some(Self::Conic(*conic)),
            GeometricObject::Point(_)
            | GeometricObject::Vector(_)
            | GeometricObject::CircularArc(_)
            | GeometricObject::CircularSector(_)
            | GeometricObject::FilledPolygon(_)
            | GeometricObject::Measurement(_) => None,
        }
    }

    fn line(self) -> Result<ProjectiveLine, ProjectiveError> {
        match self {
            Self::Line(line) => Ok(line),
            Self::Segment(segment) => {
                line_through(segment.start.projective(), segment.end.projective())
            }
            Self::Ray(ray) => line_through(ray.origin.projective(), ray.through.projective()),
            Self::Conic(_) => Err(ProjectiveError::NonRealAffineLine),
        }
    }

    fn contains(self, point: ProjectivePoint) -> bool {
        match self {
            Self::Line(_) => true,
            Self::Conic(conic) => conic.is_incident_with(point),
            Self::Segment(segment) => bounded_contains(segment.start, segment.end, point, 0.0, 1.0),
            Self::Ray(ray) => bounded_contains(ray.origin, ray.through, point, 0.0, f64::INFINITY),
        }
    }

    fn intersections(self, other: Self) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
        match (self, other) {
            (Self::Conic(first), Self::Conic(second)) => conic_conic(first, second),
            (Self::Conic(conic), straight) | (straight, Self::Conic(conic)) => {
                line_conic(straight.line()?, conic)
            }
            (first, second) => Ok(vec![first.line()?.intersection(second.line()?)?]),
        }
    }

    fn point_at(self, parameter: LocusParameter) -> Result<ProjectivePoint, ProjectiveError> {
        match self {
            Self::Line(line) => line.affine_point_at(parameter.value()),
            Self::Segment(segment) => Ok(interpolate(
                segment.start,
                segment.end,
                require_real_parameter(parameter)?.clamp(0.0, 1.0),
            )
            .projective()),
            Self::Ray(ray) => Ok(interpolate(
                ray.origin,
                ray.through,
                require_real_parameter(parameter)?.max(0.0),
            )
            .projective()),
            Self::Conic(conic) => conic.point_at_locus_parameter(parameter),
        }
    }
}

fn require_real_parameter(parameter: LocusParameter) -> Result<f64, ProjectiveError> {
    if parameter.is_real() {
        Ok(parameter.real_part())
    } else {
        Err(ProjectiveError::NonRealLocusParameter)
    }
}

fn interpolate(
    start: crate::RealAffinePoint,
    end: crate::RealAffinePoint,
    parameter: f64,
) -> crate::RealAffinePoint {
    crate::RealAffinePoint {
        x: start.x + (end.x - start.x) * parameter,
        y: start.y + (end.y - start.y) * parameter,
    }
}

/// Whether a point's affine projection falls within a bounded path parameter range.
fn bounded_contains(
    start: crate::RealAffinePoint,
    end: crate::RealAffinePoint,
    point: ProjectivePoint,
    minimum: f64,
    maximum: f64,
) -> bool {
    let Ok(point) = real_affine_point(point) else {
        return false;
    };
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_squared = dx.mul_add(dx, dy * dy);
    if length_squared <= STANDARD_PRECISION * STANDARD_PRECISION {
        return false;
    }
    let parameter = ((point.x - start.x).mul_add(dx, (point.y - start.y) * dy)) / length_squared;
    parameter >= minimum - STANDARD_PRECISION && parameter <= maximum + STANDARD_PRECISION
}

impl GeometrySnapshot {
    /// Looks up an evaluated object by its canonical label.
    #[must_use]
    pub fn object(&self, label: &Label) -> Option<GeometricObject> {
        self.objects.get(label).cloned()
    }

    /// Iterates over evaluated objects in deterministic label order.
    pub fn iter(&self) -> impl Iterator<Item = (&Label, &GeometricObject)> {
        self.objects.iter()
    }

    /// Iterates over definitions currently undefined through recoverable geometry.
    pub fn undefined(&self) -> impl Iterator<Item = (&Label, &EvaluationError)> {
        self.undefined.iter()
    }
}

fn projective_error(label: &Label, source: ProjectiveError) -> EvaluationError {
    EvaluationError::Projective {
        label: label.clone(),
        source,
    }
}

fn is_recoverably_undefined(error: &EvaluationError) -> bool {
    matches!(
        error,
        EvaluationError::Projective { .. }
            | EvaluationError::Polygon { .. }
            | EvaluationError::MissingPolygonVertex { .. }
            | EvaluationError::UndefinedDependency { .. },
    )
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
