use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

#[test]
fn removes_dependents_and_document_metadata_through_the_cli()
-> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDirectory::create()?;
    let project = directory.path().join("project.geo");
    fs::write(
        &project,
        r##"(geodesic 6
            (point A 0 0)
            (point B 1 0)
            (line_through AB A B)
            (style AB "#123456" 7 2 1 circle solid)
            (caption AB "line")
            (mark AB A ignored)
            (hide AB))"##,
    )?;

    let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
        .args(["apply"])
        .arg(&project)
        .arg("--json")
        .args(["remove", "A"])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr),
    );
    let response: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let updated = response["project"]
        .as_str()
        .ok_or("updated project missing")?;
    assert!(!updated.contains(" A "), "{updated}");
    assert!(!updated.contains("AB"), "{updated}");
    assert!(!updated.contains("(style"), "{updated}");
    assert!(!updated.contains("(caption"), "{updated}");
    assert!(!updated.contains("(mark"), "{updated}");
    assert!(!updated.contains("(hide"), "{updated}");
    Ok(())
}

#[test]
fn remove_reports_unknown_reserved_and_arity_errors() -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDirectory::create()?;
    let project = directory.path().join("project.geo");
    fs::write(&project, "(geodesic 6 (point A 0 0))")?;

    for (arguments, expected) in [
        (
            vec!["remove", "missing"],
            "object label `missing` does not exist",
        ),
        (
            vec!["remove", "builtin::I"],
            "object label `builtin::I` is reserved for a built-in object",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
            .args(["apply"])
            .arg(&project)
            .args(arguments)
            .output()?;
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{}",
            String::from_utf8_lossy(&output.stderr),
        );
    }

    let output = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
        .args(["apply"])
        .arg(&project)
        .args(["remove", "A", "extra"])
        .output()?;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unexpected argument"));
    Ok(())
}

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn create() -> std::io::Result<Self> {
        let index = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "geodesic-cli-remove-{}-{index}",
            std::process::id(),
        ));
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
