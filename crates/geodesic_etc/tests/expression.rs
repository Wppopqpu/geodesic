//! Public API checks for ETC expression parsing and evaluation.

use geodesic_etc::{
    CenterDetail, CenterKind, EtcError, Extraversion, ReferenceTriangle, evaluate_expression,
};

fn triangle() -> ReferenceTriangle {
    match ReferenceTriangle::new(4.0, 5.0, 6.0) {
        Ok(triangle) => triangle,
        Err(error) => panic!("4-5-6 must be a valid triangle: {error}"),
    }
}

fn evaluate(expression: &str) -> Result<f64, EtcError> {
    evaluate_expression(expression, &triangle())
}

#[test]
fn implicit_multiplication_matches_explicit_products() {
    let triangle = triangle();
    assert!((evaluate("2R").expect("2R") - 2.0 * triangle.circumradius()).abs() < 1e-12);
    assert!((evaluate("bc").expect("bc") - triangle.b() * triangle.c()).abs() < 1e-12);
    assert!((evaluate("sinA").expect("sinA") - triangle.angle_a().sin()).abs() < 1e-12);
    assert!(
        (evaluate("a(b + c)").expect("distributed")
            - (triangle.a() * (triangle.b() + triangle.c())))
        .abs()
            < 1e-12,
    );
}

#[test]
fn function_application_binds_tighter_than_implicit_products() {
    let triangle = triangle();
    let sin_2a = evaluate("sin 2A").expect("sin 2A");
    assert!((sin_2a - (2.0 * triangle.angle_a()).sin()).abs() < 1e-12);
    let mixed = evaluate("sin A cos B").expect("sin A cos B");
    let expected = triangle.angle_a().sin() * triangle.angle_b().cos();
    assert!((mixed - expected).abs() < 1e-12);
}

#[test]
fn parser_reports_descriptive_errors() {
    assert!(matches!(
        evaluate("a + q"),
        Err(EtcError::UnknownSymbol { .. })
    ));
    assert!(matches!(evaluate("a +"), Err(EtcError::UnexpectedEnd)));
    assert!(matches!(evaluate("(a + b"), Err(EtcError::UnexpectedEnd)));
    assert!(matches!(evaluate("a / 0"), Err(EtcError::DivisionByZero)));
    assert!(matches!(evaluate("sqrt(-1)"), Err(EtcError::NonFinite)));
    assert!(matches!(
        evaluate("1.2.3"),
        Err(EtcError::InvalidNumber { .. })
    ));
    assert!(matches!(
        evaluate("a @ b"),
        Err(EtcError::UnexpectedCharacter { .. })
    ));
    assert!(matches!(evaluate("   "), Err(EtcError::EmptyExpression)));
}

#[test]
fn malformed_center_expression_reports_component_count() {
    let detail = CenterDetail {
        kind: CenterKind::Barycentric,
        coordinates: "a : b".to_owned(),
        description: None,
    };
    assert!(matches!(
        detail.barycentric(&triangle()),
        Err(EtcError::ComponentCount { found: 2 })
    ));
}

#[test]
fn cyclic_coordinates_rotate_complete_symbols_and_preserve_functions() {
    let detail = CenterDetail {
        kind: CenterKind::Barycentric,
        coordinates: "SA + 2a + cosA : :".to_owned(),
        description: None,
    };
    detail.validate().expect("cyclic syntax");
    let weights = detail.barycentric(&triangle()).expect("cyclic weights");
    for (actual, expected) in weights.into_iter().zip([31.25, 24.0625, 14.625]) {
        assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
    }
    let trilinear = CenterDetail {
        kind: CenterKind::Trilinear,
        coordinates: "a : :".to_owned(),
        description: None,
    };
    assert_eq!(
        trilinear.barycentric(&triangle()).expect("trilinear"),
        [16.0, 25.0, 36.0],
    );
}

#[test]
fn cyclic_shorthand_rejects_ambiguous_and_unsupported_forms() {
    for coordinates in [
        "a : b :",
        "a : : c",
        " : b : c",
        " : :",
        "a : q : c",
        "q : :",
    ] {
        let detail = CenterDetail {
            kind: CenterKind::Barycentric,
            coordinates: coordinates.to_owned(),
            description: None,
        };
        assert!(detail.validate().is_err(), "accepted {coordinates}");
        assert!(
            detail.barycentric(&triangle()).is_err(),
            "evaluated {coordinates}",
        );
    }
    let detail = CenterDetail {
        kind: CenterKind::Barycentric,
        coordinates: "a".to_owned(),
        description: None,
    };
    assert!(matches!(
        detail.validate(),
        Err(EtcError::ComponentCount { found: 1 })
    ));
}

#[test]
fn zero_homogeneous_weights_are_rejected() {
    let detail = CenterDetail {
        kind: CenterKind::Barycentric,
        coordinates: "0 : 0 : 0".to_owned(),
        description: None,
    };
    assert!(matches!(
        detail.barycentric(&triangle()),
        Err(EtcError::ZeroWeights)
    ));
}

#[test]
fn extraversion_evaluates_signed_scalars_angles_and_cyclic_coordinates() {
    let triangle = ReferenceTriangle::new(5.0, 3.0, 4.0).expect("triangle");
    let cases = [
        ("s : S : r", [1.0, -6.0, -6.0]),
        ("R : SA : SB", [2.5, 0.0, 16.0]),
        ("SC : SW : omega", [9.0, 25.0, (-12.0_f64 / 25.0).atan()]),
        ("sin A : sin B : sin C", [-1.0, 0.6, 0.8]),
        ("a + 2b + 3c : :", [13.0, -4.0, 3.0]),
    ];
    for (coordinates, expected) in cases {
        let detail = CenterDetail {
            kind: CenterKind::Barycentric,
            coordinates: coordinates.to_owned(),
            description: None,
        };
        let actual = detail
            .barycentric_extraversion(&triangle, Extraversion::A)
            .expect(coordinates);
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-10,
                "{coordinates}: {actual} != {expected}",
            );
        }
    }
    let trilinear = CenterDetail {
        kind: CenterKind::Trilinear,
        coordinates: "1 : 1 : 1".to_owned(),
        description: None,
    };
    for (mode, expected) in [
        (Extraversion::Central, [5.0, 3.0, 4.0]),
        (Extraversion::A, [-5.0, 3.0, 4.0]),
        (Extraversion::B, [5.0, -3.0, 4.0]),
        (Extraversion::C, [5.0, 3.0, -4.0]),
    ] {
        assert_eq!(
            trilinear
                .barycentric_extraversion(&triangle, mode)
                .expect("weights"),
            expected,
        );
    }
}

#[test]
fn extraversion_reports_formula_singularities_without_invalidating_triangle() {
    let triangle = ReferenceTriangle::new(5.0, 3.0, 4.0).expect("triangle");
    let detail = CenterDetail {
        kind: CenterKind::Barycentric,
        coordinates: "sqrt(a) : 1 : 1".to_owned(),
        description: None,
    };
    assert!(
        detail
            .barycentric_extraversion(&triangle, Extraversion::Central)
            .is_ok(),
    );
    assert!(
        detail
            .barycentric_extraversion(&triangle, Extraversion::A)
            .is_err(),
    );
    assert!(
        detail
            .barycentric_extraversion(&triangle, Extraversion::B)
            .is_ok(),
    );
}
