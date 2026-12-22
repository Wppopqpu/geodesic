//! Native project document file operations for the desktop adapter.

use std::{
    fs,
    path::{Path, PathBuf},
};

use geodesic_document::Project;

pub(crate) const PROJECT_EXTENSION: &str = "geodesic.lisp";
pub(crate) const DEFAULT_PROJECT_FILE_NAME: &str = "untitled.geodesic.lisp";

pub(crate) fn native_project_path(path: &Path) -> PathBuf {
    let has_project_suffix = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(&format!(".{PROJECT_EXTENSION}")));
    if has_project_suffix {
        path.to_owned()
    } else {
        path.with_extension(PROJECT_EXTENSION)
    }
}

pub(crate) fn load_project(path: &Path) -> Result<(Project, String), String> {
    if path.extension().is_some_and(|extension| extension == "ggb") {
        return fs::read(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))
            .and_then(|bytes| {
                geodesic_io::import_ggb(&bytes)
                    .map(|(project, report)| {
                        let message = format!(
                            "imported {} object(s); {} compatibility placeholder(s)",
                            report.converted,
                            report.placeholders.len()
                        );
                        (project, message)
                    })
                    .map_err(|error| format!("could not import {}: {error}", path.display()))
            });
    }
    fs::read_to_string(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))
        .and_then(|source| {
            geodesic_io::load(&source)
                .map(|project| (project, format!("opened {}", path.display())))
                .map_err(|error| format!("could not open {}: {error}", path.display()))
        })
}

pub(crate) fn save_project(path: &Path, project: &Project) -> Result<(), String> {
    fs::write(path, geodesic_io::save(project))
        .map_err(|error| format!("could not save {}: {error}", path.display()))
}

pub(crate) fn export_svg(
    path: &Path,
    project: &Project,
    view: &geodesic_presentation::ViewSpec,
) -> Result<(), String> {
    geodesic_svg::render_project_for_export(project, view)
        .map_err(|error| format!("could not export SVG: {error}"))
        .and_then(|svg| {
            fs::write(path, svg)
                .map_err(|error| format!("could not write {}: {error}", path.display()))
        })
}

#[cfg(test)]
mod tests {
    use super::{PROJECT_EXTENSION, export_svg, load_project, native_project_path, save_project};
    use geodesic_document::Project;
    use std::{fs, path::PathBuf};

    #[test]
    fn native_projects_use_the_compound_lisp_extension() {
        assert_eq!(
            native_project_path(&PathBuf::from("diagram")),
            PathBuf::from("diagram.geodesic.lisp")
        );
        assert_eq!(
            native_project_path(&PathBuf::from("diagram.geodesic.lisp")),
            PathBuf::from("diagram.geodesic.lisp")
        );
        assert_eq!(
            native_project_path(&PathBuf::from("diagram.lisp")),
            PathBuf::from("diagram.geodesic.lisp")
        );
        assert_eq!(
            native_project_path(&PathBuf::from("diagram.txt")),
            PathBuf::from("diagram.geodesic.lisp")
        );
        assert_eq!(PROJECT_EXTENSION, "geodesic.lisp");
    }

    #[test]
    fn document_export_writes_dimensions() {
        let directory = PathBuf::from(format!(
            "/tmp/opencode/geodesic-dimensions-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("test directory");
        let svg_path = directory.join("diagram.svg");
        let project = Project::default();
        export_svg(
            &svg_path,
            &project,
            &geodesic_presentation::ViewSpec {
                half_width: 1.0,
                half_height: 1.0,
                world_per_pixel: 0.5,
                ..geodesic_presentation::ViewSpec::default()
            },
        )
        .expect("export");
        let svg = fs::read_to_string(&svg_path).expect("svg");
        assert!(svg.starts_with("<svg"), "{svg}");
        let root = svg.split('>').next().expect("root");
        let value = |name: &str| -> String {
            root.split(&format!("{name}=\""))
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_else(|| panic!("missing {name} in {root}"))
                .to_owned()
        };
        let width: f64 = value("width").parse().expect("width");
        let height: f64 = value("height").parse().expect("height");
        let view_box: Vec<f64> = value("viewBox")
            .split_whitespace()
            .map(|part| part.parse().expect("viewBox component"))
            .collect();
        let normal = geodesic_presentation::NORMAL_WORLD_PER_PIXEL;
        assert!((width - view_box[2] / normal).abs() < 1e-9, "{root}");
        assert!((height - view_box[3] / normal).abs() < 1e-9, "{root}");

        fs::remove_dir_all(directory).expect("clean test directory");
    }

    #[test]
    fn native_files_round_trip_and_export_svg() {
        let directory = PathBuf::from(format!(
            "/tmp/opencode/geodesic-document-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("test directory");
        let project_path = directory.join("diagram.geodesic.lisp");
        let svg_path = directory.join("diagram.svg");
        let project = Project::default();

        save_project(&project_path, &project).expect("save");
        let (loaded, _) = load_project(&project_path).expect("load");
        assert_eq!(loaded, project);
        export_svg(
            &svg_path,
            &project,
            &geodesic_presentation::ViewSpec::default(),
        )
        .expect("export");
        assert!(
            fs::read_to_string(&svg_path)
                .expect("svg")
                .starts_with("<svg")
        );

        fs::remove_dir_all(directory).expect("clean test directory");
    }
}
