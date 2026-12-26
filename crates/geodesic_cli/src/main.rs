#![forbid(unsafe_code)]
mod operation;
mod tangent_operation;
use clap::{Parser, Subcommand};
use geodesic_core::GeoCommand;
use geodesic_desktop_shared::{geodesic_core, geodesic_document, geodesic_io, geodesic_svg};
use operation::Operation;
use std::fs;
use std::process::ExitCode;
use tangent_operation::apply_tangent_at_point;

/// Project math face passed to the PNG rasterizer for any SVG text.
const MATH_FONT: &[u8] = include_bytes!("../../../assets/fonts/texgyredejavu-math.otf");

#[derive(Parser)]
#[command(name = "geodesic")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Validates a native project document.
    Validate { project: String },
    /// Renders a native project document to deterministic SVG on stdout or a file.
    RenderSvg {
        project: String,
        /// Writes SVG to this file instead of stdout.
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Renders a native project document to PNG on disk.
    RenderPng {
        project: String,
        /// Writes PNG to this file.
        #[arg(short, long)]
        output: String,
        /// Rasterization scale in pixels per SVG logical pixel.
        #[arg(long, default_value_t = 2.0)]
        scale: f32,
    },
    /// Imports a read-only .ggb archive and prints native project data.
    Import { archive: String },
    /// Evaluates a project and prints a stable object summary.
    Eval {
        project: String,
        #[arg(long)]
        json: bool,
    },
    /// Applies one construction command and prints the updated document.
    Apply {
        project: String,
        #[arg(long)]
        json: bool,
        #[command(subcommand)]
        operation: Operation,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("geodesic: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> Result<String, String> {
    match command {
        Command::Validate { project } => validate(&project),
        Command::RenderSvg { project, output } => render_svg(&project, output.as_deref()),
        Command::RenderPng {
            project,
            output,
            scale,
        } => render_png(&project, &output, scale),
        Command::Import { archive } => import(&archive),
        Command::Eval { project, json } => eval(&project, json),
        Command::Apply {
            project,
            json,
            operation,
        } => apply(&project, json, operation),
    }
}

fn validate(path: &str) -> Result<String, String> {
    let source = read_source(path)?;
    geodesic_io::load(&source)
        .map(|_| "valid".to_owned())
        .map_err(|error| error.to_string())
}

fn render_svg(path: &str, output: Option<&str>) -> Result<String, String> {
    let project = load_project(path)?;
    let svg = geodesic_svg::render_project(&project).map_err(|error| error.to_string())?;
    match output {
        Some(path) => fs::write(path, svg)
            .map(|()| format!("rendered {path}"))
            .map_err(|error| error.to_string()),
        None => Ok(svg),
    }
}

fn render_png(path: &str, output: &str, scale: f32) -> Result<String, String> {
    let project = load_project(path)?;
    let svg = geodesic_svg::render_project(&project).map_err(|error| error.to_string())?;
    let png = geodesic_svg::render_png_with_fonts(&svg, scale, &[MATH_FONT])
        .map_err(|error| error.to_string())?;
    fs::write(output, png)
        .map(|()| format!("rendered {output}"))
        .map_err(|error| error.to_string())
}

fn import(path: &str) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let (project, report) = geodesic_io::import_ggb(&bytes).map_err(|error| error.to_string())?;
    let document = serde_json::json!({
        "project": geodesic_io::save(&project).map_err(|error| error.to_string())?,
        "report": import_report(&report),
    });
    Ok(document.to_string())
}

fn import_report(report: &geodesic_document::CompatibilityReport) -> serde_json::Value {
    serde_json::json!({
        "converted": report.converted,
        "ignored_ggb_script": report.ignored_ggb_script,
        "placeholders": report.placeholders.iter().map(placeholder_json).collect::<Vec<_>>(),
    })
}

fn placeholder_json(
    placeholder: &geodesic_document::CompatibilityPlaceholder,
) -> serde_json::Value {
    serde_json::json!({
        "label": placeholder.label,
        "source_type": placeholder.source_type,
        "definition_summary": placeholder.definition_summary,
        "dependencies": placeholder.dependencies,
    })
}

fn eval(path: &str, json: bool) -> Result<String, String> {
    let project = load_project(path)?;
    let snapshot = project
        .construction
        .evaluate()
        .map_err(|error| error.to_string())?;
    Ok(if json {
        eval_json(&snapshot)
    } else {
        eval_text(&snapshot)
    })
}

fn eval_json(snapshot: &geodesic_core::GeometrySnapshot) -> String {
    let document = serde_json::json!({
        "objects": object_labels(snapshot),
        "measurements": measurements(snapshot),
        "undefined": undefined_objects(snapshot),
    });
    document.to_string()
}

fn object_labels(snapshot: &geodesic_core::GeometrySnapshot) -> Vec<String> {
    snapshot
        .iter()
        .map(|(label, _)| label.to_string())
        .collect()
}

fn measurements(
    snapshot: &geodesic_core::GeometrySnapshot,
) -> std::collections::BTreeMap<String, f64> {
    snapshot
        .iter()
        .filter_map(|(label, object)| match object {
            geodesic_core::GeometricObject::Measurement(value) => Some((label.to_string(), *value)),
            _ => None,
        })
        .collect()
}

fn undefined_objects(snapshot: &geodesic_core::GeometrySnapshot) -> Vec<serde_json::Value> {
    snapshot
        .undefined()
        .map(|(label, error)| {
            serde_json::json!({"label": label.to_string(), "error": error.to_string()})
        })
        .collect()
}

fn eval_text(snapshot: &geodesic_core::GeometrySnapshot) -> String {
    snapshot
        .iter()
        .map(|(label, object)| match object {
            geodesic_core::GeometricObject::Measurement(value) => format!("{label} = {value}"),
            _ => label.to_string(),
        })
        .chain(
            snapshot
                .undefined()
                .map(|(label, error)| format!("{label} = undefined ({error})")),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

fn apply(path: &str, json: bool, operation: Operation) -> Result<String, String> {
    let mut project = load_project(path)?;
    apply_operation(&mut project, operation)?;
    let source = geodesic_io::save(&project).map_err(|error| error.to_string())?;
    Ok(if json {
        serde_json::json!({"project": source}).to_string()
    } else {
        source
    })
}

fn load_project(path: &str) -> Result<geodesic_document::Project, String> {
    let source = read_source(path)?;
    geodesic_io::load(&source).map_err(|error| error.to_string())
}

fn read_source(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| error.to_string())
}

fn apply_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::MoveLine { label, x, y } => move_free_line(project, &label, x, y),
        Operation::Remove { label } => apply_relation(
            project,
            GeoCommand::Remove {
                label: parse_label(&label)?,
            },
        ),
        Operation::Undo => project
            .construction
            .undo()
            .map_err(|error| error.to_string()),
        Operation::Redo => project
            .construction
            .redo()
            .map_err(|error| error.to_string()),
        operation => apply_point_operation(project, operation),
    }
}

