//! Shared JSON-RPC session driver for the MCP integration tests.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// Result type shared by the session helpers and the integration tests.
pub(crate) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// A running `geodesic_mcp` server driven over line-delimited JSON-RPC.
pub(crate) struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Session {
    /// Starts the server with piped standard input and output.
    pub(crate) fn start() -> TestResult<Self> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_geodesic_mcp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take().ok_or("MCP stdin unavailable")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("MCP stdout unavailable")?);
        Ok(Self {
            child,
            stdin,
            stdout,
        })
    }

    /// Sends one request and returns its parsed response.
    pub(crate) fn request(&mut self, request: &serde_json::Value) -> TestResult<serde_json::Value> {
        writeln!(self.stdin, "{request}")?;
        self.stdin.flush()?;
        let mut line = String::new();
        self.stdout.read_line(&mut line)?;
        Ok(serde_json::from_str(&line)?)
    }

    /// Applies one command to `project` and returns the updated document.
    pub(crate) fn apply(
        &mut self,
        id: i64,
        project: &str,
        command: &serde_json::Value,
    ) -> TestResult<String> {
        let response = self.request(&serde_json::json!({
            "jsonrpc":"2.0","id":id,"method":"apply",
            "params":{"project":project,"command":command}
        }))?;
        let project = response["result"]["project"]
            .as_str()
            .ok_or_else(|| format!("unexpected response: {response}"))?;
        Ok(project.to_owned())
    }

    /// Closes standard input and waits for the server to exit.
    pub(crate) fn finish(mut self) {
        drop(self.stdin);
        let _ = self.child.wait();
    }
}
