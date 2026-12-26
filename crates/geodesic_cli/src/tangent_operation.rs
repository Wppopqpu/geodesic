use super::{apply_relation, parse_label};
use geodesic_desktop_shared::geodesic_core::GeoCommand;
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
