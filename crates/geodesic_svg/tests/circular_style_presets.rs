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
        let marker = format!("id=\"{label}\"");
        svg.split(&marker)
            .nth(1)
            .expect("object in svg")
            .split("/>")
            .next()
            .expect("element end")
    };

    for label in ["circle", "semi"] {
        let shape = element(label);
        assert!(shape.contains("stroke=\"#123456\""), "{label}: {shape}");
        assert!(shape.contains("stroke-width=\"0.2\""), "{label}: {shape}");
        assert!(shape.contains("stroke-opacity=\"0.8\""), "{label}: {shape}");
        assert!(
            shape.contains("stroke-dasharray=\"8 5\""),
            "{label}: {shape}"
        );
    }
    let arc = element("arc");
    assert!(arc.contains("stroke=\"#abcdef\""));
    assert!(arc.contains("stroke-dasharray=\"1 4\""));
    let sector = element("sector");
    assert!(sector.contains("fill=\"#ff0000\""));
    assert!(sector.contains("fill-opacity=\"0.1\""));
    assert!(sector.contains("stroke-width=\"0.4\""));
    assert!(!sector.contains("stroke-dasharray"));
    assert!(element("A").contains("fill=\"#1565c0\""));
}
