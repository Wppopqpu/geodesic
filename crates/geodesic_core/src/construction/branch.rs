//! Stable slots for the solutions of one unordered pair of loci.

use super::conic::TangentGroup;
use crate::{
    ComplexCoordinate, ProjectiveCoordinates, ProjectiveLine, ProjectivePoint, Renderability,
};

/// Last unambiguous positions associated with the numbered solution slots.
#[derive(Clone, Debug, Default)]
pub(super) struct BranchState {
    pub(super) anchors: Vec<Option<ProjectivePoint>>,
    pub(super) slot_groups: Vec<Option<TangentGroup>>,
    pub(super) ordinary_forward: Option<Vec<usize>>,
    pub(super) ordinary_reverse: Option<Vec<usize>>,
    pub(super) remaining: Option<Vec<usize>>,
}

impl PartialEq for BranchState {
    fn eq(&self, other: &Self) -> bool {
        // Views and tangent groups are evaluation caches. Stable anchors are
        // the construction identity that survives persistence and history.
        self.anchors.len() == other.anchors.len()
            && self
                .anchors
                .iter()
                .zip(&other.anchors)
                .all(|(left, right)| match (left, right) {
                    (Some(left), Some(right)) => left.is_equivalent_to(*right),
                    (None, None) => true,
                    _ => false,
                })
    }
}

impl BranchState {
    pub(super) fn merge_legacy_anchors(
        &mut self,
        incoming: &[Option<ProjectivePoint>],
        reversed: bool,
        current: Option<&[Option<ProjectivePoint>]>,
    ) {
        let mut references = self.migration_references(current);
        let points: Vec<_> = incoming.iter().flatten().copied().collect();
        fill_unknown_migration_references(&mut references, &points);
        let mut best = None;
        let scale = matching_scale(&points, &references);
        find_assignment(
            &points,
            &references,
            0,
            &mut Vec::new(),
            AssignmentCost::default(),
            scale,
            &mut best,
        );
        let assigned = best.map_or_else(Vec::new, |(_, assigned)| assigned);
        let unused: Vec<_> = (0..incoming.len())
            .filter(|slot| !assigned.contains(slot))
            .collect();
        let mut remaining = unused.into_iter();
        let mut assigned = assigned.into_iter();
        let mut order = Vec::with_capacity(incoming.len());
        for point in incoming {
            let slot = if point.is_some() {
                assigned.next()
            } else {
                remaining.next()
            };
            if let Some(slot) = slot {
                if self.anchors[slot].is_none() {
                    self.anchors[slot] = *point;
                }
                order.push(slot);
            }
        }
        if reversed {
            self.ordinary_reverse = Some(order);
        } else {
            self.ordinary_forward = Some(order);
        }
        self.remaining = None;
    }

    fn migration_references(
        &self,
        current: Option<&[Option<ProjectivePoint>]>,
    ) -> Vec<Option<ProjectivePoint>> {
        let Some(current) = current.filter(|current| current.len() == self.anchors.len()) else {
            return self.anchors.clone();
        };
        let roots: Vec<_> = current.iter().flatten().copied().collect();
        current
            .iter()
            .zip(&self.anchors)
            .map(|(point, anchor)| match point {
                Some(point) if !is_multiple_root(&roots, *point) => Some(*point),
                _ => *anchor,
            })
            .collect()
    }

    /// Assigns each current solution to one slot and advances usable anchors.
    pub(super) fn assign(
        &mut self,
        solutions: &[ProjectivePoint],
        maximum: usize,
    ) -> Vec<Option<ProjectivePoint>> {
        self.anchors.resize(maximum, None);
        let mut assigned = vec![None; maximum];
        if solutions.is_empty() {
            return assigned;
        }
        let initial = self.anchors.iter().all(Option::is_none);
        if initial {
            for (slot, point) in assigned.iter_mut().zip(solutions) {
                *slot = Some(*point);
            }
        } else {
            let mut best = None;
            let scale = matching_scale(solutions, &self.anchors);
            find_assignment(
                solutions,
                &self.anchors,
                0,
                &mut Vec::new(),
                AssignmentCost::default(),
                scale,
                &mut best,
            );
            if let Some((_, indices)) = best {
                for (point, index) in solutions.iter().zip(indices) {
                    assigned[index] = Some(*point);
                }
            }
        }
        if solutions.len() >= self.anchors.iter().flatten().count() {
            self.update_anchors(solutions, &assigned, initial);
        }
        assigned
    }