/// Applies a point construction or a point edit.
fn apply_point_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddPoint { label, x, y } => apply_relation(
            project,
            GeoCommand::AddPoint {
                label: parse_label(&label)?,
                point: geodesic_core::ProjectivePoint::real_affine(x, y),
            },
        ),
        Operation::MovePoint { label, x, y } => apply_relation(
            project,
            GeoCommand::MovePoint {
                label: parse_label(&label)?,
                point: geodesic_core::ProjectivePoint::real_affine(x, y),
            },
        ),
        Operation::AddComplexPoint {
            label,
            x_re,
            x_im,
            y_re,
            y_im,
            z_re,
            z_im,
        } => apply_relation(
            project,
            GeoCommand::AddPoint {
                label: parse_label(&label)?,
                point: complex_point(x_re, x_im, y_re, y_im, z_re, z_im)?,
            },
        ),
        operation => apply_line_operation(project, operation),
    }
}

fn complex_point(
    x_re: f64,
    x_im: f64,
    y_re: f64,
    y_im: f64,
    z_re: f64,
    z_im: f64,
) -> Result<geodesic_core::ProjectivePoint, String> {
    geodesic_core::ProjectivePoint::new(
        num_complex::Complex64::new(x_re, x_im),
        num_complex::Complex64::new(y_re, y_im),
        num_complex::Complex64::new(z_re, z_im),
    )
    .map_err(|error| error.to_string())
}

