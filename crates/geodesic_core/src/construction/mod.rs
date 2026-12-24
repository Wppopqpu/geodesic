mod apply;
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
};
pub use object::{
    AffineCircle, AffineCircularArc, AffineCircularSector, AffineRay, AffineSegment, AffineVector,
    ComplexProjectiveConic, ConicRenderability, GeometricObject, LineAngleBisectorBranch,
    LocusParameter, ObjectDefinition,
};
pub use transform::{ComplexAffineTransform, TransformDefinition, TransformError};

use crate::Label;

use self::builtin::BuiltinObject;

/// The ordered, labeled graph of construction definitions.
#[derive(Clone, Debug, PartialEq)]
pub struct Construction {
    pub(super) definitions: BTreeMap<Label, ObjectDefinition>,
    /// Definitions supplied by the construction itself. They are never part of
    /// the undo history or the persisted document.
    pub(super) builtins: BTreeMap<Label, ObjectDefinition>,
    pub(super) undo_stack: Vec<BTreeMap<Label, ObjectDefinition>>,
    pub(super) redo_stack: Vec<BTreeMap<Label, ObjectDefinition>>,
}

impl Default for Construction {
    fn default() -> Self {
        Self {
            definitions: BTreeMap::new(),
            builtins: BuiltinObject::ALL
                .into_iter()
                .map(|builtin| (builtin.label(), builtin.definition()))
                .collect(),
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