    /// Assigns grouped solutions without allowing an anchor from one group to
    /// match a candidate in another group.
    #[cfg(test)]
    pub(super) fn assign_grouped(
        &mut self,
        solutions: &[ProjectivePoint],
        groups: &[TangentGroup],
        maximum: usize,
    ) -> Vec<Option<ProjectivePoint>> {
        self.anchors.resize(maximum, None);
        self.slot_groups.resize(maximum, None);
        let mut assigned = vec![None; maximum];
        if solutions.is_empty() || solutions.len() > maximum || solutions.len() != groups.len() {
            return assigned;
        }
        let initial = self.anchors.iter().all(Option::is_none);
        let mut assigned_groups: Vec<Option<TangentGroup>> = vec![None; maximum];
        if initial {
            for (slot, ((assigned_slot, point), group)) in
                assigned.iter_mut().zip(solutions).zip(groups).enumerate()
            {
                *assigned_slot = Some(*point);
                assigned_groups[slot] = Some(*group);
            }
        } else {
            let mut best = None;
            let scale = matching_scale(solutions, &self.anchors);
            let mut search = GroupedAssignment {
                solutions,
                groups,
                anchors: &self.anchors,
                slot_groups: &self.slot_groups,
                scale,
                best: &mut best,
            };
            find_grouped_assignment(&mut search, 0, &mut Vec::new(), AssignmentCost::default());
            if let Some((_, indices)) = best {
                for ((point, group), index) in solutions.iter().zip(groups).zip(indices) {
                    assigned[index] = Some(*point);
                    assigned_groups[index] = Some(*group);
                }
            }
        }
        if solutions.len() >= self.anchors.iter().flatten().count() {
            self.update_grouped_anchors(solutions, &assigned, &assigned_groups, initial);
        }
        assigned
    }

    /// Assigns moving projective lines to persistent slots.
    ///
    /// Lines are compared through their homogeneous dual coordinates. Candidate
    /// ordering is deliberately supplied by the caller; this method knows
    /// nothing about tangent families, side classifications, or angle order.
    /// It only performs continuity matching against anchors, including
    /// multiplicity and repeated-root handling.
    pub(super) fn assign_projective_lines(
        &mut self,
        lines: &[ProjectiveLine],
        groups: Option<&[TangentGroup]>,
        maximum: usize,
    ) -> Vec<Option<ProjectiveLine>> {
        if groups.is_some_and(|groups| groups.len() != lines.len()) {
            return vec![None; maximum];
        }
        self.assign_coordinate_indices(lines, groups, maximum)
            .into_iter()
            .map(|index| index.map(|index| lines[index]))
            .collect()
    }

    fn assign_coordinate_indices<T: ProjectiveCoordinates>(
        &mut self,
        solutions: &[T],
        groups: Option<&[TangentGroup]>,
        maximum: usize,
    ) -> Vec<Option<usize>> {
        self.anchors.resize(maximum, None);
        if solutions.is_empty()
            || solutions.len() > maximum
            || groups.is_some_and(|groups| groups.len() != solutions.len())
        {
            return vec![None; maximum];
        }
        if groups.is_some() {
            self.slot_groups.resize(maximum, None);
        }
        let initial = self.anchors.iter().all(Option::is_none);
        let mut assigned = vec![None; maximum];
        let mut assigned_groups: Vec<Option<TangentGroup>> = vec![None; maximum];
        let indices = initial.then(|| (0..solutions.len()).collect()).or_else(|| {
            self.coordinate_assignment(solutions, groups, matching_scale(solutions, &self.anchors))
        });
        if let Some(indices) = indices {
            for (solution_index, slot) in indices.into_iter().enumerate() {
                assigned[slot] = Some(solution_index);
                assigned_groups[slot] = groups.map(|groups| groups[solution_index]);
            }
        }
        if solutions.len() >= self.anchors.iter().flatten().count() {
            self.update_coordinate_anchors(solutions, &assigned, &assigned_groups, initial);
        }
        assigned
    }

