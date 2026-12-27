pub(super) fn basic_relation_form(fields: &[&str]) -> Option<String> {
    match fields {
        [
            name @ ("geo::line_through"
            | "geo::parallel_through"
            | "geo::perpendicular_through"
            | "geo::perpendicular_foot"
            | "geo::segment"
            | "geo::ray"
            | "geo::vector"
            | "geo::midpoint"
            | "geo::perpendicular_bisector"
            | "geo::pole"
            | "geo::pole_from_line"
            | "geo::polar"
            | "geo::polar_from_point"
            | "geo::tangent_point"
            | "geo::tangent_at_point"
            | "geo::circle_center_point"
            | "geo::circle_diameter"
            | "geo::semicircle"),
            object,
            first,
            second,
        ] => Some(format!(r#"({name} "{object}" "{first}" "{second}")"#)),
        _ => None,
    }
}
