//! Triangle-center summaries and details.

use crate::{EtcError, ReferenceTriangle, expression};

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
        let components = expression::components(&self.coordinates);
        if components.len() != 3 {
            return Err(EtcError::ComponentCount {
                found: components.len(),
            });
        }
        let mut weights = [0.0; 3];
        for (weight, component) in weights.iter_mut().zip(components) {
            *weight = expression::evaluate(component.trim(), triangle)?;
        }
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
