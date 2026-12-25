use num_complex::Complex64;

use super::*;
use crate::{
    AffineConic, ComplexCoordinate, ComplexProjectiveConic, ConicRenderability, LocusParameter,
    ProjectivePoint, RealAffinePoint,
};

fn point(x: f64, y: f64) -> ProjectivePoint {
    ProjectivePoint::real_affine(x, y)
}

fn circle(center: (f64, f64), radius: f64) -> ComplexProjectiveConic {
    ComplexProjectiveConic::circle_center_radius(point(center.0, center.1), radius).expect("circle")
}

#[test]
fn five_points_recover_their_circle() {
    let original = circle((1.0, -2.0), 3.0);
    let parameterization = original.locus_parameterization().expect("parameterization");
    let points = [0.0, 1.0, 2.0, 3.0, 4.0].map(|angle| {
        parameterization
            .point(Complex64::new(angle, 0.0))
            .expect("point")
    });
    let rebuilt = ComplexProjectiveConic::through_five_points(points).expect("conic");
    for point in points {
        assert!(rebuilt.is_incident_with(point));
    }
    let ConicRenderability::Renderable(AffineConic::Circle(value)) = rebuilt.renderability() else {
        panic!("expected a circle, got {:?}", rebuilt.renderability());
    };
    assert!((value.center.x - 1.0).abs() < 1e-8);
    assert!((value.center.y + 2.0).abs() < 1e-8);
    assert!((value.radius - 3.0).abs() < 1e-8);
}

#[test]
fn foci_and_a_point_define_an_ellipse() {
    let conic = ComplexProjectiveConic::ellipse_foci_point(
        point(-2.0, 0.0),
        point(2.0, 0.0),
        point(0.0, 3.0),
    )
    .expect("ellipse");
    let ConicRenderability::Renderable(AffineConic::Ellipse(ellipse)) = conic.renderability()
    else {
        panic!("expected an ellipse, got {:?}", conic.renderability());
    };
    assert!(ellipse.center.x.abs() < 1e-8 && ellipse.center.y.abs() < 1e-8);
    assert!((ellipse.semi_major - 13.0_f64.sqrt()).abs() < 1e-8);
    assert!((ellipse.semi_minor - 3.0).abs() < 1e-8);
    assert!(ellipse.rotation.abs() < 1e-8);
}

#[test]
fn foci_and_a_point_define_a_hyperbola() {
    let conic = ComplexProjectiveConic::hyperbola_foci_point(
        point(-5.0, 0.0),
        point(5.0, 0.0),
        point(3.0, 0.0),
    )
    .expect("hyperbola");
    let ConicRenderability::Renderable(AffineConic::Hyperbola(hyperbola)) = conic.renderability()
    else {
        panic!("expected a hyperbola, got {:?}", conic.renderability());
    };
    assert!(hyperbola.center.x.abs() < 1e-8 && hyperbola.center.y.abs() < 1e-8);
    assert!((hyperbola.semi_transverse - 3.0).abs() < 1e-8);
    assert!((hyperbola.semi_conjugate - 4.0).abs() < 1e-8);
    assert!(hyperbola.rotation.abs() < 1e-8, "{hyperbola:?}");
}

