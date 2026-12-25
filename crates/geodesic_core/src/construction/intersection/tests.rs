use super::{conic_conic, conic_conic_with_multiplicity, line_conic, line_conic_with_multiplicity};
use crate::{ComplexProjectiveConic, ProjectiveLine, ProjectivePoint};
use num_complex::Complex64;

fn circle(center_x: f64, center_y: f64, radius: f64) -> ComplexProjectiveConic {
    ComplexProjectiveConic::circle(
        Complex64::new(center_x, 0.0),
        Complex64::new(center_y, 0.0),
        Complex64::new(radius * radius, 0.0),
    )
}

fn line(a: f64, b: f64, c: f64) -> ProjectiveLine {
    ProjectiveLine::new(
        Complex64::new(a, 0.0),
        Complex64::new(b, 0.0),
        Complex64::new(c, 0.0),
    )
    .expect("line")
}

fn circle_conic() -> ComplexProjectiveConic {
    ComplexProjectiveConic {
        coefficients: [
            1.0.into(),
            0.0.into(),
            1.0.into(),
            0.0.into(),
            0.0.into(),
            (-1.0).into(),
        ],
        circle: None,
    }
}

fn affine(point: ProjectivePoint) -> (f64, f64) {
    match point.renderability() {
        crate::Renderability::Renderable(point) => (point.x, point.y),
        other => panic!("expected a renderable point, got {other:?}"),
    }
}

#[test]
fn line_circle_intersections_are_invariant_under_line_scaling() {
    let circle = circle(0.0, 0.0, 1.0);
    for scale in [
        Complex64::new(1.0, 0.0),
        Complex64::new(1e-5, 0.0),
        Complex64::new(-3.0, 4.0),
        Complex64::new(1e5, -2e5),
    ] {
        let line = ProjectiveLine::new(0.0.into(), scale, 0.0.into()).expect("line");
        let points = line_conic_with_multiplicity(line, circle).expect("intersections");
        assert_eq!(points.len(), 2, "scale {scale}: {points:?}");
        assert!(
            points.iter().all(|(point, count)| {
                *count == 1 && circle.is_incident_with(*point) && line.is_incident_with(*point)
            }),
            "scale {scale}: {points:?}",
        );
        for x in [-1.0, 1.0] {
            assert!(
                points.iter().any(|(point, _)| {
                    let (actual_x, actual_y) = affine(*point);
                    (actual_x - x).abs() < 1e-8 && actual_y.abs() < 1e-8
                }),
                "scale {scale}: {points:?}",
            );
        }
    }
}

#[test]
fn line_circle_keeps_large_complex_roots() {
    let points = line_conic_with_multiplicity(line(0.0, 1.0, -20_000.0), circle(0.0, 0.0, 1.0))
        .expect("complex intersections");
    assert_eq!(points.len(), 2, "{points:?}");
    assert!(
        points.iter().all(|(point, multiplicity)| {
            *multiplicity == 1
                && point.renderability() == crate::Renderability::NonReal
                && circle(0.0, 0.0, 1.0).is_incident_with(*point)
                && line(0.0, 1.0, -20_000.0).is_incident_with(*point)
        }),
        "{points:?}",
    );
    let expected_imaginary = (20_000.0_f64.powi(2) - 1.0).sqrt();
    assert!(
        points.iter().all(|(point, _)| {
            let [x, y, z] = point.coordinates();
            ((y / z).re - 20_000.0).abs() < 1e-8
                && (x / z).re.abs() < 1e-8
                && ((x / z).im.abs() - expected_imaginary).abs() < 1e-8
        }),
        "{points:?}",
    );

    let points =
        line_conic_with_multiplicity(line(0.0, 1.0, -1_000_000_000.0), circle(0.0, 0.0, 1.0))
            .expect("large complex intersections");
    assert_eq!(points.len(), 2, "{points:?}");
    assert!(
        points.iter().all(|(point, multiplicity)| {
            let [x, y, z] = point.coordinates();
            *multiplicity == 1
                && z.norm() > 0.0
                && ((y / z).re - 1_000_000_000.0).abs() < 1e-6
                && ((x / z).im.abs() - 1_000_000_000.0).abs() < 1e-6
        }),
        "{points:?}",
    );
}

