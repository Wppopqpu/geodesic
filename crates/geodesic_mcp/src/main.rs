//! Line-delimited JSON-RPC adapter over the core document command surface.
#![forbid(unsafe_code)]
use geodesic_core::GeoCommand;
use geodesic_desktop_shared::{geodesic_core, geodesic_document, geodesic_io, geodesic_svg};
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
    let Some(source) = project_source(params) else {
        return error_response(id, -32602, "params.project must be a project string");
    };
    let mut project = match geodesic_io::load(source) {
        Ok(project) => project,
        Err(error) => return error_response(id, -32001, error.to_string()),
    };
    match method {
        "validate" => success_response(id, serde_json::json!({"valid": true})),
        "render_svg" => render_response(id, &project),
        "eval" => eval_response(id, &project),
        "apply" => apply_response(id, params, &mut project),
        _ => error_response(id, -32601, "unknown method"),
    }
}

fn project_source(params: Option<&serde_json::Value>) -> Option<&str> {
    params
        .and_then(|params| params.get("project"))
        .and_then(serde_json::Value::as_str)
}

fn render_response(
    id: serde_json::Value,
    project: &geodesic_document::Project,
) -> serde_json::Value {
    match geodesic_svg::render_project(project) {
        Ok(svg) => success_response(id, serde_json::json!({"svg": svg})),
        Err(error) => error_response(id, -32002, error.to_string()),
    }
}

fn eval_response(id: serde_json::Value, project: &geodesic_document::Project) -> serde_json::Value {
    match project.construction.evaluate() {
        Ok(snapshot) => success_response(id, eval_json(&snapshot)),
        Err(error) => error_response(id, -32002, error.to_string()),
    }
}

fn eval_json(snapshot: &geodesic_core::GeometrySnapshot) -> serde_json::Value {
    serde_json::json!({
        "objects": snapshot.iter().map(|(label, _)| label.to_string()).collect::<Vec<_>>(),
        "measurements": snapshot.iter().filter_map(|(label, object)| match object {
            geodesic_core::GeometricObject::Measurement(value) => Some((label.to_string(), *value)),
            _ => None,
        }).collect::<std::collections::BTreeMap<_, _>>(),
        "undefined": snapshot.undefined().map(|(label, error)| {
            serde_json::json!({"label": label.to_string(), "error": error.to_string()})
        }).collect::<Vec<_>>(),
    })
}

fn apply_response(
    id: serde_json::Value,
    params: Option<&serde_json::Value>,
    project: &mut geodesic_document::Project,
) -> serde_json::Value {
    match apply_request(params, project) {
        Ok(()) => match geodesic_io::save(project) {
            Ok(source) => success_response(id, serde_json::json!({"project": source})),
            Err(error) => error_response(id, -32002, error.to_string()),
        },
        Err(error) => error_response(id, -32602, error),
    }
}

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
    if operation == "move_line" {
        return move_line(command, project);
    }
    let command = operation_command(operation, command)?;
    geodesic_document::apply_command(project, command).map_err(|error| error.to_string())
}

/// Moves a free line to pass through a point.
fn move_line(
    command: &serde_json::Map<String, serde_json::Value>,
    project: &mut geodesic_document::Project,
) -> Result<(), String> {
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
    let line = geodesic_core::parallel_through(
        geodesic_core::ProjectivePoint::real_affine(
            json_number(command, "x")?,
            json_number(command, "y")?,
        ),
        line,
    )
    .map_err(|error| error.to_string())?;
    geodesic_document::apply_command(project, GeoCommand::MoveLine { label, line })
        .map_err(|error| error.to_string())
}

