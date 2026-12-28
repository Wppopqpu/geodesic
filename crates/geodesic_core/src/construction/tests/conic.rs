use super::*;
use crate::{ComplexProjectiveConic, Renderability, TangentSide};

fn equivalent_lines(first: ProjectiveLine, second: ProjectiveLine) -> bool {
    let first = first.coefficients();
    let second = second.coefficients();
    ProjectivePoint::new(first[0], first[1], first[2])
        .and_then(|first| {
            ProjectivePoint::new(second[0], second[1], second[2]).map(|second| (first, second))
        })
        .is_ok_and(|(first, second)| first.is_equivalent_to(second))
}

#[test]
fn conic_to_conic_polarity_produces_ordinary_conics() {
    let mut construction = polarity_construction();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("on_lines"),
            point: ProjectivePoint::real_affine(0.25, 0.0),
        })
        .expect("point");
    construction
        .apply(GeoCommand::AddPoint {
            label: label("on_poles"),
            point: ProjectivePoint::real_affine(4.0, 0.0),
        })
        .expect("point");
    construction
        .apply(GeoCommand::AddTangentAtPoint {
            label: label("line_on_lines"),
            point: label("on_lines"),
            conic: label("lines"),
        })
        .expect("tangent");
    construction
        .apply(GeoCommand::AddTangentAtPoint {
            label: label("line_on_poles"),
            point: label("on_poles"),
            conic: label("poles"),
        })
        .expect("tangent");
    let snapshot = construction.evaluate().expect("evaluation");
    for name in ["lines", "poles"] {
        assert!(matches!(
            snapshot.object(&label(name)),
            Some(GeometricObject::Conic(_))
        ));
    }
    let Some(GeometricObject::Conic(lines)) = snapshot.object(&label("lines")) else {
        panic!("polar lines conic");
    };
    let Some(GeometricObject::Conic(poles)) = snapshot.object(&label("poles")) else {
        panic!("pole locus conic");
    };
    assert!(lines.is_incident_with(ProjectivePoint::real_affine(0.25, 0.0)));
    assert!(poles.is_incident_with(ProjectivePoint::real_affine(4.0, 0.0)));
    assert!(matches!(
        snapshot.object(&label("line_on_lines")),
        Some(GeometricObject::Line(_))
    ));
    assert!(matches!(
        snapshot.object(&label("line_on_poles")),
        Some(GeometricObject::Line(_))
    ));
}

fn polarity_construction() -> Construction {
    let mut construction = Construction::new();
    for (name, x, y) in [("o", 0.0, 0.0), ("r", 2.0, 0.0), ("t", 1.0, 0.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label("reference"),
            center: label("o"),
            point: label("r"),
        })
        .expect("reference");
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label("target"),
            center: label("o"),
            point: label("t"),
        })
        .expect("target");
    for (name, mode) in [
        ("lines", crate::PolarConicMode::PolarLines),
        ("poles", crate::PolarConicMode::PoleLocus),
    ] {
        construction
            .apply(GeoCommand::AddPolarConic {
                label: label(name),
                reference: label("reference"),
                target: label("target"),
                mode,
            })
            .expect("polar conic");
    }
    construction
}

#[test]
fn conic_to_conic_polarity_rejects_degenerate_inputs() {
    let mut construction = Construction::new();
    for (name, x) in [("a", 0.0), ("b", 1.0), ("c", 2.0), ("d", 3.0), ("e", 4.0)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, 0.0),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddConicFivePoints {
            label: label("degenerate"),
            first: label("a"),
            second: label("b"),
            third: label("c"),
            fourth: label("d"),
            fifth: label("e"),
        })
        .expect("definition is accepted before evaluation");
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("reference"),
            center: label("a"),
            radius: 1.0,
        })
        .expect("reference");
    construction
        .apply(GeoCommand::AddPolarConic {
            label: label("result"),
            reference: label("reference"),
            target: label("degenerate"),
            mode: crate::PolarConicMode::PolarLines,
        })
        .expect("command validation");
    assert!(construction.evaluate().is_ok());
    assert!(
        construction
            .evaluate()
            .expect("evaluation")
            .undefined()
            .any(|(candidate, _)| candidate == &label("result")),
    );
}

#[test]
fn constructs_circles_with_complex_projective_invariants() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("center", 1.0, 2.0),
        ("point", 4.0, 2.0),
        ("third", 1.0, 5.0),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircleCenterPoint {
            label: label("circle_by_center"),
            center: label("center"),
            point: label("point"),
        })
        .expect("circle");
    construction
        .apply(GeoCommand::AddCircleThreePoints {
            label: label("circle_by_three"),
            first: label("center"),
            second: label("point"),
            third: label("third"),
        })
        .expect("circle");
    let snapshot = construction.evaluate().expect("evaluation");
    for circle_label in ["circle_by_center", "circle_by_three"] {
        let Some(GeometricObject::Conic(circle)) = snapshot.object(&label(circle_label)) else {
            panic!("circle");
        };
        let crate::ConicRenderability::Renderable(crate::AffineConic::Circle(circle_value)) =
            circle.circle_renderability()
        else {
            panic!("real circle: {:?}", circle.renderability());
        };
        let expected_radius = if circle_label == "circle_by_center" {
            3.0
        } else {
            4.5_f64.sqrt()
        };
        assert!((circle_value.radius - expected_radius).abs() < 1e-8);
        assert!(circle.is_incident_with(ProjectivePoint::real_affine(4.0, 2.0)));
    }
}

