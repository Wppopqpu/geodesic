mod common;

use common::{Session, TestResult};

const FIXTURE: &str = "(geodesic 1 (point O 0 0) (point A 2 0) (point B 0 2))";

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
];

#[test]
fn applies_circular_commands_through_json_rpc() -> TestResult {
    let mut session = Session::start()?;
    let mut project = FIXTURE.to_owned();
    for (id, command) in circular_commands() {
        project = session.apply(id, &project, &command)?;
    }
    for expected in EXPECTED_OBJECTS {
        assert!(project.contains(expected), "missing `{expected}`");
    }
    let response = session.request(&serde_json::json!({
        "jsonrpc":"2.0","id":10,"method":"eval","params":{"project":project}
    }))?;
    assert_eq!(response["result"]["measurements"]["area"], 2.0);
    session.finish();
    Ok(())
}

fn circular_commands() -> [(i64, serde_json::Value); 12] {
    [
        (
            1,
            serde_json::json!({"op":"add_circle_center_point","label":"circle","center":"O","point":"A"}),
        ),
        (
            13,
            serde_json::json!({"op":"add_circle_diameter","label":"circle_diameter","first":"O","second":"A"}),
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
    ]
}