    fn coordinate_assignment<T: ProjectiveCoordinates>(
        &self,
        solutions: &[T],
        groups: Option<&[TangentGroup]>,
        scale: f64,
    ) -> Option<Vec<usize>> {
        let mut best = None;
        if let Some(groups) = groups.filter(|_| self.slot_groups.iter().any(Option::is_some)) {
            let mut search = GroupedAssignment {
                solutions,
                groups,
                anchors: &self.anchors,
                slot_groups: &self.slot_groups,
                scale,
                best: &mut best,
            };
            find_grouped_assignment(&mut search, 0, &mut Vec::new(), AssignmentCost::default());
        } else {
            find_assignment(
                solutions,
                &self.anchors,
                0,
                &mut Vec::new(),
                AssignmentCost::default(),
                scale,
                &mut best,
            );
        }
        best.map(|(_, indices)| indices)
    }

    fn update_coordinate_anchors<T: ProjectiveCoordinates>(
        &mut self,
        solutions: &[T],
        assigned: &[Option<usize>],
        assigned_groups: &[Option<TangentGroup>],
        initial: bool,
    ) {
        let (anchors, slot_groups) = (&mut self.anchors, &mut self.slot_groups);
        for slot in 0..anchors.len() {
            let anchor = &mut anchors[slot];
            let current = assigned[slot];
            let assigned_group = assigned_groups[slot];
            let Some(index) = current else {
                continue;
            };
            let repeated = is_multiple_coordinate_root(solutions, &solutions[index]);
            let same_group = assigned_group
                .is_none_or(|group| slot_groups.get(slot).copied().flatten() == Some(group));
            if initial || !repeated || !same_group {
                let coordinates = solutions[index].coordinates_ref();
                *anchor = ProjectivePoint::new(coordinates[0], coordinates[1], coordinates[2]).ok();
            }
            if let Some(group) = assigned_group {
                slot_groups[slot] = Some(group);
            }
        }
    }

    fn update_anchors(
        &mut self,
        solutions: &[ProjectivePoint],
        assigned: &[Option<ProjectivePoint>],
        initial: bool,
    ) {
        for (anchor, current) in self.anchors.iter_mut().zip(assigned) {
            // Keep the last separated position for a multiple root, but
            // continue tracking the other, unambiguous roots.
            let repeated = current.is_some_and(|point| is_multiple_root(solutions, point));
            if current.is_some() && (initial || !repeated) {
                *anchor = *current;
            }
        }
    }

    #[cfg(test)]
    fn update_grouped_anchors(
        &mut self,
        solutions: &[ProjectivePoint],
        assigned: &[Option<ProjectivePoint>],
        assigned_groups: &[Option<TangentGroup>],
        initial: bool,
    ) {
        for (((anchor, current), slot_group), assigned_group) in self
            .anchors
            .iter_mut()
            .zip(assigned)
            .zip(&mut self.slot_groups)
            .zip(assigned_groups)
        {
            let repeated = current.is_some_and(|point| is_multiple_root(solutions, point));
            let same_group = *slot_group == *assigned_group;
            if current.is_some() && (initial || !repeated || !same_group) {
                *anchor = *current;
            }
            if assigned_group.is_some() {
                *slot_group = *assigned_group;
            }
        }
    }
}

fn fill_unknown_migration_references(
    references: &mut [Option<ProjectivePoint>],
    points: &[ProjectivePoint],
) {
    let mut used = vec![false; references.len()];
    for point in points {
        let matching = references
            .iter()
            .enumerate()
            .position(|(index, candidate)| {
                !used[index]
                    && candidate.is_some_and(|candidate| candidate.is_equivalent_to(*point))
            });
        let free = references
            .iter()
            .enumerate()
            .position(|(index, candidate)| !used[index] && candidate.is_none());
        if let Some(slot) = matching.or(free) {
            references[slot].get_or_insert(*point);
            used[slot] = true;
        }
    }
}

fn is_multiple_root(solutions: &[ProjectivePoint], point: ProjectivePoint) -> bool {
    solutions
        .iter()
        .filter(|other| point.is_equivalent_to(**other))
        .count()
        > 1
}

fn is_multiple_coordinate_root<T: ProjectiveCoordinates>(solutions: &[T], point: &T) -> bool {
    solutions
        .iter()
        .filter(|other| {
            ProjectivePoint::equivalent_coordinates(
                point.coordinates_ref(),
                other.coordinates_ref(),
            )
        })
        .count()
        > 1
}

#[derive(Clone, Copy, Default)]
struct AssignmentCost {
    unanchored: usize,
    distance: f64,
}

