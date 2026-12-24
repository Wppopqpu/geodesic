use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = "(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2))";

const CIRCULAR_OPERATIONS: &[&[&str]] = &[
    &["add-circle-center-point", "circle", "O", "A"],
    &["add-circle-diameter", "circle_diameter", "O", "A"],
    &["add-circle-center-radius", "circle_radius", "O", "3"],
    &["add-circle-three-points", "circle_three", "O", "A", "B"],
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
