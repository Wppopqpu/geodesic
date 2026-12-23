use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
fn applies_circular_commands_through_the_command_line() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDirectory::create()?;
    let project = directory.path().join("project.geo");
    fs::write(
        &project,
        "(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2))",
    )
    .expect("fixture project");

    for operation in [
        vec!["add-circle-center-point", "circle", "O", "A"],
        vec!["add-circle-center-radius", "circle_radius", "O", "3"],
        vec!["add-circle-three-points", "circle_three", "O", "A", "B"],
        vec!["add-circular-arc", "arc", "O", "A", "B"],
        vec!["add-circular-sector", "sector", "O", "A", "B"],
        vec!["add-semicircle", "semi", "A", "B"],
        vec!["add-filled-polygon", "poly", "O", "A", "B"],
        vec!["add-regular-polygon", "square", "O", "A", "4"],
        vec!["add-polygon-area", "area", "poly"],
        vec!["add-translated-polygon", "image", "poly", "2", "3"],
        vec!["translate-filled-polygon", "poly", "1", "2"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
            .args(["apply"])
            .arg(&project)
            .arg("--json")
            .args(operation)
            .output()
            .expect("CLI invocation");
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr),
        );
        let response: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("JSON response");
        let updated = response["project"]
            .as_str()
            .expect("updated project")
            .to_owned();
        fs::write(&project, updated).expect("update project fixture");
    }

    let final_project = fs::read_to_string(&project).expect("final project");
    for expected in [
        "circle_center_point circle O A",
        "circle_center_radius circle_radius O 3",
        "circle_three_points circle_three O A B",
        "circular_arc arc O A B",
        "circular_sector sector O A B",
        "semicircle semi A B",
        "filled_polygon poly O A B",
        "regular_polygon square O A 4",
        "polygon_area area poly",
        "translated_polygon image poly 2 3",
    ] {
        assert!(final_project.contains(expected), "missing `{expected}`");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
        .arg("eval")
        .arg(&project)
        .arg("--json")
        .output()
        .expect("eval");
    assert!(output.status.success());
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(result["measurements"]["area"], 2.0);
    assert!(final_project.contains("(point O 1 2)"));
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
