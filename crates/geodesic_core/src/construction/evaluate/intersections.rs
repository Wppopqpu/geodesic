use super::super::branch::exclusion_distance;
use super::super::canonical_intersection_pair;
use super::super::supporting_locus::SupportingLocus;
use super::EvaluationContext;
use super::cache::IntersectionSolutions;
use super::errors::projective_error;
use crate::{
    Construction, EvaluationError, GeometricObject, Label, ObjectDefinition, ProjectiveError,
    ProjectivePoint, Renderability,
};

#[derive(Clone, Copy)]
enum IntersectionView {
    Ordinary,
    Remaining,
}

impl Construction {
    pub(in crate::construction) fn initialize_missing_remaining_views(&mut self) {
        let pairs: Vec<_> = self.branches.pairs.keys().cloned().collect();
        for (first, second) in pairs {
            if self
                .branches
                .pairs
                .get(&(first.clone(), second.clone()))
                .is_some_and(|state| state.remaining.is_some())
            {
                continue;
            }
            let mut context = self.evaluation_context();
            let Ok((first_locus, second_locus, solutions)) =
                self.intersection_solutions(&first, &first, &second, &mut context)
            else {
                continue;
            };
            let order =
                initial_intersection_view_order(first_locus, second_locus, &solutions, None);
            if let Some(state) = self.branches.pairs.get_mut(&(first, second)) {
                state.remaining = Some(order);
            }
        }
    }

    /// Evaluates an intersection definition.
    pub(super) fn evaluate_intersection(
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
                if solutions.iter().all(Option::is_none) {
                    return Err(projective_error(
                        label,
                        ProjectiveError::UnreliableConicIntersection,
                    ));
                }
                let order = self.intersection_view_order(
                    label,
                    (first, second),
                    (first_locus, second_locus),
                    &solutions,
                    context,
                    IntersectionView::Ordinary,
                )?;
                let index = usize::try_from(*branch)
                    .ok()
                    .and_then(|branch| branch.checked_sub(1));
                let Some(point) = index
                    .and_then(|index| order.get(index))
                    .and_then(|slot| solutions.get(*slot))
                    .and_then(|point| *point)
                else {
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
        let remaining = self.remaining_branches(label, first, second, excluded, context)?;
        let Some((_, point)) = usize::try_from(*index)
            .ok()
            .and_then(|index| index.checked_sub(1))
            .and_then(|index| remaining.get(index))
            .copied()
        else {
            return Err(projective_error(
                label,
                ProjectiveError::IntersectionBranchMissing,
            ));
        };
        Ok(GeometricObject::Point(point))
    }

    /// Returns the current numbered intersection branches of two objects.
    ///
    /// Numbers identify tracked slots, matching
    /// [`GeoCommand::AddIntersection`](super::super::GeoCommand::AddIntersection).
    /// Missing slots leave gaps. Initial slots follow the documented category
    /// order; subsequent edits preserve branch identity where unambiguous.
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
        let mut context = self.evaluation_context();
        self.intersection_branches(first, first, second, &mut context)
    }

    pub(in crate::construction) fn intersection_slots_for_migration(
        &self,
        first: &Label,
        second: &Label,
    ) -> Result<IntersectionSolutions, EvaluationError> {
        let mut context = self.evaluation_context();
        let (_, _, solutions) = self.intersection_solutions(first, first, second, &mut context)?;
        Ok(solutions)
    }

