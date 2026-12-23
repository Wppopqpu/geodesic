//! Line-delimited JSON-RPC adapter over the core document command surface.
#![forbid(unsafe_code)]
use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let request: serde_json::Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                println!(
                    "{}",
                    error_response(serde_json::Value::Null, -32700, error.to_string()),
                );
                continue;
            }
        };
        let id = request
            .get("id")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let response = request
            .get("method")
            .and_then(serde_json::Value::as_str)
            .map_or_else(
                || error_response(id.clone(), -32600, "missing method"),
                |method| dispatch(method, request.get("params"), id.clone()),
            );
        println!("{response}");
    }
}

fn dispatch(
    method: &str,
    params: Option<&serde_json::Value>,
    id: serde_json::Value,
) -> serde_json::Value {
    let source = params
        .and_then(|params| params.get("project"))
        .and_then(serde_json::Value::as_str);
    let Some(source) = source else {
        return error_response(id, -32602, "params.project must be a project string");
    };
    let mut project = match geodesic_io::load(source) {
        Ok(project) => project,
        Err(error) => return error_response(id, -32001, error.to_string()),
    };
    match method {
        "validate" => success_response(id, serde_json::json!({"valid": true})),
        "render_svg" => match geodesic_svg::render_project(&project) {
            Ok(svg) => success_response(id, serde_json::json!({"svg": svg})),
            Err(error) => error_response(id, -32002, error.to_string()),
        },
        "eval" => match project.construction.evaluate() {
            Ok(snapshot) => success_response(
                id,
                serde_json::json!({"objects": snapshot.iter().map(|(label, _)| label.to_string()).collect::<Vec<_>>(),
                    "measurements": snapshot.iter().filter_map(|(label, object)| match object { geodesic_core::GeometricObject::Measurement(value) => Some((label.to_string(), *value)), _ => None }).collect::<std::collections::BTreeMap<_, _>>(),
                    "undefined": snapshot.undefined().map(|(label,error)| serde_json::json!({"label":label.to_string(), "error":error.to_string()})).collect::<Vec<_>>() }),
            ),
            Err(error) => error_response(id, -32002, error.to_string()),
        },
        "apply" => match apply_request(params, &mut project) {
            Ok(()) => success_response(
                id,
                serde_json::json!({"project": geodesic_io::save(&project)}),
            ),
            Err(error) => error_response(id, -32602, error),
        },
        _ => error_response(id, -32601, "unknown method"),
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "JSON operations map directly to the shared command boundary."
)]
fn apply_request(
    params: Option<&serde_json::Value>,
    project: &mut geodesic_document::Project,
) -> Result<(), String> {
    let command = params
        .and_then(|params| params.get("command"))
        .and_then(serde_json::Value::as_object)
        .ok_or("params.command must be an object")?;
    let operation = command
        .get("op")
        .and_then(serde_json::Value::as_str)
        .ok_or("command.op must be a string")?;
    let command = match operation {
        "add_point" => geodesic_core::GeoCommand::AddPoint {
            label: json_label(command, "label")?,
            point: geodesic_core::ProjectivePoint::real_affine(
                json_number(command, "x")?,
                json_number(command, "y")?,
            ),
        },
        "add_complex_point" => geodesic_core::GeoCommand::AddPoint {
            label: json_label(command, "label")?,
            point: geodesic_core::ProjectivePoint::new(
                num_complex::Complex64::new(
                    json_number(command, "x_re")?,
                    json_number(command, "x_im")?,
                ),
                num_complex::Complex64::new(
                    json_number(command, "y_re")?,
                    json_number(command, "y_im")?,
                ),
                num_complex::Complex64::new(
                    json_number(command, "z_re")?,
                    json_number(command, "z_im")?,
                ),
            )
            .map_err(|error| error.to_string())?,
        },
        "add_line_through" => geodesic_core::GeoCommand::AddLineThrough {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        },
        "move_point" => geodesic_core::GeoCommand::MovePoint {
            label: json_label(command, "label")?,
            point: geodesic_core::ProjectivePoint::real_affine(
                json_number(command, "x")?,
                json_number(command, "y")?,
            ),
        },
        "move_line" => {
            let label = json_label(command, "label")?;
            let line = match project
                .construction
                .evaluate()
                .map_err(|error| error.to_string())?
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
                    return Err(format!("object `{label}` is not a line"));
                }
                None => return Err(format!("object label `{label}` does not exist")),
            };
            geodesic_core::GeoCommand::MoveLine {
                label,
                line: geodesic_core::parallel_through(
                    geodesic_core::ProjectivePoint::real_affine(
                        json_number(command, "x")?,
                        json_number(command, "y")?,
                    ),
                    line,
                )
                .map_err(|error| error.to_string())?,
            }
        }
        "add_intersection" => geodesic_core::GeoCommand::AddIntersection {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            branch: json_branch(command)?,
        },
        "add_intersections" => geodesic_core::GeoCommand::AddIntersections {
            labels: json_labels(command, "labels")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        },
        "add_parallel_through" => geodesic_core::GeoCommand::AddParallelThrough {
            label: json_label(command, "label")?,
            point: json_label(command, "point")?,
            line: json_label(command, "line")?,
        },
        "add_perpendicular_through" => geodesic_core::GeoCommand::AddPerpendicularThrough {
            label: json_label(command, "label")?,
            point: json_label(command, "point")?,
            line: json_label(command, "line")?,
        },
        "add_segment" => geodesic_core::GeoCommand::AddSegment {
            label: json_label(command, "label")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        },
        "add_ray" => geodesic_core::GeoCommand::AddRay {
            label: json_label(command, "label")?,
            origin: json_label(command, "origin")?,
            through: json_label(command, "through")?,
        },
        "add_vector" => geodesic_core::GeoCommand::AddVector {
            label: json_label(command, "label")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        },
        "add_circle_center_point" => geodesic_core::GeoCommand::AddCircleCenterPoint {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            point: json_label(command, "point")?,
        },
        "add_circle_center_radius" => geodesic_core::GeoCommand::AddCircleCenterRadius {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            radius: json_number(command, "radius")?,
        },
        "add_circle_three_points" => geodesic_core::GeoCommand::AddCircleThreePoints {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            third: json_label(command, "third")?,
        },
        "add_circular_arc" => geodesic_core::GeoCommand::AddCircularArc {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        },
        "add_circular_sector" => geodesic_core::GeoCommand::AddCircularSector {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        },
        "add_semicircle" => geodesic_core::GeoCommand::AddSemicircle {
            label: json_label(command, "label")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        },
        "add_filled_polygon" => geodesic_core::GeoCommand::AddFilledPolygon {
            label: json_label(command, "label")?,
            vertices: json_labels(command, "vertices")?,
        },
        "add_polygon_area" => geodesic_core::GeoCommand::AddPolygonArea {
            label: json_label(command, "label")?,
            polygon: json_label(command, "polygon")?,
        },
        "add_translated_polygon" => geodesic_core::GeoCommand::AddTranslatedPolygon {
            label: json_label(command, "label")?,
            polygon: json_label(command, "polygon")?,
            dx: json_number(command, "dx")?,
            dy: json_number(command, "dy")?,
        },
        "translate_filled_polygon" => geodesic_core::GeoCommand::TranslateFilledPolygon {
            label: json_label(command, "label")?,
            dx: json_number(command, "dx")?,
            dy: json_number(command, "dy")?,
        },
        "reflect_line" => geodesic_core::GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::ReflectLine {
                axis: json_label(command, "axis")?,
            },
        },
        "reflect_point" => geodesic_core::GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::ReflectPoint {
                center: json_label(command, "center")?,
            },
        },
        "translate_object" => geodesic_core::GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::Translate {
                from: json_label(command, "from")?,
                to: json_label(command, "to")?,
            },
        },
        "rotate_object" => geodesic_core::GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::Rotate {
                center: json_label(command, "center")?,
                from: json_label(command, "from")?,
                to: json_label(command, "to")?,
            },
        },
        "dilate_object" => geodesic_core::GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::Dilate {
                center: json_label(command, "center")?,
                from: json_label(command, "from")?,
                to: json_label(command, "to")?,
            },
        },
        "rotate_pairs" => geodesic_core::GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::RotatePairs {
                first: json_label(command, "first")?,
                first_image: json_label(command, "first_image")?,
                second: json_label(command, "second")?,
                second_image: json_label(command, "second_image")?,
            },
        },
        "add_regular_polygon" => geodesic_core::GeoCommand::AddRegularPolygon {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            sides: command
                .get("sides")
                .and_then(serde_json::Value::as_u64)
                .map(u32::try_from)
                .and_then(Result::ok)
                .ok_or_else(|| "command.sides must be an unsigned integer".to_owned())?,
        },
        "add_midpoint" => geodesic_core::GeoCommand::AddMidpoint {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        },
        "add_perpendicular_bisector" => geodesic_core::GeoCommand::AddPerpendicularBisector {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        },
        "add_angle_bisector" => geodesic_core::GeoCommand::AddAngleBisector {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            vertex: json_label(command, "vertex")?,
            second: json_label(command, "second")?,
        },
        "add_line_angle_bisectors" => geodesic_core::GeoCommand::AddLineAngleBisectors {
            first_label: json_label(command, "first_label")?,
            second_label: json_label(command, "second_label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        },
        "add_point_on_locus" => geodesic_core::GeoCommand::AddPointOnLocus {
            label: json_label(command, "label")?,
            locus: json_label(command, "locus")?,
            parameter: geodesic_core::LocusParameter::real(json_number(command, "parameter")?),
        },
        "move_point_on_locus" => geodesic_core::GeoCommand::MovePointOnLocus {
            label: json_label(command, "label")?,
            parameter: geodesic_core::LocusParameter::real(json_number(command, "parameter")?),
        },
        _ => return Err("unsupported command.op".to_owned()),
    };
    geodesic_document::apply_command(project, command).map_err(|error| error.to_string())
}