#[test]
fn circle_construction_and_incidence_are_invariant_under_point_scaling() {
    use num_complex::Complex64;

    for scale in [Complex64::new(1e-12, 2e-12), Complex64::new(1e12, -2e12)] {
        let point = |x: f64, y: f64| {
            ProjectivePoint::new(scale * x, scale * y, scale).expect("scaled point")
        };
        let mut construction = Construction::new();
        for (name, x, y) in [("o", 0.0, 0.0), ("a", 2.0, 0.0), ("b", 0.0, 2.0)] {
            construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: point(x, y),
                })
                .expect("point");
        }
        construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: label("circle"),
                center: label("o"),
                point: label("a"),
            })
            .expect("circle");
        construction
            .apply(GeoCommand::AddCircleThreePoints {
                label: label("three"),
                first: label("o"),
                second: label("a"),
                third: label("b"),
            })
            .expect("circle");
        let snapshot = construction.evaluate().expect("evaluation");
        for name in ["circle", "three"] {
            let Some(GeometricObject::Conic(circle)) = snapshot.object(&label(name)) else {
                panic!("{name} undefined for {scale}");
            };
            assert!(
                circle.is_incident_with(point(2.0, 0.0)),
                "{name}: scaled incident point",
            );
            assert!(
                !circle.is_incident_with(point(10.0, 10.0)),
                "{name}: scaled non-incident point",
            );
        }
    }
}

#[test]
fn diameter_circles_keep_a_complex_center_and_both_ends_incident() {
    use num_complex::Complex64;

    let first = ProjectivePoint::new(
        Complex64::new(1.0, 1.0),
        Complex64::new(2.0, -1.0),
        Complex64::new(1.0, 0.0),
    )
    .expect("first");
    let second = ProjectivePoint::new(
        Complex64::new(3.0, -1.0),
        Complex64::new(4.0, 2.0),
        Complex64::new(1.0, 0.0),
    )
    .expect("second");
    let mut construction = Construction::new();
    for (name, point) in [("first", first), ("second", second)] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point,
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircleDiameter {
            label: label("diameter"),
            first: label("first"),
            second: label("second"),
        })
        .expect("circle");
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Conic(circle)) = snapshot.object(&label("diameter")) else {
        panic!("diameter circle");
    };
    let expected_center = ProjectivePoint::new(
        Complex64::new(2.0, 0.0),
        Complex64::new(3.0, 0.5),
        Complex64::new(1.0, 0.0),
    )
    .expect("expected center");
    assert!(
        circle
            .center()
            .expect("center")
            .is_equivalent_to(expected_center),
        "complex midpoint must be exact",
    );
    assert!(circle.is_incident_with(first));
    assert!(circle.is_incident_with(second));
}

#[test]
fn diameter_circles_with_coincident_ends_are_undefined() {
    let mut construction = Construction::new();
    construction
        .apply(GeoCommand::AddPoint {
            label: label("A"),
            point: ProjectivePoint::real_affine(1.0, 2.0),
        })
        .expect("point");
    construction
        .apply(GeoCommand::AddCircleDiameter {
            label: label("degenerate"),
            first: label("A"),
            second: label("A"),
        })
        .expect("definition remains structurally valid");
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(snapshot.object(&label("degenerate")).is_none());
    assert!(snapshot.undefined().any(|(name, error)| {
        name == &label("degenerate")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::DegenerateConic,
                    ..
                }
            )
    }));
}

#[test]
fn circular_arcs_reject_mismatched_radii_and_persist_valid_objects() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("o", 0.0, 0.0),
        ("a", 2.0, 0.0),
        ("b", 0.0, 2.0),
        ("bad", 0.0, 3.0),
    ] {
        construction
            .apply(GeoCommand::AddPoint {
                label: label(name),
                point: ProjectivePoint::real_affine(x, y),
            })
            .expect("point");
    }
    construction
        .apply(GeoCommand::AddCircularArc {
            label: label("arc"),
            center: label("o"),
            start: label("a"),
            end: label("b"),
        })
        .expect("arc");
    construction
        .apply(GeoCommand::AddCircularArc {
            label: label("invalid_arc"),
            center: label("o"),
            start: label("a"),
            end: label("bad"),
        })
        .expect("definition remains structurally valid");
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(matches!(
        snapshot.object(&label("arc")),
        Some(GeometricObject::CircularArc(_))
    ));
    assert!(snapshot.undefined().any(|(name, error)| {
        name == &label("invalid_arc")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::InvalidCircularArc,
                    ..
                }
            )
    }));
}

#[test]
fn points_on_a_non_circle_conic_follow_the_locus() {
    let mut construction = Construction::new();
    for (name, x, y) in [("f1", -1.0, 0.0), ("f2", 1.0, 0.0), ("through", 0.0, 2.0)] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddEllipseFociPoint {
            label: label("ellipse"),
            first_focus: label("f1"),
            second_focus: label("f2"),
            point: label("through"),
        })
        .expect("ellipse");
    for (name, parameter) in [("p0", 0.0), ("p1", 1.0), ("p2", -2.5)] {
        construction
            .apply(GeoCommand::AddPointOnLocus {
                label: label(name),
                locus: label("ellipse"),
                parameter: LocusParameter::real(parameter),
            })
            .expect("point on ellipse");
    }
    let snapshot = construction.evaluate().expect("snapshot");
    let Some(GeometricObject::Conic(ellipse)) = snapshot.object(&label("ellipse")) else {
        panic!("ellipse");
    };
    for name in ["p0", "p1", "p2"] {
        let Some(GeometricObject::Point(point)) = snapshot.object(&label(name)) else {
            panic!("{name}");
        };
        assert!(ellipse.is_incident_with(point), "{name}");
    }
}

