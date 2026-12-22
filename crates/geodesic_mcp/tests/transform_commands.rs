use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn applies_transform_commands_through_json_rpc() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_geodesic_mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("MCP server");
    let mut stdin = child.stdin.take().expect("MCP stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("MCP stdout"));
    let mut project = "(geodesic 1 (point O 0 0) (point A 1 0) (point B 0 1) (point P 1 1) (line_through axis O A))".to_owned();

    let mut request = |id: i64, command: serde_json::Value, project: &str| {
        let request = serde_json::json!({
            "jsonrpc":"2.0","id":id,"method":"apply",
            "params":{"project":project,"command":command}
        });
        writeln!(stdin, "{request}").expect("request");
        stdin.flush().expect("flush");
        let mut line = String::new();
        stdout.read_line(&mut line).expect("response");
        let response: serde_json::Value = serde_json::from_str(&line).expect("JSON response");
        response["result"]["project"]
            .as_str()
            .unwrap_or_else(|| panic!("unexpected response: {response}"))
            .to_owned()
    };

    for (id, command, expected) in [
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
    ] {
        project = request(id, command, &project);
        assert!(project.contains(expected), "missing {expected}: {project}");
    }

    drop(stdin);
    let _ = child.wait();
}