fn json_label(
    command: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<geodesic_core::Label, String> {
    let value = command
        .get(field)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("command.{field} must be a label string"))?;
    geodesic_core::Label::parse(value).map_err(|error| error.to_string())
}

fn json_number(
    command: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<f64, String> {
    command
        .get(field)
        .and_then(serde_json::Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("command.{field} must be a finite number"))
}

fn json_branch(command: &serde_json::Map<String, serde_json::Value>) -> Result<u32, String> {
    match command.get("branch") {
        None | Some(serde_json::Value::Null) => Ok(1),
        Some(value) => value
            .as_u64()
            .map(u32::try_from)
            .and_then(Result::ok)
            .ok_or_else(|| "command.branch must be an unsigned integer".to_owned()),
    }
}

fn json_labels(
    command: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<Vec<geodesic_core::Label>, String> {
    command
        .get(field)
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("command.{field} must be an array of labels"))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .ok_or_else(|| format!("command.{field} entries must be label strings"))
                .and_then(|value| {
                    geodesic_core::Label::parse(value).map_err(|error| error.to_string())
                })
        })
        .collect()
}

fn success_response(id: serde_json::Value, result: serde_json::Value) -> serde_json::Value {
    let mut response = serde_json::Map::new();
    response.insert("jsonrpc".into(), serde_json::Value::String("2.0".into()));
    response.insert("id".into(), id);
    response.insert("result".into(), result);
    serde_json::Value::Object(response)
}
fn error_response(
    id: serde_json::Value,
    code: i64,
    message: impl Into<String>,
) -> serde_json::Value {
    let mut error = serde_json::Map::new();
    error.insert("code".into(), serde_json::Value::Number(code.into()));
    error.insert("message".into(), serde_json::Value::String(message.into()));
    let mut response = serde_json::Map::new();
    response.insert("jsonrpc".into(), serde_json::Value::String("2.0".into()));
    response.insert("id".into(), id);
    response.insert("error".into(), serde_json::Value::Object(error));
    serde_json::Value::Object(response)
}