/// Builds the command named by one `apply` request.
fn operation_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_point" => Ok(GeoCommand::AddPoint {
            label: json_label(command, "label")?,
            point: geodesic_core::ProjectivePoint::real_affine(
                json_number(command, "x")?,
                json_number(command, "y")?,
            ),
        }),
        "move_point" => Ok(GeoCommand::MovePoint {
            label: json_label(command, "label")?,
            point: geodesic_core::ProjectivePoint::real_affine(
                json_number(command, "x")?,
                json_number(command, "y")?,
            ),
        }),
        "add_complex_point" => Ok(GeoCommand::AddPoint {
            label: json_label(command, "label")?,
            point: complex_point(command)?,
        }),
        "add_tangent_from_point" | "add_tangent" => Ok(GeoCommand::AddTangentFromPoint {
            label: json_label(command, "label")?,
            point: json_label(command, "point")?,
            conic: json_label(command, "conic")?,
            index: json_tangent_index(command)?,
        }),
        "add_common_tangent" => Ok(GeoCommand::AddCommonTangent {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            index: json_tangent_index(command)?,
        }),
        "add_pole_from_line" | "add_pole" => Ok(GeoCommand::AddPoleFromLine {
            label: json_label(command, "label")?,
            line: json_label(command, "line")?,
            conic: json_label(command, "conic")?,
        }),
        "add_polar_from_point" | "add_polar" => Ok(GeoCommand::AddPolarFromPoint {
            label: json_label(command, "label")?,
            point: json_label(command, "point")?,
            conic: json_label(command, "conic")?,
        }),
        "add_polar_conic" => polar_conic_command(command),
        "add_tangent_at_point" => tangent_at_point_command(command),
        "add_tangent_point" => Ok(GeoCommand::AddTangentPoint {
            label: json_label(command, "label")?,
            tangent: json_label(command, "tangent")?,
            conic: json_label(command, "conic")?,
        }),
        operation => line_command(operation, command),
    }
}

fn polar_conic_command(
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    let mode = command
        .get("mode")
        .and_then(serde_json::Value::as_str)
        .and_then(geodesic_core::PolarConicMode::parse)
        .ok_or_else(|| "mode must be polar_lines or pole_locus".to_owned())?;
    Ok(GeoCommand::AddPolarConic {
        label: json_label(command, "label")?,
        reference: json_label(command, "reference")?,
        target: json_label(command, "target")?,
        mode,
    })
}

fn tangent_at_point_command(
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    Ok(GeoCommand::AddTangentAtPoint {
        label: json_label(command, "label")?,
        point: json_label(command, "point")?,
        conic: json_label(command, "conic")?,
    })
}

fn complex_point(
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<geodesic_core::ProjectivePoint, String> {
    geodesic_core::ProjectivePoint::new(
        num_complex::Complex64::new(json_number(command, "x_re")?, json_number(command, "x_im")?),
        num_complex::Complex64::new(json_number(command, "y_re")?, json_number(command, "y_im")?),
        num_complex::Complex64::new(json_number(command, "z_re")?, json_number(command, "z_im")?),
    )
    .map_err(|error| error.to_string())
}

/// Builds a line through points or through another line.
fn line_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_line_through" => Ok(GeoCommand::AddLineThrough {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        }),
        "add_parallel_through" => Ok(GeoCommand::AddParallelThrough {
            label: json_label(command, "label")?,
            point: json_label(command, "point")?,
            line: json_label(command, "line")?,
        }),
        "add_perpendicular_through" => Ok(GeoCommand::AddPerpendicularThrough {
            label: json_label(command, "label")?,
            point: json_label(command, "point")?,
            line: json_label(command, "line")?,
        }),
        "add_perpendicular_foot" => Ok(GeoCommand::AddPerpendicularFoot {
            label: json_label(command, "label")?,
            point: json_label(command, "point")?,
            line: json_label(command, "line")?,
        }),
        operation => derived_command(operation, command),
    }
}

/// Builds an intersection or a point derived from other objects.
fn derived_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_intersection" => Ok(GeoCommand::AddIntersection {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            branch: json_branch(command)?,
        }),
        "add_intersections" => Ok(GeoCommand::AddIntersections {
            labels: json_labels(command, "labels")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        }),
        "add_midpoint" => Ok(GeoCommand::AddMidpoint {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        }),
        "add_triangle_center" => Ok(GeoCommand::AddTriangleCenter {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            third: json_label(command, "third")?,
            weights: json_weights(command)?,
        }),
        "add_etc_center" => etc_center_command(command),
        "add_perpendicular_bisector" => Ok(GeoCommand::AddPerpendicularBisector {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        }),
        operation => angle_command(operation, command),
    }
}

