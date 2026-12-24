//! Triangle-center summaries and details.

use crate::triangle::FormulaTriangle;
use crate::{EtcError, Extraversion, ReferenceTriangle, expression};

/// Summary of one triangle center from the ETC index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Center {
    /// ETC index, written `X(id)`.
    pub id: u32,
    /// Center name as published by ETC.
    pub name: String,
}

/// Which homogeneous coordinate system an ETC expression uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CenterKind {
    /// Weights over the vertices, `u : v : w`.
    Barycentric,
    /// Distances from the sidelines, `p : q : r`.
    Trilinear,
}

impl CenterKind {
    /// The kind as written in the archive.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Barycentric => "barycentric",
            Self::Trilinear => "trilinear",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, EtcError> {
        match value {
            "barycentric" => Ok(Self::Barycentric),
            "trilinear" => Ok(Self::Trilinear),
            other => Err(EtcError::Archive(format!(
                "unknown triangle-center kind {other:?}",
            ))),
        }
    }
}

/// Formula and prose for one center, loaded from its shard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CenterDetail {
    /// Coordinate system of [`Self::coordinates`].
    pub kind: CenterKind,
    /// ETC expression string, with `:`-separated homogeneous components.
    pub coordinates: String,
    /// Optional ETC prose about the center.
    pub description: Option<String>,
}

impl CenterDetail {
    /// Validates the coordinate syntax without evaluating a particular triangle.
    ///
    /// # Errors
    /// Returns an error for unsupported, malformed, or ambiguous components.
    pub fn validate(&self) -> Result<(), EtcError> {
        match self.components()? {
            Coordinates::Cyclic(component) => expression::validate(component)?,
            Coordinates::Explicit(components) => {
                for component in components {
                    expression::validate(component)?;
                }
            }
        }
        Ok(())
    }

    fn components(&self) -> Result<Coordinates<'_>, EtcError> {
        let components = expression::components(&self.coordinates);
        match components.as_slice() {
            [first, second, third] => {
                let [first, second, third] = [first.trim(), second.trim(), third.trim()];
                match (first.is_empty(), second.is_empty(), third.is_empty()) {
                    (false, true, true) => Ok(Coordinates::Cyclic(first)),
                    (false, false, false) => Ok(Coordinates::Explicit([first, second, third])),
                    _ => Err(EtcError::PartialCoordinates),
                }
            }
            _ => Err(EtcError::ComponentCount {
                found: components.len(),
            }),
        }
    }

    /// Evaluates the center over a reference triangle.
    ///
    /// Returns homogeneous barycentric weights for the vertices `A`, `B`, and
    /// `C`. Trilinear coordinates are converted with the side lengths,
    /// `(p : q : r) -> (a p : b q : c r)`.
    ///
    /// # Errors
    /// Returns an error when the expression does not have exactly three
    /// components or any component is malformed, unsupported, or not finite.
    pub fn barycentric(&self, triangle: &ReferenceTriangle) -> Result<[f64; 3], EtcError> {
        self.barycentric_extraversion(triangle, Extraversion::Central)
    }

    /// Evaluates the selected algebraic version relative to the original vertices.
    ///
    /// Trilinear coordinates are converted with the signed sides. The stored
    /// expression is transformed as written; a different equivalent central
    /// expression need not give the same result after extraversion.
    ///
    /// # Errors
    /// Returns an error for invalid or singular coordinate expressions.
    pub fn barycentric_extraversion(
        &self,
        triangle: &ReferenceTriangle,
        mode: Extraversion,
    ) -> Result<[f64; 3], EtcError> {
        let triangle = FormulaTriangle::new(triangle, mode);
        let mut weights = match self.components()? {
            Coordinates::Explicit(components) => [
                expression::evaluate_formula(components[0], &triangle)?,
                expression::evaluate_formula(components[1], &triangle)?,
                expression::evaluate_formula(components[2], &triangle)?,
            ],
            Coordinates::Cyclic(component) => {
                let next = triangle.cyclic();
                [
                    expression::evaluate_formula(component, &triangle)?,
                    expression::evaluate_formula(component, &next)?,
                    expression::evaluate_formula(component, &next.cyclic())?,
                ]
            }
        };
        if self.kind == CenterKind::Trilinear {
            weights[0] *= triangle.a();
            weights[1] *= triangle.b();
            weights[2] *= triangle.c();
        }
        if weights.iter().any(|weight| !weight.is_finite()) {
            return Err(EtcError::NonFinite);
        }
        if weights.iter().all(|weight| *weight == 0.0) {
            return Err(EtcError::ZeroWeights);
        }
        Ok(weights)
    }
}

enum Coordinates<'a> {
    Explicit([&'a str; 3]),
    Cyclic(&'a str),
}
