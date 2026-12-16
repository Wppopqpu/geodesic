use geodesic_core::{
    Construction, GeoCommand, GeometricObject, Label, LocusParameter, ProjectivePoint,
    parallel_through,
};

use crate::state::MAX_COMPLETIONS;

#[allow(
    clippy::too_many_lines,
    reason = "The command bar keeps its small public grammar in one exhaustive dispatch."
)]
pub(crate) fn execute_command(
    construction: &mut Construction,
    source: &str,
) -> Result<String, String> {
    let fields: Vec<_> = source
        .trim()
        .trim_start_matches(':')
        .split_whitespace()
        .collect();
    let command = fields.first().ok_or("empty command")?;
    match *command {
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
            let label = parse_label(fields[1])?;
            construction
                .apply(GeoCommand::TranslateFilledPolygon {
                    label: label.clone(),
                    dx: parse_coordinate(fields[2])?,
                    dy: parse_coordinate(fields[3])?,
                })
                .map_err(|error| error.to_string())?;
            Ok(format!("translated polygon {label}"))
        }
        "point" if fields.len() == 4 => {
            let label = parse_label(fields[1])?;
            let x = parse_coordinate(fields[2])?;
            let y = parse_coordinate(fields[3])?;
            construction
                .apply(GeoCommand::AddPoint {
                    label: label.clone(),
                    point: ProjectivePoint::real_affine(x, y),
                })
                .map_err(|error| error.to_string())?;
            Ok(format!("created point {label}"))
        }
        "line" if fields.len() == 4 => {
            let label = parse_label(fields[1])?;
            construction
                .apply(GeoCommand::AddLineThrough {
                    label: label.clone(),
                    first: parse_label(fields[2])?,
                    second: parse_label(fields[3])?,
                })
                .map_err(|error| error.to_string())?;
            Ok(format!("created line {label}"))
        }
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
        "regular_polygon" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddRegularPolygon {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                second: parse_label(fields[3])?,
                sides: fields[4]
                    .parse()
                    .map_err(|_| "invalid polygon side count".to_owned())?,
            },
            "regular polygon",
        ),
        "circle_center_point" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddCircleCenterPoint {
                label: parse_label(fields[1])?,
                center: parse_label(fields[2])?,
                point: parse_label(fields[3])?,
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
        "perpendicular_bisector" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddPerpendicularBisector {
                label: parse_label(fields[1])?,
                first: parse_label(fields[2])?,
                second: parse_label(fields[3])?,
            },
            "perpendicular bisector",
        ),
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
            let label = parse_label(fields[1])?;
            let parameter = LocusParameter::real(parse_coordinate(fields[2])?);
            construction
                .apply(GeoCommand::MovePointOnLocus { label, parameter })
                .map_err(|error| error.to_string())?;
            Ok("moved point on object".to_owned())
        }
        "move" if fields.len() == 4 => {
            let label = parse_label(fields[1])?;
            let x = parse_coordinate(fields[2])?;
            let y = parse_coordinate(fields[3])?;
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
        "undo" if fields.len() == 1 => construction
            .undo()
            .map(|()| "undid command".to_owned())
            .map_err(|error| error.to_string()),
        "redo" if fields.len() == 1 => construction
            .redo()
            .map(|()| "redid command".to_owned())
            .map_err(|error| error.to_string()),
        _ => Err(command_hint(source).to_owned()),
    }
}

/// Executes a command that may also edit project-level metadata.
///
/// Geometry commands delegate to [`execute_command`]; `:caption` stores a
/// display-only LaTeX caption for one object label.
pub(crate) fn execute_project_command(
    project: &mut geodesic_document::Project,
    source: &str,
) -> Result<String, String> {
    let trimmed = source.trim().trim_start_matches(':');
    let (command, remainder) = trimmed
        .split_once(char::is_whitespace)
        .map_or((trimmed, ""), |(command, remainder)| {
            (command, remainder.trim())
        });
    if command == "hide" || command == "show" {
        if remainder.is_empty() {
            return Err(format!("usage: :{command} label"));
        }
        let label = parse_label(remainder)?;
        if !project
            .construction
            .definitions()
            .any(|(candidate, _)| candidate == &label)
        {
            return Err(format!("unknown object `{label}`"));
        }
        project.set_visible(&label, command == "show");
        return Ok(format!(
            "{} {label}",
            if command == "show" { "showed" } else { "hid" }
        ));
    }
    if command != "caption" {
        return execute_command(&mut project.construction, source);
    }
    let (label, latex) = remainder
        .split_once(char::is_whitespace)
        .map_or((remainder, ""), |(label, latex)| (label, latex.trim()));
    if label.is_empty() {
        return Err("usage: :caption label [latex]".into());
    }
    let label = parse_label(label)?;
    if latex.is_empty() {
        project.captions.remove(&label);
        Ok(format!("cleared caption {label}"))
    } else {
        let latex = latex.trim_matches('"');
        project.captions.insert(label.clone(), latex.to_owned());
        Ok(format!("set caption {label}"))
    }
}