#[test]
fn conic_center_stands_in_point_positions() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 2.0, 0.0);
    add_circle(&mut construction, "c", "o", "a");
    construction
        .apply(GeoCommand::AddConicCenter {
            label: label("center"),
            conic: label("c"),
        })
        .expect("center");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("l"),
            first: label("center"),
            second: label("a"),
        })
        .expect("line through the center");
    let center = point_at(&construction, "center");
    assert!(center.is_equivalent_to(ProjectivePoint::real_affine(0.0, 0.0)));
    assert!(line_at(&construction, "l").is_incident_with(center));
}

#[test]
fn pole_polar_and_tangent_point_definitions_are_projectively_inverse() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_point(&mut construction, "p", 2.0, 0.0);
    add_circle(&mut construction, "circle", "o", "a");
    construction
        .apply(GeoCommand::AddTangentFromPoint {
            label: label("tangent"),
            point: label("p"),
            conic: label("circle"),
            index: 1,
        })
        .expect("tangent");
    construction
        .apply(GeoCommand::AddPoleFromLine {
            label: label("pole"),
            line: label("tangent"),
            conic: label("circle"),
        })
        .expect("pole");
    construction
        .apply(GeoCommand::AddPolarFromPoint {
            label: label("polar"),
            point: label("pole"),
            conic: label("circle"),
        })
        .expect("polar");
    construction
        .apply(GeoCommand::AddTangentPoint {
            label: label("contact"),
            tangent: label("tangent"),
            conic: label("circle"),
        })
        .expect("tangent point");
    let snapshot = construction.evaluate().expect("evaluation");
    assert_projective_inverse(&snapshot);
}

fn assert_projective_inverse(snapshot: &crate::GeometrySnapshot) {
    let Some(GeometricObject::Line(tangent)) = snapshot.object(&label("tangent")) else {
        panic!("tangent line");
    };
    let Some(GeometricObject::Point(pole)) = snapshot.object(&label("pole")) else {
        panic!("pole point");
    };
    let Some(GeometricObject::Line(polar)) = snapshot.object(&label("polar")) else {
        panic!("polar line");
    };
    let Some(GeometricObject::Point(contact)) = snapshot.object(&label("contact")) else {
        panic!("contact point");
    };
    assert!(equivalent_lines(polar, tangent));
    assert!(tangent.is_incident_with(contact));
    assert!(pole.is_equivalent_to(contact));
    assert!(polar.is_incident_with(pole));
}

#[test]
fn tangent_at_point_uses_the_conic_polar_and_rejects_external_points() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_point(&mut construction, "p", 0.0, 1.0);
    add_point(&mut construction, "q", 2.0, 0.0);
    add_circle(&mut construction, "circle", "o", "a");
    construction
        .apply(GeoCommand::AddTangentAtPoint {
            label: label("tangent"),
            point: label("p"),
            conic: label("circle"),
        })
        .expect("tangent at incident point");
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Line(tangent)) = snapshot.object(&label("tangent")) else {
        panic!("tangent line");
    };
    assert!(tangent.is_incident_with(ProjectivePoint::real_affine(0.0, 1.0)));
    assert!(matches!(
        construction.apply(GeoCommand::AddTangentAtPoint {
            label: label("invalid"),
            point: label("q"),
            conic: label("circle"),
        }),
        Err(crate::CommandError::PointNotOnConic { .. })
    ));
}

#[test]
fn tangent_point_rejects_an_explicit_non_tangent_line() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_point(&mut construction, "p", 0.0, 2.0);
    add_circle(&mut construction, "circle", "o", "a");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("secant"),
            first: label("o"),
            second: label("p"),
        })
        .expect("line");
    construction
        .apply(GeoCommand::AddTangentPoint {
            label: label("contact"),
            tangent: label("secant"),
            conic: label("circle"),
        })
        .expect("definition");
    let snapshot = construction.evaluate().expect("evaluation");
    assert!(snapshot.undefined().any(|(name, error)| {
        name == &label("contact")
            && matches!(
                error,
                crate::EvaluationError::Projective {
                    source: crate::ProjectiveError::NotTangentLine,
                    ..
                }
            )
    }));
}

#[test]
fn tangent_objects_select_canonical_point_candidates_and_validate_indices() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_point(&mut construction, "p", 2.0, 0.0);
    add_circle(&mut construction, "circle", "o", "a");
    for (name, index) in [("tangent_1", 1), ("tangent_2", 2)] {
        construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label(name),
                point: label("p"),
                conic: label("circle"),
                index,
            })
            .expect("tangent");
    }
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Conic(circle)) = snapshot.object(&label("circle")) else {
        panic!("circle");
    };
    for name in ["tangent_1", "tangent_2"] {
        let Some(GeometricObject::Line(line)) = snapshot.object(&label(name)) else {
            panic!("{name}");
        };
        let contact = circle.tangent_point(line).expect("contact");
        assert!(circle.is_incident_with(contact));
        assert!(line.is_incident_with(contact));
    }
    assert!(matches!(
        construction.apply(GeoCommand::AddTangentFromPoint {
            label: label("invalid"),
            point: label("p"),
            conic: label("circle"),
            index: 3,
        }),
        Err(crate::CommandError::InvalidTangentIndex {
            index: 3,
            maximum: 2,
            ..
        })
    ));
}