#[test]
fn line_circle_keeps_far_real_roots() {
    let points = line_conic_with_multiplicity(line(0.0, 1.0, 0.0), circle(1_000_000.0, 0.0, 2.0))
        .expect("far real intersections");
    assert_eq!(points.len(), 2, "{points:?}");
    assert!(
        points.iter().all(|(point, multiplicity)| {
            *multiplicity == 1
                && matches!(point.renderability(), crate::Renderability::Renderable(_))
                && circle(1_000_000.0, 0.0, 2.0).is_incident_with(*point)
                && line(0.0, 1.0, 0.0).is_incident_with(*point)
        }),
        "{points:?}",
    );
    assert!(
        points.iter().any(|(point, _)| {
            ((point.coordinates()[0] / point.coordinates()[2]).re - 999_998.0).abs() < 1e-6
        }),
        "{points:?}",
    );
    assert!(
        points.iter().any(|(point, _)| {
            ((point.coordinates()[0] / point.coordinates()[2]).re - 1_000_002.0).abs() < 1e-6
        }),
        "{points:?}",
    );
}

#[test]
fn distant_circle_line_intersections_preserve_local_geometry() {
    let circle = circle(1e9, 0.0, 2.0);
    assert!(!circle.is_incident_with(ProjectivePoint::real_affine(1e9, 0.0)));
    assert!(circle.is_incident_with(ProjectivePoint::real_affine(1e9 + 2.0, 0.0)));
    let scale = crate::ComplexCoordinate::new(3.0, -4.0);
    let scaled_point =
        ProjectivePoint::new(scale * (1e9 + 2.0), 0.0.into(), scale).expect("scaled point");
    assert!(circle.is_incident_with(scaled_point));
    let axis = line(0.0, 1.0, 0.0);
    let roots = line_conic_with_multiplicity(axis, circle).expect("real roots");
    assert_eq!(roots.len(), 2);
    for (point, count) in roots {
        let [x, y, z] = point.coordinates();
        assert_eq!(count, 1);
        assert!((((x / z).re - 1e9).abs() - 2.0).abs() < 1e-6);
        assert!((y / z).norm() < 1e-8);
        assert!(circle.is_incident_with(point));
        assert!(axis.is_incident_with(point));
    }
    let axis = line(0.0, 1.0, -3.0);
    let roots = line_conic_with_multiplicity(axis, circle).expect("complex roots");
    assert_eq!(roots.len(), 2);
    for (point, count) in roots {
        let [x, y, z] = point.coordinates();
        assert_eq!(count, 1);
        assert!(((x / z).re - 1e9).abs() < 1e-6);
        assert!(((x / z).im.abs() - 5.0_f64.sqrt()).abs() < 1e-6);
        assert!(((y / z).re - 3.0).abs() < 1e-8);
        assert!(circle.is_incident_with(point));
        assert!(axis.is_incident_with(point));
    }
    let infinity = line(0.0, 0.0, 1.0);
    let roots = line_conic_with_multiplicity(infinity, circle).expect("circular points");
    assert_eq!(roots.len(), 2);
    assert!(roots.iter().all(|(point, count)| {
        *count == 1 && point.coordinates()[2].norm() == 0.0 && circle.is_incident_with(*point)
    }));
}

#[test]
fn three_point_circle_keeps_local_radius_after_large_translation() {
    let circle = ComplexProjectiveConic::circle_three_points(
        ProjectivePoint::real_affine(1e9 + 2.0, 0.0),
        ProjectivePoint::real_affine(1e9, 2.0),
        ProjectivePoint::real_affine(1e9 - 2.0, 0.0),
    )
    .expect("circle");
    assert!(circle.is_incident_with(ProjectivePoint::real_affine(1e9, -2.0)));
    assert!(!circle.is_incident_with(ProjectivePoint::real_affine(1e9, 0.0)));
    let center = circle.center().expect("center").coordinates();
    assert!(((center[0] / center[2]).re - 1e9).abs() < 1e-6);
    let Some(parameters) = circle.circle else {
        panic!("missing local circle");
    };
    assert!((parameters.radius_squared.re - 4.0).abs() < 1e-6);
}