/// Applies a line construction through points or through another line.
fn apply_line_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddLineThrough {
            label,
            first,
            second,
        } => apply_relation(
            project,
            GeoCommand::AddLineThrough {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
            },
        ),
        Operation::AddParallelThrough { label, point, line } => apply_relation(
            project,
            GeoCommand::AddParallelThrough {
                label: parse_label(&label)?,
                point: parse_label(&point)?,
                line: parse_label(&line)?,
            },
        ),
        Operation::AddPerpendicularThrough { label, point, line } => apply_relation(
            project,
            GeoCommand::AddPerpendicularThrough {
                label: parse_label(&label)?,
                point: parse_label(&point)?,
                line: parse_label(&line)?,
            },
        ),
        Operation::AddPerpendicularFoot { label, point, line } => apply_relation(
            project,
            GeoCommand::AddPerpendicularFoot {
                label: parse_label(&label)?,
                point: parse_label(&point)?,
                line: parse_label(&line)?,
            },
        ),
        operation => apply_intersection_operation(project, operation),
    }
}

/// Applies an intersection or a point derived from other objects.
fn apply_intersection_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddIntersection {
            label,
            first,
            second,
            branch,
        } => apply_relation(
            project,
            GeoCommand::AddIntersection {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
                branch: branch.unwrap_or(1),
            },
        ),
        Operation::AddMidpoint {
            label,
            first,
            second,
        } => apply_relation(
            project,
            GeoCommand::AddMidpoint {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
            },
        ),
        Operation::AddPerpendicularBisector {
            label,
            first,
            second,
        } => apply_relation(
            project,
            GeoCommand::AddPerpendicularBisector {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
            },
        ),
        operation => apply_center_operation(project, operation),
    }
}

fn apply_center_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddTriangleCenter {
            label,
            first,
            second,
            third,
            u,
            v,
            w,
        } => add_triangle_center(project, &label, &first, &second, &third, [u, v, w]),
        Operation::AddEtcCenter {
            label,
            id,
            first,
            second,
            third,
            extraversion,
        } => add_etc_center(project, &label, id, &first, &second, &third, &extraversion),
        operation => apply_angle_operation(project, operation),
    }
}

fn add_etc_center(
    project: &mut geodesic_document::Project,
    label: &str,
    id: u32,
    first: &str,
    second: &str,
    third: &str,
    extraversion: &str,
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddEtcCenterExtraversion {
            label: parse_label(label)?,
            id,
            first: parse_label(first)?,
            second: parse_label(second)?,
            third: parse_label(third)?,
            mode: extraversion
                .parse()
                .map_err(|error: &str| error.to_owned())?,
        },
    )
}

/// Applies a barycentric triangle-center construction.
fn add_triangle_center(
    project: &mut geodesic_document::Project,
    label: &str,
    first: &str,
    second: &str,
    third: &str,
    weights: [f64; 3],
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddTriangleCenter {
            label: parse_label(label)?,
            first: parse_label(first)?,
            second: parse_label(second)?,
            third: parse_label(third)?,
            weights,
        },
    )
}

/// Applies an angle bisector construction.
fn apply_angle_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddAngleBisector {
            label,
            first,
            vertex,
            second,
        } => apply_relation(
            project,
            GeoCommand::AddAngleBisector {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                vertex: parse_label(&vertex)?,
                second: parse_label(&second)?,
            },
        ),
        Operation::AddLineAngleBisectors {
            first_label,
            second_label,
            first,
            second,
        } => apply_relation(
            project,
            GeoCommand::AddLineAngleBisectors {
                first_label: parse_label(&first_label)?,
                second_label: parse_label(&second_label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
            },
        ),
        operation => apply_bounded_operation(project, operation),
    }
}

/// Applies a segment, ray, or vector construction.
fn apply_bounded_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddSegment { label, start, end } => apply_relation(
            project,
            GeoCommand::AddSegment {
                label: parse_label(&label)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        Operation::AddRay {
            label,
            origin,
            through,
        } => apply_relation(
            project,
            GeoCommand::AddRay {
                label: parse_label(&label)?,
                origin: parse_label(&origin)?,
                through: parse_label(&through)?,
            },
        ),
        Operation::AddVector { label, start, end } => apply_relation(
            project,
            GeoCommand::AddVector {
                label: parse_label(&label)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        operation => apply_circle_operation(project, operation),
    }
}

/// Applies a circle construction.
fn apply_circle_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddCircleCenterPoint {
            label,
            center,
            point,
        } => add_circle(project, &label, &center, &point, false),
        Operation::AddCircleDiameter {
            label,
            first,
            second,
        } => add_circle(project, &label, &first, &second, true),
        Operation::AddCircleCenterRadius {
            label,
            center,
            radius,
        } => apply_relation(
            project,
            GeoCommand::AddCircleCenterRadius {
                label: parse_label(&label)?,
                center: parse_label(&center)?,
                radius,
            },
        ),
        Operation::AddCircleThreePoints {
            label,
            first,
            second,
            third,
        } => apply_relation(
            project,
            GeoCommand::AddCircleThreePoints {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
                third: parse_label(&third)?,
            },
        ),
        operation => apply_conic_operation(project, operation),
    }
}

