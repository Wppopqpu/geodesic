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

#[allow(
    clippy::too_many_lines,
    reason = "All restricted script forms are validated in one exhaustive dispatch."
)]
fn parse_command(
    fields: &[&str],
    source: &str,
    construction: &Construction,
) -> Result<GeoCommand, ScriptError> {
    let label = |value: &&str| {
        Label::parse(*value)
            .map_err(|error| error.to_string())
            .map_err(ScriptError::Invalid)
    };
    match fields {
        ["geo::translated_polygon", object, polygon, dx, dy] => {
            Ok(GeoCommand::AddTranslatedPolygon {
                label: label(object)?,
                polygon: label(polygon)?,
                dx: parse_number(dx, source)?,
                dy: parse_number(dy, source)?,
            })
        }
        ["geo::translate_filled_polygon", object, dx, dy] => {
            Ok(GeoCommand::TranslateFilledPolygon {
                label: label(object)?,
                dx: parse_number(dx, source)?,
                dy: parse_number(dy, source)?,
            })
        }
        ["geo::reflect_line", object, source_object, axis] => Ok(GeoCommand::AddTransformed {
            label: label(object)?,
            object: label(source_object)?,
            transform: TransformDefinition::ReflectLine { axis: label(axis)? },
        }),
        ["geo::reflect_point", object, source_object, center] => Ok(GeoCommand::AddTransformed {
            label: label(object)?,
            object: label(source_object)?,
            transform: TransformDefinition::ReflectPoint {
                center: label(center)?,
            },
        }),
        ["geo::translate", object, source_object, from, to] => Ok(GeoCommand::AddTransformed {
            label: label(object)?,
            object: label(source_object)?,
            transform: TransformDefinition::Translate {
                from: label(from)?,
                to: label(to)?,
            },
        }),
        ["geo::rotate", object, source_object, center, from, to] => {
            Ok(GeoCommand::AddTransformed {
                label: label(object)?,
                object: label(source_object)?,
                transform: TransformDefinition::Rotate {
                    center: label(center)?,
                    from: label(from)?,
                    to: label(to)?,
                },
            })
        }
        ["geo::dilate", object, source_object, center, from, to] => {
            Ok(GeoCommand::AddTransformed {
                label: label(object)?,
                object: label(source_object)?,
                transform: TransformDefinition::Dilate {
                    center: label(center)?,
                    from: label(from)?,
                    to: label(to)?,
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
            label: label(object)?,
            object: label(source_object)?,
            transform: TransformDefinition::RotatePairs {
                first: label(first)?,
                first_image: label(first_image)?,
                second: label(second)?,
                second_image: label(second_image)?,
            },
        }),
        ["geo::polygon_area", object, polygon] => Ok(GeoCommand::AddPolygonArea {
            label: label(object)?,
            polygon: label(polygon)?,
        }),
        ["geo::regular_polygon", object, first, second, sides] => {
            Ok(GeoCommand::AddRegularPolygon {
                label: label(object)?,
                first: label(first)?,
                second: label(second)?,
                sides: sides
                    .parse()
                    .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
            })
        }
        ["geo::filled_polygon", object, vertices @ ..] if vertices.len() >= 3 => {
            Ok(GeoCommand::AddFilledPolygon {
                label: label(object)?,
                vertices: vertices.iter().map(label).collect::<Result<_, _>>()?,
            })
        }
        ["geo::point_on_locus", object, locus, parameter] => Ok(GeoCommand::AddPointOnLocus {
            label: label(object)?,
            locus: label(locus)?,
            parameter: LocusParameter::real(parse_number(parameter, source)?),
        }),
        ["geo::point_on_locus_complex", object, locus, re, im] => Ok(GeoCommand::AddPointOnLocus {
            label: label(object)?,
            locus: label(locus)?,
            parameter: LocusParameter::complex(
                parse_number(re, source)?,
                parse_number(im, source)?,
            ),
        }),
        ["geo::move_point_on_locus", object, parameter] => Ok(GeoCommand::MovePointOnLocus {
            label: label(object)?,
            parameter: LocusParameter::real(parse_number(parameter, source)?),
        }),
        ["geo::move_point_on_locus_complex", object, re, im] => Ok(GeoCommand::MovePointOnLocus {
            label: label(object)?,
            parameter: LocusParameter::complex(
                parse_number(re, source)?,
                parse_number(im, source)?,
            ),
        }),
        ["geo::point", object, x, y] => Ok(GeoCommand::AddPoint {
            label: label(object)?,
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
            label: label(object)?,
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
        ["geo::line_through", object, first, second] => Ok(GeoCommand::AddLineThrough {
            label: label(object)?,
            first: label(first)?,
            second: label(second)?,
        }),
        ["geo::move_line", object, x, y] => {
            let label = label(object)?;
            let line = match construction
                .evaluate()
                .map_err(|error| error.to_string())
                .map_err(ScriptError::Invalid)?
                .object(&label)
            {
                Some(geodesic_core::GeometricObject::Line(line)) => line,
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
                ) => {
                    return Err(ScriptError::Invalid(format!(
                        "object `{label}` is not a line",
                    )));
                }
                None => {
                    return Err(ScriptError::Invalid(format!(
                        "object label `{label}` does not exist",
                    )));
                }
            };
            Ok(GeoCommand::MoveLine {
                label,
                line: geodesic_core::parallel_through(
                    ProjectivePoint::real_affine(
                        parse_number(x, source)?,
                        parse_number(y, source)?,
                    ),
                    line,
                )
                .map_err(|error| error.to_string())
                .map_err(ScriptError::Invalid)?,
            })
        }
        ["geo::intersection", object, first, second] => Ok(GeoCommand::AddIntersection {
            label: label(object)?,
            first: label(first)?,
            second: label(second)?,
            branch: 1,
        }),
        ["geo::intersection", object, first, second, branch] => Ok(GeoCommand::AddIntersection {
            label: label(object)?,
            first: label(first)?,
            second: label(second)?,
            branch: branch
                .parse()
                .map_err(|_| ScriptError::Invalid(source.to_owned()))?,
        }),
        ["geo::parallel_through", object, point, line] => Ok(GeoCommand::AddParallelThrough {
            label: label(object)?,
            point: label(point)?,
            line: label(line)?,
        }),
        ["geo::perpendicular_through", object, point, line] => {
            Ok(GeoCommand::AddPerpendicularThrough {
                label: label(object)?,
                point: label(point)?,
                line: label(line)?,
            })
        }
        ["geo::segment", object, start, end] => Ok(GeoCommand::AddSegment {
            label: label(object)?,
            start: label(start)?,
            end: label(end)?,
        }),
        ["geo::ray", object, origin, through] => Ok(GeoCommand::AddRay {
            label: label(object)?,
            origin: label(origin)?,
            through: label(through)?,
        }),
        ["geo::vector", object, start, end] => Ok(GeoCommand::AddVector {
            label: label(object)?,
            start: label(start)?,
            end: label(end)?,
        }),
        ["geo::circle_center_point", object, center, point] => {
            Ok(GeoCommand::AddCircleCenterPoint {
                label: label(object)?,
                center: label(center)?,
                point: label(point)?,
            })
        }
        ["geo::circle_center_radius", object, center, radius] => {
            Ok(GeoCommand::AddCircleCenterRadius {
                label: label(object)?,
                center: label(center)?,
                radius: parse_number(radius, source)?,
            })
        }
        ["geo::circle_three_points", object, first, second, third] => {
            Ok(GeoCommand::AddCircleThreePoints {
                label: label(object)?,
                first: label(first)?,
                second: label(second)?,
                third: label(third)?,
            })
        }
        ["geo::circular_arc", object, center, start, end] => Ok(GeoCommand::AddCircularArc {
            label: label(object)?,
            center: label(center)?,
            start: label(start)?,
            end: label(end)?,
        }),
        ["geo::circular_sector", object, center, start, end] => Ok(GeoCommand::AddCircularSector {
            label: label(object)?,
            center: label(center)?,
            start: label(start)?,
            end: label(end)?,
        }),
        ["geo::semicircle", object, start, end] => Ok(GeoCommand::AddSemicircle {
            label: label(object)?,
            start: label(start)?,
            end: label(end)?,
        }),
        ["geo::midpoint", object, first, second] => Ok(GeoCommand::AddMidpoint {
            label: label(object)?,
            first: label(first)?,
            second: label(second)?,
        }),
        ["geo::perpendicular_bisector", object, first, second] => {
            Ok(GeoCommand::AddPerpendicularBisector {
                label: label(object)?,
                first: label(first)?,
                second: label(second)?,
            })
        }
        ["geo::angle_bisector", object, first, vertex, second] => {
            Ok(GeoCommand::AddAngleBisector {
                label: label(object)?,
                first: label(first)?,
                vertex: label(vertex)?,
                second: label(second)?,
            })
        }
        [
            "geo::line_angle_bisectors",
            first_output,
            second_output,
            first,
            second,
        ] => Ok(GeoCommand::AddLineAngleBisectors {
            first_label: label(first_output)?,
            second_label: label(second_output)?,
            first: label(first)?,
            second: label(second)?,
        }),
        _ => Err(ScriptError::Invalid(source.to_owned())),
    }
}

fn parse_number(value: &str, source: &str) -> Result<f64, ScriptError> {
    value
        .parse()
        .map_err(|_| ScriptError::Invalid(source.to_owned()))
}

#[allow(
    clippy::too_many_lines,
    reason = "Each restricted command has an explicit Steel validation form."
)]
fn steel_form(fields: &[&str]) -> Result<String, ScriptError> {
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
        [
            name @ ("geo::line_through"
            | "geo::intersection"
            | "geo::parallel_through"
            | "geo::perpendicular_through"
            | "geo::segment"
            | "geo::ray"
            | "geo::vector"
            | "geo::midpoint"
            | "geo::perpendicular_bisector"
            | "geo::circle_center_point"
            | "geo::semicircle"),
            object,
            first,
            second,
        ] => Ok(format!(r#"({name} "{object}" "{first}" "{second}")"#)),
        ["geo::intersection", object, first, second, branch] => {
            let branch: u32 = branch
                .parse()
                .map_err(|_| ScriptError::Invalid(fields.join(" ")))?;
            Ok(format!(
                r#"(geo::intersection "{object}" "{first}" "{second}" {branch})"#,
            ))
        }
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