#[test]
fn focus_and_directrix_define_a_parabola() {
    let directrix =
        crate::ProjectiveLine::new(0.0.into(), 1.0.into(), 1.0.into()).expect("directrix");
    let conic = ComplexProjectiveConic::parabola_focus_directrix(point(0.0, 1.0), directrix)
        .expect("parabola");
    let ConicRenderability::Renderable(AffineConic::Parabola(parabola)) = conic.renderability()
    else {
        panic!("expected a parabola, got {:?}", conic.renderability());
    };
    assert!(parabola.vertex.x.abs() < 1e-8 && parabola.vertex.y.abs() < 1e-8);
    assert!((parabola.focal_length - 1.0).abs() < 1e-8);
    assert!((parabola.rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-8);
}

#[test]
fn centers_are_affine_except_for_a_parabola() {
    let circle = circle((1.0, 2.0), 3.0).center().expect("circle center");
    assert!(circle.is_equivalent_to(point(1.0, 2.0)));
    let conic = ComplexProjectiveConic::parabola_focus_directrix(
        point(0.0, 1.0),
        crate::ProjectiveLine::new(0.0.into(), 1.0.into(), 1.0.into()).expect("directrix"),
    )
    .expect("parabola");
    let center = conic.center().expect("center at infinity");
    assert!(matches!(
        center.renderability(),
        crate::Renderability::AtInfinity
    ));
    assert!(center.is_equivalent_to(
        ProjectivePoint::new(0.0.into(), 1.0.into(), 0.0.into()).expect("infinity")
    ));
}

#[test]
fn conic_conic_returns_four_distinct_points() {
    let circle = circle((0.0, 0.0), 2.0);
    let ellipse = ComplexProjectiveConic::ellipse_foci_point(
        point(-1.0, 0.0),
        point(1.0, 0.0),
        point(0.0, 3.0),
    )
    .expect("ellipse");
    let points = super::super::intersection::conic_conic(circle, ellipse).expect("intersections");
    assert_eq!(points.len(), 4);
    for point in &points {
        assert!(circle.is_incident_with(*point));
        assert!(ellipse.is_incident_with(*point));
    }
    for (index, point) in points.iter().enumerate() {
        for other in &points[index + 1..] {
            assert!(!point.is_equivalent_to(*other));
        }
    }
}

#[test]
fn an_ellipse_samples_its_axis_endpoint() {
    let conic = AffineConic::Ellipse(AffineEllipse {
        center: RealAffinePoint { x: 1.0, y: 2.0 },
        semi_major: 4.0,
        semi_minor: 2.0,
        rotation: 0.0,
    });
    let polylines = conic.polylines(AffineView {
        center: RealAffinePoint { x: 0.0, y: 0.0 },
        half_width: 10.0,
        half_height: 10.0,
    });
    assert_eq!(polylines.len(), 1);
    let first = polylines[0][0];
    assert!((first.x - 5.0).abs() < 1e-8 && (first.y - 2.0).abs() < 1e-8);
    let last = *polylines[0].last().expect("closed loop");
    assert!((last.x - first.x).abs() < 1e-8 && (last.y - first.y).abs() < 1e-8);
}

fn conic(values: [f64; 6]) -> ComplexProjectiveConic {
    ComplexProjectiveConic::normalized(values.map(ComplexCoordinate::from))
}

fn line_contains(line: crate::RealAffineLine, x: f64, y: f64) -> bool {
    (line.a * x + line.b * y + line.c).abs() < 1e-8
}

#[allow(
    clippy::many_single_char_names,
    reason = "The coefficient names mirror homogeneous line coordinates."
)]
fn equivalent_lines(first: crate::ProjectiveLine, second: crate::ProjectiveLine) -> bool {
    let [a, b, c] = first.coefficients();
    let [x, y, z] = second.coefficients();
    [b * z - c * y, c * x - a * z, a * y - b * x]
        .into_iter()
        .all(|value| value.norm() <= 1e-8)
}

#[test]
fn circle_duality_uses_the_expected_cross_term_convention() {
    let circle = circle((0.0, 0.0), 2.0);
    let matrix = circle.dual_conic_matrix().expect("dual matrix");
    let coefficients = circle.dual_conic_coefficients().expect("dual coefficients");

    assert_eq!(coefficients[1], 2.0 * matrix[0][1]);
    assert_eq!(coefficients[3], 2.0 * matrix[0][2]);
    assert_eq!(coefficients[4], 2.0 * matrix[1][2]);
    assert!((coefficients[0] / coefficients[5] + 4.0).norm() < 1e-12);
    assert!((coefficients[2] / coefficients[5] + 4.0).norm() < 1e-12);
}

#[test]
fn circle_polar_and_pole_are_projectively_inverse() {
    let circle = circle((0.0, 0.0), 2.0);
    let contact = point(0.0, 2.0);
    let tangent = circle.polar_line(contact).expect("polar");
    let expected_tangent =
        crate::ProjectiveLine::new(0.0.into(), 1.0.into(), (-2.0).into()).expect("line");
    assert!(equivalent_lines(tangent, expected_tangent));
    assert!(tangent.is_incident_with(contact));
    assert!(circle.is_incident_with(circle.tangent_point(tangent).expect("contact point")));

    let recovered = circle.pole_point(tangent).expect("pole");
    assert!(recovered.is_equivalent_to(contact));
    assert!(
        circle
            .tangent_point(tangent)
            .unwrap()
            .is_equivalent_to(contact),
    );

    let polar_again = circle.polar_line(recovered).expect("polar again");
    assert!(equivalent_lines(polar_again, tangent));

    let secant = crate::ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("secant");
    assert_eq!(
        circle.tangent_point(secant),
        Err(crate::ProjectiveError::NotTangentLine),
    );
    assert_eq!(
        circle
            .pole_point(secant)
            .expect("secant pole")
            .renderability(),
        crate::Renderability::AtInfinity,
    );
}

