use super::*;
use crate::{EvaluationError, ObjectDefinition, ProjectiveError, TransformDefinition};

fn transform(object: &str, image: &str, transform: TransformDefinition) -> GeoCommand {
    GeoCommand::AddTransformed {
        label: label(image),
        object: label(object),
        transform,
    }
}

fn centered_transforms(center: &str) -> [TransformDefinition; 2] {
    [
        TransformDefinition::Rotate {
            center: label(center),
            from: label("b"),
            to: label("c"),
        },
        TransformDefinition::Dilate {
            center: label(center),
            from: label("b"),
            to: label("c"),
        },
    ]
}

#[test]
fn object_dependencies_include_transform_center_and_excluded_objects() {
    let image = ObjectDefinition::Transformed {
        object: label("p"),
        transform: centered_transforms("a")[0].clone(),
    };
    assert_eq!(
        image.dependencies(),
        vec![&label("p"), &label("a"), &label("b"), &label("c")],
    );
    let intersection = ObjectDefinition::RemainingIntersection {
        first: label("l"),
        second: label("m"),
        excluded: vec![label("p"), label("p")],
        index: 1,
    };
    assert_eq!(
        intersection.dependencies(),
        vec![&label("l"), &label("m"), &label("p"), &label("p")],
    );
}

#[test]
fn centered_transforms_require_an_existing_point_center() {
    for definition in centered_transforms("missing") {
        let mut construction = Construction::new();
        for name in ["b", "c", "p"] {
            add_point(&mut construction, name, 0.0, 0.0);
        }
        assert!(
            matches!(
                construction.apply(transform("p", "image", definition)),
                Err(crate::CommandError::UnknownLabel { label: missing }) if missing == label("missing")
            ),
            "missing center must be rejected",
        );
    }
}

#[test]
fn centered_transforms_reject_a_non_point_center() {
    for definition in centered_transforms("circle") {
        let mut construction = Construction::new();
        for name in ["b", "c", "p"] {
            add_point(&mut construction, name, 0.0, 0.0);
        }
        construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: label("circle"),
                center: label("b"),
                point: label("c"),
            })
            .expect("circle");
        assert!(
            matches!(
                construction.apply(transform("p", "image", definition)),
                Err(crate::CommandError::WrongObjectKind { label: wrong, .. }) if wrong == label("circle")
            ),
            "non-point center must be rejected",
        );
    }
}

#[test]
fn deleting_transform_center_removes_dependent_objects() {
    for definition in centered_transforms("a") {
        let mut construction = transform_construction(definition);
        construction
            .apply(GeoCommand::Remove { label: label("a") })
            .expect("remove center");
        assert!(
            !construction.contains_label(&label("p_image")),
            "image must be removed with its center",
        );
    }
}

#[test]
fn transformed_points_follow_the_transform_objects() {
    let cases = [
        (
            TransformDefinition::ReflectLine {
                axis: label("axis"),
            },
            (1.0, -1.0),
        ),
        (
            TransformDefinition::Rotate {
                center: label("a"),
                from: label("b"),
                to: label("c"),
            },
            (-1.0, 1.0),
        ),
        (
            TransformDefinition::Dilate {
                center: label("a"),
                from: label("b"),
                to: label("d"),
            },
            (2.0, 2.0),
        ),
        (
            TransformDefinition::Translate {
                from: label("a"),
                to: label("c"),
            },
            (1.0, 2.0),
        ),
        (
            TransformDefinition::ReflectPoint { center: label("a") },
            (-1.0, -1.0),
        ),
    ];
    for (definition, expected) in cases {
        let construction = transform_construction(definition);
        let image = point_at(&construction, "p_image");
        assert!(
            image.is_equivalent_to(ProjectivePoint::real_affine(expected.0, expected.1)),
            "expected {expected:?}, got {image:?}",
        );
    }
}

fn transform_construction(definition: TransformDefinition) -> Construction {
    let mut construction = Construction::new();
    add_point(&mut construction, "a", 0.0, 0.0);
    add_point(&mut construction, "b", 1.0, 0.0);
    add_point(&mut construction, "c", 0.0, 1.0);
    add_point(&mut construction, "d", 2.0, 0.0);
    add_point(&mut construction, "p", 1.0, 1.0);
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("axis"),
            first: label("a"),
            second: label("b"),
        })
        .expect("axis");
    construction
        .apply(transform("p", "p_image", definition))
        .expect("transform");
    construction
}