#[test]
fn distant_complex_circles_keep_finite_and_circular_intersections() {
    let center = |x| {
        ProjectivePoint::new(
            crate::ComplexCoordinate::new(x, 1.0),
            0.0.into(),
            1.0.into(),
        )
        .expect("center")
    };
    let first =
        ComplexProjectiveConic::circle_center_radius(center(1e9), 2.0).expect("first circle");
    let second = ComplexProjectiveConic::circle_center_radius(center(1e9 + 2.0), 2.0)
        .expect("second circle");
    assert_eq!(first.renderability(), crate::ConicRenderability::NonReal);
    assert_eq!(second.renderability(), crate::ConicRenderability::NonReal);
    let roots = conic_conic_with_multiplicity(first, second).expect("intersections");
    assert_eq!(roots.len(), 4, "{roots:?}");
    let mut finite = 0;
    let mut infinite = 0;
    for (point, count) in roots {
        assert_eq!(count, 1);
        assert!(first.is_incident_with(point));
        assert!(second.is_incident_with(point));
        let [x, y, z] = point.coordinates();
        if z.norm() > 0.0 {
            finite += 1;
            assert!(((x / z).re - (1e9 + 1.0)).abs() < 1e-6);
            assert!(((x / z).im - 1.0).abs() < 1e-6);
            assert!(((y / z).re.abs() - 3.0_f64.sqrt()).abs() < 1e-6);
        } else {
            infinite += 1;
        }
    }
    assert_eq!((finite, infinite), (2, 2));
}

#[test]
fn mixed_circle_conic_intersections_allow_complex_coefficient_scaling() {
    let circle = circle(0.0, 0.0, 2.0);
    let coefficients = [1.0 / 9.0, 0.0, 1.0, 0.0, 0.0, -1.0].map(crate::ComplexCoordinate::from);
    let scale = crate::ComplexCoordinate::new(3.0, -4.0);
    let ellipse = ComplexProjectiveConic {
        coefficients,
        circle: None,
    };
    let scaled = ComplexProjectiveConic {
        coefficients: coefficients.map(|value| value * scale),
        circle: None,
    };
    for (first, second) in [(circle, scaled), (scaled, circle)] {
        let roots = conic_conic_with_multiplicity(first, second).expect("intersections");
        assert_eq!(roots.len(), 4);
        assert!(roots.iter().all(|(point, count)| {
            *count == 1 && circle.is_incident_with(*point) && ellipse.is_incident_with(*point)
        }));
    }
}

#[test]
fn multiplicities_cover_line_tangency_and_shared_circle_points() {
    let tangent =
        line_conic_with_multiplicity(line(0.0, 1.0, -1.0), circle(0.0, 0.0, 1.0)).expect("tangent");
    assert_eq!(tangent.len(), 1);
    assert_eq!(tangent[0].1, 2);

    let circles = conic_conic_with_multiplicity(circle(0.0, 0.0, 1.0), circle(2.0, 0.0, 1.0))
        .expect("tangent circles");
    assert_eq!(
        circles
            .iter()
            .map(|(_, multiplicity)| multiplicity)
            .sum::<usize>(),
        4,
    );
    assert!(
        circles.iter().any(|(point, multiplicity)| {
            *multiplicity == 2 && point.is_equivalent_to(ProjectivePoint::real_affine(1.0, 0.0))
        }),
        "{circles:?}",
    );
}

#[test]
fn near_tangent_line_keeps_separated_real_and_complex_roots() {
    for offset in [-1e-4, 1e-4] {
        let points =
            line_conic_with_multiplicity(line(0.0, 1.0, -(1.0 + offset)), circle(0.0, 0.0, 1.0))
                .expect("near tangent");
        assert_eq!(points.len(), 2, "{offset}: {points:?}");
        assert!(points.iter().all(|(_, multiplicity)| *multiplicity == 1));
        for (point, _) in points {
            assert!(circle(0.0, 0.0, 1.0).is_incident_with(point));
            assert!(line(0.0, 1.0, -(1.0 + offset)).is_incident_with(point));
        }
    }
}

#[test]
fn multiplicities_detect_fourth_order_contact() {
    let first = ComplexProjectiveConic {
        circle: None,
        coefficients: [
            0.0.into(),
            0.0.into(),
            1.0.into(),
            (-1.0).into(),
            0.0.into(),
            0.0.into(),
        ],
    };
    let second = ComplexProjectiveConic {
        circle: None,
        coefficients: [
            1.0.into(),
            0.0.into(),
            1.0.into(),
            (-1.0).into(),
            0.0.into(),
            0.0.into(),
        ],
    };
    let intersections = conic_conic_with_multiplicity(first, second).expect("contact");
    assert_eq!(intersections.len(), 1, "{intersections:?}");
    assert_eq!(intersections[0].1, 4, "{intersections:?}");
    assert!(
        intersections[0]
            .0
            .is_equivalent_to(ProjectivePoint::real_affine(0.0, 0.0)),
    );
}