#[test]
fn dual_operations_are_invariant_under_complex_conic_scaling() {
    let base = conic([1.0, 2.0, 3.0, 4.0, 5.0, 7.0]);
    let factor = ComplexCoordinate::new(-3.0, 4.0);
    let scaled = ComplexProjectiveConic {
        coefficients: base.coefficients().map(|value| value * factor),
        circle: None,
    };
    let point = ProjectivePoint::new(
        ComplexCoordinate::new(1.0, 0.5),
        ComplexCoordinate::new(-0.25, 2.0),
        1.0.into(),
    )
    .expect("point");
    let base_polar = base.polar_line(point).expect("base polar");
    let scaled_polar = scaled.polar_line(point).expect("scaled polar");
    assert!(equivalent_lines(base_polar, scaled_polar));

    let base_coefficients = base.dual_conic_coefficients().expect("base dual");
    let scaled_coefficients = scaled.dual_conic_coefficients().expect("scaled dual");
    let ratio = scaled_coefficients[0] / base_coefficients[0];
    assert!(ratio.norm() > 0.0);
    assert!(
        base_coefficients
            .into_iter()
            .zip(scaled_coefficients)
            .all(|(left, right)| (right - ratio * left).norm() < 1e-10),
    );
}

#[test]
fn tangent_candidates_include_multiplicity_and_do_not_depend_on_root_order() {
    let circle = circle((0.0, 0.0), 2.0);
    let on_conic = circle
        .tangent_lines_from_point(point(2.0, 0.0))
        .expect("tangent at point");
    assert_eq!(on_conic.len(), 1);
    assert_eq!(on_conic[0].1, 2);
    assert!(on_conic[0].0.is_incident_with(point(2.0, 0.0)));
    assert!(
        circle
            .tangent_point(on_conic[0].0)
            .expect("contact")
            .is_equivalent_to(point(2.0, 0.0)),
    );

    let outside = circle
        .tangent_lines_from_point(point(4.0, 0.0))
        .expect("two tangents");
    assert_eq!(outside.len(), 2);
    assert!(outside.iter().all(|(line, multiplicity)| {
        *multiplicity == 1
            && line.is_incident_with(point(4.0, 0.0))
            && circle.is_incident_with(circle.tangent_point(*line).expect("contact"))
    }));
}

#[test]
fn duality_works_for_ellipse_hyperbola_and_parabola() {
    let ellipse = ComplexProjectiveConic::ellipse_foci_point(
        point(-2.0, 0.0),
        point(2.0, 0.0),
        point(0.0, 3.0),
    )
    .expect("ellipse");
    let hyperbola = ComplexProjectiveConic::hyperbola_foci_point(
        point(-5.0, 0.0),
        point(5.0, 0.0),
        point(3.0, 0.0),
    )
    .expect("hyperbola");
    let directrix =
        crate::ProjectiveLine::new(0.0.into(), 1.0.into(), 1.0.into()).expect("directrix");
    let parabola = ComplexProjectiveConic::parabola_focus_directrix(point(0.0, 1.0), directrix)
        .expect("parabola");

    for conic in [ellipse, hyperbola, parabola] {
        let contact = conic
            .point_at_locus_parameter(LocusParameter::real(0.37))
            .expect("point on conic");
        let tangent = conic.polar_line(contact).expect("polar");
        assert!(tangent.is_incident_with(contact));
        assert!(
            conic
                .tangent_point(tangent)
                .expect("tangent contact")
                .is_equivalent_to(contact),
        );
        assert!(conic.dual_conic_matrix().is_ok());
        assert!(conic.dual_conic_coefficients().is_ok());
    }
}