fn etc_center_command(
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    Ok(GeoCommand::AddEtcCenterExtraversion {
        label: json_label(command, "label")?,
        id: command
            .get("id")
            .and_then(serde_json::Value::as_u64)
            .map(u32::try_from)
            .and_then(Result::ok)
            .ok_or_else(|| "command.id must be an unsigned integer".to_owned())?,
        first: json_label(command, "first")?,
        second: json_label(command, "second")?,
        third: json_label(command, "third")?,
        mode: match command.get("extraversion") {
            None => geodesic_core::Extraversion::Central,
            Some(value) => value
                .as_str()
                .ok_or("command.extraversion must be a string")?
                .parse()
                .map_err(|error: &str| error.to_owned())?,
        },
    })
}

/// Builds an angle bisector.
fn angle_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_angle_bisector" => Ok(GeoCommand::AddAngleBisector {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            vertex: json_label(command, "vertex")?,
            second: json_label(command, "second")?,
        }),
        "add_line_angle_bisectors" => Ok(GeoCommand::AddLineAngleBisectors {
            first_label: json_label(command, "first_label")?,
            second_label: json_label(command, "second_label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        }),
        operation => bounded_command(operation, command),
    }
}

/// Builds a segment, ray, or vector.
fn bounded_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_segment" => Ok(GeoCommand::AddSegment {
            label: json_label(command, "label")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        }),
        "add_ray" => Ok(GeoCommand::AddRay {
            label: json_label(command, "label")?,
            origin: json_label(command, "origin")?,
            through: json_label(command, "through")?,
        }),
        "add_vector" => Ok(GeoCommand::AddVector {
            label: json_label(command, "label")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        }),
        operation => circle_command(operation, command),
    }
}

/// Builds a circle.
fn circle_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_circle_center_point" => Ok(GeoCommand::AddCircleCenterPoint {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            point: json_label(command, "point")?,
        }),
        "add_circle_diameter" => Ok(GeoCommand::AddCircleDiameter {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
        }),
        "add_circle_center_radius" => Ok(GeoCommand::AddCircleCenterRadius {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            radius: json_number(command, "radius")?,
        }),
        "add_circle_three_points" => Ok(GeoCommand::AddCircleThreePoints {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            third: json_label(command, "third")?,
        }),
        operation => arc_command(operation, command),
    }
}

/// Builds a circular arc, sector, or semicircle.
fn arc_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_circular_arc" => Ok(GeoCommand::AddCircularArc {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        }),
        "add_circular_sector" => Ok(GeoCommand::AddCircularSector {
            label: json_label(command, "label")?,
            center: json_label(command, "center")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        }),
        "add_semicircle" => Ok(GeoCommand::AddSemicircle {
            label: json_label(command, "label")?,
            start: json_label(command, "start")?,
            end: json_label(command, "end")?,
        }),
        operation => polygon_command(operation, command),
    }
}

/// Builds a polygon or a polygon measurement.
fn polygon_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_filled_polygon" => Ok(GeoCommand::AddFilledPolygon {
            label: json_label(command, "label")?,
            vertices: json_labels(command, "vertices")?,
        }),
        "add_polygon_area" => Ok(GeoCommand::AddPolygonArea {
            label: json_label(command, "label")?,
            polygon: json_label(command, "polygon")?,
        }),
        "add_translated_polygon" => Ok(GeoCommand::AddTranslatedPolygon {
            label: json_label(command, "label")?,
            polygon: json_label(command, "polygon")?,
            dx: json_number(command, "dx")?,
            dy: json_number(command, "dy")?,
        }),
        "translate_filled_polygon" => Ok(GeoCommand::TranslateFilledPolygon {
            label: json_label(command, "label")?,
            dx: json_number(command, "dx")?,
            dy: json_number(command, "dy")?,
        }),
        "add_regular_polygon" => Ok(GeoCommand::AddRegularPolygon {
            label: json_label(command, "label")?,
            first: json_label(command, "first")?,
            second: json_label(command, "second")?,
            sides: json_sides(command)?,
        }),
        operation => reflection_command(operation, command),
    }
}