#[test]
fn multiplicities_include_degenerate_components_and_infinite_double_roots() {
    let double_line = ComplexProjectiveConic {
        circle: None,
        coefficients: [
            1.0.into(),
            0.0.into(),
            0.0.into(),
            0.0.into(),
            0.0.into(),
            0.0.into(),
        ],
    };
    let points = conic_conic_with_multiplicity(double_line, circle(0.0, 0.0, 1.0))
        .expect("double line and circle");
    assert_eq!(points.len(), 2, "{points:?}");
    assert!(
        points.iter().all(|(_, multiplicity)| *multiplicity == 2),
        "{points:?}",
    );

    let parallel_lines = ComplexProjectiveConic {
        circle: None,
        coefficients: [
            1.0.into(),
            0.0.into(),
            0.0.into(),
            0.0.into(),
            0.0.into(),
            (-1.0).into(),
        ],
    };
    let points = line_conic_with_multiplicity(line(1.0, 0.0, 0.0), parallel_lines)
        .expect("parallel components");
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].1, 2);
    assert!(points[0].0.is_equivalent_to(
        ProjectivePoint::new(0.0.into(), 1.0.into(), 0.0.into()).expect("point")
    ));
}

#[test]
fn conic_intersections_order_finite_real_before_real_infinity() {
    let first = ComplexProjectiveConic {
        circle: None,
        coefficients: [
            0.0.into(),
            0.0.into(),
            1.0.into(),
            0.5.into(),
            0.0.into(),
            (-1.0).into(),
        ],
    };
    let second = ComplexProjectiveConic {
        circle: None,
        coefficients: [
            0.0.into(),
            1.0.into(),
            1.0.into(),
            0.5.into(),
            0.0.into(),
            (-1.0).into(),
        ],
    };
    let mut points = conic_conic_with_multiplicity(first, second).expect("intersections");
    points.sort_by(|(left, _), (right, _)| {
        crate::projective::compare_points_by_category(left, right)
    });
    assert_eq!(points.len(), 4, "{points:?}");
    let remaining: Vec<_> = points
        .into_iter()
        .map(|(point, _)| point)
        .filter(|point| !point.is_equivalent_to(ProjectivePoint::real_affine(0.0, 1.0)))
        .collect();
    assert!(
        remaining[1].is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)),
        "{remaining:?}",
    );
    assert!(
        remaining[2].is_equivalent_to(
            ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("infinity")
        ),
        "{remaining:?}",
    );
}

#[test]
fn secant_line_cuts_a_circle_in_parameter_order() {
    let points = line_conic(line(0.0, 1.0, 0.0), circle(0.0, 0.0, 1.0)).expect("secant");
    assert_eq!(points.len(), 2);
    let (first_x, first_y) = affine(points[0]);
    let (second_x, second_y) = affine(points[1]);
    assert!((first_x + 1.0).abs() < 1e-9 && first_y.abs() < 1e-9);
    assert!((second_x - 1.0).abs() < 1e-9 && second_y.abs() < 1e-9);
}

#[test]
fn tangent_line_yields_one_point() {
    let points = line_conic(line(0.0, 1.0, -1.0), circle(0.0, 0.0, 1.0)).expect("tangent");
    assert_eq!(points.len(), 1);
    let (x, y) = affine(points[0]);
    assert!(x.abs() < 1e-9 && (y - 1.0).abs() < 1e-9);
}

#[test]
fn missing_line_keeps_complex_conjugate_points() {
    let points = line_conic(line(0.0, 1.0, -2.0), circle(0.0, 0.0, 1.0)).expect("passant");
    assert_eq!(points.len(), 2);
    let mut imaginary: Vec<_> = points
        .iter()
        .map(|point| {
            let [x, y, z] = point.coordinates();
            assert!(x.re.abs() < 1e-9 && (y.re - 2.0).abs() < 1e-9);
            assert!((z.re - 1.0).abs() < 1e-9);
            assert!(y.im.abs() < 1e-9);
            x.im
        })
        .collect();
    imaginary.sort_by(f64::total_cmp);
    assert!((imaginary[0] + 3.0_f64.sqrt()).abs() < 1e-9);
    assert!((imaginary[1] - 3.0_f64.sqrt()).abs() < 1e-9);
}