    /// Returns ordered solution occurrences remaining after exclusions.
    ///
    /// Each excluded label resolves to a point and consumes the currently
    /// nearest unconsumed occurrence. Numbers are positions in the pair's
    /// stable remaining view before exclusions, not ordinary branch numbers.
    /// All projective points are matched by the same phase-invariant
    /// homogeneous distance. An undefined exclusion is an error.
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
        let mut context = self.evaluation_context();
        self.remaining_branches(first, first, second, excluded, &mut context)
    }

    fn remaining_branches(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        excluded: &[Label],
        context: &mut EvaluationContext,
    ) -> Result<Vec<(u32, ProjectivePoint)>, EvaluationError> {
        let (first_locus, second_locus, solutions) =
            self.intersection_solutions(label, first, second, context)?;
        let no_candidates = solutions.iter().all(Option::is_none);
        let order = self.intersection_view_order(
            label,
            (first, second),
            (first_locus, second_locus),
            &solutions,
            context,
            IntersectionView::Remaining,
        )?;
        let mut remaining: Vec<_> = order
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                Some((
                    u32::try_from(index + 1).ok()?,
                    solutions.get(*slot).copied().flatten()?,
                ))
            })
            .collect();
        self.remove_excluded_branches(label, excluded, &mut remaining, no_candidates, context)?;
        if no_candidates {
            return Err(projective_error(
                label,
                ProjectiveError::UnreliableConicIntersection,
            ));
        }
        Ok(remaining)
    }

    fn remove_excluded_branches(
        &self,
        label: &Label,
        excluded: &[Label],
        remaining: &mut Vec<(u32, ProjectivePoint)>,
        no_candidates: bool,
        context: &mut EvaluationContext,
    ) -> Result<(), EvaluationError> {
        for dependency in excluded {
            let point = self.point_dependency(label, dependency, context)?;
            let Some(index) = remaining
                .iter()
                .enumerate()
                .min_by(|(left_index, (_, left)), (right_index, (_, right))| {
                    exclusion_distance(point, *left)
                        .total_cmp(&exclusion_distance(point, *right))
                        .then_with(|| left_index.cmp(right_index))
                })
                .map(|(index, _)| index)
            else {
                return Err(projective_error(
                    label,
                    if no_candidates {
                        ProjectiveError::UnreliableConicIntersection
                    } else {
                        ProjectiveError::IntersectionBranchMissing
                    },
                ));
            };
            remaining.remove(index);
        }
        Ok(())
    }

    /// Returns the currently present intersection slots of two loci.
    fn intersection_branches(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        context: &mut EvaluationContext,
    ) -> Result<Vec<(u32, ProjectivePoint)>, EvaluationError> {
        let (first_locus, second_locus, solutions) =
            self.intersection_solutions(label, first, second, context)?;
        let order = self.intersection_view_order(
            label,
            (first, second),
            (first_locus, second_locus),
            &solutions,
            context,
            IntersectionView::Ordinary,
        )?;
        Ok(order
            .into_iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                Some((
                    u32::try_from(index + 1).ok()?,
                    solutions.get(slot).copied().flatten()?,
                ))
            })
            .collect())
    }

    /// The shared intersection solutions of an unordered locus pair.
    ///
    /// The pair is solved once per evaluation pass, so every branch object on
    /// the same two objects reuses one (potentially quartic) solve. Initial
    /// solutions are stably partitioned by bounded-locus membership; later
    /// solutions are assigned to the remembered slots.
    fn intersection_solutions(
        &self,
        label: &Label,
        first: &Label,
        second: &Label,
        context: &mut EvaluationContext,
    ) -> Result<(SupportingLocus, SupportingLocus, IntersectionSolutions), EvaluationError> {
        let first_locus = self.supporting_locus_dependency(label, first, context)?;
        let second_locus = self.supporting_locus_dependency(label, second, context)?;
        let (key, reversed) = canonical_intersection_pair(first, second);
        let (solver_first, solver_second) = if reversed {
            (second_locus, first_locus)
        } else {
            (first_locus, second_locus)
        };
        let solutions = match context.cache.intersections.get(&key) {
            Some(Ok(solutions)) => solutions.clone(),
            Some(Err(error)) => return Err(projective_error(label, *error)),
            None => match solver_first.intersections_with_multiplicity(solver_second) {
                Ok(roots) => {
                    let solutions = order_intersection_roots(solver_first, solver_second, roots);
                    let maximum = self
                        .intersection_branch_limit(first, second)
                        .ok()
                        .map(usize::try_from)
                        .and_then(Result::ok)
                        .unwrap_or(solutions.len());
                    if solutions.len() > maximum {
                        return Err(projective_error(
                            label,
                            ProjectiveError::UnsupportedConicIntersection,
                        ));
                    }
                    let assigned = context
                        .branches
                        .pairs
                        .entry(key.clone())
                        .or_default()
                        .assign(&solutions, maximum);
                    context
                        .cache
                        .intersections
                        .insert(key, Ok(assigned.clone()));
                    assigned
                }
                Err(error) => {
                    context.cache.intersections.insert(key, Err(error));
                    return Err(projective_error(label, error));
                }
            },
        };
        Ok((first_locus, second_locus, solutions))
    }

    fn intersection_view_order(
        &self,
        label: &Label,
        (first, second): (&Label, &Label),
        (first_locus, second_locus): (SupportingLocus, SupportingLocus),
        solutions: &IntersectionSolutions,
        context: &mut EvaluationContext,
        kind: IntersectionView,
    ) -> Result<Vec<usize>, EvaluationError> {
        let (key, reversed) = canonical_intersection_pair(first, second);
        let state = context.branches.pairs.entry(key).or_default();
        let view = if matches!(kind, IntersectionView::Remaining) {
            &mut state.remaining
        } else if reversed {
            &mut state.ordinary_reverse
        } else {
            &mut state.ordinary_forward
        };
        if let Some(order) = view {
            return Ok(order.clone());
        }
        let legacy = if self.legacy_intersection_order && matches!(kind, IntersectionView::Ordinary)
        {
            Some(
                first_locus
                    .intersections(second_locus)
                    .map_err(|error| projective_error(label, error))?,
            )
        } else {
            None
        };
        let order = legacy.map_or_else(
            || (0..solutions.len()).collect(),
            |legacy| {
                initial_intersection_view_order(first_locus, second_locus, solutions, Some(&legacy))
            },
        );
        *view = Some(order.clone());
        Ok(order)
    }
}

