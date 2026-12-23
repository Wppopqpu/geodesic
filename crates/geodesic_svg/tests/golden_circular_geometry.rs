use geodesic_io::load;

#[test]
fn circular_construction_svg_matches_the_golden_fixture() {
    let project = load("(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2) (circle_center_point circle O A) (circular_arc arc O A B) (circular_sector sector O A B) (semicircle semi A B))")
        .expect("project");
    let svg = geodesic_svg::render_project(&project).expect("svg");
    assert_eq!(
        svg,
        include_str!("fixtures/circular_geometry.svg").trim_end_matches('\n'),
    );
}
