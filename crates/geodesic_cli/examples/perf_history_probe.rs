//! Measures construction history overhead for independent point commands.

use geodesic_desktop_shared::geodesic_core::{Construction, GeoCommand, Label, ProjectivePoint};
use std::error::Error;
use std::hint::black_box;
use std::time::Instant;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("usage: perf_history_probe COUNT individual|batch|equality".into());
    }
    let count: u32 = args[1].parse()?;
    let commands = (0..count)
        .map(|index| {
            Ok(GeoCommand::AddPoint {
                label: Label::parse(format!("P{index}"))?,
                point: ProjectivePoint::real_affine(f64::from(index % 100), f64::from(index / 100)),
            })
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    let mut construction = Construction::new();
    if args[2] == "equality" {
        for command in commands {
            construction.apply(command)?;
        }
        let other = construction.clone();
        let start = Instant::now();
        let equal = black_box(&construction) == black_box(&other);
        assert!(equal);
        println!(
            r#"{{"mode":"equality","count":{},"elapsed_ns":{}}}"#,
            count,
            start.elapsed().as_nanos(),
        );
        return Ok(());
    }
    let start = Instant::now();
    match args[2].as_str() {
        "individual" => {
            for command in commands {
                construction.apply(command)?;
            }
        }
        "batch" => construction.apply_batch(commands)?,
        _ => return Err("expected individual or batch".into()),
    }
    println!(
        r#"{{"mode":"{}","count":{},"elapsed_ns":{},"undo_len":{}}}"#,
        args[2],
        count,
        start.elapsed().as_nanos(),
        construction.undo_len(),
    );
    black_box(construction);
    Ok(())
}
