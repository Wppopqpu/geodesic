mod apply;
mod branch;
mod builtin;
mod command;
mod conic;
mod etc;
mod evaluate;
mod intersection;
mod object;
mod supporting_locus;
mod transform;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

pub use builtin::{CIRCULAR_POINT_I, CIRCULAR_POINT_J, LINE_AT_INFINITY};
pub use command::GeoCommand;
pub use conic::{
    AffineConic, AffineEllipse, AffineHyperbola, AffineParabola, AffineView, LocusParameterization,
    TangentCandidate, TangentGroup, TangentRenderability, TangentSide,
};
pub use object::{
    AffineCircle, AffineCircularArc, AffineCircularSector, AffineRay, AffineSegment, AffineVector,
    ComplexProjectiveConic, ConicRenderability, GeometricObject, LineAngleBisectorBranch,
    LocusParameter, ObjectDefinition, PolarConicMode,
};
pub use transform::{ComplexAffineTransform, TransformDefinition, TransformError};

use crate::{CommandError, Label, ProjectivePoint};

use self::branch::BranchState;
use self::builtin::BuiltinObject;

pub(crate) fn install_etc_catalog(
    catalog: geodesic_etc::CenterCatalog,
) -> Result<(), geodesic_etc::CenterCatalog> {
    etc::install_catalog(catalog)
}

#[derive(Clone, Debug, Default, PartialEq)]
struct BranchMemory {
    pairs: BTreeMap<(Label, Label), BranchState>,
    point_tangents: BTreeMap<(Label, Label), BranchState>,
    common_tangents: BTreeMap<(Label, Label), BranchState>,
}

fn canonical_intersection_pair(first: &Label, second: &Label) -> ((Label, Label), bool) {
    if first <= second {
        ((first.clone(), second.clone()), false)
    } else {
        ((second.clone(), first.clone()), true)
    }
}

fn identity_order(length: usize) -> Vec<usize> {
    (0..length).collect()
}

#[derive(Clone, Debug, PartialEq)]
struct ConstructionState {
    definitions: BTreeMap<Label, ObjectDefinition>,
    branches: BranchMemory,
}

#[derive(Clone, Debug, PartialEq)]
enum HistoryState {
    Snapshot(ConstructionState),
    Point {
        label: Label,
        definition: Option<ObjectDefinition>,
        branches: BranchMemory,
    },
}

/// The ordered, labeled graph of construction definitions.
#[derive(Clone, Debug)]
pub struct Construction {
    pub(super) definitions: BTreeMap<Label, ObjectDefinition>,
    /// Definitions supplied by the construction itself. They are never part of
    /// the undo history or the persisted document.
    pub(super) builtins: BTreeMap<Label, ObjectDefinition>,
    branches: BranchMemory,
    legacy_intersection_order: bool,
    preview_origin: Option<ConstructionState>,
    preview_command: Option<GeoCommand>,
    undo_stack: Vec<HistoryState>,
    redo_stack: Vec<HistoryState>,
}

impl PartialEq for Construction {
    fn eq(&self, other: &Self) -> bool {
        self.definitions == other.definitions
            && self.builtins == other.builtins
            && self.branches == other.branches
            && self.legacy_intersection_order == other.legacy_intersection_order
            && self.preview_origin == other.preview_origin
            && self.preview_command == other.preview_command
            && self.history_equals(other, &self.undo_stack, &other.undo_stack)
            && self.history_equals(other, &self.redo_stack, &other.redo_stack)
    }
}

impl Construction {
    fn history_equals(&self, other: &Self, left: &[HistoryState], right: &[HistoryState]) -> bool {
        if left.len() != right.len() {
            return false;
        }
        if left
            .iter()
            .all(|entry| matches!(entry, HistoryState::Point { .. }))
            && left == right
        {
            return true;
        }
        let mut left_state = ConstructionState {
            definitions: self.definitions.clone(),
            branches: self.branches.clone(),
        };
        let mut right_state = ConstructionState {
            definitions: other.definitions.clone(),
            branches: other.branches.clone(),
        };
        left.iter().rev().zip(right.iter().rev()).all(|(a, b)| {
            left_state.restore_history(a);
            right_state.restore_history(b);
            left_state == right_state
        })
    }
}