fn apply_conic_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddTangentFromPoint {
            label,
            point,
            conic,
            index,
        } => apply_tangent(project, &label, &point, &conic, index),
        Operation::AddCommonTangent {
            label,
            first,
            second,
            index,
        } => apply_common_tangent(project, &label, &first, &second, index),
        Operation::AddPoleFromLine { label, line, conic } => {
            apply_pole(project, &label, &line, &conic)
        }
        Operation::AddPolarFromPoint {
            label,
            point,
            conic,
        } => apply_polar(project, &label, &point, &conic),
        Operation::AddTangentAtPoint {
            label,
            point,
            conic,
        } => apply_tangent_at_point(project, &label, &point, &conic),
        Operation::AddTangentPoint {
            label,
            tangent,
            conic,
        } => apply_tangent_point(project, &label, &tangent, &conic),
        operation => apply_arc_operation(project, operation),
    }
}

fn apply_tangent(
    project: &mut geodesic_document::Project,
    label: &str,
    point: &str,
    conic: &str,
    index: u32,
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddTangentFromPoint {
            label: parse_label(label)?,
            point: parse_label(point)?,
            conic: parse_label(conic)?,
            index,
        },
    )
}

fn apply_common_tangent(
    project: &mut geodesic_document::Project,
    label: &str,
    first: &str,
    second: &str,
    index: u32,
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddCommonTangent {
            label: parse_label(label)?,
            first: parse_label(first)?,
            second: parse_label(second)?,
            index,
        },
    )
}

fn apply_pole(
    project: &mut geodesic_document::Project,
    label: &str,
    line: &str,
    conic: &str,
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddPoleFromLine {
            label: parse_label(label)?,
            line: parse_label(line)?,
            conic: parse_label(conic)?,
        },
    )
}

fn apply_polar(
    project: &mut geodesic_document::Project,
    label: &str,
    point: &str,
    conic: &str,
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddPolarFromPoint {
            label: parse_label(label)?,
            point: parse_label(point)?,
            conic: parse_label(conic)?,
        },
    )
}

fn apply_tangent_point(
    project: &mut geodesic_document::Project,
    label: &str,
    tangent: &str,
    conic: &str,
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddTangentPoint {
            label: parse_label(label)?,
            tangent: parse_label(tangent)?,
            conic: parse_label(conic)?,
        },
    )
}

/// Adds a circle from two points, as center/through or as a diameter.
fn add_circle(
    project: &mut geodesic_document::Project,
    label: &str,
    first: &str,
    second: &str,
    diameter: bool,
) -> Result<(), String> {
    let label = parse_label(label)?;
    let first = parse_label(first)?;
    let second = parse_label(second)?;
    let command = if diameter {
        GeoCommand::AddCircleDiameter {
            label,
            first,
            second,
        }
    } else {
        GeoCommand::AddCircleCenterPoint {
            label,
            center: first,
            point: second,
        }
    };
    apply_relation(project, command)
}

/// Applies a circular arc, sector, or semicircle construction.
fn apply_arc_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddCircularArc {
            label,
            center,
            start,
            end,
        } => apply_relation(
            project,
            GeoCommand::AddCircularArc {
                label: parse_label(&label)?,
                center: parse_label(&center)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        Operation::AddCircularSector {
            label,
            center,
            start,
            end,
        } => apply_relation(
            project,
            GeoCommand::AddCircularSector {
                label: parse_label(&label)?,
                center: parse_label(&center)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        Operation::AddSemicircle { label, start, end } => apply_relation(
            project,
            GeoCommand::AddSemicircle {
                label: parse_label(&label)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        operation => apply_polygon_operation(project, operation),
    }
}

/// Applies a polygon construction or a polygon measurement.
fn apply_polygon_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddFilledPolygon { label, vertices } => apply_relation(
            project,
            GeoCommand::AddFilledPolygon {
                label: parse_label(&label)?,
                vertices: vertices
                    .iter()
                    .map(|vertex| parse_label(vertex))
                    .collect::<Result<_, _>>()?,
            },
        ),
        Operation::AddRegularPolygon {
            label,
            first,
            second,
            sides,
        } => apply_relation(
            project,
            GeoCommand::AddRegularPolygon {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
                sides,
            },
        ),
        Operation::AddPolygonArea { label, polygon } => apply_relation(
            project,
            GeoCommand::AddPolygonArea {
                label: parse_label(&label)?,
                polygon: parse_label(&polygon)?,
            },
        ),
        operation => apply_polygon_transform_operation(project, operation),
    }
}

/// Applies a translation of an existing polygon.
fn apply_polygon_transform_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::TranslateFilledPolygon { label, dx, dy } => apply_relation(
            project,
            GeoCommand::TranslateFilledPolygon {
                label: parse_label(&label)?,
                dx,
                dy,
            },
        ),
        Operation::AddTranslatedPolygon {
            label,
            polygon,
            dx,
            dy,
        } => apply_relation(
            project,
            GeoCommand::AddTranslatedPolygon {
                label: parse_label(&label)?,
                polygon: parse_label(&polygon)?,
                dx,
                dy,
            },
        ),
        operation => apply_reflection_operation(project, operation),
    }
}

