mod common;

use common::{Session, TestResult};

#[test]
fn applies_triangle_center_through_json_rpc() -> TestResult {
    let mut session = Session::start()?;
    let project = "(geodesic 1 (point A 0 0) (point B 6 0) (point C 0 6))";
    let project = session.apply(
        1,
        project,
        &serde_json::json!({
            "op":"add_triangle_center",
            "label":"centroid",
            "first":"A",
            "second":"B",
            "third":"C",
            "weights":[1.0,2.0,3.0],
        }),
    )?;
    assert!(
        project.contains("(triangle_center centroid A B C 1 2 3)"),
        "{project}",
    );
    let response = session.request(&serde_json::json!({
        "jsonrpc":"2.0","id":2,"method":"eval","params":{"project":project}
    }))?;
    let objects = response["result"]["objects"].as_array().expect("objects");
    assert!(
        objects.iter().any(|object| object == "centroid"),
        "{response}",
    );
    session.finish();
    Ok(())
}
