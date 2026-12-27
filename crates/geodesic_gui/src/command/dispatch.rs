use crate::geodesic_core::{
    Construction, GeoCommand, GeometricObject, LocusParameter, PolarConicMode, ProjectivePoint,
    TransformDefinition, parallel_through,
};

use super::parse::{parse_coordinate, parse_label};
use super::spec::command_hint;

pub(crate) fn execute_command(
    construction: &mut Construction,
    source: &str,
) -> Result<String, String> {
    let fields: Vec<_> = source
        .trim()
        .trim_start_matches(':')
        .split_whitespace()
        .collect();
    let Some(command) = fields.first().copied() else {
        return Err("empty command".to_owned());
    };
    if let Some(result) = dispatch_transformed(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_similarity(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_base_objects(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_circles(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_polygons(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_conics(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_conic_loci(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_arcs(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_straight_loci(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_loci(construction, command, &fields)? {
        return Ok(result);
    }
    if let Some(result) = dispatch_history(construction, command, &fields)? {
        return Ok(result);
    }
    Err(command_hint(source).to_owned())
}

/// A transform command shared by every reflected, translated, or rotated image.
fn transformed(
    construction: &mut Construction,
    label: &str,
    object: &str,
    transform: TransformDefinition,
    description: &str,
) -> Result<String, String> {
    apply_relation(
        construction,
        GeoCommand::AddTransformed {
            label: parse_label(label)?,
            object: parse_label(object)?,
            transform,
        },
        description,
    )
}

/// Object transforms about lines and points.
fn dispatch_transformed(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "reflect_line" if fields.len() == 4 => transformed(
            construction,
            fields[1],
            fields[2],
            TransformDefinition::ReflectLine {
                axis: parse_label(fields[3])?,
            },
            "reflected object",
        ),
        "reflect_point" if fields.len() == 4 => transformed(
            construction,
            fields[1],
            fields[2],
            TransformDefinition::ReflectPoint {
                center: parse_label(fields[3])?,
            },
            "reflected object",
        ),
        "translate" if fields.len() == 5 => transformed(
            construction,
            fields[1],
            fields[2],
            TransformDefinition::Translate {
                from: parse_label(fields[3])?,
                to: parse_label(fields[4])?,
            },
            "translated object",
        ),
        "rotate" if fields.len() == 6 => transformed(
            construction,
            fields[1],
            fields[2],
            TransformDefinition::Rotate {
                center: parse_label(fields[3])?,
                from: parse_label(fields[4])?,
                to: parse_label(fields[5])?,
            },
            "rotated object",
        ),
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

/// Similarity transforms and polygon translations.
fn dispatch_similarity(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "rotate_pairs" if fields.len() == 7 => transformed(
            construction,
            fields[1],
            fields[2],
            TransformDefinition::RotatePairs {
                first: parse_label(fields[3])?,
                first_image: parse_label(fields[4])?,
                second: parse_label(fields[5])?,
                second_image: parse_label(fields[6])?,
            },
            "rotated object",
        ),
        "dilate" if fields.len() == 6 => transformed(
            construction,
            fields[1],
            fields[2],
            TransformDefinition::Dilate {
                center: parse_label(fields[3])?,
                from: parse_label(fields[4])?,
                to: parse_label(fields[5])?,
            },
            "dilated object",
        ),
        "translated_polygon" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddTranslatedPolygon {
                label: parse_label(fields[1])?,
                polygon: parse_label(fields[2])?,
                dx: parse_coordinate(fields[3])?,
                dy: parse_coordinate(fields[4])?,
            },
            "translated polygon",
        ),
        "translate_filled_polygon" if fields.len() == 4 => {
            translate_filled_polygon(construction, fields[1], fields[2], fields[3])
        }
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

/// Moves a filled polygon by a coordinate offset.
fn translate_filled_polygon(
    construction: &mut Construction,
    label: &str,
    dx: &str,
    dy: &str,
) -> Result<String, String> {
    let label = parse_label(label)?;
    construction
        .apply(GeoCommand::TranslateFilledPolygon {
            label: label.clone(),
            dx: parse_coordinate(dx)?,
            dy: parse_coordinate(dy)?,
        })
        .map_err(|error| error.to_string())?;
    Ok(format!("translated polygon {label}"))
}

/// Independent points, lines, and bounded objects.
fn dispatch_base_objects(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "point" if fields.len() == 4 => add_point(construction, fields[1], fields[2], fields[3]),
        "line" if fields.len() == 4 => add_line(construction, fields[1], fields[2], fields[3]),
        "segment" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddSegment {
                label: parse_label(fields[1])?,
                start: parse_label(fields[2])?,
                end: parse_label(fields[3])?,
            },
            "segment",
        ),
        "ray" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddRay {
                label: parse_label(fields[1])?,
                origin: parse_label(fields[2])?,
                through: parse_label(fields[3])?,
            },
            "ray",
        ),
        "vector" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddVector {
                label: parse_label(fields[1])?,
                start: parse_label(fields[2])?,
                end: parse_label(fields[3])?,
            },
            "vector",
        ),
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

fn add_point(
    construction: &mut Construction,
    label: &str,
    x: &str,
    y: &str,
) -> Result<String, String> {
    let label = parse_label(label)?;
    construction
        .apply(GeoCommand::AddPoint {
            label: label.clone(),
            point: ProjectivePoint::real_affine(parse_coordinate(x)?, parse_coordinate(y)?),
        })
        .map_err(|error| error.to_string())?;
    Ok(format!("created point {label}"))
}

fn add_line(
    construction: &mut Construction,
    label: &str,
    first: &str,
    second: &str,
) -> Result<String, String> {
    let label = parse_label(label)?;
    construction
        .apply(GeoCommand::AddLineThrough {
            label: label.clone(),
            first: parse_label(first)?,
            second: parse_label(second)?,
        })
        .map_err(|error| error.to_string())?;
    Ok(format!("created line {label}"))
}

/// Circles and the conic through five points.
fn dispatch_circles(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "circle_center_point" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddCircleCenterPoint {
                label: parse_label(fields[1])?,
                center: parse_label(fields[2])?,
                point: parse_label(fields[3])?,
            },
            "circle",
        ),
        "circle_diameter" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddCircleDiameter {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                second: parse_label(fields[3])?,
            },
            "circle",
        ),
        "circle_center_radius" if fields.len() == 4 => {
            let radius = parse_coordinate(fields[3])?;
            apply_relation(
                construction,
                GeoCommand::AddCircleCenterRadius {
                    label: parse_label(fields[1])?,
                    center: parse_label(fields[2])?,
                    radius,
                },
                "circle",
            )
        }
        "circle_three_points" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddCircleThreePoints {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                second: parse_label(fields[3])?,
                third: parse_label(fields[4])?,
            },
            "circle",
        ),
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

/// Polygons and their measurements.
fn dispatch_polygons(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "filled_polygon" if fields.len() >= 5 => apply_relation(
            construction,
            GeoCommand::AddFilledPolygon {
                label: parse_label(fields[1])?,
                vertices: fields[2..]
                    .iter()
                    .map(|field| parse_label(field))
                    .collect::<Result<_, _>>()?,
            },
            "filled polygon",
        ),
        "polygon_area" if fields.len() == 3 => apply_relation(
            construction,
            GeoCommand::AddPolygonArea {
                label: parse_label(fields[1])?,
                polygon: parse_label(fields[2])?,
            },
            "polygon area",
        ),
        "regular_polygon" if fields.len() == 5 => {
            add_regular_polygon(construction, fields[1], fields[2], fields[3], fields[4])
        }
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

fn add_regular_polygon(
    construction: &mut Construction,
    label: &str,
    first: &str,
    second: &str,
    sides: &str,
) -> Result<String, String> {
    let sides: u32 = sides
        .parse()
        .map_err(|_| "invalid polygon side count".to_owned())?;
    crate::canvas::add_regular_polygon(
        construction,
        &parse_label(label)?,
        &parse_label(first)?,
        &parse_label(second)?,
        sides,
    )
    .map(|vertices| {
        format!(
            "created regular polygon with {} vertex points",
            vertices.len(),
        )
    })
}

/// Conics from foci and points.
fn dispatch_conics(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "conic_five_points" if fields.len() == 7 => apply_relation(
            construction,
            GeoCommand::AddConicFivePoints {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                second: parse_label(fields[3])?,
                third: parse_label(fields[4])?,
                fourth: parse_label(fields[5])?,
                fifth: parse_label(fields[6])?,
            },
            "conic",
        ),
        "ellipse" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddEllipseFociPoint {
                label: parse_label(fields[1])?,
                first_focus: parse_label(fields[2])?,
                second_focus: parse_label(fields[3])?,
                point: parse_label(fields[4])?,
            },
            "ellipse",
        ),
        "hyperbola" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddHyperbolaFociPoint {
                label: parse_label(fields[1])?,
                first_focus: parse_label(fields[2])?,
                second_focus: parse_label(fields[3])?,
                point: parse_label(fields[4])?,
            },
            "hyperbola",
        ),
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

/// Conics from a focus and directrix, and the center of a conic.
fn dispatch_conic_loci(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "parabola" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddParabolaFocusDirectrix {
                label: parse_label(fields[1])?,
                focus: parse_label(fields[2])?,
                directrix: parse_label(fields[3])?,
            },
            "parabola",
        ),
        "center" if fields.len() == 3 => apply_relation(
            construction,
            GeoCommand::AddConicCenter {
                label: parse_label(fields[1])?,
                conic: parse_label(fields[2])?,
            },
            "center",
        ),
        "pole" | "polar" | "polar_conic" | "tangent_point" | "tangent_at_point" | "tangent"
        | "common_tangent" => dispatch_conic_relation(construction, command, fields)?,
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

fn dispatch_conic_relation(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Result<String, String>, String> {
    if command == "polar_conic" {
        return Ok(dispatch_polar_conic(construction, fields));
    }
    let result = match command {
        "pole" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddPoleFromLine {
                label: parse_label(fields[1])?,
                line: parse_label(fields[2])?,
                conic: parse_label(fields[3])?,
            },
            "pole",
        ),
        "polar" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddPolarFromPoint {
                label: parse_label(fields[1])?,
                point: parse_label(fields[2])?,
                conic: parse_label(fields[3])?,
            },
            "polar",
        ),
        "tangent_point" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddTangentPoint {
                label: parse_label(fields[1])?,
                tangent: parse_label(fields[2])?,
                conic: parse_label(fields[3])?,
            },
            "tangent point",
        ),
        "tangent_at_point" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddTangentAtPoint {
                label: parse_label(fields[1])?,
                point: parse_label(fields[2])?,
                conic: parse_label(fields[3])?,
            },
            "tangent at point",
        ),
        "tangent" | "common_tangent" if matches!(fields.len(), 4 | 5) => {
            dispatch_tangent_relation(construction, command, fields)?
        }
        _ => return Ok(Err("invalid conic command arguments".to_owned())),
    };
    Ok(result)
}

fn dispatch_polar_conic(
    construction: &mut Construction,
    fields: &[&str],
) -> Result<String, String> {
    if fields.len() != 5 {
        return Err("invalid conic command arguments".to_owned());
    }
    let mode = PolarConicMode::parse(fields[4])
        .ok_or_else(|| "mode must be polar_lines or pole_locus".to_owned())?;
    apply_relation(
        construction,
        GeoCommand::AddPolarConic {
            label: parse_label(fields[1])?,
            reference: parse_label(fields[2])?,
            target: parse_label(fields[3])?,
            mode,
        },
        "polar conic",
    )
}

fn dispatch_tangent_relation(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Result<String, String>, String> {
    let index = fields.get(4).map_or(Ok(1), |index| {
        index
            .parse()
            .map_err(|_| "invalid tangent index".to_owned())
    })?;
    let command_name = if command == "tangent" {
        "tangent"
    } else {
        "common tangent"
    };
    let geo_command = if command == "tangent" {
        GeoCommand::AddTangentFromPoint {
            label: parse_label(fields[1])?,
            point: parse_label(fields[2])?,
            conic: parse_label(fields[3])?,
            index,
        }
    } else {
        GeoCommand::AddCommonTangent {
            label: parse_label(fields[1])?,
            first: parse_label(fields[2])?,
            second: parse_label(fields[3])?,
            index,
        }
    };
    Ok(apply_relation(construction, geo_command, command_name))
}

/// Circular arcs, sectors, and points derived from point triples.
fn dispatch_arcs(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "circular_arc" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddCircularArc {
                label: parse_label(fields[1])?,
                center: parse_label(fields[2])?,
                start: parse_label(fields[3])?,
                end: parse_label(fields[4])?,
            },
            "circular arc",
        ),
        "circular_sector" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddCircularSector {
                label: parse_label(fields[1])?,
                center: parse_label(fields[2])?,
                start: parse_label(fields[3])?,
                end: parse_label(fields[4])?,
            },
            "circular sector",
        ),
        "semicircle" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddSemicircle {
                label: parse_label(fields[1])?,
                start: parse_label(fields[2])?,
                end: parse_label(fields[3])?,
            },
            "semicircle",
        ),
        "midpoint" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddMidpoint {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                second: parse_label(fields[3])?,
            },
            "midpoint",
        ),
        "triangle_center" if fields.len() == 8 => add_triangle_center(construction, fields),
        "etc_center" if fields.len() == 6 || fields.len() == 7 => {
            add_etc_center(construction, fields)
        }
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

fn add_etc_center(construction: &mut Construction, fields: &[&str]) -> Result<String, String> {
    apply_relation(
        construction,
        GeoCommand::AddEtcCenterExtraversion {
            label: parse_label(fields[1])?,
            id: fields[2]
                .parse()
                .map_err(|_| "ETC id must be an unsigned integer".to_owned())?,
            first: parse_label(fields[3])?,
            second: parse_label(fields[4])?,
            third: parse_label(fields[5])?,
            mode: fields
                .get(6)
                .copied()
                .unwrap_or("central")
                .parse()
                .map_err(|error: &str| error.to_owned())?,
        },
        "ETC center",
    )
}

/// Adds a barycentric center of three existing points.
fn add_triangle_center(construction: &mut Construction, fields: &[&str]) -> Result<String, String> {
    apply_relation(
        construction,
        GeoCommand::AddTriangleCenter {
            label: parse_label(fields[1])?,
            first: parse_label(fields[2])?,
            second: parse_label(fields[3])?,
            third: parse_label(fields[4])?,
            weights: [
                parse_coordinate(fields[5])?,
                parse_coordinate(fields[6])?,
                parse_coordinate(fields[7])?,
            ],
        },
        "triangle center",
    )
}

/// Lines through points and their intersections.
fn dispatch_straight_loci(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "perpendicular_bisector" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddPerpendicularBisector {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                second: parse_label(fields[3])?,
            },
            "perpendicular bisector",
        ),
        "intersection" if matches!(fields.len(), 4 | 5) => add_intersection(construction, fields),
        "parallel" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddParallelThrough {
                label: parse_label(fields[1])?,
                point: parse_label(fields[2])?,
                line: parse_label(fields[3])?,
            },
            "parallel line",
        ),
        "perpendicular" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddPerpendicularThrough {
                label: parse_label(fields[1])?,
                point: parse_label(fields[2])?,
                line: parse_label(fields[3])?,
            },
            "perpendicular line",
        ),
        "perpendicular_foot" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddPerpendicularFoot {
                label: parse_label(fields[1])?,
                point: parse_label(fields[2])?,
                line: parse_label(fields[3])?,
            },
            "perpendicular foot",
        ),
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

