use crate::ScriptError;

use super::parse::parse_number;
use super::polar_conic;

pub(super) fn steel_form(fields: &[&str]) -> Result<String, ScriptError> {
    let Some(name) = fields.first() else {
        return Err(ScriptError::Invalid(fields.join(" ")));
    };
    match *name {
        "geo::translated_polygon"
        | "geo::translate_filled_polygon"
        | "geo::polygon_area"
        | "geo::regular_polygon"
        | "geo::filled_polygon" => steel_polygon_form(fields),
        "geo::point_on_locus"
        | "geo::move_point_on_locus"
        | "geo::point_on_locus_complex"
        | "geo::move_point_on_locus_complex" => steel_locus_form(fields),
        "geo::point" | "geo::point_complex" => steel_point_form(fields),
        "geo::line_through"
        | "geo::intersection"
        | "geo::tangent"
        | "geo::tangent_from_point"
        | "geo::common_tangent"
        | "geo::pole"
        | "geo::pole_from_line"
        | "geo::polar"
        | "geo::polar_from_point"
        | "geo::tangent_point"
        | "geo::tangent_at_point"
        | "geo::parallel_through"
        | "geo::perpendicular_through"
        | "geo::perpendicular_foot"
        | "geo::segment"
        | "geo::ray"
        | "geo::vector"
        | "geo::midpoint"
        | "geo::perpendicular_bisector"
        | "geo::circle_center_point"
        | "geo::circle_diameter"
        | "geo::semicircle"
        | "geo::circle_center_radius"
        | "geo::circle_three_points"
        | "geo::circular_arc"
        | "geo::circular_sector" => steel_relation_form(fields),
        "geo::polar_conic" => polar_conic::steel_form(fields),
        "geo::angle_bisector" | "geo::line_angle_bisectors" => steel_bisector_form(fields),
        "geo::triangle_center" => steel_triangle_center_form(fields),
        "geo::etc_center" | "geo::etc_center_extraversion" => steel_etc_center_form(fields),
        "geo::move_line" | "geo::reflect_line" | "geo::reflect_point" | "geo::translate" => {
            steel_transform_form(fields)
        }
        "geo::rotate" | "geo::dilate" | "geo::rotate_pairs" => steel_rotation_form(fields),
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_etc_center_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        ["geo::etc_center", label, id, first, second, third] => {
            let id: u32 = id
                .parse()
                .map_err(|_| ScriptError::Invalid(fields.join(" ")))?;
            Ok(format!(
                r#"(geo::etc_center "{label}" {id} "{first}" "{second}" "{third}")"#,
            ))
        }
        [
            "geo::etc_center_extraversion",
            label,
            id,
            first,
            second,
            third,
            mode,
        ] => {
            let id: u32 = id
                .parse()
                .map_err(|_| ScriptError::Invalid(fields.join(" ")))?;
            Ok(format!(
                r#"(geo::etc_center_extraversion "{label}" {id} "{first}" "{second}" "{third}" "{mode}")"#,
            ))
        }
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_polygon_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        ["geo::translated_polygon", object, polygon, dx, dy] => {
            let dx = parse_number(dx, "number")?;
            let dy = parse_number(dy, "number")?;
            Ok(format!(
                r#"(geo::translated_polygon "{object}" "{polygon}" {dx:?} {dy:?})"#,
            ))
        }
        ["geo::translate_filled_polygon", object, dx, dy] => {
            let dx = parse_number(dx, "number")?;
            let dy = parse_number(dy, "number")?;
            Ok(format!(
                r#"(geo::translate_filled_polygon "{object}" {dx:?} {dy:?})"#,
            ))
        }
        ["geo::polygon_area", object, polygon] => {
            Ok(format!(r#"(geo::polygon_area "{object}" "{polygon}")"#))
        }
        ["geo::regular_polygon", object, first, second, sides] => {
            let sides: u32 = sides
                .parse()
                .map_err(|_| ScriptError::Invalid(fields.join(" ")))?;
            Ok(format!(
                r#"(geo::regular_polygon "{object}" "{first}" "{second}" {sides})"#,
            ))
        }
        ["geo::filled_polygon", object, first, second, third, ..] => Ok(format!(
            r#"(geo::filled_polygon "{object}" "{first}" "{second}" "{third}")"#,
        )),
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_locus_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        ["geo::point_on_locus", object, locus, parameter] => {
            let parameter = parse_number(parameter, "number")?;
            Ok(format!(
                r#"(geo::point_on_locus "{object}" "{locus}" {parameter:?})"#,
            ))
        }
        ["geo::move_point_on_locus", object, parameter] => {
            let parameter = parse_number(parameter, "number")?;
            Ok(format!(
                r#"(geo::move_point_on_locus "{object}" {parameter:?})"#,
            ))
        }
        ["geo::point_on_locus_complex", object, locus, re, im] => {
            let re = parse_number(re, "number")?;
            let im = parse_number(im, "number")?;
            Ok(format!(
                r#"(geo::point_on_locus_complex "{object}" "{locus}" {re:?} {im:?})"#,
            ))
        }
        ["geo::move_point_on_locus_complex", object, re, im] => {
            let re = parse_number(re, "number")?;
            let im = parse_number(im, "number")?;
            Ok(format!(
                r#"(geo::move_point_on_locus_complex "{object}" {re:?} {im:?})"#,
            ))
        }
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_point_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        ["geo::point", label, x, y] => {
            let x = parse_number(x, "number")?;
            let y = parse_number(y, "number")?;
            Ok(format!(r#"(geo::point "{label}" {x:?} {y:?})"#))
        }
        [
            "geo::point_complex",
            label,
            x_re,
            x_im,
            y_re,
            y_im,
            z_re,
            z_im,
        ] => {
            let x_re = parse_number(x_re, "number")?;
            let x_im = parse_number(x_im, "number")?;
            let y_re = parse_number(y_re, "number")?;
            let y_im = parse_number(y_im, "number")?;
            let z_re = parse_number(z_re, "number")?;
            let z_im = parse_number(z_im, "number")?;
            Ok(format!(
                r#"(geo::point_complex "{label}" {x_re:?} {x_im:?} {y_re:?} {y_im:?} {z_re:?} {z_im:?})"#,
            ))
        }
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_relation_form(fields: &[&str]) -> Result<String, ScriptError> {
    if let Some(form) = super::steel::basic_relation_form(fields) {
        return Ok(form);
    }
    match fields {
        ["geo::intersection", object, first, second, branch] => {
            let branch: u32 = branch
                .parse()
                .map_err(|_| ScriptError::Invalid(fields.join(" ")))?;
            Ok(format!(
                r#"(geo::intersection "{object}" "{first}" "{second}" {branch})"#,
            ))
        }
        [
            "geo::tangent" | "geo::tangent_from_point" | "geo::common_tangent",
            ..,
        ] => steel_tangent_form(fields),
        ["geo::circle_center_radius", object, center, radius] => {
            let radius = parse_number(radius, "number")?;
            Ok(format!(
                r#"(geo::circle_center_radius "{object}" "{center}" {radius:?})"#,
            ))
        }
        [
            name @ ("geo::circle_three_points" | "geo::circular_arc" | "geo::circular_sector"),
            object,
            first,
            second,
            third,
        ] => Ok(format!(
            r#"({name} "{object}" "{first}" "{second}" "{third}")"#,
        )),
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_tangent_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        [
            "geo::tangent" | "geo::tangent_from_point",
            object,
            point,
            conic,
        ] => Ok(format!(
            r#"(geo::tangent "{object}" "{point}" "{conic}" 1)"#,
        )),
        [
            "geo::tangent" | "geo::tangent_from_point",
            object,
            point,
            conic,
            index,
        ] => {
            let index: u32 = index
                .parse()
                .map_err(|_| ScriptError::Invalid(fields.join(" ")))?;
            Ok(format!(
                r#"(geo::tangent "{object}" "{point}" "{conic}" {index})"#,
            ))
        }
        ["geo::common_tangent", object, first, second] => Ok(format!(
            r#"(geo::common_tangent "{object}" "{first}" "{second}" 1)"#,
        )),
        ["geo::common_tangent", object, first, second, index] => {
            let index: u32 = index
                .parse()
                .map_err(|_| ScriptError::Invalid(fields.join(" ")))?;
            Ok(format!(
                r#"(geo::common_tangent "{object}" "{first}" "{second}" {index})"#,
            ))
        }
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_bisector_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        ["geo::angle_bisector", object, first, vertex, second] => Ok(format!(
            r#"(geo::angle_bisector "{object}" "{first}" "{vertex}" "{second}")"#,
        )),
        [
            "geo::line_angle_bisectors",
            first_output,
            second_output,
            first,
            second,
        ] => Ok(format!(
            r#"(geo::line_angle_bisectors "{first_output}" "{second_output}" "{first}" "{second}")"#,
        )),
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_triangle_center_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        [
            "geo::triangle_center",
            object,
            first,
            second,
            third,
            u,
            v,
            w,
        ] => {
            let u = parse_number(u, "number")?;
            let v = parse_number(v, "number")?;
            let w = parse_number(w, "number")?;
            Ok(format!(
                r#"(geo::triangle_center "{object}" "{first}" "{second}" "{third}" {u:?} {v:?} {w:?})"#,
            ))
        }
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_transform_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        ["geo::move_line", label, x, y] => {
            let x = parse_number(x, "number")?;
            let y = parse_number(y, "number")?;
            Ok(format!(r#"(geo::move_line "{label}" {x:?} {y:?})"#))
        }
        [
            name @ ("geo::reflect_line" | "geo::reflect_point"),
            object,
            source_object,
            parameter,
        ] => Ok(format!(
            r#"({name} "{object}" "{source_object}" "{parameter}")"#,
        )),
        ["geo::translate", object, source_object, from, to] => Ok(format!(
            r#"(geo::translate "{object}" "{source_object}" "{from}" "{to}")"#,
        )),
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}

fn steel_rotation_form(fields: &[&str]) -> Result<String, ScriptError> {
    match fields {
        [
            name @ ("geo::rotate" | "geo::dilate"),
            object,
            source_object,
            center,
            from,
            to,
        ] => Ok(format!(
            r#"({name} "{object}" "{source_object}" "{center}" "{from}" "{to}")"#,
        )),
        [
            "geo::rotate_pairs",
            object,
            source_object,
            first,
            first_image,
            second,
            second_image,
        ] => Ok(format!(
            r#"(geo::rotate_pairs "{object}" "{source_object}" "{first}" "{first_image}" "{second}" "{second_image}")"#,
        )),
        _ => Err(ScriptError::Invalid(fields.join(" "))),
    }
}
