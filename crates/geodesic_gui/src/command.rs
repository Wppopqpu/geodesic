use std::fmt::Write as _;

use geodesic_core::{
    Construction, GeoCommand, GeometricObject, GeometrySnapshot, Label, LocusParameter,
    ObjectDefinition, ProjectivePoint, TransformDefinition, parallel_through,
};
use geodesic_document::Project;

use crate::state::{ActiveTool, GuiState};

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
        "reflect_line" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddTransformed {
                label: parse_label(fields[1])?,
                object: parse_label(fields[2])?,
                transform: TransformDefinition::ReflectLine {
                    axis: parse_label(fields[3])?,
                },
            },
            "reflected object",
        ),
        "reflect_point" if fields.len() == 4 => apply_relation(
            construction,
            GeoCommand::AddTransformed {
                label: parse_label(fields[1])?,
                object: parse_label(fields[2])?,
                transform: TransformDefinition::ReflectPoint {
                    center: parse_label(fields[3])?,
                },
            },
            "reflected object",
        ),
        "translate" if fields.len() == 5 => apply_relation(
            construction,
            GeoCommand::AddTransformed {
                label: parse_label(fields[1])?,
                object: parse_label(fields[2])?,
                transform: TransformDefinition::Translate {
                    from: parse_label(fields[3])?,
                    to: parse_label(fields[4])?,
                },
            },
            "translated object",
        ),
        "rotate" if fields.len() == 6 => apply_relation(
            construction,
            GeoCommand::AddTransformed {
                label: parse_label(fields[1])?,
                object: parse_label(fields[2])?,
                transform: TransformDefinition::Rotate {
                    center: parse_label(fields[3])?,
                    from: parse_label(fields[4])?,
                    to: parse_label(fields[5])?,
                },
            },
            "rotated object",
        ),
        "rotate_pairs" if fields.len() == 7 => apply_relation(
            construction,
            GeoCommand::AddTransformed {
                label: parse_label(fields[1])?,
                object: parse_label(fields[2])?,
                transform: TransformDefinition::RotatePairs {
                    first: parse_label(fields[3])?,
                    first_image: parse_label(fields[4])?,
                    second: parse_label(fields[5])?,
                    second_image: parse_label(fields[6])?,
                },
            },
            "rotated object",
        ),
        "dilate" if fields.len() == 6 => apply_relation(
            construction,
            GeoCommand::AddTransformed {
                label: parse_label(fields[1])?,
                object: parse_label(fields[2])?,
                transform: TransformDefinition::Dilate {
                    center: parse_label(fields[3])?,
                    from: parse_label(fields[4])?,
                    to: parse_label(fields[5])?,
                },
            },
            "dilated object",
        ),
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
        "regular_polygon" if fields.len() == 5 => {
            let sides: u32 = fields[4]
                .parse()
                .map_err(|_| "invalid polygon side count".to_owned())?;
            crate::canvas::add_regular_polygon(
                construction,
                &parse_label(fields[1])?,
                &parse_label(fields[2])?,
                &parse_label(fields[3])?,
                sides,
            )
            .map(|vertices| {
                format!(
                    "created regular polygon with {} vertex points",
                    vertices.len(),
                )
            })
        }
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
        "intersection" if matches!(fields.len(), 4 | 5) => {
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

/// Executes `:intersection_remaining label first second [n] [excluded...]`.
///
/// Without explicit excluded labels the marked intersections of the pair are
/// excluded. An omitted index creates every remaining branch; the first uses
/// the supplied label and the others receive generated labels.
fn execute_remaining_intersection(state: &mut GuiState, remainder: &str) -> Result<String, String> {
    let mut fields = remainder.split_whitespace();
    let (Some(label), Some(first), Some(second)) = (fields.next(), fields.next(), fields.next())
    else {
        return Err(
            "usage: :intersection_remaining label first second [n] [excluded...]".to_owned(),
        );
    };
    let label = parse_label(label)?;
    let first = parse_label(first)?;
    let second = parse_label(second)?;
    let mut rest = fields.peekable();
    let index = match rest
        .peek()
        .map(|token| token.parse::<u32>())
        .and_then(Result::ok)
    {
        Some(index) => {
            rest.next();
            Some(index)
        }
        None => None,
    };
    let explicit = rest.map(parse_label).collect::<Result<Vec<_>, _>>()?;
    let excluded = if explicit.is_empty() {
        geodesic_document::marked_intersections(&state.project, &first, &second)
    } else {
        explicit
    };
    let remaining = state
        .project
        .construction
        .remaining_intersection_candidates(&first, &second, &excluded)
        .map_err(|error| error.to_string())?;
    if remaining.is_empty() {
        return Ok("all intersections already exist".to_owned());
    }
    let Some(index) = index else {
        let count = u32::try_from(remaining.len()).unwrap_or(u32::MAX);
        let generated = crate::canvas::next_tool_labels(
            &state.project.construction,
            ActiveTool::Intersection,
            count,
        )
        .ok_or_else(|| "unable to create object labels".to_owned())?;
        let mut labels = vec![label];
        for candidate in generated {
            if labels.len() >= remaining.len() {
                break;
            }
            if !labels.contains(&candidate) {
                labels.push(candidate);
            }
        }
        if labels.len() < remaining.len() {
            return Err("unable to create enough object labels".to_owned());
        }
        state
            .project
            .construction
            .apply(GeoCommand::AddRemainingIntersections {
                labels,
                first,
                second,
                excluded,
            })
            .map_err(|error| error.to_string())?;
        return Ok(format!(
            "created {} remaining intersections",
            remaining.len(),
        ));
    };
    let limit = usize::try_from(index).unwrap_or(usize::MAX);
    if index == 0 || limit > remaining.len() {
        return Err(format!(
            "remaining index must be between 1 and {}",
            remaining.len(),
        ));
    }
    state
        .project
        .construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label.clone(),
            first,
            second,
            excluded,
            index,
        })
        .map_err(|error| error.to_string())?;
    Ok(format!("created intersection {label}"))
}