#[test]
fn point_tangent_branches_continue_through_real_and_complex_previews() {
    let mut construction = point_tangent_construction();
    let mut previous = None;
    let mut previous_lines: Option<[ProjectiveLine; 2]> = None;
    for x in [1.8, 1.2, 0.8, 0.0, -0.8, -1.2, -1.8] {
        let (preview, lines) = point_tangent_preview(&construction, previous.as_ref(), x);
        if let Some(previous_lines) = previous_lines {
            assert_continuous_tangent_lines(lines, previous_lines, x);
        }
        previous_lines = Some(lines);
        previous = Some(preview);
    }
    let preview = previous.expect("preview chain");
    construction
        .apply_with_preview(
            GeoCommand::MovePoint {
                label: label("p"),
                point: ProjectivePoint::real_affine(-1.8, 0.0),
            },
            &preview,
        )
        .expect("commit tangent preview");
    assert!(construction.evaluate().is_ok());
}

#[test]
fn point_tangent_branches_restore_their_number_after_complex_state() {
    let mut through_complex = point_tangent_construction();
    let initial = through_complex.evaluate().expect("initial evaluation");
    let initial = ["first", "second"].map(|name| {
        let Some(GeometricObject::Line(line)) = initial.object(&label(name)) else {
            panic!("{name} tangent");
        };
        line
    });
    through_complex
        .apply(GeoCommand::MovePoint {
            label: label("p"),
            point: ProjectivePoint::real_affine(0.5, 0.0),
        })
        .expect("move inside circle");
    let complex = through_complex.evaluate().expect("complex evaluation");
    for name in ["first", "second"] {
        let Some(GeometricObject::Line(line)) = complex.object(&label(name)) else {
            panic!("{name} tangent");
        };
        assert_eq!(line.renderability(), Renderability::NonReal);
    }
    through_complex
        .apply(GeoCommand::MovePoint {
            label: label("p"),
            point: ProjectivePoint::real_affine(1.8, 0.0),
        })
        .expect("move back outside circle");
    let restored = through_complex.evaluate().expect("restored evaluation");

    let mut direct = point_tangent_construction();
    direct
        .apply(GeoCommand::MovePoint {
            label: label("p"),
            point: ProjectivePoint::real_affine(1.8, 0.0),
        })
        .expect("direct move");
    let direct = direct.evaluate().expect("direct evaluation");
    for (name, expected) in ["first", "second"].into_iter().zip(initial) {
        let Some(GeometricObject::Line(restored)) = restored.object(&label(name)) else {
            panic!("{name} restored tangent");
        };
        let Some(GeometricObject::Line(direct)) = direct.object(&label(name)) else {
            panic!("{name} direct tangent");
        };
        assert!(
            equivalent_lines(restored, direct),
            "{name} swapped after complex state",
        );
        assert!(!equivalent_lines(restored, expected), "{name} did not move");
    }
}

fn point_tangent_construction() -> Construction {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_point(&mut construction, "p", 2.0, 0.0);
    add_circle(&mut construction, "circle", "o", "a");
    for (name, index) in [("first", 1), ("second", 2)] {
        construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label(name),
                point: label("p"),
                conic: label("circle"),
                index,
            })
            .expect("tangent");
    }
    construction
}

#[test]
fn points_on_tangents_follow_rotating_input_without_jumping() {
    let mut construction = point_tangent_construction();
    for (name, tangent) in [("on_first", "first"), ("on_second", "second")] {
        construction
            .apply(GeoCommand::AddPointOnLocus {
                label: label(name),
                locus: label(tangent),
                parameter: LocusParameter::real(2.0),
            })
            .expect("point on tangent");
    }
    let mut previous = None;
    for step in 0..=360 {
        let angle = f64::from(step) * std::f64::consts::TAU / 360.0;
        construction
            .apply(GeoCommand::MovePoint {
                label: label("p"),
                point: ProjectivePoint::real_affine(2.0 * angle.cos(), 2.0 * angle.sin()),
            })
            .expect("move tangent input");
        let current = ["on_first", "on_second"].map(|name| {
            let Renderability::Renderable(point) = point_at(&construction, name).renderability()
            else {
                panic!("real point on tangent");
            };
            point
        });
        if let Some(previous) = previous {
            let previous: [crate::RealAffinePoint; 2] = previous;
            for (before, after) in previous.into_iter().zip(current) {
                assert!(
                    before.distance_to(after) < 0.1,
                    "point on tangent jumped at angle {angle}: {before:?} -> {after:?}",
                );
            }
        }
        previous = Some(current);
    }
}

