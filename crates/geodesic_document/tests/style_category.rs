use geodesic_core::{Construction, GeoCommand, Label, ProjectivePoint, TransformDefinition};
use geodesic_document::StyleCategory;

#[test]
fn classifies_stored_objects_and_transforms_but_not_builtins()
-> Result<(), Box<dyn std::error::Error>> {
    let mut construction = Construction::new();
    let a = Label::parse("A")?;
    let b = Label::parse("B")?;
    let line = Label::parse("line")?;
    let image = Label::parse("image")?;
    let image2 = Label::parse("image2")?;

    for (label, x) in [(a.clone(), 0.0), (b.clone(), 1.0)] {
        construction.apply(GeoCommand::AddPoint {
            label,
            point: ProjectivePoint::real_affine(x, 0.0),
        })?;
    }
    construction.apply(GeoCommand::AddLineThrough {
        label: line.clone(),
        first: a.clone(),
        second: b,
    })?;
    for (label, object) in [(image.clone(), line.clone()), (image2.clone(), image)] {
        construction.apply(GeoCommand::AddTransformed {
            label,
            object,
            transform: TransformDefinition::ReflectPoint { center: a.clone() },
        })?;
    }

    assert_eq!(
        StyleCategory::for_label(&construction, &a),
        Some(StyleCategory::Point),
    );
    assert_eq!(
        StyleCategory::for_label(&construction, &line),
        Some(StyleCategory::Line),
    );
    assert_eq!(
        StyleCategory::for_label(&construction, &image2),
        Some(StyleCategory::Line),
    );
    assert_eq!(
        StyleCategory::for_label(&construction, &Label::parse("missing")?),
        None,
    );
    assert_eq!(
        StyleCategory::for_label(&construction, &Label::parse("builtin::I")?),
        None,
    );
    Ok(())
}
