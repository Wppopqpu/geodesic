//! Built-in projective objects available in every construction.

use crate::{Label, ObjectDefinition, ProjectiveLine, ProjectivePoint};

/// Label of the first circular point at infinity, `(1 : i : 0)`.
pub const CIRCULAR_POINT_I: &str = "builtin::I";
/// Label of the second circular point at infinity, `(1 : -i : 0)`.
pub const CIRCULAR_POINT_J: &str = "builtin::J";
/// Label of the line at infinity, `z = 0`.
pub const LINE_AT_INFINITY: &str = "builtin::infinity_line";

/// One object supplied by the construction itself rather than by a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BuiltinObject {
    CircularPointI,
    CircularPointJ,
    LineAtInfinity,
}

impl BuiltinObject {
    pub(super) const ALL: [Self; 3] = [
        Self::CircularPointI,
        Self::CircularPointJ,
        Self::LineAtInfinity,
    ];

    pub(super) const fn label_str(self) -> &'static str {
        match self {
            Self::CircularPointI => CIRCULAR_POINT_I,
            Self::CircularPointJ => CIRCULAR_POINT_J,
            Self::LineAtInfinity => LINE_AT_INFINITY,
        }
    }

    pub(super) fn label(self) -> Label {
        Label::parse(self.label_str()).expect("built-in labels are valid ASCII identifiers")
    }

    pub(super) fn definition(self) -> ObjectDefinition {
        match self {
            Self::CircularPointI => {
                ObjectDefinition::FreePoint(ProjectivePoint::circular_point(1.0))
            }
            Self::CircularPointJ => {
                ObjectDefinition::FreePoint(ProjectivePoint::circular_point(-1.0))
            }
            Self::LineAtInfinity => ObjectDefinition::FreeLine(ProjectiveLine::line_at_infinity()),
        }
    }
}