impl AssignmentCost {
    fn better_than(self, other: Self) -> bool {
        match self.unanchored.cmp(&other.unanchored) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Greater => false,
            std::cmp::Ordering::Equal => {
                // Equal costs keep the earlier slot order; otherwise use the
                // nearest anchored assignment directly.
                self.distance < other.distance
            }
        }
    }
}

fn affine_coordinates<T: ProjectiveCoordinates>(point: &T) -> Option<[ComplexCoordinate; 2]> {
    let [x, y, z] = *point.coordinates_ref();
    if z.norm() == 0.0 {
        return None;
    }
    let coordinates = [x / z, y / z];
    coordinates
        .iter()
        .all(|value| value.re.is_finite() && value.im.is_finite())
        .then_some(coordinates)
}

fn matching_scale<T: ProjectiveCoordinates>(
    solutions: &[T],
    anchors: &[Option<ProjectivePoint>],
) -> f64 {
    // Normalize by candidate separation, not distance from the affine origin.
    let mut scale = 0.0_f64;
    for anchor in anchors.iter().flatten().filter_map(affine_coordinates) {
        for point in solutions
            .iter()
            .filter_map(|point| affine_coordinates(point))
        {
            scale = scale.max(coordinate_difference_scale(anchor, point));
        }
    }
    if scale == 0.0 { 1.0 } else { scale }
}

fn coordinate_difference_scale(
    first: [ComplexCoordinate; 2],
    second: [ComplexCoordinate; 2],
) -> f64 {
    first
        .into_iter()
        .zip(second)
        .fold(0.0_f64, |scale, (left, right)| {
            [(left.re, right.re), (left.im, right.im)]
                .into_iter()
                .map(|(left, right)| (left - right).abs())
                .map(|delta| if delta.is_finite() { delta } else { f64::MAX })
                .fold(scale, f64::max)
        })
}

fn scaled_difference(first: f64, second: f64, scale: f64) -> f64 {
    let difference = first - second;
    if difference.is_finite() {
        difference / scale
    } else {
        first / scale - second / scale
    }
}

fn matching_cost<T: ProjectiveCoordinates>(
    anchor: Option<ProjectivePoint>,
    point: &T,
    scale: f64,
) -> AssignmentCost {
    let Some(anchor) = anchor else {
        return AssignmentCost {
            unanchored: 1,
            ..AssignmentCost::default()
        };
    };
    // The projective fallback keeps chart transitions eligible for matching.
    let distance = match (affine_coordinates(&anchor), affine_coordinates(point)) {
        (Some(first), Some(second)) => first
            .into_iter()
            .zip(second)
            .map(|(left, right)| {
                scaled_difference(left.re, right.re, scale).powi(2)
                    + scaled_difference(left.im, right.im, scale).powi(2)
            })
            .sum(),
        _ => projective_distance_to(anchor, point),
    };
    AssignmentCost {
        unanchored: 0,
        distance,
    }
}

fn find_assignment<T: ProjectiveCoordinates>(
    solutions: &[T],
    anchors: &[Option<ProjectivePoint>],
    index: usize,
    used: &mut Vec<usize>,
    cost: AssignmentCost,
    scale: f64,
    best: &mut Option<(AssignmentCost, Vec<usize>)>,
) {
    if index == solutions.len() {
        if best
            .as_ref()
            .is_none_or(|(previous, _)| cost.better_than(*previous))
        {
            *best = Some((cost, used.clone()));
        }
        return;
    }
    for (slot, anchor) in anchors.iter().enumerate() {
        if used.contains(&slot) {
            continue;
        }
        let added = matching_cost(*anchor, &solutions[index], scale);
        used.push(slot);
        find_assignment(
            solutions,
            anchors,
            index + 1,
            used,
            AssignmentCost {
                unanchored: cost.unanchored + added.unanchored,
                distance: cost.distance + added.distance,
            },
            scale,
            best,
        );
        used.pop();
    }
}

struct GroupedAssignment<'a, T: ProjectiveCoordinates> {
    solutions: &'a [T],
    groups: &'a [TangentGroup],
    anchors: &'a [Option<ProjectivePoint>],
    slot_groups: &'a [Option<TangentGroup>],
    scale: f64,
    best: &'a mut Option<(AssignmentCost, Vec<usize>)>,
}

