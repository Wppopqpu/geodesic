#![forbid(unsafe_code)]
use clap::{Parser, Subcommand};
use std::fs;
use std::process::ExitCode;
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
    /// Imports a read-only .ggb archive and prints native project data.
    Import { archive: String },
    /// Evaluates a project and prints a stable object summary.
    Eval {
        project: String,
        #[arg(long)]
        json: bool,
    },
    /// Applies one point-line construction command and prints the updated document.
    Apply {
        project: String,
        #[arg(long)]
        json: bool,
        #[command(subcommand)]
        operation: Operation,
    },
}

#[derive(Subcommand)]
enum Operation {
    AddPoint {
        label: String,
        x: f64,
        y: f64,
    },
    AddComplexPoint {
        label: String,
        x_re: f64,
        x_im: f64,
        y_re: f64,
        y_im: f64,
        z_re: f64,
        z_im: f64,
    },
    AddLineThrough {
        label: String,
        first: String,
        second: String,
    },
    MovePoint {
        label: String,
        x: f64,
        y: f64,
    },
    MoveLine {
        label: String,
        x: f64,
        y: f64,
    },
    AddIntersection {
        label: String,
        first: String,
        second: String,
        /// 1-based intersection branch; defaults to the first.
        branch: Option<u32>,
    },
    AddParallelThrough {
        label: String,
        point: String,
        line: String,
    },
    AddPerpendicularThrough {
        label: String,
        point: String,
        line: String,
    },
    AddSegment {
        label: String,
        start: String,
        end: String,
    },
    AddRay {
        label: String,
        origin: String,
        through: String,
    },
    AddVector {
        label: String,
        start: String,
        end: String,
    },
    AddCircleCenterPoint {
        label: String,
        center: String,
        point: String,
    },
    AddCircleCenterRadius {
        label: String,
        center: String,
        radius: f64,
    },
    AddCircleThreePoints {
        label: String,
        first: String,
        second: String,
        third: String,
    },
    AddCircularArc {
        label: String,
        center: String,
        start: String,
        end: String,
    },
    AddCircularSector {
        label: String,
        center: String,
        start: String,
        end: String,
    },
    AddSemicircle {
        label: String,
        start: String,
        end: String,
    },
    AddFilledPolygon {
        label: String,
        vertices: Vec<String>,
    },
    AddRegularPolygon {
        label: String,
        first: String,
        second: String,
        sides: u32,
    },
    AddPolygonArea {
        label: String,
        polygon: String,
    },
    TranslateFilledPolygon {
        label: String,
        dx: f64,
        dy: f64,
    },
    AddTranslatedPolygon {
        label: String,
        polygon: String,
        dx: f64,
        dy: f64,
    },
    AddReflectedLine {
        label: String,
        object: String,
        axis: String,
    },
    AddReflectedPoint {
        label: String,
        object: String,
        center: String,
    },
    AddTranslatedObject {
        label: String,
        object: String,
        from: String,
        to: String,
    },
    AddRotated {
        label: String,
        object: String,
        center: String,
        from: String,
        to: String,
    },
    AddDilated {
        label: String,
        object: String,
        center: String,
        from: String,
        to: String,
    },
    AddRotatedPairs {
        label: String,
        object: String,
        first: String,
        first_image: String,
        second: String,
        second_image: String,
    },
    AddMidpoint {
        label: String,
        first: String,
        second: String,
    },
    AddPerpendicularBisector {
        label: String,
        first: String,
        second: String,
    },
    AddAngleBisector {
        label: String,
        first: String,
        vertex: String,
        second: String,
    },
    AddLineAngleBisectors {
        first_label: String,
        second_label: String,
        first: String,
        second: String,
    },
    AddPointOnLocus {
        label: String,
        locus: String,
        parameter: f64,
    },
    MovePointOnLocus {
        label: String,
        parameter: f64,
    },
    Undo,
    Redo,
}
fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Validate { project } => fs::read_to_string(project)
            .map_err(|error| error.to_string())
            .and_then(|source| {
                geodesic_io::load(&source)
                    .map(|_| "valid".to_owned())
                    .map_err(|error| error.to_string())
            }),
        Command::RenderSvg { project, output } => fs::read_to_string(project)
            .map_err(|error| error.to_string())
            .and_then(|source| geodesic_io::load(&source).map_err(|error| error.to_string()))
            .and_then(|project| geodesic_svg::render_project(&project).map_err(|error| error.to_string()))
            .and_then(|svg| match output {
                Some(path) => fs::write(&path, svg)
                    .map(|()| format!("rendered {path}"))
                    .map_err(|error| error.to_string()),
                None => Ok(svg),
            }),
        Command::Import { archive } => fs::read(archive)
            .map_err(|error| error.to_string())
            .and_then(|bytes| geodesic_io::import_ggb(&bytes).map_err(|error| error.to_string()))
            .map(|(project, report)| serde_json::json!({
                "project": geodesic_io::save(&project),
                "report": {"converted": report.converted, "ignored_ggb_script": report.ignored_ggb_script, "placeholders": report.placeholders.iter().map(|placeholder| serde_json::json!({"label": placeholder.label, "source_type": placeholder.source_type, "definition_summary": placeholder.definition_summary, "dependencies": placeholder.dependencies})).collect::<Vec<_>>()}
            }).to_string()),
        Command::Eval { project, json } => fs::read_to_string(project)
            .map_err(|error| error.to_string())
            .and_then(|source| geodesic_io::load(&source).map_err(|error| error.to_string()))
            .and_then(|project| project.construction.evaluate().map_err(|error| error.to_string()))
            .map(|snapshot| {
                let labels: Vec<_> = snapshot.iter().map(|(label, _)| label.to_string()).collect();
                let measurements: std::collections::BTreeMap<_, _> = snapshot.iter().filter_map(|(label, object)| match object { geodesic_core::GeometricObject::Measurement(value) => Some((label.to_string(), *value)), _ => None }).collect();
                let undefined: Vec<_> = snapshot.undefined().map(|(label, error)| serde_json::json!({"label":label.to_string(), "error":error.to_string()})).collect();
                if json { serde_json::json!({"objects": labels, "measurements": measurements, "undefined": undefined}).to_string() } else { snapshot.iter().map(|(label, object)| match object { geodesic_core::GeometricObject::Measurement(value) => format!("{label} = {value}"), _ => label.to_string() }).chain(snapshot.undefined().map(|(label,error)| format!("{label} = undefined ({error})"))).collect::<Vec<_>>().join("\n") }
            }),
        Command::Apply { project, json, operation } => fs::read_to_string(project)
            .map_err(|error| error.to_string())
            .and_then(|source| geodesic_io::load(&source).map_err(|error| error.to_string()))
            .and_then(|mut project| {
                apply_operation(&mut project, operation)?;
                let source = geodesic_io::save(&project);
                Ok(if json { serde_json::json!({"project": source}).to_string() } else { source })
            }),
    };
    match result {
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

#[allow(
    clippy::too_many_lines,
    reason = "Clap operations map directly to the shared command boundary."
)]
fn apply_operation(
    project: &mut geodesic_document::Project,
    operation: Operation,
) -> Result<(), String> {
    match operation {
        Operation::AddPoint { label, x, y } => geodesic_document::apply_command(
            project,
            geodesic_core::GeoCommand::AddPoint {
                label: parse_label(&label)?,
                point: geodesic_core::ProjectivePoint::real_affine(x, y),
            },
        )
        .map_err(|error| error.to_string()),
        Operation::AddComplexPoint {
            label,
            x_re,
            x_im,
            y_re,
            y_im,
            z_re,
            z_im,
        } => geodesic_document::apply_command(
            project,
            geodesic_core::GeoCommand::AddPoint {
                label: parse_label(&label)?,
                point: geodesic_core::ProjectivePoint::new(
                    num_complex::Complex64::new(x_re, x_im),
                    num_complex::Complex64::new(y_re, y_im),
                    num_complex::Complex64::new(z_re, z_im),
                )
                .map_err(|error| error.to_string())?,
            },
        )
        .map_err(|error| error.to_string()),
        Operation::AddLineThrough {
            label,
            first,
            second,
        } => geodesic_document::apply_command(
            project,
            geodesic_core::GeoCommand::AddLineThrough {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
            },
        )
        .map_err(|error| error.to_string()),
        Operation::MovePoint { label, x, y } => geodesic_document::apply_command(
            project,
            geodesic_core::GeoCommand::MovePoint {
                label: parse_label(&label)?,
                point: geodesic_core::ProjectivePoint::real_affine(x, y),
            },
        )
        .map_err(|error| error.to_string()),
        Operation::MoveLine { label, x, y } => move_free_line(project, &label, x, y),
        Operation::AddIntersection {
            label,
            first,
            second,
            branch,
        } => geodesic_document::apply_command(
            project,
            geodesic_core::GeoCommand::AddIntersection {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
                branch: branch.unwrap_or(1),
            },
        )
        .map_err(|error| error.to_string()),
        Operation::AddParallelThrough { label, point, line } => geodesic_document::apply_command(
            project,
            geodesic_core::GeoCommand::AddParallelThrough {
                label: parse_label(&label)?,
                point: parse_label(&point)?,
                line: parse_label(&line)?,
            },
        )
        .map_err(|error| error.to_string()),
        Operation::AddPerpendicularThrough { label, point, line } => {
            geodesic_document::apply_command(
                project,
                geodesic_core::GeoCommand::AddPerpendicularThrough {
                    label: parse_label(&label)?,
                    point: parse_label(&point)?,
                    line: parse_label(&line)?,
                },
            )
            .map_err(|error| error.to_string())
        }
        Operation::AddSegment { label, start, end } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddSegment {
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
            geodesic_core::GeoCommand::AddRay {
                label: parse_label(&label)?,
                origin: parse_label(&origin)?,
                through: parse_label(&through)?,
            },
        ),
        Operation::AddVector { label, start, end } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddVector {
                label: parse_label(&label)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        Operation::AddCircleCenterPoint {
            label,
            center,
            point,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddCircleCenterPoint {
                label: parse_label(&label)?,
                center: parse_label(&center)?,
                point: parse_label(&point)?,
            },
        ),
        Operation::AddCircleCenterRadius {
            label,
            center,
            radius,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddCircleCenterRadius {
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
            geodesic_core::GeoCommand::AddCircleThreePoints {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
                third: parse_label(&third)?,
            },
        ),
        Operation::AddCircularArc {
            label,
            center,
            start,
            end,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddCircularArc {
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
            geodesic_core::GeoCommand::AddCircularSector {
                label: parse_label(&label)?,
                center: parse_label(&center)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        Operation::AddSemicircle { label, start, end } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddSemicircle {
                label: parse_label(&label)?,
                start: parse_label(&start)?,
                end: parse_label(&end)?,
            },
        ),
        Operation::AddFilledPolygon { label, vertices } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddFilledPolygon {
                label: parse_label(&label)?,
                vertices: vertices
                    .iter()
                    .map(|vertex| parse_label(vertex))
                    .collect::<Result<_, _>>()?,
            },
        ),
        Operation::AddPolygonArea { label, polygon } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddPolygonArea {
                label: parse_label(&label)?,
                polygon: parse_label(&polygon)?,
            },
        ),
        Operation::AddTranslatedPolygon {
            label,
            polygon,
            dx,
            dy,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddTranslatedPolygon {
                label: parse_label(&label)?,
                polygon: parse_label(&polygon)?,
                dx,
                dy,
            },
        ),
        Operation::AddReflectedLine {
            label,
            object,
            axis,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddTransformed {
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
            geodesic_core::GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::ReflectPoint {
                    center: parse_label(&center)?,
                },
            },
        ),
        Operation::AddTranslatedObject {
            label,
            object,
            from,
            to,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddTransformed {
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
            geodesic_core::GeoCommand::AddTransformed {
                label: parse_label(&label)?,
                object: parse_label(&object)?,
                transform: geodesic_core::TransformDefinition::Rotate {
                    center: parse_label(&center)?,
                    from: parse_label(&from)?,
                    to: parse_label(&to)?,
                },
            },
        ),
        Operation::AddDilated {
            label,
            object,
            center,
            from,
            to,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddTransformed {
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
            geodesic_core::GeoCommand::AddTransformed {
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
        Operation::TranslateFilledPolygon { label, dx, dy } => apply_relation(
            project,
            geodesic_core::GeoCommand::TranslateFilledPolygon {
                label: parse_label(&label)?,
                dx,
                dy,
            },
        ),
        Operation::AddRegularPolygon {
            label,
            first,
            second,
            sides,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddRegularPolygon {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
                sides,
            },
        ),
        Operation::AddMidpoint {
            label,
            first,
            second,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddMidpoint {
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
            geodesic_core::GeoCommand::AddPerpendicularBisector {
                label: parse_label(&label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
            },
        ),
        Operation::AddAngleBisector {
            label,
            first,
            vertex,
            second,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddAngleBisector {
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
            geodesic_core::GeoCommand::AddLineAngleBisectors {
                first_label: parse_label(&first_label)?,
                second_label: parse_label(&second_label)?,
                first: parse_label(&first)?,
                second: parse_label(&second)?,
            },
        ),
        Operation::AddPointOnLocus {
            label,
            locus,
            parameter,
        } => apply_relation(
            project,
            geodesic_core::GeoCommand::AddPointOnLocus {
                label: parse_label(&label)?,
                locus: parse_label(&locus)?,
                parameter: geodesic_core::LocusParameter::real(parameter),
            },
        ),
        Operation::MovePointOnLocus { label, parameter } => geodesic_document::apply_command(
            project,
            geodesic_core::GeoCommand::MovePointOnLocus {
                label: parse_label(&label)?,
                parameter: geodesic_core::LocusParameter::real(parameter),
            },
        )
        .map_err(|error| error.to_string()),
        Operation::Undo => project
            .construction
            .undo()
            .map_err(|error| error.to_string()),
        Operation::Redo => project
            .construction
            .redo()
            .map_err(|error| error.to_string()),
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