#[test]
fn tangent_candidates_support_complex_and_infinite_points() {
    let circle = circle((0.0, 0.0), 2.0);
    let infinity = ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("infinity");
    let infinite_tangents = circle
        .tangent_lines_from_point(infinity)
        .expect("tangents from infinity");
    assert_eq!(infinite_tangents.len(), 2);
    assert!(infinite_tangents.iter().all(|(line, multiplicity)| {
        *multiplicity == 1 && line.is_incident_with(infinity) && circle.tangent_point(*line).is_ok()
    }));

    let complex_point = ProjectivePoint::new(
        ComplexCoordinate::new(0.5, 1.5),
        ComplexCoordinate::new(-0.25, 0.75),
        1.0.into(),
    )
    .expect("complex point");
    let complex_tangents = circle
        .tangent_lines_from_point(complex_point)
        .expect("complex tangents");
    assert_eq!(complex_tangents.len(), 2);
    assert!(complex_tangents.iter().all(|(line, multiplicity)| {
        *multiplicity == 1
            && line.is_incident_with(complex_point)
            && circle.tangent_point(*line).is_ok()
    }));
}

fn tangent_angle(conic: &ComplexProjectiveConic, line: crate::ProjectiveLine) -> Option<f64> {
    let center = crate::real_affine_point(conic.center().ok()?).ok()?;
    let contact = crate::real_affine_point(conic.tangent_point(line).ok()?).ok()?;
    Some(
        (contact.y - center.y)
            .atan2(contact.x - center.x)
            .rem_euclid(std::f64::consts::TAU),
    )
}

fn same_side_of_line(
    line: crate::ProjectiveLine,
    first: RealAffinePoint,
    second: RealAffinePoint,
) -> Option<bool> {
    let crate::Renderability::Renderable(line) = line.renderability() else {
        return None;
    };
    let first_value = line.a * first.x + line.b * first.y + line.c;
    let second_value = line.a * second.x + line.b * second.y + line.c;
    Some(first_value.is_sign_positive() == second_value.is_sign_positive())
}

#[test]
fn canonical_common_tangents_put_outer_circle_tangents_first() {
    let first = circle((0.0, 0.0), 1.0);
    let second = circle((4.0, 0.0), 1.0);
    let candidates = first
        .canonical_common_tangent_lines(&second)
        .expect("common tangents");
    assert_eq!(candidates.len(), 4);

    let sides: Vec<_> = candidates
        .iter()
        .map(|(line, _)| {
            same_side_of_line(
                *line,
                RealAffinePoint { x: 0.0, y: 0.0 },
                RealAffinePoint { x: 4.0, y: 0.0 },
            )
            .expect("real common tangent")
        })
        .collect();
    assert_eq!(sides, [true, true, false, false]);

    let outer_angles = candidates[..2]
        .iter()
        .map(|(line, _)| tangent_angle(&first, *line).expect("outer contact"))
        .collect::<Vec<_>>();
    assert!(outer_angles[0] < outer_angles[1]);
}

#[test]
fn common_tangent_metadata_is_symmetric_and_classified() {
    let first = circle((0.0, 0.0), 1.0);
    let second = circle((4.0, 0.0), 1.0);
    let forward = first
        .common_tangent_candidates(&second)
        .expect("forward candidates");
    let reverse = second
        .common_tangent_candidates(&first)
        .expect("reverse candidates");
    assert_eq!(forward.len(), 4);
    assert_eq!(
        forward
            .iter()
            .map(|candidate| candidate.side)
            .collect::<Vec<_>>(),
        [
            crate::TangentSide::Outer,
            crate::TangentSide::Outer,
            crate::TangentSide::Inner,
            crate::TangentSide::Inner,
        ],
    );
    assert!(
        forward
            .iter()
            .all(|candidate| candidate.renderability == crate::TangentRenderability::Renderable),
    );
    assert!(
        forward
            .iter()
            .zip(reverse)
            .all(|(left, right)| equivalent_lines(left.line, right.line)),
    );
}

#[test]
fn common_tangent_metadata_preserves_tangent_contact_multiplicity() {
    let first = circle((0.0, 0.0), 1.0);
    let second = circle((2.0, 0.0), 1.0);
    let candidates = first
        .common_tangent_candidates(&second)
        .expect("tangent candidates");
    assert_eq!(
        candidates
            .iter()
            .map(|candidate| candidate.multiplicity)
            .sum::<usize>(),
        4,
    );
    assert!(
        candidates
            .iter()
            .any(|candidate| candidate.multiplicity > 1),
    );
}