#[test]
fn line_conic_and_multiplicity_keep_an_infinite_double_root() {
    let conic = circle_conic();
    let tangent_at_infinity =
        ProjectiveLine::new(1.0.into(), Complex64::new(0.0, 1.0), 0.0.into()).expect("line");
    let plain = line_conic(tangent_at_infinity, conic).expect("intersection");
    let with_multiplicity =
        line_conic_with_multiplicity(tangent_at_infinity, conic).expect("intersection");
    assert_eq!(plain.len(), 1, "{plain:?}");
    assert_eq!(with_multiplicity.len(), 1, "{with_multiplicity:?}");
    assert_eq!(with_multiplicity[0].1, 2);
    assert!(
        plain[0].is_equivalent_to(with_multiplicity[0].0),
        "{plain:?} != {with_multiplicity:?}",
    );
    assert_eq!(plain[0].coordinates()[2].norm(), 0.0);
    assert!(conic.is_incident_with(plain[0]));
    assert!(tangent_at_infinity.is_incident_with(plain[0]));
}

#[test]
fn dual_tangent_candidates_keep_projective_multiplicity() {
    let conic = circle(0.0, 0.0, 1.0);
    let point = ProjectivePoint::real_affine(2.0, 0.0);
    let tangents = conic
        .tangent_lines_from_point(point)
        .expect("tangent candidates");
    assert_eq!(tangents.len(), 2, "{tangents:?}");
    assert!(tangents.iter().all(|(_, multiplicity)| *multiplicity == 1));
    assert!(
        tangents
            .iter()
            .all(|(line, _)| line.is_incident_with(point)),
    );
    assert!(tangents.iter().all(|(line, _)| {
        conic
            .tangent_point(*line)
            .is_ok_and(|contact| conic.is_incident_with(contact))
    }));
}

#[test]
fn two_circles_meet_in_four_points_including_the_circular_ones() {
    let points = conic_conic(circle(0.0, 0.0, 1.0), circle(1.0, 0.0, 1.0)).expect("circles");
    assert_eq!(points.len(), 4);
    let mut ys: Vec<_> = points
        .iter()
        .filter_map(|point| match point.renderability() {
            crate::Renderability::Renderable(point) => {
                assert!((point.x - 0.5).abs() < 1e-9);
                Some(point.y)
            }
            _ => None,
        })
        .collect();
    assert_eq!(ys.len(), 2);
    ys.sort_by(f64::total_cmp);
    assert!((ys[0] + 3.0_f64.sqrt() / 2.0).abs() < 1e-9);
    assert!((ys[1] - 3.0_f64.sqrt() / 2.0).abs() < 1e-9);
}

#[test]
fn tangent_circles_yield_the_tangent_and_circular_points() {
    let points = conic_conic(circle(0.0, 0.0, 1.0), circle(2.0, 0.0, 1.0)).expect("circles");
    assert_eq!(points.len(), 3);
    assert!(
        points[2].is_equivalent_to(
            ProjectivePoint::new(1.0.into(), Complex64::new(0.0, -1.0), 0.0.into())
                .expect("circular point")
        ),
        "{points:?}",
    );
    let renderable: Vec<_> = points
        .iter()
        .filter_map(|point| match point.renderability() {
            crate::Renderability::Renderable(point) => Some(point),
            _ => None,
        })
        .collect();
    assert_eq!(renderable.len(), 1);
    assert!((renderable[0].x - 1.0).abs() < 1e-9 && renderable[0].y.abs() < 1e-9);
}

#[test]
fn concentric_circles_meet_at_the_circular_points_at_infinity() {
    let points = conic_conic(circle(0.0, 0.0, 2.0), circle(0.0, 0.0, 1.0)).expect("circles");
    assert_eq!(points.len(), 2);
    for point in points {
        let [_, _, z] = point.coordinates();
        assert!(z.norm() < 1e-9, "concentric circles meet only at infinity");
        assert!(!matches!(
            point.renderability(),
            crate::Renderability::Renderable(_)
        ));
    }
}

#[test]
fn identical_circles_are_not_a_unique_intersection() {
    assert_eq!(
        conic_conic(circle(0.0, 0.0, 1.0), circle(0.0, 0.0, 1.0)),
        Err(crate::ProjectiveError::NonUniqueIntersection),
    );
}