fn find_grouped_assignment<T: ProjectiveCoordinates>(
    search: &mut GroupedAssignment<'_, T>,
    index: usize,
    used: &mut Vec<usize>,
    cost: AssignmentCost,
) {
    if index == search.solutions.len() {
        if search
            .best
            .as_ref()
            .is_none_or(|(previous, _)| cost.better_than(*previous))
        {
            *search.best = Some((cost, used.clone()));
        }
        return;
    }
    for slot in 0..search.anchors.len() {
        if used.contains(&slot) {
            continue;
        }
        let anchor = (search.slot_groups[slot] == Some(search.groups[index]))
            .then_some(search.anchors[slot])
            .flatten();
        let added = matching_cost(anchor, &search.solutions[index], search.scale);
        used.push(slot);
        find_grouped_assignment(
            search,
            index + 1,
            used,
            AssignmentCost {
                unanchored: cost.unanchored + added.unanchored,
                distance: cost.distance + added.distance,
            },
        );
        used.pop();
    }
}

/// Returns the distance used to match an excluded point to an occurrence.
///
/// Finite real-affine points use geometric Euclidean distance. All other
/// projective points use the phase-invariant squared chordal distance below,
/// which remains defined for complex points and points at infinity.
pub(super) fn exclusion_distance(first: ProjectivePoint, second: ProjectivePoint) -> f64 {
    match (
        real_affine_coordinates(first),
        real_affine_coordinates(second),
    ) {
        (Some(first), Some(second)) => (first[0] - second[0]).hypot(first[1] - second[1]),
        _ => projective_distance(first, second),
    }
}

fn real_affine_coordinates(point: ProjectivePoint) -> Option<[f64; 2]> {
    match point.renderability() {
        Renderability::Renderable(point) => Some([point.x, point.y]),
        Renderability::AtInfinity
        | Renderability::NonReal
        | Renderability::NumericallyUncertain => None,
    }
}

/// Squared chordal distance is invariant under complex homogeneous scaling.
fn projective_distance(first: ProjectivePoint, second: ProjectivePoint) -> f64 {
    projective_distance_to(first, &second)
}