#[test]
fn canonical_circle_tangent_order_survives_small_center_and_radius_changes() {
    let original_first = circle((0.0, 0.0), 1.0);
    let original_second = circle((4.0, 0.0), 1.0);
    let changed_first = circle((0.001, -0.002), 1.001);
    let changed_second = circle((4.002, 0.003), 0.999);
    let original = original_first
        .canonical_common_tangent_lines(&original_second)
        .expect("original tangents");
    let changed = changed_first
        .canonical_common_tangent_lines(&changed_second)
        .expect("changed tangents");
    assert_eq!(original.len(), changed.len());

    let original_angles: Vec<_> = original
        .iter()
        .map(|(line, _)| tangent_angle(&original_first, *line).expect("original contact"))
        .collect();
    let changed_angles: Vec<_> = changed
        .iter()
        .map(|(line, _)| tangent_angle(&changed_first, *line).expect("changed contact"))
        .collect();
    assert!(
        original_angles[..2]
            .windows(2)
            .all(|pair| pair[0] <= pair[1]),
    );
    assert!(
        original_angles[2..]
            .windows(2)
            .all(|pair| pair[0] <= pair[1]),
    );
    assert!(
        changed_angles[..2]
            .windows(2)
            .all(|pair| pair[0] <= pair[1]),
    );
    assert!(
        changed_angles[2..]
            .windows(2)
            .all(|pair| pair[0] <= pair[1]),
    );
    assert!(
        original_angles
            .iter()
            .zip(changed_angles)
            .all(|(left, right)| (left - right).abs() < 0.01),
    );
}

#[test]
fn canonical_point_tangent_order_handles_real_complex_and_infinite_points() {
    let circle = circle((0.0, 0.0), 2.0);
    let real = circle
        .canonical_tangent_lines_from_point(point(4.0, 0.0))
        .expect("real point tangents");
    let real_angles: Vec<_> = real
        .iter()
        .map(|(line, _)| tangent_angle(&circle, *line).expect("real contact"))
        .collect();
    assert!(real_angles.windows(2).all(|pair| pair[0] <= pair[1]));

    let complex_point = ProjectivePoint::new(
        ComplexCoordinate::new(0.5, 1.5),
        ComplexCoordinate::new(-0.25, 0.75),
        1.0.into(),
    )
    .expect("complex point");
    let complex = circle
        .canonical_tangent_lines_from_point(complex_point)
        .expect("complex point tangents");
    assert_eq!(complex.len(), 2);
    assert!(
        complex
            .iter()
            .all(|(line, _)| !matches!(line.renderability(), crate::Renderability::Renderable(_))),
    );
    let repeat = circle
        .canonical_tangent_lines_from_point(complex_point)
        .expect("repeat complex point tangents");
    assert!(
        complex
            .iter()
            .zip(repeat)
            .all(|((left, _), (right, _))| { equivalent_lines(*left, right) }),
    );

    let infinity = ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("infinity");
    let infinite_candidates = circle
        .canonical_tangent_lines_from_point(infinity)
        .expect("infinite point tangents");
    assert_eq!(infinite_candidates.len(), 2);
    assert!(
        infinite_candidates
            .iter()
            .all(|(line, _)| line.is_incident_with(infinity)),
    );
}

#[test]
fn canonical_common_tangents_fall_back_for_a_parabola() {
    let directrix =
        crate::ProjectiveLine::new(0.0.into(), 1.0.into(), 1.0.into()).expect("directrix");
    let parabola = ComplexProjectiveConic::parabola_focus_directrix(point(0.0, 1.0), directrix)
        .expect("parabola");
    assert!(matches!(
        parabola.center().expect("parabola center").renderability(),
        crate::Renderability::AtInfinity
    ));

    let circle = circle((4.0, 0.0), 1.0);
    let candidates = parabola
        .canonical_common_tangent_lines(&circle)
        .expect("parabola common tangents");
    let repeat = parabola
        .canonical_common_tangent_lines(&circle)
        .expect("repeat parabola common tangents");
    assert_eq!(candidates.len(), repeat.len());
    assert!(
        candidates
            .iter()
            .zip(repeat)
            .all(|((left, _), (right, _))| equivalent_lines(*left, right)),
    );
}

