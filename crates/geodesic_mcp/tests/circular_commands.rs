use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn applies_circular_commands_through_json_rpc() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_geodesic_mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("MCP server");
    let mut stdin = child.stdin.take().expect("MCP stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("MCP stdout"));
    let mut project = "(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2))".to_owned();
    for (id, command) in [
        (
            1,
            serde_json::json!({"op":"add_circle_center_point","label":"circle","center":"O","point":"A"}),
        ),
        (
            2,
            serde_json::json!({"op":"add_circle_center_radius","label":"circle_radius","center":"O","radius":3.0}),
        ),
        (
            3,
            serde_json::json!({"op":"add_circle_three_points","label":"circle_three","first":"O","second":"A","third":"B"}),
        ),
        (
            4,
            serde_json::json!({"op":"add_circular_arc","label":"arc","center":"O","start":"A","end":"B"}),
        ),
        (
            5,
            serde_json::json!({"op":"add_circular_sector","label":"sector","center":"O","start":"A","end":"B"}),
        ),
        (
            6,
            serde_json::json!({"op":"add_semicircle","label":"semi","start":"A","end":"B"}),
        ),
        (
            7,
            serde_json::json!({"op":"add_filled_polygon","label":"poly","vertices":["O","A","B"]}),
        ),
        (
            8,
            serde_json::json!({"op":"add_regular_polygon","label":"square","first":"O","second":"A","sides":4}),
        ),
        (
            9,
            serde_json::json!({"op":"add_polygon_area","label":"area","polygon":"poly"}),
        ),
        (
            11,
            serde_json::json!({"op":"translate_filled_polygon","label":"poly","dx":1.0,"dy":2.0}),
        ),
        (
            12,
            serde_json::json!({"op":"add_translated_polygon","label":"image","polygon":"poly","dx":2.0,"dy":3.0}),
        ),
    ] {
        let request = serde_json::json!({
            "jsonrpc":"2.0",
            "id":id,
            "method":"apply",
            "params":{"project":project,"command":command}
        });
        writeln!(stdin, "{request}").expect("request");
        stdin.flush().expect("flush");
        let mut line = String::new();
        stdout.read_line(&mut line).expect("response");
        let response: serde_json::Value = serde_json::from_str(&line).expect("JSON response");
        project = response["result"]["project"]
            .as_str()
            .unwrap_or_else(|| panic!("unexpected response: {response}"))
            .to_owned();
    }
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
        assert!(project.contains(expected), "missing `{expected}`");
    }
    writeln!(
        stdin,
        "{}",
        serde_json::json!({"jsonrpc":"2.0","id":10,"method":"eval","params":{"project":project}})
    )
    .expect("eval");
    stdin.flush().expect("flush");
    let mut line = String::new();
    stdout.read_line(&mut line).expect("response");
    let response: serde_json::Value = serde_json::from_str(&line).expect("json");
    assert_eq!(response["result"]["measurements"]["area"], 2.0);
    drop(stdin);
    let _ = child.wait();
}