/// Replaces quoted caption references with their object labels.
///
/// Only argument positions that expect an existing object are resolved, so
/// `:caption A "text"` keeps its text argument untouched. The project always
/// stores the resolved label; the caption layer exists only in the command
/// bar.
fn resolve_caption_references(project: &Project, source: &str) -> Result<String, String> {
    let (tokens, _) = command_tokens(source);
    let Some(command_token) = tokens.first() else {
        return Ok(source.to_owned());
    };
    let command = command_token.text.trim_start_matches(':');
    let Some(spec) = COMMANDS.iter().find(|spec| spec.name == command) else {
        return Ok(source.to_owned());
    };
    let mut replacements = Vec::new();
    for (index, token) in tokens.iter().enumerate().skip(1) {
        if !token.quoted
            || !spec
                .argument_kind(index - 1)
                .is_some_and(ArgKind::is_object)
        {
            continue;
        }
        let matches: Vec<_> = project
            .captions
            .iter()
            .filter(|(_, caption)| caption.as_str() == token.text)
            .map(|(label, _)| label)
            .collect();
        let replacement = match matches.as_slice() {
            [label] => label.to_string(),
            [] => return Err(format!(r#"no object has caption "{}""#, token.text)),
            many => {
                return Err(format!(
                    r#"caption "{}" is ambiguous: {}"#,
                    token.text,
                    many.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
            }
        };
        replacements.push((token.start, token.end, replacement));
    }
    let mut resolved = source.to_owned();
    for (start, end, replacement) in replacements.into_iter().rev() {
        resolved.replace_range(start..end, &replacement);
    }
    Ok(resolved)
}

/// Executes a command that may also edit project-level metadata.
///
/// Geometry commands delegate to [`execute_command`]; `:caption` stores a
/// display-only LaTeX caption for one object label.
pub(crate) fn execute_project_command(
    state: &mut GuiState,
    source: &str,
) -> Result<String, String> {
    let resolved = resolve_caption_references(&state.project, source)?;
    let source = resolved.as_str();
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
        if !state.project.construction.contains_label(&label) {
            return Err(format!("unknown object `{label}`"));
        }
        state.toggle_visibility(&label);
        return Ok(state.message.clone());
    }
    if command == "intersection_remaining" {
        return execute_remaining_intersection(state, remainder);
    }
    if command == "mark" || command == "unmark" {
        let usage = if command == "mark" {
            "usage: :mark track point [ordinary|trivial|ignored]"
        } else {
            "usage: :unmark track point"
        };
        let mut fields = remainder.split_whitespace();
        let (Some(track), Some(point)) = (fields.next(), fields.next()) else {
            return Err(usage.to_owned());
        };
        let track = parse_label(track)?;
        let point = parse_label(point)?;
        let mark = if command == "unmark" {
            if fields.next().is_some() {
                return Err(usage.to_owned());
            }
            geodesic_document::MarkCommand::Remove { track, point }
        } else {
            let kind = match fields.next().unwrap_or("ordinary") {
                "ordinary" => geodesic_document::MarkKind::Ordinary,
                "trivial" => geodesic_document::MarkKind::Trivial,
                "ignored" => geodesic_document::MarkKind::Ignored,
                other => return Err(format!("unknown mark kind `{other}`")),
            };
            if fields.next().is_some() {
                return Err(usage.to_owned());
            }
            geodesic_document::MarkCommand::Add { track, point, kind }
        };
        state.edit_mark(mark).map_err(|error| error.to_string())?;
        return Ok(format!(
            "{} mark",
            if command == "mark" {
                "added"
            } else {
                "removed"
            },
        ));
    }
    if command != "caption" {
        return execute_command(&mut state.project.construction, source);
    }
    let (label, latex) = remainder
        .split_once(char::is_whitespace)
        .map_or((remainder, ""), |(label, latex)| (label, latex.trim()));
    if label.is_empty() {
        return Err("usage: :caption label [latex]".into());
    }
    let label = parse_label(label)?;
    if latex.is_empty() {
        state.project.captions.remove(&label);
        Ok(format!("cleared caption {label}"))
    } else {
        let latex = latex.trim_matches('"');
        state
            .project
            .captions
            .insert(label.clone(), latex.to_owned());
        Ok(format!("set caption {label}"))
    }
}

/// How a command argument is completed in the command bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArgKind {
    /// A label for a new object.
    NewLabel,
    /// Any existing object label.
    AnyObject,
    /// A point label.
    Point,
    /// A line, segment, or ray.
    StraightLocus,
    /// A line, segment, ray, or circle.
    PointPath,
    /// A conic.
    Conic,
    /// A point constrained to a locus.
    ConstrainedPoint,
    /// A filled polygon.
    Polygon,
    /// A free point or line, for `:move`.
    Movable,
    /// A finite number.
    Number,
    /// Free text such as a mark kind or caption.
    Text,
}

impl ArgKind {
    /// Short description shown by signature help.
    const fn description(self) -> &'static str {
        match self {
            Self::NewLabel => "new label",
            Self::AnyObject => "any object",
            Self::Point => "point",
            Self::StraightLocus => "line, segment, or ray",
            Self::PointPath => "line, segment, ray, or circle",
            Self::Conic => "conic",
            Self::ConstrainedPoint => "point on a locus",
            Self::Polygon => "filled polygon",
            Self::Movable => "free point or line",
            Self::Number => "number",
            Self::Text => "text",
        }
    }

    /// Whether the argument names an existing object.
    const fn is_object(self) -> bool {
        !matches!(self, Self::NewLabel | Self::Number | Self::Text)
    }

    /// Whether an existing object is a valid value for this argument.
    fn accepts(self, project: &Project, snapshot: &GeometrySnapshot, label: &Label) -> bool {
        let object = snapshot.object(label);
        match self {
            Self::NewLabel | Self::Number | Self::Text => false,
            Self::AnyObject => true,
            Self::Point => matches!(object, Some(GeometricObject::Point(_))),
            Self::StraightLocus => matches!(
                object,
                Some(
                    GeometricObject::Line(_)
                        | GeometricObject::Segment(_)
                        | GeometricObject::Ray(_)
                ),
            ),
            Self::PointPath => matches!(
                object,
                Some(
                    GeometricObject::Line(_)
                        | GeometricObject::Segment(_)
                        | GeometricObject::Ray(_)
                        | GeometricObject::Conic(_)
                ),
            ),
            Self::Conic => matches!(object, Some(GeometricObject::Conic(_))),
            Self::ConstrainedPoint => {
                matches!(object, Some(GeometricObject::Point(_)))
                    && project
                        .construction
                        .definitions()
                        .any(|(candidate, definition)| {
                            candidate == label
                                && matches!(definition, ObjectDefinition::PointOnLocus { .. })
                        })
            }
            Self::Polygon => matches!(object, Some(GeometricObject::FilledPolygon(_))),
            Self::Movable => project
                .construction
                .definitions()
                .any(|(candidate, definition)| {
                    candidate == label
                        && matches!(
                            definition,
                            ObjectDefinition::FreePoint(_) | ObjectDefinition::FreeLine(_),
                        )
                }),
        }
    }
}

/// One command-bar entry: name, usage line, and argument kinds.
struct CommandSpec {
    name: &'static str,
    usage: &'static str,
    arguments: &'static [ArgKind],
    /// Whether the last argument kind repeats (polygon vertices).
    variadic: bool,
}

const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "point",
        usage: "usage: :point label x y",
        arguments: &[ArgKind::NewLabel, ArgKind::Number, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "line",
        usage: "usage: :line label point_a point_b",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "segment",
        usage: "usage: :segment label start end",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "ray",
        usage: "usage: :ray label origin through",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "vector",
        usage: "usage: :vector label start end",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "filled_polygon",
        usage: "usage: :filled_polygon label vertex_a vertex_b vertex_c [vertices...]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: true,
    },
    CommandSpec {
        name: "regular_polygon",
        usage: "usage: :regular_polygon label first second sides",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "polygon_area",
        usage: "usage: :polygon_area label polygon",
        arguments: &[ArgKind::NewLabel, ArgKind::Polygon],
        variadic: false,
    },
    CommandSpec {
        name: "translate_filled_polygon",
        usage: "usage: :translate_filled_polygon polygon dx dy",
        arguments: &[ArgKind::Polygon, ArgKind::Number, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "translated_polygon",
        usage: "usage: :translated_polygon label polygon dx dy",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Polygon,
            ArgKind::Number,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "reflect_line",
        usage: "usage: :reflect_line label object axis",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::StraightLocus,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "reflect_point",
        usage: "usage: :reflect_point label object center",
        arguments: &[ArgKind::NewLabel, ArgKind::AnyObject, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "translate",
        usage: "usage: :translate label object from to",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "rotate",
        usage: "usage: :rotate label object center from to",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "rotate_pairs",
        usage: "usage: :rotate_pairs label object first first_image second second_image",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "dilate",
        usage: "usage: :dilate label object center from to",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::AnyObject,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "circle_center_point",
        usage: "usage: :circle_center_point label center point",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "circle_center_radius",
        usage: "usage: :circle_center_radius label center radius",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "circle_three_points",
        usage: "usage: :circle_three_points label first second third",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "conic_five_points",
        usage: "usage: :conic_five_points label first second third fourth fifth",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "ellipse",
        usage: "usage: :ellipse label first_focus second_focus point",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "hyperbola",
        usage: "usage: :hyperbola label first_focus second_focus point",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "parabola",
        usage: "usage: :parabola label focus directrix",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::StraightLocus],
        variadic: false,
    },
    CommandSpec {
        name: "center",
        usage: "usage: :center label conic",
        arguments: &[ArgKind::NewLabel, ArgKind::Conic],
        variadic: false,
    },
    CommandSpec {
        name: "circular_arc",
        usage: "usage: :circular_arc label center start end",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "circular_sector",
        usage: "usage: :circular_sector label center start end",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "semicircle",
        usage: "usage: :semicircle label start end",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "midpoint",
        usage: "usage: :midpoint label first second",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "perpendicular_bisector",
        usage: "usage: :perpendicular_bisector label first second",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "perpendicular",
        usage: "usage: :perpendicular label point line",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::StraightLocus],
        variadic: false,
    },
    CommandSpec {
        name: "parallel",
        usage: "usage: :parallel label point line",
        arguments: &[ArgKind::NewLabel, ArgKind::Point, ArgKind::StraightLocus],
        variadic: false,
    },
    CommandSpec {
        name: "intersection",
        usage: "usage: :intersection label first second [branch]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::PointPath,
            ArgKind::PointPath,
            ArgKind::Number,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "intersection_remaining",
        usage: "usage: :intersection_remaining label first second [n] [excluded...]",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::PointPath,
            ArgKind::PointPath,
            ArgKind::Number,
            ArgKind::AnyObject,
        ],
        variadic: true,
    },
    CommandSpec {
        name: "angle_bisector",
        usage: "usage: :angle_bisector label first vertex second",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::Point,
            ArgKind::Point,
            ArgKind::Point,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "line_angle_bisectors",
        usage: "usage: :line_angle_bisectors first_label second_label line_a line_b",
        arguments: &[
            ArgKind::NewLabel,
            ArgKind::NewLabel,
            ArgKind::StraightLocus,
            ArgKind::StraightLocus,
        ],
        variadic: false,
    },
    CommandSpec {
        name: "point_on_locus",
        usage: "usage: :point_on_locus label line_segment_ray_or_circle parameter",
        arguments: &[ArgKind::NewLabel, ArgKind::PointPath, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "move_point_on_locus",
        usage: "usage: :move_point_on_locus label parameter",
        arguments: &[ArgKind::ConstrainedPoint, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "move",
        usage: "usage: :move free_point_or_line x y",
        arguments: &[ArgKind::Movable, ArgKind::Number, ArgKind::Number],
        variadic: false,
    },
    CommandSpec {
        name: "caption",
        usage: "usage: :caption label [latex]; omit latex to clear",
        arguments: &[ArgKind::AnyObject, ArgKind::Text],
        variadic: false,
    },
    CommandSpec {
        name: "mark",
        usage: "usage: :mark track point [ordinary|trivial|ignored]",
        arguments: &[ArgKind::AnyObject, ArgKind::Point, ArgKind::Text],
        variadic: false,
    },
    CommandSpec {
        name: "unmark",
        usage: "usage: :unmark track point",
        arguments: &[ArgKind::AnyObject, ArgKind::Point],
        variadic: false,
    },
    CommandSpec {
        name: "hide",
        usage: "usage: :hide label",
        arguments: &[ArgKind::AnyObject],
        variadic: false,
    },
    CommandSpec {
        name: "show",
        usage: "usage: :show label",
        arguments: &[ArgKind::AnyObject],
        variadic: false,
    },
    CommandSpec {
        name: "undo",
        usage: "usage: :undo",
        arguments: &[],
        variadic: false,
    },
    CommandSpec {
        name: "redo",
        usage: "usage: :redo",
        arguments: &[],
        variadic: false,
    },
];

impl CommandSpec {
    /// Argument kind at a zero-based position.
    ///
    /// Variadic commands repeat their final kind for later arguments.
    fn argument_kind(&self, index: usize) -> Option<ArgKind> {
        self.arguments.get(index).copied().or_else(|| {
            self.variadic
                .then(|| self.arguments.last().copied())
                .flatten()
        })
    }
}

/// Whether the command bar knows a command name.
#[cfg(test)]
pub(crate) fn has_command(name: &str) -> bool {
    COMMANDS.iter().any(|spec| spec.name == name)
}

/// Command-bar names that cover a canvas tool.
pub(crate) fn commands_for_tool(tool: ActiveTool) -> &'static [&'static str] {
    match tool {
        ActiveTool::Move => &["move"],
        ActiveTool::Visibility => &["hide", "show"],
        ActiveTool::Mark => &["mark", "unmark"],
        ActiveTool::FilledPolygon => &["filled_polygon"],
        ActiveTool::RegularPolygon => &["regular_polygon"],
        ActiveTool::PolygonArea => &["polygon_area"],
        ActiveTool::Point => &["point"],
        ActiveTool::PointOnLocus => &["point_on_locus"],
        ActiveTool::Intersection => &["intersection"],
        ActiveTool::Midpoint => &["midpoint", "center"],
        ActiveTool::Line => &["line"],
        ActiveTool::Segment => &["segment"],
        ActiveTool::Ray => &["ray"],
        ActiveTool::Vector => &["vector"],
        ActiveTool::Parallel => &["parallel"],
        ActiveTool::Perpendicular => &["perpendicular"],
        ActiveTool::PerpendicularBisector => &["perpendicular_bisector"],
        ActiveTool::AngleBisector => &["angle_bisector"],
        ActiveTool::CircleCenterPoint => &["circle_center_point"],
        ActiveTool::CircleThreePoints => &["circle_three_points"],
        ActiveTool::ConicFivePoints => &["conic_five_points"],
        ActiveTool::Ellipse => &["ellipse"],
        ActiveTool::Hyperbola => &["hyperbola"],
        ActiveTool::Parabola => &["parabola"],
        ActiveTool::CircularArc => &["circular_arc"],
        ActiveTool::CircularSector => &["circular_sector"],
        ActiveTool::Semicircle => &["semicircle"],
        ActiveTool::ReflectLine => &["reflect_line"],
        ActiveTool::ReflectPoint => &["reflect_point"],
        ActiveTool::Translate => &["translate"],
        ActiveTool::Rotate => &["rotate", "rotate_pairs"],
        ActiveTool::Dilate => &["dilate"],
    }
}

