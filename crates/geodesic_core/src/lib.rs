//! Domain-only geometric construction kernel.
//!
//! This crate deliberately has no GUI, persistence, scripting, or platform
//! dependencies. Adapters submit [`GeoCommand`] values and consume immutable
//! [`GeometrySnapshot`] values.

#![forbid(unsafe_code)]
#![cfg_attr(dylint_lib = "perfectionist", feature(register_tool))]
#![cfg_attr(dylint_lib = "perfectionist", register_tool(perfectionist))]

mod construction;
mod error;
mod incidence;
mod label;
mod polygon;
mod projective;

pub use construction::{
    AffineCircle, AffineCircularArc, AffineCircularSector, AffineConic, AffineEllipse,
    AffineHyperbola, AffineParabola, AffineRay, AffineSegment, AffineVector, AffineView,
    CIRCULAR_POINT_I, CIRCULAR_POINT_J, ComplexAffineTransform, ComplexProjectiveConic,
    ConicRenderability, Construction, GeoCommand, GeometricObject, GeometrySnapshot,
    LINE_AT_INFINITY, LineAngleBisectorBranch, LocusParameter, LocusParameterization,
    ObjectDefinition, PolarConicMode, TangentCandidate, TangentGroup, TangentRenderability,
    TangentSide, TransformDefinition, TransformError,
};
pub use error::{
    CommandError, EvaluationError, HistoryError, LabelError, PreviewError, ProjectiveError,
};
pub use geodesic_etc::Extraversion;
pub use incidence::marked_line_span;
pub use label::{Label, natural_label_cmp};
pub use polygon::{FilledPolygon, PolygonError};
pub(crate) use projective::ProjectiveCoordinates;
pub use projective::{
    ComplexCoordinate, ProjectiveLine, ProjectivePoint, RealAffineLine, RealAffinePoint,
    Renderability, STANDARD_PRECISION, STANDARD_PRECISION_F32, angle_bisector, line_angle_bisector,
    line_through, midpoint, parallel_through, perpendicular_bisector, perpendicular_foot,
    perpendicular_through, real_affine_point, triangle_center,
};

/// Installs ETC data loaded by a platform asset adapter before construction.
///
/// The first catalog wins. A caller that has already evaluated an ETC center
/// keeps the catalog it used, preserving the construction's data source.
///
/// # Errors
///
/// Returns the supplied catalog when another catalog was installed first.
pub fn install_etc_catalog(
    catalog: geodesic_etc::CenterCatalog,
) -> Result<(), geodesic_etc::CenterCatalog> {
    construction::install_etc_catalog(catalog)
}

/// Version of the domain kernel.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
