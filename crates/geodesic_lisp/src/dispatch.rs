use crate::steel::validate_with_steel;
use crate::{ScriptError, ScriptLimits};
use geodesic_core::{
    Construction, GeoCommand, Label, LocusParameter, ProjectivePoint, TransformDefinition,
};

/// Executes registered `geo::point` commands incrementally; prior commands persist on failure.
///
/// This adapter deliberately exposes no host I/O primitives.
///
/// # Errors
///
/// Returns an error for malformed forms, rejected commands, or exhausted limits.
pub fn dispatch(
    source: &str,
    construction: &mut Construction,
    limits: ScriptLimits,
) -> Result<usize, ScriptError> {
    if source.len() > limits.max_source_bytes {
        return Err(ScriptError::SourceLimit);
    }
    validate_nesting(source, limits.max_nesting_depth)?;
    let mut applied = 0;
    for form in source.split(')').filter(|form| !form.trim().is_empty()) {
        if applied == limits.max_commands {
            return Err(ScriptError::Limit);
        }
        let fields: Vec<_> = form
            .trim()
            .trim_start_matches('(')
            .split_whitespace()
            .collect();
        let command = parse_command(&fields, form.trim(), construction)?;
        validate_with_steel(steel_form(&fields)?)?;
        construction.apply(command)?;
        applied += 1;
    }
    Ok(applied)
}

