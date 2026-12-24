//! Measures individual project operations without including CLI startup.

use geodesic_desktop_shared::{geodesic_core, geodesic_document, geodesic_io, geodesic_svg};
use std::error::Error;
use std::hint::black_box;
use std::time::Instant;

const MATH_FONT: &[u8] = include_bytes!("../../../assets/fonts/texgyredejavu-math.otf");

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        return Err("usage: perf_stages PROJECT STAGE REPETITIONS".into());
    }
    let source = std::fs::read_to_string(&args[1])?;
    let stage = args[2].as_str();
    let repetitions: usize = args[3].parse()?;
    let mut project = geodesic_io::load(&source)?;
    let snapshot = project.construction.evaluate()?;
    let svg = geodesic_svg::render_project(&project)?;
    let command = geodesic_core::GeoCommand::AddPoint {
        label: geodesic_core::Label::parse("benchmark_extra")?,
        point: geodesic_core::ProjectivePoint::real_affine(1.0, 1.0),
    };

    for iteration in 0..=repetitions {
        let start = Instant::now();
        measure(stage, &source, &mut project, &snapshot, &svg, &command)?;
        let elapsed = start.elapsed();
        if stage == "apply" {
            project.construction.undo()?;
        }
        println!(
            r#"{{"stage":"{stage}","iteration":{iteration},"warmup":{},"elapsed_ns":{}}}"#,
            iteration == 0,
            elapsed.as_nanos(),
        );
    }
    Ok(())
}

fn measure(
    stage: &str,
    source: &str,
    project: &mut geodesic_document::Project,
    snapshot: &geodesic_core::GeometrySnapshot,
    svg: &str,
    command: &geodesic_core::GeoCommand,
) -> Result<(), Box<dyn Error>> {
    match stage {
        "load" => {
            black_box(geodesic_io::load(black_box(source))?);
        }
        "evaluate" => {
            black_box(project.construction.evaluate()?);
        }
        "save" => {
            black_box(geodesic_io::save(project)?);
        }
        "draw-snapshot" => {
            black_box(geodesic_svg::render(snapshot));
        }
        "export-svg" => {
            black_box(geodesic_svg::render_project(project)?);
        }
        "raster-png" => {
            black_box(geodesic_svg::render_png_with_fonts(
                svg,
                0.02,
                &[MATH_FONT],
            )?);
        }
        "apply" => project.construction.apply(command.clone())?,
        _ => return Err(format!("unknown stage: {stage}").into()),
    }
    Ok(())
}