/// Applies a reflection of an existing object.
fn apply_reflection_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddReflectedLine {
            label,
            object,
            axis,
        } => apply_relation(
            project,
            GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::ReflectLine {
                    axis: parse_label(&axis)?,
                },
            },
        ),
        Operation::AddReflectedPoint {
            label,
            object,
            center,
        } => apply_relation(
            project,
            GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::ReflectPoint {
                    center: parse_label(&center)?,
                },
            },
        ),
        operation => apply_translation_operation(project, operation),
    }
}

/// Applies a translation or rotation of an existing object.
fn apply_translation_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddTranslatedObject {
            label,
            object,
            from,
            to,
        } => apply_relation(
            project,
            GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::Translate {
                    from: parse_label(&from)?,
                    to: parse_label(&to)?,
                },
            },
        ),
        Operation::AddRotated {
            label,
            object,
            center,
            from,
            to,
        } => apply_relation(
            project,
            GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::Rotate {
                    center: parse_label(&center)?,
                    from: parse_label(&from)?,
                    to: parse_label(&to)?,
                },
            },
        ),
        operation => apply_dilation_operation(project, operation),
    }
}

/// Applies a dilation or a rotation defined by two point pairs.
fn apply_dilation_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddDilated {
            label,
            object,
            center,
            from,
            to,
        } => apply_relation(
            project,
            GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::Dilate {
                    center: parse_label(&center)?,
                    from: parse_label(&from)?,
                    to: parse_label(&to)?,
                },
            },
        ),
        Operation::AddRotatedPairs {
            label,
            object,
            first,
            first_image,
            second,
            second_image,
        } => apply_relation(
            project,
            GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::RotatePairs {
                    first: parse_label(&first)?,
                    first_image: parse_label(&first_image)?,
                    second: parse_label(&second)?,
                    second_image: parse_label(&second_image)?,
                },
            },
        ),
        operation => apply_locus_operation(project, operation),
    }
}

/// Applies a point-on-locus construction or parameter change.
fn apply_locus_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddPointOnLocus {
            label,
            locus,
            parameter,
        } => apply_relation(
            project,
            GeoCommand::AddPointOnLocus {
                label: parse_label(&label)?,
                locus: parse_label(&locus)?,
                parameter: geodesic_core::LocusParameter::real(parameter),
            },
        ),
        Operation::MovePointOnLocus { label, parameter } => apply_relation(
            project,
            GeoCommand::MovePointOnLocus {
                label: parse_label(&label)?,
                parameter: geodesic_core::LocusParameter::real(parameter),
            },
        ),
        _ => Err("unsupported operation".to_owned()),
    }
}

fn apply_relation(
    project: &mut geodesic_document::Project,
    command: geodesic_core::GeoCommand,
) -> Result<(), String> {
    geodesic_document::apply_command(project, command).map_err(|error| error.to_string())
}

fn move_free_line(
    project: &mut geodesic_document::Project,
    label: &str,
    x: f64,
    y: f64,
) -> Result<(), String> {
    let label = parse_label(label)?;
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
    let line =
        geodesic_core::parallel_through(geodesic_core::ProjectivePoint::real_affine(x, y), line)
            .map_err(|error| error.to_string())?;
    geodesic_document::apply_command(project, geodesic_core::GeoCommand::MoveLine { label, line })
        .map_err(|error| error.to_string())
}

fn parse_label(value: &str) -> Result<geodesic_core::Label, String> {
    geodesic_core::Label::parse(value).map_err(|error| error.to_string())
}