/// One command token with its source span.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CommandToken {
    /// Token text with surrounding quotes and escapes removed.
    text: String,
    /// Whether the token started inside double quotes.
    quoted: bool,
    start: usize,
    end: usize,
}

/// Splits a command into whitespace-separated tokens, keeping quoted text
/// (including captions with spaces) together.
fn command_tokens(source: &str) -> (Vec<CommandToken>, bool) {
    let mut tokens = Vec::new();
    let mut characters = source.char_indices().peekable();
    let mut trailing_space = false;
    while let Some((start, character)) = characters.next() {
        if character.is_whitespace() {
            trailing_space = true;
            continue;
        }
        trailing_space = false;
        let mut text = String::new();
        let mut quoted = false;
        let mut end = start + character.len_utf8();
        if character == '"' {
            quoted = true;
            let mut escaped = false;
            for (index, character) in characters.by_ref() {
                end = index + character.len_utf8();
                if escaped {
                    text.push(character);
                    escaped = false;
                } else if character == '\\' {
                    escaped = true;
                } else if character == '"' {
                    break;
                } else {
                    text.push(character);
                }
            }
        } else {
            text.push(character);
            while let Some(&(index, character)) = characters.peek() {
                if character.is_whitespace() {
                    break;
                }
                text.push(character);
                end = index + character.len_utf8();
                characters.next();
            }
        }
        tokens.push(CommandToken {
            text,
            quoted,
            start,
            end,
        });
    }
    (tokens, trailing_space)
}

