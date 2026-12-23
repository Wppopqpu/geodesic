use geodesic_io::load;

#[test]
fn conic_category_preset_and_object_overrides_reach_svg() {
    let project = load(
        "(geodesic 1 \
         (point O 0 0) (point A 2 0) (point B 0 2) \
         (circle_center_point circle O A) \
         (circular_arc arc O A B) \
         (circular_sector sector O A B) \
         (semicircle semi A B) \
         (style_preset default_conic \"#123456\" 0.2 0.8 circle dashed) \
         (style_preset accent \"#abcdef\" 0.3 0.6 circle dotted) \
         (style_category conic default_conic) \
         (style_use arc accent) \
         (style sector \"#ff0000\" 0.4 0.4 circle solid))",
    )
    .expect("project");
    let svg = geodesic_svg::render_project(&project).expect("svg");
    let element = |label: &str| {
        let marker = format!(r#"id="{label}""#);
        svg.split(&marker)
            .nth(1)
            .expect("object in svg")
            .split("/>")
            .next()
            .expect("element end")
    };
    // Styles persist PostScript points; the default view converts them at
    // the application's default camera scale.
    let view = geodesic_presentation::ViewSpec::default();
    let units = |points: f64| view.points_to_world(points);
    let dashed = format!(
        r#"stroke-dasharray="{} {}""#,
        units(geodesic_document::flandre::DASHED_BP.0),
        units(geodesic_document::flandre::DASHED_BP.1),
    );

    for label in ["circle", "semi"] {
        let shape = element(label);
        assert!(shape.contains(r##"stroke="#123456""##), "{label}: {shape}");
        assert!(
            shape.contains(&format!(r#"stroke-width="{}""#, units(2.5))),
            "{label}: {shape}",
        );
        assert!(
            shape.contains(r#"stroke-opacity="0.8""#),
            "{label}: {shape}",
        );
        assert!(shape.contains(&dashed), "{label}: {shape}");
    }
    let arc = element("arc");
    assert!(arc.contains(r##"stroke="#abcdef""##));
    assert!(arc.contains(&format!(
        r#"stroke-dasharray="0 {}""#,
        units(geodesic_document::flandre::DOTTED_BP.1)
    )));
    assert!(arc.contains(r#"stroke-linecap="round""#));
    let sector = element("sector");
    assert!(sector.contains(r##"fill="#ff0000""##));
    assert!(sector.contains(r#"fill-opacity="0.1""#));
    assert!(sector.contains(&format!(r#"stroke-width="{}""#, units(5.0))));
    assert!(!sector.contains("stroke-dasharray"));
    assert!(element("A").contains(&format!(r#"fill="{}""#, geodesic_document::flandre::PLUM)));
}
