use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn applies_point_on_locus_commands_through_the_command_line() {
    let directory = std::env::temp_dir().join(format!("geodesic-cli-{}", std::process::id()));
    fs::create_dir_all(&directory).expect("test directory");
    let project = PathBuf::from(&directory).join("project.geo");
    fs::write(
        &project,
        "(geodesic 1 (point point_a 0 0) (point point_b 2 0) (line_through my_line point_a point_b))",
    )
    .expect("fixture project");

    let create = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
        .args(["apply"])
        .arg(&project)
        .args(["add-point-on-locus", "on_line", "my_line", "0.5"])
        .output()
        .expect("CLI invocation");
    assert!(
        create.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&create.stderr),
    );
    let updated = String::from_utf8(create.stdout).expect("utf8");
    assert!(
        updated.contains("(point_on_locus on_line my_line 0.5)"),
        "missing created point_on_locus: {updated}",
    );

    fs::write(&project, updated).expect("update fixture");
    let move_it = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"))
        .args(["apply"])
        .arg(&project)
        .args(["move-point-on-locus", "on_line", "0.75"])
        .output()
        .expect("CLI invocation");
    assert!(
        move_it.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&move_it.stderr),
    );
    let updated = String::from_utf8(move_it.stdout).expect("utf8");
    assert!(
        updated.contains("(point_on_locus on_line my_line 0.75)"),
        "parameter not moved: {updated}",
    );

    let _ = fs::remove_dir_all(&directory);
}