/// Whether a completion candidate is a command or an existing object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompletionKind {
    Command,
    Object,
}

/// One candidate in the command-bar completion popup.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CompletionItem {
    /// Text inserted when the candidate is accepted.
    pub(crate) insert: String,
    /// Command name or object label.
    pub(crate) label: String,
    /// Object caption, when one is set.
    pub(crate) caption: Option<String>,
    /// Plain-text summary for the candidate row.
    pub(crate) summary: String,
    /// Object definition as LaTeX, or the command usage.
    pub(crate) definition: String,
    /// Plain help shown beside the list.
    pub(crate) documentation: String,
    pub(crate) kind: CompletionKind,
}

/// Signature help for the argument under the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SignatureHelp {
    pub(crate) usage: &'static str,
    /// One-based argument position.
    pub(crate) argument: Option<usize>,
    pub(crate) argument_hint: &'static str,
}

/// Completion results for the current command-bar text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CompletionState {
    pub(crate) items: Vec<CompletionItem>,
    pub(crate) signature: Option<SignatureHelp>,
}

/// Resolves completions for the command-bar text.
///
/// Command names complete while the first token is typed. Later tokens only
/// offer objects the command can actually accept, or fresh labels when the
/// command defines a new object. A token opened with `"` completes captions.
pub(crate) fn command_completions(project: &Project, source: &str) -> CompletionState {
    let (tokens, trailing_space) = command_tokens(source);
    let position = if trailing_space {
        tokens.len()
    } else {
        tokens.len().saturating_sub(1)
    };
    let (partial, quoted) = if trailing_space {
        ("", false)
    } else {
        tokens
            .last()
            .map_or(("", false), |token| (token.text.as_str(), token.quoted))
    };
    if tokens.is_empty() || position == 0 {
        let partial = partial.trim_start_matches(':');
        let items = COMMANDS
            .iter()
            .filter(|spec| spec.name.starts_with(partial))
            .map(command_item)
            .collect();
        return CompletionState {
            items,
            signature: None,
        };
    }
    let command = tokens[0].text.trim_start_matches(':');
    let Some(spec) = COMMANDS.iter().find(|spec| spec.name == command) else {
        return CompletionState::default();
    };
    let index = position - 1;
    let kind = spec.argument_kind(index);
    let signature = Some(SignatureHelp {
        usage: spec.usage,
        argument: kind.map(|_| index + 1),
        argument_hint: kind.map_or("no more arguments", ArgKind::description),
    });
    let items = kind.map_or_else(Vec::new, |kind| {
        completion_items(project, spec, kind, partial, quoted)
    });
    CompletionState { items, signature }
}