fn initial_intersection_view_order(
    first: SupportingLocus,
    second: SupportingLocus,
    solutions: &IntersectionSolutions,
    legacy: Option<&[ProjectivePoint]>,
) -> Vec<usize> {
    let mut order: Vec<_> = (0..solutions.len()).collect();
    if let Some(legacy) = legacy {
        order.sort_by_key(|slot| legacy_slot_position(solutions[*slot], legacy));
    } else {
        order.sort_by(|left, right| match (solutions[*left], solutions[*right]) {
            (Some(left), Some(right)) => {
                crate::projective::compare_points_by_category(&left, &right)
            }
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
    }
    order.sort_by_key(|slot| {
        !solutions[*slot].is_some_and(|point| first.contains(point) && second.contains(point))
    });
    order
}

fn legacy_slot_position(point: Option<ProjectivePoint>, legacy: &[ProjectivePoint]) -> usize {
    let Some(point) = point else {
        return usize::MAX;
    };
    legacy
        .iter()
        .position(|candidate| candidate.is_equivalent_to(point))
        .unwrap_or(usize::MAX)
}

fn order_intersection_roots(
    first: SupportingLocus,
    second: SupportingLocus,
    mut roots: Vec<(ProjectivePoint, usize)>,
) -> Vec<ProjectivePoint> {
    roots.sort_by(|(left, _), (right, _)| compare_intersection_points(left, right));
    let mut solutions: Vec<_> = roots
        .into_iter()
        .flat_map(|(point, multiplicity)| std::iter::repeat_n(point, multiplicity))
        .collect();
    solutions.sort_by_key(|point| !(first.contains(*point) && second.contains(*point)));
    solutions
}

/// Gives finite real roots a deterministic affine order before continuity
/// matching takes over. Other projective categories retain the CP2 category
/// order and normalized-coordinate tie-breaker.
fn compare_intersection_points(
    left: &ProjectivePoint,
    right: &ProjectivePoint,
) -> std::cmp::Ordering {
    match (left.renderability(), right.renderability()) {
        (Renderability::Renderable(left), Renderability::Renderable(right)) => left
            .x
            .total_cmp(&right.x)
            .then_with(|| left.y.total_cmp(&right.y)),
        _ => crate::projective::compare_points_by_category(left, right),
    }
}
