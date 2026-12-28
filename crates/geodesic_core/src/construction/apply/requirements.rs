use std::collections::btree_map::Entry;

use crate::{CommandError, Label};

use super::super::{Construction, GeometricObject, ObjectDefinition, TransformDefinition};
use super::dependencies::{
    IntersectableKind, definition_dependencies, is_conic, is_directional_definition,
    is_point_definition, is_supporting_line,
};

impl Construction {
    pub(super) fn require_transform_dependencies(
        &self,
        transform: &TransformDefinition,
    ) -> Result<(), CommandError> {
        match transform {
            TransformDefinition::ReflectLine { axis } => self.require_supporting_line(axis),
            TransformDefinition::ReflectPoint { center } => self.require_point(center),
            TransformDefinition::Translate { from, to } => self.require_points([from, to]),
            TransformDefinition::Rotate { center, from, to }
            | TransformDefinition::Dilate { center, from, to } => {
                self.require_points([center, from, to])
            }
            TransformDefinition::RotatePairs {
                first,
                first_image,
                second,
                second_image,
            } => self.require_points([first, first_image, second, second_image]),
        }
    }

    pub(super) fn require_points<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a Label>,
    ) -> Result<(), CommandError> {
        for label in labels {
            self.require_point(label)?;
        }
        Ok(())
    }

    pub(super) fn require_real_affine_points<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a Label>,
    ) -> Result<(), CommandError> {
        for label in labels {
            self.require_real_affine_point(label)?;
        }
        Ok(())
    }

    pub(super) fn require_supporting_lines<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a Label>,
    ) -> Result<(), CommandError> {
        for label in labels {
            self.require_supporting_line(label)?;
        }
        Ok(())
    }

    pub(super) fn insert(
        &mut self,
        label: Label,
        definition: ObjectDefinition,
    ) -> Result<(), CommandError> {
        if self.is_builtin(&label) {
            return Err(CommandError::ReservedLabel { label });
        }
        match self.definitions.entry(label) {
            Entry::Occupied(entry) => Err(CommandError::DuplicateLabel {
                label: entry.key().clone(),
            }),
            Entry::Vacant(entry) => {
                entry.insert(definition);
                Ok(())
            }
        }
    }

    pub(super) fn require_point(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_point(definition) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "point or directed straight object",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    pub(super) fn require_supporting_line(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_supporting_line(definition) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "line, segment, or ray",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    /// Whether a definition denotes a point, following transform sources.
    fn resolves_to_point(&self, definition: &ObjectDefinition) -> bool {
        is_point_definition(definition)
            || is_directional_definition(definition)
            || match definition {
                ObjectDefinition::Transformed { object, .. } => self
                    .definition(object)
                    .is_some_and(|source| self.resolves_to_point(source)),
                _ => false,
            }
    }

    /// Whether a definition denotes a line, segment, or ray, following
    /// transform sources.
    fn resolves_to_supporting_line(&self, definition: &ObjectDefinition) -> bool {
        is_supporting_line(definition)
            || match definition {
                ObjectDefinition::Transformed { object, .. } => self
                    .definition(object)
                    .is_some_and(|source| self.resolves_to_supporting_line(source)),
                _ => false,
            }
    }

    /// Whether a definition denotes a conic, following transform sources.
    fn resolves_to_conic(&self, definition: &ObjectDefinition) -> bool {
        is_conic(definition)
            || match definition {
                ObjectDefinition::Transformed { object, .. } => self
                    .definition(object)
                    .is_some_and(|source| self.resolves_to_conic(source)),
                _ => false,
            }
    }

    /// Returns how many canonical intersection branches a pair of objects has.
    ///
    /// The limit is the geometric maximum for the pair kind. Branches outside
    /// a bounded locus are included: they are ordered last and evaluate as
    /// undefined.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError`] when either label is not an intersectable locus.
    pub fn intersection_branch_limit(
        &self,
        first: &Label,
        second: &Label,
    ) -> Result<u32, CommandError> {
        let first = self.intersectable_kind(first)?;
        let second = self.intersectable_kind(second)?;
        Ok(match (first, second) {
            (IntersectableKind::Straight, IntersectableKind::Straight) => 1,
            (IntersectableKind::Straight, IntersectableKind::Conic)
            | (IntersectableKind::Conic, IntersectableKind::Straight) => 2,
            (IntersectableKind::Conic, IntersectableKind::Conic) => 4,
        })
    }

    fn intersectable_kind(&self, label: &Label) -> Result<IntersectableKind, CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_supporting_line(definition) => {
                Ok(IntersectableKind::Straight)
            }
            Some(definition) if self.resolves_to_conic(definition) => Ok(IntersectableKind::Conic),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "line, segment, ray, or circle",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    pub(super) fn require_locus(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition)
                if self.resolves_to_supporting_line(definition)
                    || self.resolves_to_conic(definition) =>
            {
                Ok(())
            }
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "line, segment, ray, or circle",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    pub(super) fn require_conic(&self, label: &Label) -> Result<(), CommandError> {
        match self.definition(label) {
            Some(definition) if self.resolves_to_conic(definition) => Ok(()),
            Some(_) => Err(CommandError::WrongObjectKind {
                label: label.clone(),
                expected: "conic",
            }),
            None => Err(CommandError::UnknownLabel {
                label: label.clone(),
            }),
        }
    }

    fn require_real_affine_point(&self, label: &Label) -> Result<(), CommandError> {
        self.require_point(label)?;
        let point = self
            .evaluate()
            .ok()
            .and_then(|snapshot| snapshot.object(label))
            .and_then(|object| match object {
                GeometricObject::Point(point) => Some(point),
                GeometricObject::Line(_)
                | GeometricObject::Segment(_)
                | GeometricObject::Ray(_)
                | GeometricObject::Vector(_)
                | GeometricObject::Conic(_)
                | GeometricObject::CircularArc(_)
                | GeometricObject::CircularSector(_)
                | GeometricObject::FilledPolygon(_)
                | GeometricObject::Measurement(_) => None,
            });
        match point.map(crate::real_affine_point).and_then(Result::ok) {
            Some(_) => Ok(()),
            None => Err(CommandError::NotRealAffinePoint {
                label: label.clone(),
            }),
        }
    }

    pub(super) fn remove_with_dependents(&mut self, label: &Label) -> Result<(), CommandError> {
        if self.is_builtin(label) {
            return Err(CommandError::ReservedLabel {
                label: label.clone(),
            });
        }
        if !self.definitions.contains_key(label) {
            return Err(CommandError::UnknownLabel {
                label: label.clone(),
            });
        }
        let mut removed = std::collections::BTreeSet::from([label.clone()]);
        loop {
            let mut changed = false;
            for (candidate, definition) in &self.definitions {
                if removed.contains(candidate) {
                    continue;
                }
                let grouped_with_removed = matches!(definition, ObjectDefinition::LineAngleBisector { group, .. } if removed.iter().any(|removed_label| matches!(self.definitions.get(removed_label), Some(ObjectDefinition::LineAngleBisector { group: removed_group, .. }) if group == removed_group)));
                if grouped_with_removed
                    || definition_dependencies(definition)
                        .iter()
                        .any(|dependency| removed.contains(*dependency))
                {
                    removed.insert(candidate.clone());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        self.definitions
            .retain(|candidate, _| !removed.contains(candidate));
        Ok(())
    }
}