/// Candidates for one argument position.
fn completion_items(
    project: &Project,
    spec: &CommandSpec,
    kind: ArgKind,
    partial: &str,
    quoted: bool,
) -> Vec<CompletionItem> {
    if kind == ArgKind::NewLabel {
        return fresh_labels(&project.construction, spec.name)
            .into_iter()
            .filter(|label| label.starts_with(partial))
            .map(|label| CompletionItem {
                insert: label.clone(),
                label,
                caption: None,
                summary: "unused".to_owned(),
                definition: "unused label".to_owned(),
                documentation: format!("A new unused label for :{}.", spec.name),
                kind: CompletionKind::Object,
            })
            .collect();
    }
    if !kind.is_object() {
        return Vec::new();
    }
    let Ok(snapshot) = project.construction.evaluate() else {
        return Vec::new();
    };
    if quoted {
        return caption_items(project, &snapshot, kind, partial);
    }
    snapshot
        .iter()
        .filter(|(label, _)| kind.accepts(project, &snapshot, label))
        .filter(|(label, _)| label.to_string().starts_with(partial))
        .map(|(label, object)| object_item(project, label, object))
        .collect()
}

/// Next unused labels for a command that defines a new object.
fn fresh_labels(construction: &Construction, prefix: &str) -> Vec<String> {
    (1..=999)
        .filter_map(|index| Label::parse(format!("{prefix}_{index}")).ok())
        .filter(|label| !construction.contains_label(label))
        .take(8)
        .map(|label| label.to_string())
        .collect()
}

