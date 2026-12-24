//! Project document operations shared by the platform file backends.

use crate::geodesic_document::Project;

pub(crate) const PROJECT_EXTENSION: &str = "geodesic.lisp";
pub(crate) const DEFAULT_PROJECT_FILE_NAME: &str = "untitled.geodesic.lisp";

/// Whether a display name denotes a native project document.
pub(crate) fn is_project_name(name: &str) -> bool {
    name.ends_with(&format!(".{PROJECT_EXTENSION}"))
}

/// Whether a display name denotes a `GeoGebra` ZIP archive.
pub(crate) fn is_archive_name(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ggb"))
}

/// Whether the document is a `GeoGebra` ZIP archive.
///
/// The picker filters by name, but content is authoritative: a file renamed
/// without its `.ggb` extension is still an archive.
fn is_ggb(name: &str, bytes: &[u8]) -> bool {
    is_archive_name(name) || bytes.starts_with(b"PK\x03\x04")
}

/// Loads a project from a display name and its raw bytes.
///
/// Returns the project and a user-facing message; archives are imported and
/// native documents are parsed as UTF-8 S-expressions.
pub(crate) fn load_project(name: &str, bytes: &[u8]) -> Result<(Project, String), String> {
    if is_ggb(name, bytes) {
        return crate::geodesic_io::import_ggb(bytes)
            .map(|(project, report)| {
                let message = format!(
                    "imported {} object(s); {} compatibility placeholder(s)",
                    report.converted,
                    report.placeholders.len(),
                );
                (project, message)
            })
            .map_err(|error| format!("could not import {name}: {error}"));
    }
    let source =
        std::str::from_utf8(bytes).map_err(|error| format!("could not read {name}: {error}"))?;
    crate::geodesic_io::load(source)
        .map(|project| (project, format!("opened {name}")))
        .map_err(|error| format!("could not open {name}: {error}"))
}

/// Serializes the project as the bytes a save writes.
///
/// # Errors
///
/// Returns a user-facing message when the project's definitions cannot be
/// ordered, so no caller can write a truncated document by accident.
pub(crate) fn save_project(project: &Project) -> Result<Vec<u8>, String> {
    crate::geodesic_io::save(project)
        .map(String::into_bytes)
        .map_err(|error| error.to_string())
}

/// Renders the SVG export as the bytes an export writes.
pub(crate) fn export_svg(
    project: &Project,
    view: &crate::geodesic_presentation::ViewSpec,
) -> Result<Vec<u8>, String> {
    crate::geodesic_svg::render_project_for_export(project, view)
        .map(String::into_bytes)
        .map_err(|error| format!("could not export SVG: {error}"))
}

/// Rasterizes the same visible SVG view at the CLI's default scale.
pub(crate) fn export_png(
    project: &Project,
    view: &crate::geodesic_presentation::ViewSpec,
) -> Result<Vec<u8>, String> {
    let svg = crate::geodesic_svg::render_project_for_export(project, view)
        .map_err(|error| format!("could not export PNG: {error}"))?;
    crate::geodesic_svg::render_png_with_fonts(
        &svg,
        2.0,
        &[crate::geodesic_presentation::TEX_GYRE_DEJAVU_MATH],
    )
    .map_err(|error| format!("could not export PNG: {error}"))
}

/// Default project file name for a save dialog.
pub(crate) fn project_file_name(document_name: Option<&str>) -> String {
    document_name
        .filter(|name| is_project_name(name))
        .map_or_else(|| DEFAULT_PROJECT_FILE_NAME.to_owned(), str::to_owned)
}

/// Default SVG file name derived from the project document name.
pub(crate) fn svg_file_name(document_name: Option<&str>) -> String {
    let suffix = format!(".{PROJECT_EXTENSION}");
    match document_name.and_then(|name| name.strip_suffix(&suffix)) {
        Some(stem) => format!("{stem}.svg"),
        None => "untitled.svg".to_owned(),
    }
}

