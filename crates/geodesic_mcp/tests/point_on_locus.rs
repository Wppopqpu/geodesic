use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn applies_point_on_locus_commands_through_json_rpc() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_geodesic_mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("MCP server");
    let mut stdin = child.stdin.take().expect("MCP stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("MCP stdout"));
    let mut project = "(geodesic 1 (point point_a 0 0) (point point_b 2 0) (line_through my_line point_a point_b))".to_owned();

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

    project = request(
        1,
        serde_json::json!({"op":"add_point_on_locus","label":"on_line","locus":"my_line","parameter":0.5}),
        &project,
    );
    assert!(
        project.contains("(point_on_locus on_line my_line 0.5)"),
        "missing created point_on_locus: {project}"
    );

    project = request(
        2,
        serde_json::json!({"op":"move_point_on_locus","label":"on_line","parameter":0.75}),
        &project,
    );
    assert!(
        project.contains("(point_on_locus on_line my_line 0.75)"),
        "parameter not moved: {project}"
    );

    drop(stdin);
    let _ = child.wait();
}