fn add_intersection(construction: &mut Construction, fields: &[&str]) -> Result<String, String> {
    let branch = if fields.len() == 5 {
        fields[4]
            .parse()
            .map_err(|_| "invalid intersection branch".to_owned())?
    } else {
        1
    };
    apply_relation(
        construction,
        GeoCommand::AddIntersection {
            label: parse_label(fields[1])?,
            first: parse_label(fields[2])?,
            second: parse_label(fields[3])?,
            branch,
        },
        "intersection",
    )
}

/// Angle bisectors and points constrained to a locus.
fn dispatch_loci(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "angle_bisector" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddAngleBisector {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                vertex: parse_label(fields[3])?,
                second: parse_label(fields[4])?,
            },
            "angle bisector",
        ),
        "line_angle_bisectors" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddLineAngleBisectors {
                first_label: parse_label(fields[1])?,
                second_label: parse_label(fields[2])?,
                first: parse_label(fields[3])?,
                second: parse_label(fields[4])?,
            },
            "line angle bisectors",
        ),
        "point_on_locus" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddPointOnLocus {
                label: parse_label(fields[1])?,
                locus: parse_label(fields[2])?,
                parameter: LocusParameter::real(parse_coordinate(fields[3])?),
            },
            "point on object",
        ),
        "move_point_on_locus" if fields.len() == 3 => {
            move_point_on_locus(construction, fields[1], fields[2])
        }
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