/// Default PNG file name derived from the project document name.
pub(crate) fn png_file_name(document_name: Option<&str>) -> String {
    let suffix = format!(".{PROJECT_EXTENSION}");
    match document_name.and_then(|name| name.strip_suffix(&suffix)) {
        Some(stem) => format!("{stem}.png"),
        None => "untitled.png".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        export_svg, is_archive_name, is_project_name, load_project, project_file_name,
        save_project, svg_file_name,
    };
    use crate::geodesic_document::Project;

    #[test]
    fn document_names_select_matching_default_file_names() {
        assert!(is_project_name("diagram.geodesic.lisp"));
        assert!(!is_project_name("diagram.ggb"));
        assert!(is_archive_name("archive.ggb"));
        assert!(is_archive_name("ARCHIVE.GGB"));
        assert!(!is_archive_name("diagram.geodesic.lisp"));
        assert_eq!(
            project_file_name(Some("diagram.geodesic.lisp")),
            "diagram.geodesic.lisp",
        );
        assert_eq!(
            project_file_name(Some("archive.ggb")),
            super::DEFAULT_PROJECT_FILE_NAME,
        );
        assert_eq!(project_file_name(None), super::DEFAULT_PROJECT_FILE_NAME);
        assert_eq!(svg_file_name(Some("diagram.geodesic.lisp")), "diagram.svg");
        assert_eq!(svg_file_name(Some("archive.ggb")), "untitled.svg");
        assert_eq!(svg_file_name(None), "untitled.svg");
    }

    #[test]
    fn documents_round_trip_through_bytes() {
        let mut project = Project::default();
        project.canvas.grid = !project.canvas.grid;
        let bytes = save_project(&project).expect("project serializes");
        let (loaded, message) = load_project("diagram.geodesic.lisp", &bytes).expect("load");
        assert_eq!(loaded, project);
        assert_eq!(message, "opened diagram.geodesic.lisp");
    }

    #[test]
    fn archives_are_recognized_by_name_or_content() {
        let by_name = load_project("archive.ggb", b"not a zip").expect_err("invalid archive");
        assert!(
            by_name.contains("could not import archive.ggb"),
            "{by_name}",
        );
        let by_content = load_project("archive.bin", b"PK\x03\x04not a zip")
            .expect_err("invalid archive content");
        assert!(
            by_content.contains("could not import archive.bin"),
            "{by_content}",
        );
    }

    #[test]
    fn invalid_utf8_reports_the_document_name() {
        let error = load_project("broken.geodesic.lisp", &[0xff, 0xfe]).expect_err("invalid utf8");
        assert!(
            error.contains("could not read broken.geodesic.lisp"),
            "{error}",
        );
    }

    #[test]
    fn exported_svg_uses_the_view_spec() {
        let svg = export_svg(
            &Project::default(),
            &crate::geodesic_presentation::ViewSpec {
                half_width: 1.0,
                half_height: 1.0,
                world_per_pixel: 0.5,
                ..crate::geodesic_presentation::ViewSpec::default()
            },
        )
        .expect("export");
        let svg = String::from_utf8(svg).expect("utf8");
        assert!(svg.starts_with("<svg"), "{svg}");
        let root = svg.split('>').next().expect("root");
        let value = |name: &str| -> String {
            root.split(&format!(r#"{name}=""#))
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_else(|| panic!("missing {name} in {root}"))
                .to_owned()
        };
        let width: f64 = value("width").parse().expect("width");
        let height: f64 = value("height").parse().expect("height");
        let view_box: Vec<f64> = value("viewBox")
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .expect("viewBox component");
        let normal = crate::geodesic_presentation::NORMAL_WORLD_PER_PIXEL;
        assert!((width - view_box[2] / normal).abs() < 1e-9, "{root}");
        assert!((height - view_box[3] / normal).abs() < 1e-9, "{root}");
    }

    #[test]
    fn empty_export_preserves_base_center_but_not_zoom() {
        let project = Project::default();
        let base = crate::geodesic_presentation::ViewSpec {
            center_x: 7.0,
            center_y: -3.0,
            half_width: 1.0,
            half_height: 2.0,
            world_per_pixel: 0.5,
            ..Default::default()
        };
        let zoomed = crate::geodesic_presentation::ViewSpec {
            half_width: 4.0,
            half_height: 6.0,
            world_per_pixel: 0.1,
            ..base.clone()
        };
        assert_eq!(export_svg(&project, &base), export_svg(&project, &zoomed));
        let centered = crate::geodesic_presentation::ViewSpec {
            center_x: 0.0,
            ..base.clone()
        };
        assert_ne!(export_svg(&project, &base), export_svg(&project, &centered));
        assert_eq!(
            super::export_png(&project, &base),
            super::export_png(&project, &zoomed),
        );
    }
}