fn projective_distance_to<T: ProjectiveCoordinates>(first: ProjectivePoint, second: &T) -> f64 {
    let first = first
        .normalized_coordinates()
        .unwrap_or(first.coordinates());
    let second = second.coordinates_ref();
    let second = crate::projective::normalized(*second).unwrap_or(*second);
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

#[cfg(test)]
mod tests {
    use super::{BranchState, exclusion_distance, projective_distance};
    use crate::{
        ComplexCoordinate, ProjectiveLine, ProjectivePoint, TangentGroup, TangentRenderability,
        TangentSide,
    };

    fn group(side: TangentSide) -> TangentGroup {
        TangentGroup {
            renderability: TangentRenderability::Renderable,
            side,
        }
    }

    #[test]
    fn roots_can_continue_through_infinity_without_swapping_charts() {
        let finite_x = ProjectivePoint::new(1.0.into(), 0.0.into(), 1e-6.into()).expect("point");
        let infinite_y = ProjectivePoint::new(0.0.into(), 1.0.into(), 0.0.into()).expect("point");
        let infinite_x = ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("point");
        let finite_y = ProjectivePoint::new(0.0.into(), 1.0.into(), 1e-6.into()).expect("point");
        let mut state = BranchState::default();
        state.assign(&[finite_x, infinite_y], 2);
        let assigned = state.assign(&[finite_y, infinite_x], 2);
        assert_eq!(assigned, vec![Some(infinite_x), Some(finite_y)]);
    }

    #[test]
    fn distance_distinguishes_far_finite_points() {
        let first = ProjectivePoint::real_affine(1e9, 1.0);
        let second = ProjectivePoint::real_affine(1e9, -1.0);
        let distance = projective_distance(first, second);
        assert!((distance - 4e-18).abs() < 1e-27, "distance: {distance}");
    }

    #[test]
    fn exclusion_distance_uses_euclidean_distance_for_real_finite_points() {
        let first = ProjectivePoint::real_affine(3.0, 4.0);
        let second = ProjectivePoint::real_affine(0.0, 0.0);
        assert_eq!(exclusion_distance(first, second), 5.0);
    }

    #[test]
    fn distance_is_invariant_under_complex_scaling_at_infinity_and_far_away() {
        let scale = ComplexCoordinate::new(3.0, -4.0);
        let first = ProjectivePoint::real_affine(1e9, 1.0);
        let second = ProjectivePoint::real_affine(1e9, -1.0);
        let scaled = ProjectivePoint::new(scale * 1e9, scale, scale).expect("scaled point");
        let expected = projective_distance(first, second);
        assert!((projective_distance(scaled, second) - expected).abs() < 1e-27);

        let infinity =
            ProjectivePoint::new(1.0.into(), ComplexCoordinate::new(0.0, 1.0), 0.0.into())
                .expect("point at infinity");
        let scaled_infinity =
            ProjectivePoint::new(scale, scale * ComplexCoordinate::new(0.0, 1.0), 0.0.into())
                .expect("scaled point at infinity");
        let other = ProjectivePoint::new(1.0.into(), ComplexCoordinate::new(0.0, -1.0), 0.0.into())
            .expect("other point at infinity");
        assert!((projective_distance(infinity, other) - 1.0).abs() < 1e-14);
        assert!((projective_distance(scaled_infinity, other) - 1.0).abs() < 1e-14);
    }

    #[test]
    fn preserves_slots_when_candidates_reverse_and_disappear() {
        let left = ProjectivePoint::real_affine(-2.0, 0.0);
        let right = ProjectivePoint::real_affine(2.0, 0.0);
        let mut state = BranchState::default();
        assert_eq!(
            state.assign(&[left, right], 2),
            vec![Some(left), Some(right)],
        );
        assert_eq!(
            state.assign(&[right, left], 2),
            vec![Some(left), Some(right)],
        );
        assert_eq!(state.assign(&[], 2), vec![None, None]);
        assert_eq!(
            state.assign(&[right, left], 2),
            vec![Some(left), Some(right)],
        );
    }

    #[test]
    fn grouped_slots_preserve_same_group_identity() {
        let left = ProjectivePoint::real_affine(-2.0, 0.0);
        let right = ProjectivePoint::real_affine(2.0, 0.0);
        let outer = group(TangentSide::Outer);
        let mut state = BranchState::default();
        state.assign_grouped(&[left, right], &[outer, outer], 4);
        assert_eq!(
            state.assign_grouped(&[right, left], &[outer, outer], 4),
            vec![Some(left), Some(right), None, None],
        );
    }

    #[test]
    fn grouped_slots_do_not_match_across_classification_groups() {
        let left = ProjectivePoint::real_affine(-2.0, 0.0);
        let right = ProjectivePoint::real_affine(2.0, 0.0);
        let outer = group(TangentSide::Outer);
        let inner = group(TangentSide::Inner);
        let mut state = BranchState::default();
        state.assign_grouped(&[left, right], &[outer, outer], 4);
        assert_eq!(
            state.assign_grouped(&[right, left], &[inner, inner], 4),
            vec![Some(right), Some(left), None, None],
        );
    }

    #[test]
    fn projective_line_slots_keep_empty_positions() {
        let first = ProjectiveLine::new(1.0.into(), 0.0.into(), 0.0.into()).expect("line");
        let second = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line");
        let mut state = BranchState::default();
        assert_eq!(
            state.assign_projective_lines(&[first, second], None, 2),
            vec![Some(first), Some(second)],
        );
        assert_eq!(
            state.assign_projective_lines(&[second], None, 2),
            vec![None, Some(second)],
        );
    }

    #[test]
    fn tracks_distinct_roots_while_another_pair_remains_coincident() {
        let tangent = ProjectivePoint::real_affine(0.0, 0.0);
        let point = |angle: f64| ProjectivePoint::real_affine(5.0 * angle.cos(), 5.0 * angle.sin());
        let mut state = BranchState::default();
        for step in 0..=36 {
            let angle = std::f64::consts::PI * f64::from(step) / 36.0;
            let first = point(angle);
            let second = point(angle + std::f64::consts::PI);
            let assigned = state.assign(&[tangent, tangent, first, second], 4);
            assert!(
                assigned[2].is_some_and(|actual| actual.is_equivalent_to(first)),
                "first simple root swapped at step {step}",
            );
            assert!(
                assigned[3].is_some_and(|actual| actual.is_equivalent_to(second)),
                "second simple root swapped at step {step}",
            );
        }
    }
}