#[test]
fn point_on_tangent_at_moving_contact_does_not_jump() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_circle(&mut construction, "circle", "o", "a");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("contact"),
            locus: label("circle"),
            parameter: LocusParameter::real(0.0),
        })
        .expect("point on circle");
    construction
        .apply(GeoCommand::AddTangentAtPoint {
            label: label("tangent"),
            point: label("contact"),
            conic: label("circle"),
        })
        .expect("tangent");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_tangent"),
            locus: label("tangent"),
            parameter: LocusParameter::real(2.0),
        })
        .expect("point on tangent");
    let mut previous = None;
    for step in 0..=360 {
        let angle = f64::from(step) * std::f64::consts::TAU / 360.0;
        construction
            .apply(GeoCommand::MovePointOnLocus {
                label: label("contact"),
                parameter: LocusParameter::real(angle),
            })
            .expect("move contact");
        let Renderability::Renderable(point) =
            point_at(&construction, "on_tangent").renderability()
        else {
            panic!("real point on tangent");
        };
        if let Some(previous) = previous {
            let previous: crate::RealAffinePoint = previous;
            assert!(
                previous.distance_to(point) < 0.1,
                "point on tangent jumped at angle {angle}: {previous:?} -> {point:?}",
            );
        }
        previous = Some(point);
    }
}

#[test]
fn points_on_common_tangents_follow_rotating_circle_without_jumping() {
    let mut construction = rotating_common_tangent_construction();
    let mut previous = None;
    for step in 0..=360 {
        let angle = f64::from(step) * std::f64::consts::TAU / 360.0;
        construction
            .apply(GeoCommand::MovePoint {
                label: label("o2"),
                point: ProjectivePoint::real_affine(4.0 * angle.cos(), 4.0 * angle.sin()),
            })
            .expect("move circle");
        let current = [1, 2, 3, 4].map(|index| {
            let Renderability::Renderable(point) =
                point_at(&construction, &format!("on_{index}")).renderability()
            else {
                panic!("real point on tangent");
            };
            point
        });
        if let Some(previous) = previous {
            let previous: [crate::RealAffinePoint; 4] = previous;
            for (before, after) in previous.into_iter().zip(current) {
                assert!(
                    before.distance_to(after) < 0.2,
                    "point on common tangent jumped at angle {angle}: {before:?} -> {after:?}",
                );
            }
        }
        previous = Some(current);
    }
}

fn rotating_common_tangent_construction() -> Construction {
    let mut construction = Construction::new();
    add_point(&mut construction, "o1", 0.0, 0.0);
    add_point(&mut construction, "a1", 1.0, 0.0);
    add_point(&mut construction, "o2", 4.0, 0.0);
    add_circle(&mut construction, "c1", "o1", "a1");
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("c2"),
            center: label("o2"),
            radius: 1.0,
        })
        .expect("circle");
    for index in 1..=4 {
        let tangent = format!("tangent_{index}");
        construction
            .apply(GeoCommand::AddCommonTangent {
                label: label(&tangent),
                first: label("c1"),
                second: label("c2"),
                index,
            })
            .expect("common tangent");
        construction
            .apply(GeoCommand::AddPointOnLocus {
                label: label(&format!("on_{index}")),
                locus: label(&tangent),
                parameter: LocusParameter::real(2.0),
            })
            .expect("point on tangent");
    }
    construction
}

#[test]
fn attached_points_follow_diameter_circle_tangents_continuously() {
    let mut construction = diameter_tangent_construction();
    let mut previous = None;
    for step in 0..=720 {
        let angle = f64::from(step) * std::f64::consts::TAU / 720.0;
        construction
            .apply(GeoCommand::MovePoint {
                label: label("b"),
                point: ProjectivePoint::real_affine(
                    -2.726 + 2.6 * angle.cos(),
                    -1.151 + 2.6 * angle.sin(),
                ),
            })
            .expect("move diameter endpoint");
        let current = ["on_tangent", "on_remaining"].map(|name| {
            let Renderability::Renderable(point) = point_at(&construction, name).renderability()
            else {
                panic!("real point");
            };
            point
        });
        if let Some(previous) = previous {
            let previous: [crate::RealAffinePoint; 2] = previous;
            for (before, after) in previous.into_iter().zip(current) {
                assert!(
                    before.distance_to(after) < 0.8,
                    "point jumped at angle {angle}: {before:?} -> {after:?}",
                );
            }
        }
        previous = Some(current);
    }
}

fn diameter_tangent_construction() -> Construction {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("a", -2.725_999_593_734_741, -1.150_937_438_011_169_4),
        ("b", -0.110_999_755_561_351_78, -1.196_937_203_407_287_6),
    ] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(GeoCommand::AddCircleDiameter {
            label: label("circle"),
            first: label("a"),
            second: label("b"),
        })
        .expect("diameter circle");
    construction
        .apply(GeoCommand::AddTangentAtPoint {
            label: label("tangent"),
            point: label("b"),
            conic: label("circle"),
        })
        .expect("tangent");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_tangent"),
            locus: label("tangent"),
            parameter: LocusParameter::real(-1.342_959_173_513_455_4),
        })
        .expect("point");
    construction
        .apply(GeoCommand::AddRemainingTangentFromPoint {
            label: label("remaining"),
            point: label("on_tangent"),
            conic: label("circle"),
            excluded: vec![label("tangent")],
            index: 1,
        })
        .expect("remaining tangent");
    construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label("on_remaining"),
            locus: label("remaining"),
            parameter: LocusParameter::real(4.426_408_753_850_497),
        })
        .expect("point");
    construction
}

fn point_tangent_preview(
    construction: &Construction,
    previous: Option<&Construction>,
    x: f64,
) -> (Construction, [ProjectiveLine; 2]) {
    let preview = construction
        .preview_construction(
            GeoCommand::MovePoint {
                label: label("p"),
                point: ProjectivePoint::real_affine(x, 0.0),
            },
            previous,
        )
        .expect("continuous tangent preview");
    let snapshot = preview.evaluate().expect("preview snapshot");
    let lines = ["first", "second"].map(|name| {
        let Some(GeometricObject::Line(line)) = snapshot.object(&label(name)) else {
            panic!("{name} tangent missing");
        };
        line
    });
    (preview, lines)
}

