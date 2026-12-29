//! Public API checks against the external ETC archive.

use geodesic_etc::{CenterCatalog, CenterKind, EtcError, ReferenceTriangle};

fn triangle() -> ReferenceTriangle {
    match ReferenceTriangle::new(4.0, 5.0, 6.0) {
        Ok(triangle) => triangle,
        Err(error) => panic!("4-5-6 must be a valid triangle: {error}"),
    }
}

fn normalized(weights: [f64; 3]) -> [f64; 3] {
    let scale = weights
        .iter()
        .fold(0.0_f64, |maximum, weight| maximum.max(weight.abs()));
    assert!(scale > 0.0, "weights must not all be zero");
    [weights[0] / scale, weights[1] / scale, weights[2] / scale]
}

fn assert_proportional(actual: [f64; 3], expected: [f64; 3]) {
    let actual = normalized(actual);
    let expected = normalized(expected);
    for index in 0..3 {
        assert!(
            (actual[index] - expected[index]).abs() < 1e-12,
            "actual {actual:?}, expected {expected:?}",
        );
    }
}

#[test]
fn x1_is_the_incenter() {
    let triangle = triangle();
    let detail = CenterCatalog::new().detail(1).expect("X(1)");
    assert_eq!(detail.kind, CenterKind::Barycentric);
    let weights = detail.barycentric(&triangle).expect("weights");
    assert_proportional(weights, [triangle.a(), triangle.b(), triangle.c()]);
}

#[test]
fn x100_explicit_cyclic_shorthand_uses_ordered_vertices() {
    let detail = CenterCatalog::new().detail(100).expect("X(100)");
    detail.validate().expect("cyclic formula");
    assert_proportional(
        detail.barycentric(&triangle()).expect("weights"),
        [8.0, -5.0, 12.0],
    );
}

#[test]
fn x2_is_the_centroid() {
    let detail = CenterCatalog::new().detail(2).expect("X(2)");
    let weights = detail.barycentric(&triangle()).expect("weights");
    assert_proportional(weights, [1.0, 1.0, 1.0]);
}

#[test]
fn x3_is_the_circumcenter() {
    let triangle = triangle();
    let detail = CenterCatalog::new().detail(3).expect("X(3)");
    let weights = detail.barycentric(&triangle).expect("weights");
    assert_proportional(
        weights,
        [
            (2.0 * triangle.angle_a()).sin(),
            (2.0 * triangle.angle_b()).sin(),
            (2.0 * triangle.angle_c()).sin(),
        ],
    );
}

#[test]
fn x4_is_the_orthocenter() {
    let triangle = triangle();
    let detail = CenterCatalog::new().detail(4).expect("X(4)");
    let weights = detail.barycentric(&triangle).expect("weights");
    assert_proportional(
        weights,
        [
            1.0 / triangle.conway_a(),
            1.0 / triangle.conway_b(),
            1.0 / triangle.conway_c(),
        ],
    );
}

#[test]
fn x6_is_the_symmedian_point() {
    let triangle = triangle();
    let detail = CenterCatalog::new().detail(6).expect("X(6)");
    assert_eq!(detail.coordinates, "a^(2) : b^(2) : c^(2)");
    let weights = detail.barycentric(&triangle).expect("weights");
    assert_proportional(
        weights,
        [
            triangle.a() * triangle.a(),
            triangle.b() * triangle.b(),
            triangle.c() * triangle.c(),
        ],
    );
}

#[test]
fn trilinear_center_converts_with_side_lengths() {
    let triangle = triangle();
    let detail = CenterCatalog::new().detail(9233).expect("X(9233)");
    assert_eq!(detail.kind, CenterKind::Trilinear);
    let weights = detail.barycentric(&triangle).expect("weights");
    assert_proportional(
        weights,
        [
            triangle.a().powi(8),
            triangle.b().powi(8),
            triangle.c().powi(8),
        ],
    );
}

#[test]
fn unknown_center_is_a_domain_error() {
    let catalog = CenterCatalog::new();
    assert!(matches!(
        catalog.center(u32::MAX),
        Err(EtcError::UnknownCenter(u32::MAX))
    ));
    assert!(matches!(
        catalog.detail(u32::MAX),
        Err(EtcError::UnknownCenter(u32::MAX))
    ));
}