impl ConstructionState {
    fn restore_history(&mut self, state: &HistoryState) {
        match state {
            HistoryState::Snapshot(snapshot) => self.clone_from(snapshot),
            HistoryState::Point {
                label,
                definition,
                branches,
            } => {
                if let Some(definition) = definition {
                    self.definitions.insert(label.clone(), definition.clone());
                } else {
                    self.definitions.remove(label);
                }
                self.branches.clone_from(branches);
            }
        }
    }
}

impl Default for Construction {
    fn default() -> Self {
        Self {
            definitions: BTreeMap::new(),
            builtins: BuiltinObject::ALL
                .into_iter()
                .map(|builtin| (builtin.label(), builtin.definition()))
                .collect(),
            branches: BranchMemory::default(),
            legacy_intersection_order: false,
            preview_origin: None,
            preview_command: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

/// An immutable evaluated view used by renderers and adapters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeometrySnapshot {
    pub(super) objects: BTreeMap<Label, GeometricObject>,
    pub(super) undefined: BTreeMap<Label, crate::EvaluationError>,
}

impl Construction {
    /// Creates an empty construction.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Selects the legacy initial intersection order while loading older files.
    pub fn set_legacy_intersection_order(&mut self, legacy: bool) {
        self.legacy_intersection_order = legacy;
    }

    /// Returns whether a successful command is available to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns whether a reverted command is available to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Returns the number of commands that can be undone.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// Discards reverted commands so they can no longer be redone.
    pub fn discard_redo(&mut self) {
        self.redo_stack.clear();
    }

    /// Iterates over definitions in deterministic label order.
    ///
    /// Built-in objects are not part of the persisted or undoable definition
    /// graph and are not yielded.
    pub fn definitions(&self) -> impl Iterator<Item = (&Label, &ObjectDefinition)> {
        self.definitions.iter()
    }

    /// Returns the persisted anchors of each canonical unordered intersection pair.
    pub fn intersection_branch_states(
        &self,
    ) -> impl Iterator<Item = (&Label, &Label, &[Option<ProjectivePoint>])> {
        self.branches
            .pairs
            .iter()
            .map(|((first, second), state)| (first, second, state.anchors.as_slice()))
    }

    /// Iterates over the stable ordinary and remaining views of each root pool.
    ///
    /// The three entries are ordinary forward, ordinary reverse, and remaining.
    /// Each present list is a permutation of zero-based root slots.
    pub fn intersection_branch_views(
        &self,
    ) -> impl Iterator<Item = (&Label, &Label, [Option<&[usize]>; 3])> {
        self.branches.pairs.iter().map(|((first, second), state)| {
            (
                first,
                second,
                [
                    state.ordinary_forward.as_deref(),
                    state.ordinary_reverse.as_deref(),
                    state.remaining.as_deref(),
                ],
            )
        })
    }

    /// Returns persisted common-tangent dual-line anchors.
    pub fn common_tangent_branch_states(
        &self,
    ) -> impl Iterator<Item = (&Label, &Label, &[Option<ProjectivePoint>])> {
        self.branches
            .common_tangents
            .iter()
            .map(|((first, second), state)| (first, second, state.anchors.as_slice()))
    }

    /// Returns persisted point/conic tangent anchors.
    pub fn point_tangent_branch_states(
        &self,
    ) -> impl Iterator<Item = (&Label, &Label, &[Option<ProjectivePoint>])> {
        self.branches
            .point_tangents
            .iter()
            .map(|((point, conic), state)| (point, conic, state.anchors.as_slice()))
    }

    /// Restores persisted point/conic tangent slots without changing history.
    ///
    /// The pair is role-ordered (point, then second locus), unlike common
    /// tangents, whose locus pair is unordered.
    ///
    /// # Errors
    ///
    /// Returns an error when the pair is not used by a tangent definition, the
    /// slot count is not two, or an anchor is not normalizable.
    pub fn restore_point_tangent_branches(
        &mut self,
        point: &Label,
        conic: &Label,
        anchors: Vec<Option<ProjectivePoint>>,
    ) -> Result<(), CommandError> {
        let valid_pair = self.definitions.values().any(|definition| {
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
        });
        if !valid_pair
            || anchors.len() != 2
            || anchors
                .iter()
                .flatten()
                .map(|point| point.normalized_coordinates())
                .any(|point| point.is_none())
        {
            return Err(CommandError::InvalidPointTangentState {
                reason: "invalid point tangent pair, slot count, or anchor".into(),
            });
        }
        self.branches.point_tangents.insert(
            (point.clone(), conic.clone()),
            BranchState {
                anchors,
                ..BranchState::default()
            },
        );
        Ok(())
    }

    /// Restores persisted common-tangent slots without changing command history.
    ///
    /// # Errors
    ///
    /// Returns an error when the pair, slot count, anchor coordinates, or
    /// classification metadata is invalid.
    pub fn restore_common_tangent_branches(
        &mut self,
        first: &Label,
        second: &Label,
        anchors: Vec<Option<ProjectivePoint>>,
    ) -> Result<(), CommandError> {
        if !self.valid_common_tangent_state(first, second, &anchors) {
            return Err(CommandError::InvalidCommonTangentState {
                reason: "invalid pair, canonical order, slot count, or anchor".into(),
            });
        }
        let anchors = anchors
            .into_iter()
            .map(|point| {
                point.and_then(|point| {
                    let [x, y, z] = point.normalized_coordinates()?;
                    ProjectivePoint::new(x, y, z).ok()
                })
            })
            .collect();
        let state = BranchState {
            anchors,
            ..BranchState::default()
        };
        self.branches
            .common_tangents
            .insert((first.clone(), second.clone()), state);
        Ok(())
    }

    fn valid_common_tangent_state(
        &self,
        first: &Label,
        second: &Label,
        anchors: &[Option<ProjectivePoint>],
    ) -> bool {
        let valid_pair = self.definitions.values().any(|definition| {
            matches!(
                definition,
                ObjectDefinition::CommonTangent { first: a, second: b, .. }
                    | ObjectDefinition::RemainingCommonTangent { first: a, second: b, .. }
                    if (a == first && b == second) || (a == second && b == first),
            )
        });
        let slot_count_valid = anchors.len() == 4;
        let coordinates_valid = anchors
            .iter()
            .flatten()
            .map(|point| point.normalized_coordinates())
            .all(|coordinates| coordinates.is_some());
        valid_pair && first <= second && slot_count_valid && coordinates_valid
    }

    /// Restores persisted branch anchors without changing command history.
    ///
    /// # Errors
    ///
    /// Returns an error when the pair, slot count, or anchor coordinates are invalid.
    pub fn restore_intersection_branches(
        &mut self,
        first: &Label,
        second: &Label,
        anchors: Vec<Option<ProjectivePoint>>,
    ) -> Result<(), CommandError> {
        let valid_pair = self.definitions.values().any(|definition| {
            matches!(
                definition,
                ObjectDefinition::Intersection { first: a, second: b, .. }
                    | ObjectDefinition::RemainingIntersection { first: a, second: b, .. }
                    if (a == first && b == second) || (a == second && b == first),
            )
        });
        let maximum = self.intersection_branch_limit(first, second)?;
        if !valid_pair
            || usize::try_from(maximum).ok() != Some(anchors.len())
            || anchors
                .iter()
                .flatten()
                .map(|point| point.normalized_coordinates())
                .any(|point| point.is_none())
        {
            return Err(CommandError::InvalidIntersectionState {
                reason: "invalid pair, slot count, or anchor".into(),
            });
        }
        let (key, reversed) = canonical_intersection_pair(first, second);
        let order = identity_order(anchors.len());
        let state = BranchState {
            anchors,
            ordinary_forward: (!reversed).then_some(order.clone()),
            ordinary_reverse: reversed.then_some(order),
            ..BranchState::default()
        };
        self.branches.pairs.insert(key, state);
        Ok(())
    }

    /// Merges a second v14 ordering for the same unordered pair.
    ///
    /// # Errors
    ///
    /// Returns an error if the pair or the incoming anchors are invalid.
    pub fn merge_legacy_intersection_branches(
        &mut self,
        first: &Label,
        second: &Label,
        anchors: &[Option<ProjectivePoint>],
    ) -> Result<(), CommandError> {
        let (key, reversed) = canonical_intersection_pair(first, second);
        let current = self.intersection_slots_for_migration(first, second).ok();
        let Some(state) = self.branches.pairs.get_mut(&key) else {
            return Err(CommandError::InvalidIntersectionState {
                reason: "missing intersection pair".into(),
            });
        };
        if anchors.len() != state.anchors.len()
            || anchors
                .iter()
                .flatten()
                .map(|point| point.normalized_coordinates())
                .any(|point| point.is_none())
        {
            return Err(CommandError::InvalidIntersectionState {
                reason: "invalid legacy anchors".into(),
            });
        }
        state.merge_legacy_anchors(anchors, reversed, current.as_deref());
        Ok(())
    }

    /// Restores the three views of a canonical intersection root pool.
    ///
    /// # Errors
    ///
    /// Returns an error for a missing pair or an invalid slot permutation.
    pub fn restore_intersection_views(
        &mut self,
        first: &Label,
        second: &Label,
        views: [Option<Vec<usize>>; 3],
    ) -> Result<(), CommandError> {
        let (key, reversed) = canonical_intersection_pair(first, second);
        let Some(state) = self.branches.pairs.get_mut(&key).filter(|_| !reversed) else {
            return Err(CommandError::InvalidIntersectionState {
                reason: "missing or noncanonical intersection pair".into(),
            });
        };
        let size = state.anchors.len();
        if views.iter().flatten().any(|order| {
            order.len() != size
                || (0..size).any(|slot| order.iter().filter(|entry| **entry == slot).count() != 1)
        }) {
            return Err(CommandError::InvalidIntersectionState {
                reason: "invalid intersection view".into(),
            });
        }
        [
            state.ordinary_forward,
            state.ordinary_reverse,
            state.remaining,
        ] = views;
        Ok(())
    }

    /// Migrates legacy display views into branch numbers and clears the
    /// non-persistent view maps.
    ///
    /// Anchors identify the stable solution slots. Legacy views only changed
    /// which slot a historical branch number selected, so migration rewrites
    /// those definition numbers once and then lets new documents use identity
    /// views.
    ///
    /// # Errors
    ///
    /// Returns an error when a legacy intersection cannot be evaluated or its
    /// exclusion is undefined.
    pub fn migrate_intersection_views(&mut self) -> Result<(), CommandError> {
        let snapshot = self
            .evaluate()
            .map_err(|error| CommandError::InvalidIntersectionState {
                reason: error.to_string(),
            })?;
        let definitions: Vec<_> = self
            .definitions
            .iter()
            .map(|(label, definition)| (label.clone(), definition.clone()))
            .collect();
        let updates: Vec<_> = definitions
            .iter()
            .map(|(label, definition)| {
                self.migrate_intersection_definition(&snapshot, label, definition)
            })
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        for (label, index) in updates {
            if let Some(definition) = self.definitions.get_mut(&label) {
                match definition {
                    ObjectDefinition::Intersection { branch, .. } => *branch = index,
                    ObjectDefinition::RemainingIntersection { index: saved, .. } => {
                        *saved = index;
                    }
                    _ => {}
                }
            }
        }
        for state in self.branches.pairs.values_mut() {
            let order = identity_order(state.anchors.len());
            state.ordinary_forward = Some(order.clone());
            state.ordinary_reverse = Some(order);
            state.remaining = Some(identity_order(state.anchors.len()));
        }
        Ok(())
    }

    fn migrate_intersection_definition(
        &self,
        snapshot: &GeometrySnapshot,
        label: &Label,
        definition: &ObjectDefinition,
    ) -> Result<Option<(Label, u32)>, CommandError> {
        let (first, second, old_index, remaining) = match definition {
            ObjectDefinition::Intersection {
                first,
                second,
                branch,
            } => (first, second, *branch, false),
            ObjectDefinition::RemainingIntersection {
                first,
                second,
                index,
                ..
            } => (first, second, *index, true),
            _ => return Ok(None),
        };
        let (key, reversed) = canonical_intersection_pair(first, second);
        let Some(state) = self.branches.pairs.get(&key) else {
            return Ok(None);
        };
        let order = if remaining {
            state
                .remaining
                .clone()
                .unwrap_or_else(|| identity_order(state.anchors.len()))
        } else if reversed {
            state
                .ordinary_reverse
                .clone()
                .unwrap_or_else(|| identity_order(state.anchors.len()))
        } else {
            state
                .ordinary_forward
                .clone()
                .unwrap_or_else(|| identity_order(state.anchors.len()))
        };
        let Some(old_slot) = legacy_slot(order.as_slice(), old_index) else {
            return Ok(None);
        };
        let new_index = if remaining {
            let ObjectDefinition::RemainingIntersection { excluded, .. } = definition else {
                unreachable!("remaining was matched from a remaining intersection");
            };
            self.migrate_remaining_index(snapshot, first, second, old_index, old_slot, excluded)?
        } else {
            u32::try_from(old_slot + 1).unwrap_or(u32::MAX)
        };
        Ok(Some((label.clone(), new_index)))
    }

    fn migrate_remaining_index(
        &self,
        snapshot: &GeometrySnapshot,
        first: &Label,
        second: &Label,
        old_index: u32,
        old_slot: usize,
        excluded: &[Label],
    ) -> Result<u32, CommandError> {
        let solutions = self
            .intersection_slots_for_migration(first, second)
            .map_err(|error| CommandError::InvalidIntersectionState {
                reason: error.to_string(),
            })?;
        let mut available: Vec<_> = identity_order(solutions.len())
            .into_iter()
            .filter(|slot| solutions.get(*slot).and_then(|point| *point).is_some())
            .collect();
        for dependency in excluded {
            let point = snapshot
                .object(dependency)
                .and_then(|object| object.point_value())
                .ok_or_else(|| CommandError::InvalidIntersectionState {
                    reason: "legacy remaining exclusion is undefined".into(),
                })?;
            let Some(position) = available
                .iter()
                .enumerate()
                .filter_map(|(position, slot)| {
                    solutions
                        .get(*slot)
                        .and_then(|candidate| *candidate)
                        .map(|candidate| (position, branch::exclusion_distance(point, candidate)))
                })
                .min_by(
                    |(left_position, left_distance), (right_position, right_distance)| {
                        left_distance
                            .total_cmp(right_distance)
                            .then_with(|| left_position.cmp(right_position))
                    },
                )
                .map(|(position, _)| position)
            else {
                return Ok(old_index);
            };
            available.remove(position);
        }
        Ok(available
            .iter()
            .position(|slot| *slot == old_slot)
            .map_or(old_index, |index| {
                u32::try_from(index + 1).unwrap_or(u32::MAX)
            }))
    }

    /// Completes missing intersection state after project loading.
    pub fn initialize_intersection_branches(&mut self) {
        self.refresh_branches();
        self.initialize_missing_remaining_views();
    }

    /// Rebuilds remaining views using the pre-schema-15 initial ordering.
    pub fn initialize_legacy_remaining_views(&mut self) {
        for state in self.branches.pairs.values_mut() {
            state.remaining = None;
        }
        self.initialize_missing_remaining_views();
    }

    /// Returns the stored or built-in definition of a label.
    #[must_use]
    pub fn definition(&self, label: &Label) -> Option<&ObjectDefinition> {
        self.definitions
            .get(label)
            .or_else(|| self.builtins.get(label))
    }

    /// Returns whether a label names a stored or built-in object.
    #[must_use]
    pub fn contains_label(&self, label: &Label) -> bool {
        self.definition(label).is_some()
    }

    /// Returns whether a label is reserved for a built-in object.
    #[must_use]
    pub fn is_builtin(&self, label: &Label) -> bool {
        self.builtins.contains_key(label)
    }
}

fn legacy_slot(order: &[usize], old_index: u32) -> Option<usize> {
    old_index
        .checked_sub(1)
        .map(usize::try_from)
        .and_then(Result::ok)
        .and_then(|index| order.get(index))
        .copied()
}