fn assert_continuous_tangent_lines(
    lines: [ProjectiveLine; 2],
    previous: [ProjectiveLine; 2],
    x: f64,
) {
    assert!(
        line_distance(lines[0], previous[0]) <= line_distance(lines[0], previous[1]) + 1e-10,
        "first tangent branch swapped at x={x}",
    );
    assert!(
        line_distance(lines[1], previous[1]) <= line_distance(lines[1], previous[0]) + 1e-10,
        "second tangent branch swapped at x={x}",
    );
}

fn line_distance(first: ProjectiveLine, second: ProjectiveLine) -> f64 {
    let dual = |line: ProjectiveLine| {
        let [a, b, c] = line.coefficients();
        ProjectivePoint::new(a, b, c)
            .expect("dual line point")
            .normalized_coordinates()
            .expect("normalized dual line point")
    };
    dual(first)
        .into_iter()
        .zip(dual(second))
        .map(|(first, second)| (first - second).norm_sqr())
        .sum::<f64>()
        .sqrt()
}

#[test]
fn common_tangent_fixture_keeps_complex_dual_intersections() {
    let first_center: (f64, f64) = (-0.497_187_495_231_628_4, 5.063_359_260_559_082);
    let first_point: (f64, f64) = (3.794_245_004_653_930_7, -1.810_373_544_692_993_2);
    let second_center: (f64, f64) = (-2.023_671_865_463_257, -1.859_843_730_926_513_7);
    let second_point: (f64, f64) = (2.739_921_808_242_798, -2.169_609_308_242_798);
    let first_radius = (first_center.0 - first_point.0).hypot(first_center.1 - first_point.1);
    let second_radius = (second_center.0 - second_point.0).hypot(second_center.1 - second_point.1);
    let first = ComplexProjectiveConic::circle(
        first_center.0.into(),
        first_center.1.into(),
        (first_radius * first_radius).into(),
    );
    let second = ComplexProjectiveConic::circle(
        second_center.0.into(),
        second_center.1.into(),
        (second_radius * second_radius).into(),
    );
    let candidates = first
        .common_tangent_candidates(&second)
        .expect("fixture common tangents");
    assert_eq!(candidates.len(), 4);
    assert_eq!(
        candidates
            .iter()
            .filter(|candidate| candidate.renderability == crate::TangentRenderability::Renderable)
            .count(),
        2,
    );
}

#[test]
fn tangent_on_conic_preserves_double_candidate_slots() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_circle(&mut construction, "circle", "o", "a");
    add_point(&mut construction, "touch", 1.0, 0.0);
    for (name, index) in [("first", 1), ("second", 2)] {
        construction
            .apply(GeoCommand::AddTangentFromPoint {
                label: label(name),
                point: label("touch"),
                conic: label("circle"),
                index,
            })
            .expect("tangent");
    }
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Line(first)) = snapshot.object(&label("first")) else {
        panic!("first tangent");
    };
    let Some(GeometricObject::Line(second)) = snapshot.object(&label("second")) else {
        panic!("second tangent");
    };
    assert_eq!(first.coefficients(), second.coefficients());
}

#[test]
fn common_tangent_objects_expose_four_canonical_circle_candidates() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o1", 0.0, 0.0);
    add_point(&mut construction, "o2", 4.0, 0.0);
    add_point(&mut construction, "a1", 1.0, 0.0);
    add_point(&mut construction, "a2", 5.0, 0.0);
    add_circle(&mut construction, "first", "o1", "a1");
    add_circle(&mut construction, "second", "o2", "a2");
    for index in 1..=4 {
        construction
            .apply(GeoCommand::AddCommonTangent {
                label: label(&format!("common_{index}")),
                first: label("first"),
                second: label("second"),
                index,
            })
            .expect("common tangent");
    }
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Conic(first)) = snapshot.object(&label("first")) else {
        panic!("first circle");
    };
    let Some(GeometricObject::Conic(second)) = snapshot.object(&label("second")) else {
        panic!("second circle");
    };
    for index in 1..=4 {
        let name = label(&format!("common_{index}"));
        let Some(GeometricObject::Line(line)) = snapshot.object(&name) else {
            panic!("common tangent {index}");
        };
        assert!(first.tangent_point(line).is_ok());
        assert!(second.tangent_point(line).is_ok());
    }
    assert!(matches!(
        construction.apply(GeoCommand::AddCommonTangent {
            label: label("invalid_common"),
            first: label("first"),
            second: label("second"),
            index: 5,
        }),
        Err(crate::CommandError::InvalidTangentIndex {
            index: 5,
            maximum: 4,
            ..
        })
    ));
}

#[test]
fn remaining_point_tangent_definition_consumes_an_excluded_line() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 1.0, 0.0);
    add_point(&mut construction, "p", 2.0, 0.0);
    add_circle(&mut construction, "circle", "o", "a");
    construction
        .apply(GeoCommand::AddLine {
            label: label("marked"),
            line: ProjectiveLine::new(0.5.into(), 0.866_025_403_784_438_6.into(), (-1.0).into())
                .expect("marked tangent"),
        })
        .expect("marked line");
    let excluded = [label("marked")];
    let remaining = construction
        .remaining_tangent_candidates(&label("p"), &label("circle"), &excluded)
        .expect("remaining tangent");
    assert_eq!(remaining.len(), 1);
    construction
        .apply(GeoCommand::AddRemainingTangentFromPoint {
            label: label("remaining"),
            point: label("p"),
            conic: label("circle"),
            excluded: excluded.to_vec(),
            index: 1,
        })
        .expect("remaining tangent definition");
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label("remaining")) else {
        panic!("remaining tangent line");
    };
    assert!(equivalent_lines(line, remaining[0].1));
}

