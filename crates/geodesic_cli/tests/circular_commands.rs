use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = "(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2))";

const CIRCULAR_OPERATIONS: &[&[&str]] = &[
    &["add-circle-center-point", "circle", "O", "A"],
    &["add-circle-diameter", "circle_diameter", "O", "A"],
    &["add-circle-center-radius", "circle_radius", "O", "3"],
    &["add-circle-three-points", "circle_three", "O", "A", "B"],
    &["add-tangent-from-point", "tangent", "A", "circle", "1"],
    &["add-pole-from-line", "pole", "tangent", "circle"],
    &["add-polar-from-point", "polar", "pole", "circle"],
    &["add-tangent-point", "contact", "tangent", "circle"],
    &[
        "add-common-tangent",
        "common_tangent",
        "circle",
        "circle_diameter",
        "1",
    ],
    &["add-circular-arc", "arc", "O", "A", "B"],
    &["add-circular-sector", "sector", "O", "A", "B"],
    &["add-semicircle", "semi", "A", "B"],
    &["add-filled-polygon", "poly", "O", "A", "B"],
    &["add-regular-polygon", "square", "O", "A", "4"],
    &["add-polygon-area", "area", "poly"],
    &["add-translated-polygon", "image", "poly", "2", "3"],
    &["translate-filled-polygon", "poly", "1", "2"],
    &[
        "add-triangle-center",
        "centroid",
        "O",
        "A",
        "B",
        "1",
        "2",
        "3",
    ],
    &["add-etc-center", "incenter", "1", "O", "A", "B"],
    &[
        "add-etc-center",
        "excenter",
        "1",
        "O",
        "A",
        "B",
        "--extraversion",
        "a",
    ],
];

const EXPECTED_OBJECTS: &[&str] = &[
    "circle_center_point circle O A",
    "circle_diameter circle_diameter O A",
    "circle_center_radius circle_radius O 3",
    "circle_three_points circle_three O A B",
    "tangent tangent A circle 1",
    "pole pole tangent circle",
    "polar polar pole circle",
    "tangent_point contact tangent circle",
    "common_tangent common_tangent circle circle_diameter 1",
    "circular_arc arc O A B",
    "circular_sector sector O A B",
    "semicircle semi A B",
    "filled_polygon poly O A B",
    "regular_polygon square O A 4",
    "polygon_area area poly",
    "translated_polygon image poly 2 3",
    "triangle_center centroid O A B 1 2 3",
    "etc_center incenter 1 O A B",
    "etc_center_extraversion excenter 1 O A B a",
];

#[test]
fn applies_circular_commands_through_the_command_line() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDirectory::create()?;
    let project = directory.path().join("project.geo");
    fs::write(&project, FIXTURE).expect("fixture project");

    for &operation in CIRCULAR_OPERATIONS {
        apply_operation(&project, operation)?;
    }

    let final_project = fs::read_to_string(&project).expect("final project");
    for expected in EXPECTED_OBJECTS {
        assert!(final_project.contains(expected), "missing `{expected}`");
    }
    assert_polygon_area(&project)?;
    assert!(final_project.contains("(point O 1 2)"));
    Ok(())
}

#[test]
fn moving_a_circle_through_the_cli_persists_intersection_identity()
-> Result<(), Box<dyn std::error::Error>> {
    use geodesic_desktop_shared::{
        geodesic_core::{GeometricObject, Label, Renderability},
        geodesic_io,
    };
    let directory = TestDirectory(
        std::env::temp_dir().join(format!("geodesic-cli-intersection-{}", std::process::id())),
    );
    fs::create_dir_all(directory.path())?;
    let path = directory.path().join("project.geo");
    let angle = 14.0_f64.to_radians();
    fs::write(
        &path,
        format!(
            "(geodesic 13 (point A 0 0) (point B {} {}) (circle_center_radius c A 2) (circle_center_radius d B 2) (intersection X c d 1))",
            2.0 * angle.cos(),
            2.0 * angle.sin(),
        ),
    )?;
    let side = |source: &str, angle: f64| {
        let project = geodesic_io::load(source).expect("project");
        let Some(GeometricObject::Point(point)) = project
            .construction
            .evaluate()
            .expect("snapshot")
            .object(&Label::parse("X").expect("label"))
        else {
            panic!("missing intersection");
        };
        let Renderability::Renderable(point) = point.renderability() else {
            panic!("intersection is not real");
        };
        2.0 * (angle.cos() * point.y - angle.sin() * point.x)
    };
    let before = side(&fs::read_to_string(&path)?, angle);
    let next_angle = 16.0_f64.to_radians();
    let x = (2.0 * next_angle.cos()).to_string();
    let y = (2.0 * next_angle.sin()).to_string();
    apply_operation(&path, &["move-point", "B", &x, &y])?;
    let saved = fs::read_to_string(&path)?;
    assert!(saved.contains("(intersection_state c d"));
    assert!(before * side(&saved, next_angle) > 0.0);
    Ok(())
}

#[test]
fn sparse_v14_opposite_anchors_keep_a_cli_line_defined() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDirectory(
        std::env::temp_dir().join(format!("geodesic-cli-sparse-{}", std::process::id())),
    );
    fs::create_dir_all(directory.path())?;
    let path = directory.path().join("sparse.geo");
    fs::write(
        &path,
        "(geodesic 14 (point O 0 0) (point P 2 0) (circle_center_radius c O 2) \
         (line l 0 1 0) (intersection X c l 2) (intersection Y l c 1) \
         (line_through verify Y P) \
         (intersection_state c l none (point 2 0 0 0 1 0)) \
         (intersection_state l c (point -2 0 0 0 1 0) none))",
    )?;
    for after_save in [false, true] {
        if after_save {
            apply_operation(&path, &["move-point", "P", "2", "0"])?;
        }
        let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
            .arg("eval")
            .arg(&path)
            .arg("--json")
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr),
        );
        let response: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert!(
            response["objects"]
                .as_array()
                .expect("objects")
                .iter()
                .any(|object| object == "verify"),
            "after_save={after_save}: {response}",
        );
        assert_eq!(
            response["undefined"].as_array().expect("undefined").len(),
            0,
            "{response}",
        );
    }
    Ok(())
}

fn apply_operation(project: &Path, operation: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
        .args(["apply"])
        .arg(project)
        .arg("--json")
        .args(operation)
        .output()
        .map_err(|error| format!("CLI invocation: {error}"))?;
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr),
    );
    let response: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("JSON response: {error}"))?;
    let updated = response["project"]
        .as_str()
        .ok_or("updated project missing from response")?
        .to_owned();
    fs::write(project, updated)
        .map_err(|error| format!("update project fixture `{}`: {error}", project.display()))?;
    Ok(())
}

fn assert_polygon_area(project: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
        .arg("eval")
        .arg(project)
        .arg("--json")
        .output()
        .map_err(|error| format!("eval invocation: {error}"))?;
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr),
    );
    let result: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|error| format!("eval JSON: {error}"))?;
    assert_eq!(result["measurements"]["area"], 2.0);
    Ok(())
}

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn create() -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("geodesic-cli-{}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
