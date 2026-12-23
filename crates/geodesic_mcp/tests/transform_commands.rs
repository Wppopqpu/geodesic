mod common;

use common::{Session, TestResult};

#[test]
fn applies_transform_commands_through_json_rpc() -> TestResult {
    let mut session = Session::start()?;
    let mut project = "(geodesic 1 (point O 0 0) (point A 1 0) (point B 0 1) (point P 1 1) (line_through axis O A))".to_owned();
    for (id, command, expected) in transform_commands() {
        project = session.apply(id, &project, &command)?;
        assert!(project.contains(expected), "missing {expected}: {project}");
    }
    session.finish();
    Ok(())
}

fn transform_commands() -> [(i64, serde_json::Value, &'static str); 6] {
    [
        (
            1,
            serde_json::json!({"op":"reflect_line","label":"r1","object":"P","axis":"axis"}),
            "(transformed r1 P (reflect_line axis))",
        ),
        (
            2,
            serde_json::json!({"op":"reflect_point","label":"r2","object":"P","center":"O"}),
            "(transformed r2 P (reflect_point O))",
        ),
        (
            3,
            serde_json::json!({"op":"translate_object","label":"r3","object":"P","from":"O","to":"A"}),
            "(transformed r3 P (translate O A))",
        ),
        (
            4,
            serde_json::json!({"op":"rotate_object","label":"r4","object":"P","center":"O","from":"A","to":"B"}),
            "(transformed r4 P (rotate O A B))",
        ),
        (
            6,
            serde_json::json!({"op":"dilate_object","label":"r6","object":"P","center":"O","from":"A","to":"B"}),
            "(transformed r6 P (dilate O A B))",
        ),
        (
            7,
            serde_json::json!({"op":"rotate_pairs","label":"r7","object":"P","first":"A","first_image":"B","second":"O","second_image":"A"}),
            "(transformed r7 P (rotate_pairs A B O A))",
        ),
    ]
}
