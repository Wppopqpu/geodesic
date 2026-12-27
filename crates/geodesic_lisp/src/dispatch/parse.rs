use geodesic_core::{
    Construction, GeoCommand, Label, LocusParameter, ProjectivePoint, TransformDefinition,
};

use crate::ScriptError;

use super::polar_conic;

pub(super) fn parse_command(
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
        "geo::polar_conic" => polar_conic::parse_command(fields, source),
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

pub(super) fn script_label(value: &&str) -> Result<Label, ScriptError> {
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

pub(super) fn parse_number(value: &str, source: &str) -> Result<f64, ScriptError> {
    value
        .parse()
        .map_err(|_| ScriptError::Invalid(source.to_owned()))
}