#[test]
fn two_ellipses_return_four_intersections() {
    // Reconstructed from the tablet project: ellipse_2 has foci point_1 and
    // point_2 through point_4, ellipse_3 has foci point_2 and point_3
    // through point_5.
    use crate::ProjectivePoint;
    let point_1 = ProjectivePoint::real_affine(-6.093_999_862_670_898, 1.026_999_592_781_067);
    let point_2 = ProjectivePoint::real_affine(-7.716_000_080_108_643, -1.787_000_417_709_350_6);
    let point_3 = ProjectivePoint::real_affine(-2.704_939_842_224_121, -3.621_975_183_486_938_5);
    let point_4 = ProjectivePoint::real_affine(-4.489_000_320_434_57, 1.711_999_535_560_608);
    let point_5 = ProjectivePoint::real_affine(-4.703_333_377_838_135, -5.649_884_223_937_988);
    let ellipse_2 =
        ComplexProjectiveConic::ellipse_foci_point(point_1, point_2, point_4).expect("ellipse_2");
    let ellipse_3 =
        ComplexProjectiveConic::ellipse_foci_point(point_2, point_3, point_5).expect("ellipse_3");

    let points = conic_conic(ellipse_2, ellipse_3).expect("intersections");
    assert_eq!(points.len(), 4, "{points:?}");
    let with_multiplicity = conic_conic_with_multiplicity(ellipse_2, ellipse_3)
        .expect("intersections with multiplicity");
    assert_eq!(with_multiplicity.len(), 4, "{with_multiplicity:?}");
    assert!(
        with_multiplicity
            .iter()
            .all(|(_, multiplicity)| *multiplicity == 1),
    );
    for point in &points {
        assert!(ellipse_2.is_incident_with(*point), "{point:?}");
        assert!(ellipse_3.is_incident_with(*point), "{point:?}");
    }
    let real: Vec<_> = points
        .iter()
        .map(|point| super::is_real_point(*point))
        .collect();
    assert_eq!(real, vec![true, true, false, false], "{points:?}");
}

#[test]
fn invalid_points_sort_after_finite_complex_points() {
    use crate::ProjectivePoint;
    let real = ProjectivePoint::real_affine(1.0, 2.0);
    let finite_complex = ProjectivePoint::new(
        Complex64::new(1.0, 2.0),
        Complex64::new(3.0, 4.0),
        Complex64::new(1.0, 0.0),
    )
    .expect("finite complex point");
    let non_finite = ProjectivePoint::from_raw_coordinates([
        Complex64::new(f64::NAN, 0.0),
        Complex64::new(f64::INFINITY, 0.0),
        Complex64::new(1.0, 0.0),
    ]);
    let zero = ProjectivePoint::from_raw_coordinates([
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
    ]);

    let mut points = [non_finite, finite_complex, zero, real];
    points.sort_by(super::compare_points);
    assert_eq!(points[0], real);
    assert_eq!(points[1], finite_complex);
    assert!(points[2].normalized_coordinates().is_none());
    assert!(points[3].normalized_coordinates().is_none());
}

#[test]
fn real_intersections_are_ordered_before_imaginary_ones() {
    let circle = circle(0.0, 0.0, 1.0);
    let parabola = ComplexProjectiveConic {
        circle: None,
        coefficients: [
            1.0.into(),
            0.0.into(),
            0.0.into(),
            0.0.into(),
            (-1.0).into(),
            0.0.into(),
        ],
    };
    let points = conic_conic(circle, parabola).expect("intersections");
    assert_eq!(points.len(), 4);
    let real: Vec<_> = points
        .iter()
        .map(|point| super::is_real_point(*point))
        .collect();
    assert_eq!(real, vec![true, true, false, false]);
    for point in &points {
        assert!(circle.is_incident_with(*point));
        assert!(parabola.is_incident_with(*point));
    }

    let scaled = ComplexProjectiveConic {
        circle: None,
        coefficients: parabola
            .coefficients
            .map(|value| value * Complex64::new(0.0, 2.0)),
    };
    let scaled_points = conic_conic(circle, scaled).expect("scaled intersections");
    let scaled_real: Vec<_> = scaled_points
        .iter()
        .map(|point| super::is_real_point(*point))
        .collect();
    assert_eq!(scaled_real, vec![true, true, false, false]);
}