fn json_sides(command: &serde_json::Map<String, serde_json::Value>) -> Result<u32, String> {
    command
        .get("sides")
        .and_then(serde_json::Value::as_u64)
        .map(u32::try_from)
        .and_then(Result::ok)
        .ok_or_else(|| "command.sides must be an unsigned integer".to_owned())
}

fn json_weights(command: &serde_json::Map<String, serde_json::Value>) -> Result<[f64; 3], String> {
    command
        .get("weights")
        .and_then(serde_json::Value::as_array)
        .and_then(|weights| match weights.as_slice() {
            [u, v, w] => Some([u.as_f64()?, v.as_f64()?, w.as_f64()?]),
            _ => None,
        })
        .ok_or_else(|| "command.weights must be three numbers".to_owned())
}

/// Builds a reflection of an existing object.
fn reflection_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "reflect_line" => Ok(GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::ReflectLine {
                axis: json_label(command, "axis")?,
            },
        }),
        "reflect_point" => Ok(GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::ReflectPoint {
                center: json_label(command, "center")?,
            },
        }),
        operation => translation_command(operation, command),
    }
}

/// Builds a translation or rotation of an existing object.
fn translation_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "translate_object" => Ok(GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::Translate {
                from: json_label(command, "from")?,
                to: json_label(command, "to")?,
            },
        }),
        "rotate_object" => Ok(GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::Rotate {
                center: json_label(command, "center")?,
                from: json_label(command, "from")?,
                to: json_label(command, "to")?,
            },
        }),
        operation => dilation_command(operation, command),
    }
}

/// Builds a dilation or a rotation defined by two point pairs.
fn dilation_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "dilate_object" => Ok(GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::Dilate {
                center: json_label(command, "center")?,
                from: json_label(command, "from")?,
                to: json_label(command, "to")?,
            },
        }),
        "rotate_pairs" => Ok(GeoCommand::AddTransformed {
            label: json_label(command, "label")?,
            object: json_label(command, "object")?,
            transform: geodesic_core::TransformDefinition::RotatePairs {
                first: json_label(command, "first")?,
                first_image: json_label(command, "first_image")?,
                second: json_label(command, "second")?,
                second_image: json_label(command, "second_image")?,
            },
        }),
        operation => locus_command(operation, command),
    }
}

/// Builds a point-on-locus construction or parameter change.
fn locus_command(
    operation: &str,
    command: &serde_json::Map<String, serde_json::Value>,
) -> Result<GeoCommand, String> {
    match operation {
        "add_point_on_locus" => Ok(GeoCommand::AddPointOnLocus {
            label: json_label(command, "label")?,
            locus: json_label(command, "locus")?,
            parameter: geodesic_core::LocusParameter::real(json_number(command, "parameter")?),
        }),
        "move_point_on_locus" => Ok(GeoCommand::MovePointOnLocus {
            label: json_label(command, "label")?,
            parameter: geodesic_core::LocusParameter::real(json_number(command, "parameter")?),
        }),
        _ => Err("unsupported command.op".to_owned()),
    }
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

fn json_tangent_index(command: &serde_json::Map<String, serde_json::Value>) -> Result<u32, String> {
    match command.get("index").or_else(|| command.get("branch")) {
        None | Some(serde_json::Value::Null) => Ok(1),
        Some(value) => value
            .as_u64()
            .map(u32::try_from)
            .and_then(Result::ok)
            .ok_or_else(|| "command.index must be an unsigned integer".to_owned()),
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