#[test]
fn canonical_common_tangents_report_repeated_and_degenerate_inputs() {
    let circle = circle((0.0, 0.0), 1.0);
    assert_eq!(
        circle.canonical_common_tangent_lines(&circle),
        Err(crate::ProjectiveError::NonUniqueIntersection),
    );

    let degenerate = conic([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        degenerate.canonical_common_tangent_lines(&circle),
        Err(crate::ProjectiveError::DegenerateConic),
    );
}

#[test]
fn canonical_point_tangent_order_supports_general_central_conics() {
    let ellipse = ComplexProjectiveConic::ellipse_foci_point(
        point(-2.0, 0.0),
        point(2.0, 0.0),
        point(0.0, 3.0),
    )
    .expect("ellipse");
    let hyperbola = ComplexProjectiveConic::hyperbola_foci_point(
        point(-5.0, 0.0),
        point(5.0, 0.0),
        point(3.0, 0.0),
    )
    .expect("hyperbola");

    for (conic, source) in [(ellipse, point(0.0, 4.0)), (hyperbola, point(6.0, 0.0))] {
        let candidates = conic
            .canonical_tangent_lines_from_point(source)
            .expect("central conic tangents");
        assert_eq!(candidates.len(), 2);
        assert!(
            candidates
                .iter()
                .all(|(line, _)| line.is_incident_with(source)),
        );
        let repeat = conic
            .canonical_tangent_lines_from_point(source)
            .expect("repeat central conic tangents");
        assert!(
            candidates
                .iter()
                .zip(repeat)
                .all(|((left, _), (right, _))| equivalent_lines(*left, right)),
        );
    }
}

#[test]
fn dual_operations_reject_a_singular_conic() {
    let degenerate = conic([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let point = point(1.0, 1.0);
    let line = crate::ProjectiveLine::new(1.0.into(), 0.0.into(), 0.0.into()).expect("line");

    assert_eq!(
        degenerate.dual_conic_matrix(),
        Err(crate::ProjectiveError::DegenerateConic),
    );
    assert_eq!(
        degenerate.dual_conic_coefficients(),
        Err(crate::ProjectiveError::DegenerateConic),
    );
    assert_eq!(
        degenerate.polar_line(point),
        Err(crate::ProjectiveError::DegenerateConic),
    );
    assert_eq!(
        degenerate.pole_point(line),
        Err(crate::ProjectiveError::DegenerateConic),
    );
    assert_eq!(
        degenerate.tangent_lines_from_point(point),
        Err(crate::ProjectiveError::DegenerateConic),
    );
    assert_eq!(
        degenerate.tangent_point(line),
        Err(crate::ProjectiveError::DegenerateConic),
    );
}

#[test]
fn degenerate_conics_classify_as_lines_or_points() {
    let pair = conic([1.0, 0.0, -1.0, 0.0, 0.0, 0.0]);
    let ConicRenderability::Renderable(AffineConic::LinePair(lines)) = pair.renderability() else {
        panic!("expected a line pair, got {:?}", pair.renderability());
    };
    assert!(
        (line_contains(lines.first, 1.0, 1.0) && line_contains(lines.second, 1.0, -1.0))
            || (line_contains(lines.first, 1.0, -1.0) && line_contains(lines.second, 1.0, 1.0)),
    );
    assert!(
        pair.center()
            .expect("center")
            .is_equivalent_to(point(0.0, 0.0)),
    );

    let parallel = conic([1.0, 0.0, 0.0, 0.0, 0.0, -1.0]);
    let ConicRenderability::Renderable(AffineConic::LinePair(lines)) = parallel.renderability()
    else {
        panic!(
            "expected parallel lines, got {:?}",
            parallel.renderability(),
        );
    };
    assert!(
        (line_contains(lines.first, 1.0, 0.0) && line_contains(lines.second, -1.0, 0.0))
            || (line_contains(lines.first, -1.0, 0.0) && line_contains(lines.second, 1.0, 0.0)),
    );

    let double = conic([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(matches!(
        double.renderability(),
        ConicRenderability::Renderable(AffineConic::DoubleLine(_))
    ));

    let isolated = conic([1.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    let ConicRenderability::Renderable(AffineConic::Point(value)) = isolated.renderability() else {
        panic!(
            "expected an isolated point, got {:?}",
            isolated.renderability(),
        );
    };
    assert!(value.x.abs() < 1e-8 && value.y.abs() < 1e-8);
}

#[test]
fn conic_conic_handles_a_degenerate_component() {
    let pair = conic([1.0, 0.0, -1.0, 0.0, 0.0, 0.0]);
    let circle = circle((0.0, 0.0), 1.0);
    let points = super::super::intersection::conic_conic(pair, circle).expect("intersections");
    assert_eq!(points.len(), 4);
    for point in points {
        assert!(circle.is_incident_with(point));
        assert!(pair.is_incident_with(point));
    }
}