#[test]
fn transformed_objects_update_with_their_dependencies() {
    let mut construction = Construction::new();
    add_point(&mut construction, "a", 0.0, 0.0);
    add_point(&mut construction, "b", 1.0, 0.0);
    add_point(&mut construction, "c", 0.0, 1.0);
    add_point(&mut construction, "p", 1.0, 1.0);
    construction
        .apply(transform(
            "p",
            "p_image",
            TransformDefinition::Rotate {
                center: label("a"),
                from: label("b"),
                to: label("c"),
            },
        ))
        .expect("transform");
    construction
        .apply(GeoCommand::MovePoint {
            label: label("c"),
            point: ProjectivePoint::real_affine(1.0, 0.0),
        })
        .expect("move");
    let image = point_at(&construction, "p_image");
    // A zero angle leaves the source point in place.
    assert!(image.is_equivalent_to(ProjectivePoint::real_affine(1.0, 1.0)));
}

#[test]
fn transformed_lines_segments_and_conics_keep_their_kind() {
    let mut construction = Construction::new();
    add_point(&mut construction, "a", 0.0, 0.0);
    add_point(&mut construction, "b", 1.0, 0.0);
    add_point(&mut construction, "p", 2.0, 1.0);
    add_point(&mut construction, "q", 3.0, 1.0);
    add_circle(&mut construction, "circle", "a", "b");
    construction
        .apply(GeoCommand::AddSegment {
            label: label("segment"),
            start: label("p"),
            end: label("q"),
        })
        .expect("segment");
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label("line"),
            first: label("p"),
            second: label("q"),
        })
        .expect("line");
    let half_turn = TransformDefinition::ReflectPoint { center: label("a") };
    for object in ["segment", "line", "circle"] {
        construction
            .apply(GeoCommand::AddTransformed {
                label: label(&format!("{object}_image")),
                object: label(object),
                transform: half_turn.clone(),
            })
            .expect("transform");
    }
    let snapshot = construction.evaluate().expect("snapshot");
    assert!(matches!(
        snapshot.object(&label("segment_image")),
        Some(GeometricObject::Segment(_))
    ));
    assert!(matches!(
        snapshot.object(&label("line_image")),
        Some(GeometricObject::Line(_))
    ));
    assert!(matches!(
        snapshot.object(&label("circle_image")),
        Some(GeometricObject::Conic(_))
    ));
}

#[test]
fn two_point_pairs_determine_the_similarity() {
    let mut construction = Construction::new();
    for (name, x, y) in [
        ("first", 1.0, 0.0),
        ("first_image", 0.0, 2.0),
        ("second", 0.0, 1.0),
        ("second_image", -2.0, 0.0),
        ("p", 2.0, 1.0),
    ] {
        add_point(&mut construction, name, x, y);
    }
    construction
        .apply(transform(
            "p",
            "p_image",
            TransformDefinition::RotatePairs {
                first: label("first"),
                first_image: label("first_image"),
                second: label("second"),
                second_image: label("second_image"),
            },
        ))
        .expect("transform");
    let image = point_at(&construction, "p_image");
    assert!(
        image.is_equivalent_to(ProjectivePoint::real_affine(-2.0, 4.0)),
        "{image:?}",
    );
}

#[test]
fn a_center_that_coincides_with_its_point_is_undefined() {
    let mut construction = Construction::new();
    add_point(&mut construction, "a", 0.0, 0.0);
    add_point(&mut construction, "p", 1.0, 1.0);
    construction
        .apply(transform(
            "p",
            "p_image",
            TransformDefinition::Dilate {
                center: label("a"),
                from: label("a"),
                to: label("p"),
            },
        ))
        .expect("definition");

    let snapshot = construction.evaluate().expect("snapshot");
    let error = snapshot
        .undefined()
        .find_map(|(failed, error)| (failed == &label("p_image")).then_some(error))
        .expect("the image is undefined");
    assert!(
        matches!(
            error,
            EvaluationError::Projective {
                source: ProjectiveError::CoincidentAffinePoints,
                ..
            }
        ),
        "{error}",
    );
}