fn parse_command(
    fields: &[&str],
    source: &str,
    construction: &Construction,
) -> Result<GeoCommand, ScriptError> {
    let name = command_name(fields, source)?;
    match name {
        "geo::translated_polygon"
        | "geo::translate_filled_polygon"
        | "geo::polygon_area"
        | "geo::regular_polygon"
        | "geo::filled_polygon" => parse_polygon_command(fields, source),
        "geo::reflect_line" | "geo::reflect_point" | "geo::translate" => {
            parse_transformed_command(fields, source)
        }
        "geo::rotate" | "geo::dilate" | "geo::rotate_pairs" => {
            parse_rotation_command(fields, source)
        }
        "geo::point_on_locus"
        | "geo::point_on_locus_complex"
        | "geo::move_point_on_locus"
        | "geo::move_point_on_locus_complex" => parse_locus_command(fields, source),
        "geo::point" | "geo::point_complex" => parse_point_command(fields, source),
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
        | "geo::perpendicular_foot" => parse_line_command(fields, source),
        "geo::move_line" => parse_move_line(fields, source, construction),
        "geo::segment" | "geo::ray" | "geo::vector" => parse_segment_command(fields, source),
        "geo::circle_center_point"
        | "geo::circle_diameter"
        | "geo::circle_center_radius"
        | "geo::circle_three_points" => parse_circle_command(fields, source),
        "geo::circular_arc" | "geo::circular_sector" | "geo::semicircle" => {
            parse_arc_command(fields, source)
        }
        "geo::midpoint"
        | "geo::perpendicular_bisector"
        | "geo::angle_bisector"
        | "geo::line_angle_bisectors" => parse_bisector_command(fields, source),
        "geo::triangle_center" => parse_triangle_center_command(fields, source),
        "geo::etc_center" | "geo::etc_center_extraversion" => parse_etc_command(fields, source),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn command_name<'a>(fields: &'a [&'a str], source: &str) -> Result<&'a str, ScriptError> {
    fields
        .first()
        .copied()
        .ok_or_else(|| ScriptError::Invalid(source.to_owned()))
}

fn parse_etc_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields.first().copied() {
        Some("geo::etc_center") => parse_etc_center_command(fields, source),
        Some("geo::etc_center_extraversion") => parse_etc_center_extraversion(fields, source),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_etc_center_extraversion(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        [_, label, id, first, second, third, mode] => Ok(GeoCommand::AddEtcCenterExtraversion {
            label: script_label(label)?,
            id: id
                .parse()
                .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
            first: script_label(first)?,
            second: script_label(second)?,
            third: script_label(third)?,
            mode: mode
                .parse()
                .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_etc_center_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        [_, label, id, first, second, third] => Ok(GeoCommand::AddEtcCenter {
            label: script_label(label)?,
            id: id
                .parse()
                .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
            first: script_label(first)?,
            second: script_label(second)?,
            third: script_label(third)?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn script_label(value: &&str) -> Result<Label, ScriptError> {
    Label::parse(*value)
        .map_err(|error| error.to_string())
        .map_err(ScriptError::Invalid)
}

fn parse_polygon_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::translated_polygon", object, polygon, dx, dy] => {
            Ok(GeoCommand::AddTranslatedPolygon {
                label: script_label(object)?,
                polygon: script_label(polygon)?,
                dx: parse_number(dx, source)?,
                dy: parse_number(dy, source)?,
            })
        }
        ["geo::translate_filled_polygon", object, dx, dy] => {
            Ok(GeoCommand::TranslateFilledPolygon {
                label: script_label(object)?,
                dx: parse_number(dx, source)?,
                dy: parse_number(dy, source)?,
            })
        }
        ["geo::polygon_area", object, polygon] => Ok(GeoCommand::AddPolygonArea {
            label: script_label(object)?,
            polygon: script_label(polygon)?,
        }),
        ["geo::regular_polygon", object, first, second, sides] => {
            Ok(GeoCommand::AddRegularPolygon {
                label: script_label(object)?,
                first: script_label(first)?,
                second: script_label(second)?,
                sides: sides
                    .parse()
                    .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
            })
        }
        ["geo::filled_polygon", object, vertices @ ..] if vertices.len() >= 3 => {
            Ok(GeoCommand::AddFilledPolygon {
                label: script_label(object)?,
                vertices: vertices
                    .iter()
                    .map(script_label)
                    .collect::<Result<_, _>>()?,
            })
        }
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_transformed_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::reflect_line", object, source_object, axis] => Ok(GeoCommand::AddTransformed {
            label: script_label(object)?,
            object: script_label(source_object)?,
            transform: TransformDefinition::ReflectLine {
                axis: script_label(axis)?,
            },
        }),
        ["geo::reflect_point", object, source_object, center] => Ok(GeoCommand::AddTransformed {
            label: script_label(object)?,
            object: script_label(source_object)?,
            transform: TransformDefinition::ReflectPoint {
                center: script_label(center)?,
            },
        }),
        ["geo::translate", object, source_object, from, to] => Ok(GeoCommand::AddTransformed {
            label: script_label(object)?,
            object: script_label(source_object)?,
            transform: TransformDefinition::Translate {
                from: script_label(from)?,
                to: script_label(to)?,
            },
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_rotation_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::rotate", object, source_object, center, from, to] => {
            Ok(GeoCommand::AddTransformed {
                label: script_label(object)?,
                object: script_label(source_object)?,
                transform: TransformDefinition::Rotate {
                    center: script_label(center)?,
                    from: script_label(from)?,
                    to: script_label(to)?,
                },
            })
        }
        ["geo::dilate", object, source_object, center, from, to] => {
            Ok(GeoCommand::AddTransformed {
                label: script_label(object)?,
                object: script_label(source_object)?,
                transform: TransformDefinition::Dilate {
                    center: script_label(center)?,
                    from: script_label(from)?,
                    to: script_label(to)?,
                },
            })
        }
        [
            "geo::rotate_pairs",
            object,
            source_object,
            first,
            first_image,
            second,
            second_image,
        ] => Ok(GeoCommand::AddTransformed {
            label: script_label(object)?,
            object: script_label(source_object)?,
            transform: TransformDefinition::RotatePairs {
                first: script_label(first)?,
                first_image: script_label(first_image)?,
                second: script_label(second)?,
                second_image: script_label(second_image)?,
            },
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_locus_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::point_on_locus", object, locus, parameter] => Ok(GeoCommand::AddPointOnLocus {
            label: script_label(object)?,
            locus: script_label(locus)?,
            parameter: LocusParameter::real(parse_number(parameter, source)?),
        }),
        ["geo::point_on_locus_complex", object, locus, re, im] => Ok(GeoCommand::AddPointOnLocus {
            label: script_label(object)?,
            locus: script_label(locus)?,
            parameter: LocusParameter::complex(
                parse_number(re, source)?,
                parse_number(im, source)?,
            ),
        }),
        ["geo::move_point_on_locus", object, parameter] => Ok(GeoCommand::MovePointOnLocus {
            label: script_label(object)?,
            parameter: LocusParameter::real(parse_number(parameter, source)?),
        }),
        ["geo::move_point_on_locus_complex", object, re, im] => Ok(GeoCommand::MovePointOnLocus {
            label: script_label(object)?,
            parameter: LocusParameter::complex(
                parse_number(re, source)?,
                parse_number(im, source)?,
            ),
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_point_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::point", object, x, y] => Ok(GeoCommand::AddPoint {
            label: script_label(object)?,
            point: ProjectivePoint::real_affine(parse_number(x, source)?, parse_number(y, source)?),
        }),
        [
            "geo::point_complex",
            object,
            x_re,
            x_im,
            y_re,
            y_im,
            z_re,
            z_im,
        ] => Ok(GeoCommand::AddPoint {
            label: script_label(object)?,
            point: ProjectivePoint::new(
                geodesic_core::ComplexCoordinate::new(
                    parse_number(x_re, source)?,
                    parse_number(x_im, source)?,
                ),
                geodesic_core::ComplexCoordinate::new(
                    parse_number(y_re, source)?,
                    parse_number(y_im, source)?,
                ),
                geodesic_core::ComplexCoordinate::new(
                    parse_number(z_re, source)?,
                    parse_number(z_im, source)?,
                ),
            )
            .map_err(|error| error.to_string())
            .map_err(ScriptError::Invalid)?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_line_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::line_through", object, first, second] => Ok(GeoCommand::AddLineThrough {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
        }),
        ["geo::intersection", object, first, second] => Ok(GeoCommand::AddIntersection {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
            branch: 1,
        }),
        ["geo::intersection", object, first, second, branch] => Ok(GeoCommand::AddIntersection {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
            branch: branch
                .parse()
                .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
        }),
        [
            "geo::tangent" | "geo::tangent_from_point" | "geo::common_tangent",
            ..,
        ] => parse_tangent_line(fields, source),
        _ => parse_other_line_command(fields, source),
    }
}

fn parse_tangent_line(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        [
            "geo::tangent" | "geo::tangent_from_point",
            object,
            point,
            conic,
        ] => Ok(GeoCommand::AddTangentFromPoint {
            label: script_label(object)?,
            point: script_label(point)?,
            conic: script_label(conic)?,
            index: 1,
        }),
        [
            "geo::tangent" | "geo::tangent_from_point",
            object,
            point,
            conic,
            index,
        ] => Ok(GeoCommand::AddTangentFromPoint {
            label: script_label(object)?,
            point: script_label(point)?,
            conic: script_label(conic)?,
            index: index
                .parse()
                .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
        }),
        ["geo::common_tangent", object, first, second] => Ok(GeoCommand::AddCommonTangent {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
            index: 1,
        }),
        ["geo::common_tangent", object, first, second, index] => Ok(GeoCommand::AddCommonTangent {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
            index: index
                .parse()
                .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_other_line_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::pole" | "geo::pole_from_line", object, line, conic] => {
            Ok(GeoCommand::AddPoleFromLine {
                label: script_label(object)?,
                line: script_label(line)?,
                conic: script_label(conic)?,
            })
        }
        ["geo::polar" | "geo::polar_from_point", object, point, conic] => {
            Ok(GeoCommand::AddPolarFromPoint {
                label: script_label(object)?,
                point: script_label(point)?,
                conic: script_label(conic)?,
            })
        }
        ["geo::tangent_point", object, tangent, conic] => Ok(GeoCommand::AddTangentPoint {
            label: script_label(object)?,
            tangent: script_label(tangent)?,
            conic: script_label(conic)?,
        }),
        ["geo::tangent_at_point", object, point, conic] => Ok(GeoCommand::AddTangentAtPoint {
            label: script_label(object)?,
            point: script_label(point)?,
            conic: script_label(conic)?,
        }),
        ["geo::parallel_through", object, point, line] => Ok(GeoCommand::AddParallelThrough {
            label: script_label(object)?,
            point: script_label(point)?,
            line: script_label(line)?,
        }),
        ["geo::perpendicular_through", object, point, line] => {
            Ok(GeoCommand::AddPerpendicularThrough {
                label: script_label(object)?,
                point: script_label(point)?,
                line: script_label(line)?,
            })
        }
        ["geo::perpendicular_foot", object, point, line] => Ok(GeoCommand::AddPerpendicularFoot {
            label: script_label(object)?,
            point: script_label(point)?,
            line: script_label(line)?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_move_line(
    fields: &[&str],
    source: &str,
    construction: &Construction,
) -> Result<GeoCommand, ScriptError> {
    let ["geo::move_line", object, x, y] = fields else {
        return Err(ScriptError::Invalid(source.to_owned()));
    };
    let label = script_label(object)?;
    let line = evaluated_line(construction, &label)?;
    Ok(GeoCommand::MoveLine {
        label,
        line: geodesic_core::parallel_through(
            ProjectivePoint::real_affine(parse_number(x, source)?, parse_number(y, source)?),
            line,
        )
        .map_err(|error| error.to_string())
        .map_err(ScriptError::Invalid)?,
    })
}

fn evaluated_line(
    construction: &Construction,
    label: &Label,
) -> Result<geodesic_core::ProjectiveLine, ScriptError> {
    match construction
        .evaluate()
        .map_err(|error| error.to_string())
        .map_err(ScriptError::Invalid)?
        .object(label)
    {
        Some(geodesic_core::GeometricObject::Line(line)) => Ok(line),
        Some(
            geodesic_core::GeometricObject::Point(_)
            | geodesic_core::GeometricObject::Segment(_)
            | geodesic_core::GeometricObject::Ray(_)
            | geodesic_core::GeometricObject::Vector(_)
            | geodesic_core::GeometricObject::Conic(_)
            | geodesic_core::GeometricObject::CircularArc(_)
            | geodesic_core::GeometricObject::CircularSector(_)
            | geodesic_core::GeometricObject::FilledPolygon(_)
            | geodesic_core::GeometricObject::Measurement(_),
        ) => Err(ScriptError::Invalid(format!(
            "object `{label}` is not a line",
        ))),
        None => Err(ScriptError::Invalid(format!(
            "object label `{label}` does not exist",
        ))),
    }
}

fn parse_segment_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::segment", object, start, end] => Ok(GeoCommand::AddSegment {
            label: script_label(object)?,
            start: script_label(start)?,
            end: script_label(end)?,
        }),
        ["geo::ray", object, origin, through] => Ok(GeoCommand::AddRay {
            label: script_label(object)?,
            origin: script_label(origin)?,
            through: script_label(through)?,
        }),
        ["geo::vector", object, start, end] => Ok(GeoCommand::AddVector {
            label: script_label(object)?,
            start: script_label(start)?,
            end: script_label(end)?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_circle_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::circle_center_point", object, center, point] => {
            Ok(GeoCommand::AddCircleCenterPoint {
                label: script_label(object)?,
                center: script_label(center)?,
                point: script_label(point)?,
            })
        }
        ["geo::circle_diameter", object, first, second] => Ok(GeoCommand::AddCircleDiameter {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
        }),
        ["geo::circle_center_radius", object, center, radius] => {
            Ok(GeoCommand::AddCircleCenterRadius {
                label: script_label(object)?,
                center: script_label(center)?,
                radius: parse_number(radius, source)?,
            })
        }
        ["geo::circle_three_points", object, first, second, third] => {
            Ok(GeoCommand::AddCircleThreePoints {
                label: script_label(object)?,
                first: script_label(first)?,
                second: script_label(second)?,
                third: script_label(third)?,
            })
        }
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_arc_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::circular_arc", object, center, start, end] => Ok(GeoCommand::AddCircularArc {
            label: script_label(object)?,
            center: script_label(center)?,
            start: script_label(start)?,
            end: script_label(end)?,
        }),
        ["geo::circular_sector", object, center, start, end] => Ok(GeoCommand::AddCircularSector {
            label: script_label(object)?,
            center: script_label(center)?,
            start: script_label(start)?,
            end: script_label(end)?,
        }),
        ["geo::semicircle", object, start, end] => Ok(GeoCommand::AddSemicircle {
            label: script_label(object)?,
            start: script_label(start)?,
            end: script_label(end)?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_bisector_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
    match fields {
        ["geo::midpoint", object, first, second] => Ok(GeoCommand::AddMidpoint {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
        }),
        ["geo::perpendicular_bisector", object, first, second] => {
            Ok(GeoCommand::AddPerpendicularBisector {
                label: script_label(object)?,
                first: script_label(first)?,
                second: script_label(second)?,
            })
        }
        ["geo::angle_bisector", object, first, vertex, second] => {
            Ok(GeoCommand::AddAngleBisector {
                label: script_label(object)?,
                first: script_label(first)?,
                vertex: script_label(vertex)?,
                second: script_label(second)?,
            })
        }
        [
            "geo::line_angle_bisectors",
            first_output,
            second_output,
            first,
            second,
        ] => Ok(GeoCommand::AddLineAngleBisectors {
            first_label: script_label(first_output)?,
            second_label: script_label(second_output)?,
            first: script_label(first)?,
            second: script_label(second)?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_triangle_center_command(fields: &[&str], source: &str) -> Result<GeoCommand, ScriptError> {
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
        ] => Ok(GeoCommand::AddTriangleCenter {
            label: script_label(object)?,
            first: script_label(first)?,
            second: script_label(second)?,
            third: script_label(third)?,
            weights: [
                parse_number(u, source)?,
                parse_number(v, source)?,
                parse_number(w, source)?,
            ],
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_number(value: &str, source: &str) -> Result<f64, ScriptError> {
    value
        .parse()
        .map_err(|_| ScriptError::Invalid(source.to_owned()))
}

fn steel_form(fields: &[&str]) -> Result<String, ScriptError> {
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
    if let Some(form) = steel_basic_relation_form(fields) {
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

fn steel_basic_relation_form(fields: &[&str]) -> Option<String> {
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

pub(super) fn validate_nesting(source: &str, maximum: usize) -> Result<(), ScriptError> {
    let mut depth = 0_usize;
    for character in source.chars() {
        match character {
            '(' => {
                depth += 1;
                if depth > maximum {
                    return Err(ScriptError::NestingLimit);
                }
            }
            ')' => depth = depth.checked_sub(1).ok_or(ScriptError::UnbalancedSource)?,
            _ => {}
        }
    }
    if depth == 0 {
        Ok(())
    } else {
        Err(ScriptError::UnbalancedSource)
    }
}