#[test]
fn remaining_common_tangent_definition_consumes_an_excluded_line() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o1", -3.0, 0.0);
    add_point(&mut construction, "a1", -2.0, 0.0);
    add_point(&mut construction, "o2", 3.0, 0.0);
    add_point(&mut construction, "a2", 4.0, 0.0);
    add_circle(&mut construction, "first", "o1", "a1");
    add_circle(&mut construction, "second", "o2", "a2");
    construction
        .apply(GeoCommand::AddLine {
            label: label("marked"),
            line: ProjectiveLine::new(0.0.into(), 1.0.into(), (-1.0).into())
                .expect("marked common tangent"),
        })
        .expect("marked line");
    let excluded = [label("marked")];
    let remaining = construction
        .remaining_common_tangent_candidates(&label("first"), &label("second"), &excluded)
        .expect("remaining common tangent");
    assert_eq!(remaining.len(), 3);
    construction
        .apply(GeoCommand::AddRemainingCommonTangent {
            label: label("remaining"),
            first: label("first"),
            second: label("second"),
            excluded: excluded.to_vec(),
            index: 1,
        })
        .expect("remaining common tangent definition");
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Line(line)) = snapshot.object(&label("remaining")) else {
        panic!("remaining common tangent line");
    };
    assert!(equivalent_lines(line, remaining[0].1));
}

#[test]
fn common_tangent_branches_keep_outer_inner_identity_through_complex_state() {
    let mut construction = common_fixed_circle_tangents();
    let candidates = common_tangent_candidates(&construction);
    assert!(
        candidates[..2]
            .iter()
            .all(|candidate| candidate.side == TangentSide::Outer),
    );
    assert!(
        candidates[2..]
            .iter()
            .all(|candidate| candidate.side == TangentSide::Inner),
    );
    let initial = common_tangent_lines(&construction);
    construction
        .apply(GeoCommand::MovePoint {
            label: label("o2"),
            point: ProjectivePoint::real_affine(1.5, 0.0),
        })
        .expect("move to complex inner tangents");
    assert_complex_common_tangents(&construction);
    construction
        .apply(GeoCommand::MovePoint {
            label: label("o2"),
            point: ProjectivePoint::real_affine(4.0, 0.0),
        })
        .expect("move back to separated circles");
    for (index, expected) in (1..=4).zip(initial) {
        let actual = common_tangent_lines(&construction)[index - 1];
        assert!(
            equivalent_lines(actual, expected),
            "branch {index} changed family",
        );
    }
}

fn common_fixed_circle_tangents() -> Construction {
    let mut construction = Construction::new();
    add_point(&mut construction, "o1", 0.0, 0.0);
    add_point(&mut construction, "o2", 4.0, 0.0);
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("first"),
            center: label("o1"),
            radius: 1.0,
        })
        .expect("first circle");
    construction
        .apply(GeoCommand::AddCircleCenterRadius {
            label: label("second"),
            center: label("o2"),
            radius: 1.0,
        })
        .expect("second circle");
    for index in 1..=4 {
        construction
            .apply(GeoCommand::AddCommonTangent {
                label: label(&format!("common_{index}")),
                first: label("first"),
                second: label("second"),
                index,
            })
            .expect("common tangent");
    }
    construction
}

fn common_tangent_candidates(construction: &Construction) -> Vec<crate::TangentCandidate> {
    let snapshot = construction.evaluate().expect("evaluation");
    let Some(GeometricObject::Conic(first)) = snapshot.object(&label("first")) else {
        panic!("first circle");
    };
    let Some(GeometricObject::Conic(second)) = snapshot.object(&label("second")) else {
        panic!("second circle");
    };
    first
        .common_tangent_candidates(&second)
        .expect("candidates")
}

fn common_tangent_lines(construction: &Construction) -> Vec<ProjectiveLine> {
    let snapshot = construction.evaluate().expect("evaluation");
    (1..=4)
        .map(|index| {
            let Some(GeometricObject::Line(line)) =
                snapshot.object(&label(&format!("common_{index}")))
            else {
                panic!("common tangent {index}");
            };
            line
        })
        .collect()
}

fn assert_complex_common_tangents(construction: &Construction) {
    let snapshot = construction.evaluate().expect("complex evaluation");
    for index in 3..=4 {
        let Some(GeometricObject::Line(line)) = snapshot.object(&label(&format!("common_{index}")))
        else {
            panic!("complex common tangent {index}");
        };
        assert_eq!(line.renderability(), Renderability::NonReal);
    }
}

