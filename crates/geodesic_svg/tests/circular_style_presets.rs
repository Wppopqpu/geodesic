use geodesic_io::load;
use geodesic_presentation::ViewSpec;

const PROJECT: &str = "(geodesic 1 \
     (point O 0 0) (point A 2 0) (point B 0 2) \
     (circle_center_point circle O A) \
     (circular_arc arc O A B) \
     (circular_sector sector O A B) \
     (semicircle semi A B) \
     (style_preset default_conic \"#123456\" 0.2 0.8 circle dashed) \
     (style_preset accent \"#abcdef\" 0.3 0.6 circle dotted) \
     (style_category conic default_conic) \
     (style_use arc accent) \
     (style sector \"#ff0000\" 0.4 0.4 circle solid))";

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn conic_category_preset_and_object_overrides_reach_svg() -> TestResult {
    let project = load(PROJECT)?;
    let svg = geodesic_svg::render_project(&project)?;
    let view = ViewSpec::default();

    assert_default_conic_style(&svg, &view)?;
    assert_accent_arc(&svg, &view)?;
    assert_sector_override(&svg, &view)?;
    assert!(
        element(&svg, "A")?.contains(&format!(r#"fill="{}""#, geodesic_document::flandre::PLUM)),
    );
    Ok(())
}

fn element<'a>(svg: &'a str, label: &str) -> TestResult<&'a str> {
    let marker = format!(r#"id="{label}""#);
    let element = svg
        .split(&marker)
        .nth(1)
        .ok_or_else(|| format!("object `{label}` not found in svg"))?;
    element
        .split("/>")
        .next()
        .ok_or_else(|| format!("unterminated element `{label}`").into())
}

// Styles persist PostScript points; the default view converts them at
// the application's default camera scale.
fn units(view: &ViewSpec, points: f64) -> f64 {
    view.points_to_world(points)
}

fn dashed(view: &ViewSpec) -> String {
    format!(
        r#"stroke-dasharray="{} {}""#,
        units(view, geodesic_document::flandre::DASHED_BP.0),
        units(view, geodesic_document::flandre::DASHED_BP.1),
    )
}

fn assert_default_conic_style(svg: &str, view: &ViewSpec) -> TestResult {
    for label in ["circle", "semi"] {
        let shape = element(svg, label)?;
        assert!(shape.contains(r##"stroke="#123456""##), "{label}: {shape}");
        assert!(
            shape.contains(&format!(r#"stroke-width="{}""#, units(view, 2.5))),
            "{label}: {shape}",
        );
        assert!(
            shape.contains(r#"stroke-opacity="0.8""#),
            "{label}: {shape}",
        );
        assert!(shape.contains(&dashed(view)), "{label}: {shape}");
    }
    Ok(())
}

fn assert_accent_arc(svg: &str, view: &ViewSpec) -> TestResult {
    let arc = element(svg, "arc")?;
    assert!(arc.contains(r##"stroke="#abcdef""##));
    assert!(arc.contains(&format!(
        r#"stroke-dasharray="0 {}""#,
        units(view, geodesic_document::flandre::DOTTED_BP.1)
    )));
    assert!(arc.contains(r#"stroke-linecap="round""#));
    Ok(())
}

fn assert_sector_override(svg: &str, view: &ViewSpec) -> TestResult {
    let sector = element(svg, "sector")?;
    assert!(sector.contains(r##"fill="#ff0000""##));
    assert!(sector.contains(r#"fill-opacity="0.1""#));
    assert!(sector.contains(&format!(r#"stroke-width="{}""#, units(view, 5.0))));
    assert!(!sector.contains("stroke-dasharray"));
    Ok(())
}
