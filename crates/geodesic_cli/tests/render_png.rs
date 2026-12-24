use std::fs;
use std::process::Command;

#[test]
fn render_png_defaults_to_double_scale_and_reports_errors() {
    let directory = std::env::temp_dir().join(format!("geodesic-cli-png-{}", std::process::id()));
    fs::create_dir(&directory).expect("fresh directory");
    let project = directory.join("project.lisp");
    let image = directory.join("image.png");
    fs::write(&project, "(geodesic 6 (point A 0 0) (point B 4 3))").expect("fixture");
    let run = |scale: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_geodesic_cli"));
        command
            .arg("render-png")
            .arg(&project)
            .arg("-o")
            .arg(&image);
        if let Some(scale) = scale {
            command.args(["--scale", scale]);
        }
        command.output().expect("CLI")
    };
    let result = run(None);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr),
    );
    let png = fs::read(&image).expect("PNG");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let edge = |offset| u32::from_be_bytes(png[offset..offset + 4].try_into().expect("edge"));
    assert_eq!((edge(16), edge(20)), (464, 364));
    let invalid = run(Some("0"));
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("scale"));
    assert_eq!(fs::read(&image).expect("unchanged PNG"), png);
    fs::remove_file(image).expect("remove PNG");
    fs::remove_file(project).expect("remove project");
    fs::remove_dir(directory).expect("remove directory");
}
