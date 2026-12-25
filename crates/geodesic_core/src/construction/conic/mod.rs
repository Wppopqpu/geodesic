//! General projective conics: construction, center, affine classification,
//! and parametric sampling.
//!
//! The implementation is grouped into the affine shapes and their sampling
//! ([`affine`]), the affine classification of a projective conic
//! ([`classification`]), and construction plus locus parameterization
//! ([`construction`]).

mod affine;
mod classification;
mod construction;
mod dual;
mod tangent_order;

#[cfg(test)]
mod tests;

pub use affine::{
    AffineConic, AffineEllipse, AffineHyperbola, AffineLinePair, AffineParabola, AffineView,
};
pub use construction::LocusParameterization;
pub use tangent_order::{TangentCandidate, TangentGroup, TangentRenderability, TangentSide};