fn move_point_on_locus(
    construction: &mut Construction,
    label: &str,
    parameter: &str,
) -> Result<String, String> {
    let label = parse_label(label)?;
    let parameter = LocusParameter::real(parse_coordinate(parameter)?);
    construction
        .apply(GeoCommand::MovePointOnLocus { label, parameter })
        .map_err(|error| error.to_string())?;
    Ok("moved point on object".to_owned())
}

/// Moving a free object and the construction history.
fn dispatch_history(
    construction: &mut Construction,
    command: &str,
    fields: &[&str],
) -> Result<Option<String>, String> {
    let result = match command {
        "move" if fields.len() == 4 => move_object(construction, fields[1], fields[2], fields[3]),
        "undo" if fields.len() == 1 => construction
            .undo()
            .map(|()| "undid command".to_owned())
            .map_err(|error| error.to_string()),
        "redo" if fields.len() == 1 => construction
            .redo()
            .map(|()| "redid command".to_owned())
            .map_err(|error| error.to_string()),
        _ => return Ok(None),
    };
    Ok(Some(result?))
}

/// Moves a free point or line to a real affine position.
fn move_object(
    construction: &mut Construction,
    label: &str,
    x: &str,
    y: &str,
) -> Result<String, String> {
    let label = parse_label(label)?;
    let x = parse_coordinate(x)?;
    let y = parse_coordinate(y)?;
    let object = construction
        .evaluate()
        .map_err(|error| error.to_string())?
        .object(&label)
        .ok_or_else(|| format!("object label `{label}` does not exist"))?;
    let command = match object {
        GeometricObject::Point(_) => GeoCommand::MovePoint {
            label: label.clone(),
            point: ProjectivePoint::real_affine(x, y),
        },
        GeometricObject::Line(line) => GeoCommand::MoveLine {
            label: label.clone(),
            line: parallel_through(ProjectivePoint::real_affine(x, y), line)
                .map_err(|error| error.to_string())?,
        },
        GeometricObject::Segment(_)
        | GeometricObject::Ray(_)
        | GeometricObject::Vector(_)
        | GeometricObject::Conic(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::FilledPolygon(_)
        | GeometricObject::Measurement(_) => {
            return Err("only free points and lines can be moved".to_owned());
        }
    };
    construction
        .apply(command)
        .map_err(|error| error.to_string())?;
    Ok(format!("moved object {label}"))
}

fn apply_relation(
    construction: &mut Construction,
    command: GeoCommand,
    description: &str,
) -> Result<String, String> {
    construction
        .apply(command)
        .map(|()| format!("created {description}"))
        .map_err(|error| error.to_string())
}