const COMMAND_NAMES: [&str; 28] = [
    "point",
    "line",
    "segment",
    "ray",
    "vector",
    "filled_polygon",
    "regular_polygon",
    "polygon_area",
    "translate_filled_polygon",
    "translated_polygon",
    "circle_center_point",
    "circle_center_radius",
    "circle_three_points",
    "circular_arc",
    "circular_sector",
    "semicircle",
    "midpoint",
    "perpendicular_bisector",
    "angle_bisector",
    "line_angle_bisectors",
    "point_on_locus",
    "move_point_on_locus",
    "move",
    "caption",
    "hide",
    "show",
    "undo",
    "redo",
];

pub(crate) fn command_completions(construction: &Construction, source: &str) -> Vec<String> {
    let trimmed = source.trim_start();
    let without_colon = trimmed.strip_prefix(':').unwrap_or(trimmed);
    let fields: Vec<_> = without_colon.split_whitespace().collect();
    let trailing_space = without_colon.ends_with(char::is_whitespace);
    let position = if trailing_space {
        fields.len()
    } else {
        fields.len().saturating_sub(1)
    };
    let partial = if trailing_space {
        ""
    } else {
        fields.last().copied().unwrap_or_default()
    };

    if fields.is_empty() || position == 0 {
        return COMMAND_NAMES
            .into_iter()
            .filter(|name| name.starts_with(partial))
            .map(str::to_owned)
            .collect();
    }

    let command = fields[0];
    let labels = labels_for_position(construction, command, position);
    labels
        .into_iter()
        .filter(|label| label.starts_with(partial))
        .take(MAX_COMPLETIONS)
        .collect()
}

fn labels_for_position(construction: &Construction, command: &str, position: usize) -> Vec<String> {
    let Ok(snapshot) = construction.evaluate() else {
        return Vec::new();
    };
    snapshot
        .iter()
        .filter(|(_, object)| match command {
            "caption"
            | "hide"
            | "show"
            | "point"
            | "line"
            | "segment"
            | "ray"
            | "vector"
            | "filled_polygon"
            | "regular_polygon"
            | "polygon_area"
            | "translated_polygon"
            | "circle_center_point"
            | "circle_center_radius"
            | "circle_three_points"
            | "circular_arc"
            | "circular_sector"
            | "semicircle"
            | "midpoint"
            | "perpendicular_bisector"
            | "angle_bisector"
            | "line_angle_bisectors"
                if position == 1 =>
            {
                true
            }
            "move" if position == 1 => {
                matches!(object, GeometricObject::Point(_) | GeometricObject::Line(_))
            }
            "line"
            | "segment"
            | "ray"
            | "vector"
            | "filled_polygon"
            | "circle_center_point"
            | "circle_three_points"
            | "circular_arc"
            | "circular_sector"
            | "semicircle"
            | "midpoint"
            | "perpendicular_bisector"
            | "angle_bisector"
                if position >= 2 =>
            {
                matches!(object, GeometricObject::Point(_))
            }
            "circle_center_radius" if position == 2 => {
                matches!(object, GeometricObject::Point(_))
            }
            "regular_polygon" if position == 2 || position == 3 => {
                matches!(object, GeometricObject::Point(_))
            }
            "polygon_area" if position == 2 => matches!(object, GeometricObject::FilledPolygon(_)),
            "translated_polygon" if position == 2 => {
                matches!(object, GeometricObject::FilledPolygon(_))
            }
            "translate_filled_polygon" if position == 1 => {
                matches!(object, GeometricObject::FilledPolygon(_))
            }
            "line_angle_bisectors" if position >= 3 => matches!(
                object,
                GeometricObject::Line(_) | GeometricObject::Segment(_) | GeometricObject::Ray(_)
            ),
            "point_on_locus" if position == 2 => matches!(
                object,
                GeometricObject::Line(_)
                    | GeometricObject::Segment(_)
                    | GeometricObject::Ray(_)
                    | GeometricObject::Conic(_)
            ),
            _ => false,
        })
        .map(|(label, _)| label.to_string())
        .collect()
}

