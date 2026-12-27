use super::{apply_relation, parse_label};
use geodesic_desktop_shared::geodesic_core::{GeoCommand, PolarConicMode};
use geodesic_desktop_shared::geodesic_document;

pub(super) fn apply_tangent_at_point(
    project: &mut geodesic_document::Project,
    label: &str,
    point: &str,
    conic: &str,
) -> Result<(), String> {
    apply_relation(
        project,
        GeoCommand::AddTangentAtPoint {
            label: parse_label(label)?,
            point: parse_label(point)?,
            conic: parse_label(conic)?,
        },
    )
}

pub(super) fn apply_polar(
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

pub(super) fn apply_polar_conic(
    project: &mut geodesic_document::Project,
    label: &str,
    reference: &str,
    target: &str,
    mode: &str,
) -> Result<(), String> {
    let mode = PolarConicMode::parse(mode)
        .ok_or_else(|| "mode must be polar_lines or pole_locus".to_owned())?;
    apply_relation(
        project,
        GeoCommand::AddPolarConic {
            label: parse_label(label)?,
            reference: parse_label(reference)?,
            target: parse_label(target)?,
            mode,
        },
    )
}
