use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
fn applies_transform_commands_through_the_command_line() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDirectory::create()?;
    let project = directory.path().join("project.geo");
    fs::write(
        &project,
        "(geodesic 1 (point O 0 0) (point A 1 0) (point B 0 1) (point P 1 1) (line_through axis O A))",
    )
    .expect("fixture project");

    for operation in [
        vec!["add-reflected-line", "r1", "P", "axis"],
        vec!["add-reflected-point", "r2", "P", "O"],
        vec!["add-translated-object", "r3", "P", "O", "A"],
        vec!["add-rotated", "r4", "P", "O", "A", "B"],
        vec!["add-dilated", "r6", "P", "O", "A", "B"],
        vec!["add-rotated-pairs", "r7", "P", "A", "B", "O", "A"],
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
        "(transformed r1 P (reflect_line axis))",
        "(transformed r2 P (reflect_point O))",
        "(transformed r3 P (translate O A))",
        "(transformed r4 P (rotate O A B))",
        "(transformed r6 P (dilate O A B))",
        "(transformed r7 P (rotate_pairs A B O A))",
    ] {
        assert!(final_project.contains(expected), "missing `{expected}`");
    }
    Ok(())
}

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn create() -> std::io::Result<Self> {
        let path =
            std::env::temp_dir().join(format!("geodesic-cli-transform-{}", std::process::id()));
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
