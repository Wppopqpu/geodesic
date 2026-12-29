use std::sync::OnceLock;

use geodesic_etc::{CenterCatalog, EtcError, ReferenceTriangle};

use crate::{
    EvaluationError, Label, ProjectivePoint, RealAffinePoint, STANDARD_PRECISION,
    real_affine_point, triangle_center,
};

pub(super) fn catalog() -> &'static CenterCatalog {
    catalog_storage().get_or_init(CenterCatalog::new)
}

pub(super) fn install_catalog(catalog: CenterCatalog) -> Result<(), CenterCatalog> {
    catalog_storage().set(catalog)
}

fn catalog_storage() -> &'static OnceLock<CenterCatalog> {
    static CATALOG: OnceLock<CenterCatalog> = OnceLock::new();
    &CATALOG
}

pub(super) fn evaluate(
    label: &Label,
    id: u32,
    points: [ProjectivePoint; 3],
    mode: crate::Extraversion,
) -> Result<ProjectivePoint, EvaluationError> {
    let [first, second, third] = points.map(real_affine_point);
    let projective_error = |source| EvaluationError::Projective {
        label: label.clone(),
        source,
    };
    let [first, second, third] = [
        first.map_err(projective_error)?,
        second.map_err(projective_error)?,
        third.map_err(projective_error)?,
    ];
    let error = |source: EtcError| EvaluationError::EtcCenter {
        label: label.clone(),
        id,
        reason: source.to_string(),
    };
    let triangle = reference_triangle(first, second, third).map_err(error)?;
    let weights = catalog()
        .detail(id)
        .and_then(|detail| detail.barycentric_extraversion(&triangle, mode))
        .map_err(error)?;
    triangle_center(points[0], points[1], points[2], weights).map_err(projective_error)
}

fn reference_triangle(
    first: RealAffinePoint,
    second: RealAffinePoint,
    third: RealAffinePoint,
) -> Result<ReferenceTriangle, EtcError> {
    let ab = first.distance_to(second);
    let ac = first.distance_to(third);
    if !ab.is_finite() || !ac.is_finite() || ab == 0.0 || ac == 0.0 {
        return Err(EtcError::InvalidTriangle(
            "vertices are coincident or non-finite",
        ));
    }
    let sine = ((second.x - first.x) / ab) * ((third.y - first.y) / ac)
        - ((second.y - first.y) / ab) * ((third.x - first.x) / ac);
    if sine.abs() <= STANDARD_PRECISION {
        return Err(EtcError::InvalidTriangle("vertices are nearly collinear"));
    }
    ReferenceTriangle::new(second.distance_to(third), ac, ab)
}
