#[test]
fn exports_only_the_filled_polygon_without_implicit_edges() {
    let project = geodesic_io::load("(geodesic 1 (point A 0 0) (point B 4 0) (point C 0 3) (filled_polygon P A B C) (style P \"#ff0000\" 0.1 0.8))").expect("project");
    let svg = geodesic_svg::render_project(&project).expect("svg");
    assert!(svg.contains("<polygon id=\"P\" points=\"0,-0 4,-0 0,-3\" fill=\"#ff0000\" fill-opacity=\"0.2\" fill-rule=\"evenodd\" stroke=\"none\" />"), "{svg}");
    assert!(!svg.contains("<line"), "{svg}");
}