pub(crate) fn replace_completion(source: &str, completion: &str) -> String {
    let token_start = source
        .char_indices()
        .rev()
        .find(|(_, character)| character.is_whitespace())
        .map_or_else(
            || usize::from(source.starts_with(':')),
            |(index, character)| index + character.len_utf8(),
        );
    format!("{}{}", &source[..token_start], completion)
}

pub(crate) fn command_hint(source: &str) -> &'static str {
    let fields: Vec<_> = source
        .trim()
        .trim_start_matches(':')
        .split_whitespace()
        .collect();
    match fields.first().copied() {
        None => {
            "commands: :point | :line | :segment | :ray | :vector | :filled_polygon | :regular_polygon | :polygon_area | :translate_filled_polygon | :translated_polygon | :circle_center_point | :circle_center_radius | :circle_three_points | :circular_arc | :circular_sector | :semicircle | :midpoint | :perpendicular_bisector | :angle_bisector | :line_angle_bisectors | :point_on_locus | :move_point_on_locus | :move | :undo | :redo"
        }
        Some("point") => "usage: :point label x y",
        Some("line") => "usage: :line label point_a point_b",
        Some("segment") => "usage: :segment label start end",
        Some("ray") => "usage: :ray label origin through",
        Some("vector") => "usage: :vector label start end",
        Some("filled_polygon") => {
            "usage: :filled_polygon label vertex_a vertex_b vertex_c [vertices...]"
        }
        Some("regular_polygon") => "usage: :regular_polygon label first second sides",
        Some("polygon_area") => "usage: :polygon_area label polygon",
        Some("translate_filled_polygon") => "usage: :translate_filled_polygon polygon dx dy",
        Some("translated_polygon") => "usage: :translated_polygon label polygon dx dy",
        Some("circle_center_point") => "usage: :circle_center_point label center point",
        Some("circle_center_radius") => "usage: :circle_center_radius label center radius",
        Some("circle_three_points") => "usage: :circle_three_points label first second third",
        Some("circular_arc") => "usage: :circular_arc label center start end",
        Some("circular_sector") => "usage: :circular_sector label center start end",
        Some("semicircle") => "usage: :semicircle label start end",
        Some("midpoint") => "usage: :midpoint label first second",
        Some("perpendicular_bisector") => "usage: :perpendicular_bisector label first second",
        Some("angle_bisector") => "usage: :angle_bisector label first vertex second",
        Some("line_angle_bisectors") => {
            "usage: :line_angle_bisectors first_label second_label line_a line_b"
        }
        Some("point_on_locus") => {
            "usage: :point_on_locus label line_segment_ray_or_circle parameter"
        }
        Some("move_point_on_locus") => "usage: :move_point_on_locus label parameter",
        Some("move") => "usage: :move free_point_or_line x y",
        Some("caption") => "usage: :caption label [latex]; omit latex to clear",
        Some("hide" | "show") => "usage: :hide label or :show label",
        Some("undo") => "usage: :undo",
        Some("redo") => "usage: :redo",
        Some(_) => "unknown command; use a geometry command or :move, :undo, :redo",
    }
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

pub(crate) fn history_previous(
    command: &mut String,
    cursor: &mut Option<usize>,
    history: &[String],
) {
    if history.is_empty() {
        return;
    }
    let index = cursor.map_or(history.len() - 1, |index| index.saturating_sub(1));
    *cursor = Some(index);
    command.clone_from(&history[index]);
}

pub(crate) fn history_next(command: &mut String, cursor: &mut Option<usize>, history: &[String]) {
    let Some(index) = *cursor else {
        return;
    };
    if index + 1 < history.len() {
        let next = index + 1;
        *cursor = Some(next);
        command.clone_from(&history[next]);
    } else {
        *cursor = None;
        command.clear();
    }
}

fn parse_label(source: &str) -> Result<Label, String> {
    Label::parse(source).map_err(|error| error.to_string())
}

fn parse_coordinate(source: &str) -> Result<f64, String> {
    source
        .parse()
        .map_err(|_| format!("invalid coordinate `{source}`"))
}