#[test]
fn common_tangent_swapped_arguments_keep_the_same_slots() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o1", 0.0, 0.0);
    add_point(&mut construction, "o2", 4.0, 0.0);
    add_point(&mut construction, "a1", 1.0, 0.0);
    add_point(&mut construction, "a2", 5.0, 0.0);
    add_circle(&mut construction, "first", "o1", "a1");
    add_circle(&mut construction, "second", "o2", "a2");
    for index in 1..=4 {
        construction
            .apply(GeoCommand::AddCommonTangent {
                label: label(&format!("forward_{index}")),
                first: label("first"),
                second: label("second"),
                index,
            })
            .expect("forward tangent");
        construction
            .apply(GeoCommand::AddCommonTangent {
                label: label(&format!("reverse_{index}")),
                first: label("second"),
                second: label("first"),
                index,
            })
            .expect("reverse tangent");
    }
    let snapshot = construction.evaluate().expect("evaluation");
    for index in 1..=4 {
        let Some(GeometricObject::Line(forward)) =
            snapshot.object(&label(&format!("forward_{index}")))
        else {
            panic!("forward tangent {index}");
        };
        let Some(GeometricObject::Line(reverse)) =
            snapshot.object(&label(&format!("reverse_{index}")))
        else {
            panic!("reverse tangent {index}");
        };
        assert!(equivalent_lines(forward, reverse), "slot {index}");
        let forward_point = forward.affine_point_at(2.0.into()).expect("forward point");
        let reverse_point = reverse.affine_point_at(2.0.into()).expect("reverse point");
        assert!(
            forward_point.is_equivalent_to(reverse_point),
            "slot {index} changed orientation",
        );
    }
}

#[test]
fn common_tangent_objects_expand_a_repeated_root_to_four_slots() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o1", 0.0, 0.0);
    add_point(&mut construction, "o2", 2.0, 0.0);
    add_point(&mut construction, "a1", 1.0, 0.0);
    add_point(&mut construction, "a2", 3.0, 0.0);
    add_circle(&mut construction, "first", "o1", "a1");
    add_circle(&mut construction, "second", "o2", "a2");
    for index in 1..=4 {
        construction
            .apply(GeoCommand::AddCommonTangent {
                label: label(&format!("common_{index}")),
                first: label("first"),
                second: label("second"),
                index,
            })
            .expect("common tangent");
    }
    let snapshot = construction.evaluate().expect("evaluation");
    let lines = (1..=4)
        .map(|index| {
            let Some(GeometricObject::Line(line)) =
                snapshot.object(&label(&format!("common_{index}")))
            else {
                panic!("common tangent {index}");
            };
            line
        })
        .collect::<Vec<_>>();
    assert!(
        lines
            .windows(2)
            .any(|pair| equivalent_lines(pair[0], pair[1])),
    );
}

#[test]
fn prepared_locus_parameterization_matches_point_at_locus_parameter() {
    let mut construction = Construction::new();
    add_point(&mut construction, "o", 0.0, 0.0);
    add_point(&mut construction, "a", 2.0, 0.0);
    add_circle(&mut construction, "c", "o", "a");
    add_point(&mut construction, "f1", -1.0, 0.0);
    add_point(&mut construction, "f2", 1.0, 0.0);
    add_point(&mut construction, "p", 0.0, 2.0);
    construction
        .apply(GeoCommand::AddEllipseFociPoint {
            label: label("e"),
            first_focus: label("f1"),
            second_focus: label("f2"),
            point: label("p"),
        })
        .expect("ellipse");
    let snapshot = construction.evaluate().expect("snapshot");
    for name in ["c", "e"] {
        let Some(GeometricObject::Conic(conic)) = snapshot.object(&label(name)) else {
            panic!("{name}");
        };
        let prepared = conic.locus_parameterization().expect("parameterization");
        for value in [-2.0, -0.5, 0.0, 0.5, 2.0] {
            let parameter = LocusParameter::real(value);
            let expected = conic.point_at_locus_parameter(parameter).expect("point");
            let actual = prepared.point(parameter.value()).expect("prepared point");
            assert!(actual.is_equivalent_to(expected), "{name} at {value}");
        }
    }
}

#[test]
fn open_conic_branches_span_the_view() {
    let view = crate::AffineView {
        center: crate::RealAffinePoint { x: 0.0, y: 0.0 },
        half_width: 100.0,
        half_height: 100.0,
    };
    let shapes = [
        crate::AffineConic::Parabola(crate::AffineParabola {
            vertex: crate::RealAffinePoint { x: 0.0, y: 0.0 },
            focal_length: 0.1,
            rotation: 0.0,
        }),
        crate::AffineConic::Hyperbola(crate::AffineHyperbola {
            center: crate::RealAffinePoint { x: 0.0, y: 0.0 },
            semi_transverse: 0.1,
            semi_conjugate: 0.1,
            rotation: 0.0,
        }),
    ];
    for shape in shapes {
        let polylines = shape.polylines(view);
        assert!(!polylines.is_empty(), "{shape:?}");
        for polyline in polylines {
            for point in [
                polyline.first().expect("start"),
                polyline.last().expect("end"),
            ] {
                assert!(
                    point.x.abs() >= view.half_width - 1e-9
                        || point.y.abs() >= view.half_height - 1e-9,
                    "{shape:?} ends inside the view at {point:?}",
                );
            }
        }
    }
    // A huge branch whose vertex is far from the view still reaches it.
    let far = crate::AffineConic::Hyperbola(crate::AffineHyperbola {
        center: crate::RealAffinePoint { x: 1000.0, y: 0.0 },
        semi_transverse: 1000.0,
        semi_conjugate: 1.0,
        rotation: 0.0,
    });
    let min_x = far
        .sample_points(view)
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    assert!(
        min_x <= -view.half_width,
        "the far branch must reach the left view edge, got {min_x}",
    );
}