/// Items for a quoted token: captions of objects the argument accepts.
fn caption_items(
    project: &Project,
    snapshot: &GeometrySnapshot,
    kind: ArgKind,
    partial: &str,
) -> Vec<CompletionItem> {
    project
        .captions
        .iter()
        .filter(|(label, caption)| {
            snapshot.object(label).is_some()
                && kind.accepts(project, snapshot, label)
                && caption.starts_with(partial)
        })
        .map(|(label, caption)| {
            let shared = project
                .captions
                .values()
                .filter(|other| *other == caption)
                .count()
                > 1;
            let escaped = caption.replace('\\', r"\\").replace('"', r#"\""#);
            CompletionItem {
                insert: format!(r#""{escaped}""#),
                label: label.to_string(),
                caption: Some(caption.clone()),
                summary: "caption".to_owned(),
                definition: format!(r#"caption "{caption}""#),
                documentation: if shared {
                    format!(
                        r#"Caption "{caption}" is shared by several objects; a quoted reference would be ambiguous."#,
                    )
                } else {
                    format!(r#"Quoted caption reference "{caption}" resolves to object {label}."#)
                },
                kind: CompletionKind::Object,
            }
        })
        .collect()
}

/// One existing object as a completion candidate.
fn object_item(project: &Project, label: &Label, object: &GeometricObject) -> CompletionItem {
    let definition = project
        .construction
        .definitions()
        .find_map(|(candidate, definition)| (candidate == label).then_some(definition));
    let latex = definition.map_or_else(
        || {
            format!(
                r"{} = \mathrm{{{}}}",
                crate::math::label_latex(label),
                object_kind(object),
            )
        },
        |definition| crate::math::algebra_latex(label, definition),
    );
    let caption = project.captions.get(label).cloned();
    let caption_text = caption
        .as_ref()
        .map_or_else(String::new, |caption| format!(r#" caption: "{caption}""#));
    CompletionItem {
        insert: label.to_string(),
        label: label.to_string(),
        caption,
        summary: object_kind(object).to_owned(),
        definition: latex,
        documentation: format!("{} ({}){caption_text}", label, object_kind(object)),
        kind: CompletionKind::Object,
    }
}

/// Short name of an evaluated object kind.
fn object_kind(object: &GeometricObject) -> &'static str {
    match object {
        GeometricObject::Point(_) => "point",
        GeometricObject::Line(_) => "line",
        GeometricObject::Segment(_) => "segment",
        GeometricObject::Ray(_) => "ray",
        GeometricObject::Vector(_) => "vector",
        GeometricObject::Conic(_) => "conic",
        GeometricObject::CircularArc(_) => "arc",
        GeometricObject::CircularSector(_) => "sector",
        GeometricObject::FilledPolygon(_) => "polygon",
        GeometricObject::Measurement(_) => "measurement",
    }
}

/// One command as a completion candidate.
fn command_item(spec: &CommandSpec) -> CompletionItem {
    CompletionItem {
        insert: spec.name.to_owned(),
        label: spec.name.to_owned(),
        caption: None,
        summary: String::new(),
        definition: spec.usage.to_owned(),
        documentation: command_documentation(spec),
        kind: CompletionKind::Command,
    }
}

/// Tool description plus argument summary for one command.
fn command_documentation(spec: &CommandSpec) -> String {
    let tool = ActiveTool::ALL
        .into_iter()
        .find(|tool| commands_for_tool(*tool).contains(&spec.name));
    let mut documentation = String::new();
    if let Some(tool) = tool {
        documentation.push_str(tool.documentation());
        documentation.push('\n');
    }
    documentation.push_str(&argument_summary(spec));
    documentation
}

/// Argument kinds of one command, for the documentation pane.
fn argument_summary(spec: &CommandSpec) -> String {
    if spec.arguments.is_empty() {
        return "No arguments.".to_owned();
    }
    let mut summary = String::from("Arguments:");
    for (index, kind) in spec.arguments.iter().enumerate() {
        let _ = write!(summary, "\n  {}: {}", index + 1, kind.description());
    }
    if spec.variadic {
        summary.push_str("\n  …: the last kind repeats");
    }
    summary
}

/// Replaces the token under the caret with an accepted completion.
pub(crate) fn replace_completion(source: &str, completion: &str) -> String {
    let (tokens, trailing_space) = command_tokens(source);
    let Some(last) = tokens.last() else {
        return format!("{source}{completion}");
    };
    if trailing_space {
        return format!("{source}{completion}");
    }
    // A leading colon belongs to the command syntax, not to the token.
    let start = if tokens.len() == 1 && source.starts_with(':') {
        1
    } else {
        last.start
    };
    let mut replaced = source.to_owned();
    replaced.replace_range(start..last.end, completion);
    replaced
}

pub(crate) fn command_hint(source: &str) -> &'static str {
    let fields: Vec<_> = source
        .trim()
        .trim_start_matches(':')
        .split_whitespace()
        .collect();
    match fields.first().copied() {
        None => empty_command_hint(),
        Some(name) => COMMANDS.iter().find(|spec| spec.name == name).map_or(
            "unknown command; use a geometry command or :move, :undo, :redo",
            |spec| spec.usage,
        ),
    }
}

/// All known command names, generated from [`COMMANDS`].
fn empty_command_hint() -> &'static str {
    static HINT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let mut hint = String::from("commands:");
        for spec in COMMANDS {
            hint.push_str(" :");
            hint.push_str(spec.name);
            hint.push_str(" |");
        }
        hint.truncate(hint.len() - 2);
        hint
    });
    &HINT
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
