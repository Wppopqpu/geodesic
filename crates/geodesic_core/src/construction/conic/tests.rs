use num_complex::Complex64;

use super::*;
use crate::{
    AffineConic, ComplexCoordinate, ComplexProjectiveConic, ConicRenderability, ProjectivePoint,
    RealAffinePoint,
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
