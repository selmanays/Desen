//! MCP over stdin/stdout for one in-memory authoring session. The lifecycle,
//! the tool, the guidance and the work prompt are the shared agent
//! pipeline's (`desen_agent::mcp`); this transport frames lines and runs
//! each tool call in its session. It owns no files, network requests,
//! accounts or credentials.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use desen_agent::mcp::{Server, Step, VERSIONS};
use desen_core::authoring::{MAX_REQUEST_BYTES, Session};
use desen_core::base::json;

pub const USAGE: &str = "desen mcp";

/// What this host adds to the shared instructions and the tool's description.
const NOTE: &str = "Files are supplied by the client; this server never reads paths or saves files. \
    This process retains one document until stdin closes; it is independent of a running App editor. \
    Revision guards protect only edits routed through this same session.";

pub fn command(args: &[String]) -> ExitCode {
    if args == ["--help"] {
        println!(
            "usage: {USAGE}\nServe MCP {} (also {}) over stdin/stdout; retain one in-memory document.",
            VERSIONS[0], VERSIONS[1]
        );
        return ExitCode::SUCCESS;
    }
    if !args.is_empty() {
        eprintln!("desen mcp: unexpected arguments\nusage: {USAGE}");
        return ExitCode::from(2);
    }
    match run(io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("desen mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut server = Server::new(&[], NOTE);
    let mut session = Session::new();
    let mut bytes = Vec::new();
    // The framing budget includes the JSON-RPC envelope. The embedded core
    // request is also checked by Session's own byte-budget entry point.
    while crate::api::read_request(&mut input, &mut bytes, MAX_REQUEST_BYTES)? {
        let reply = match server.handle_bytes(&bytes) {
            Step::Silent => None,
            Step::Reply(reply) => Some(reply),
            Step::Call(call) => match json::parse(&session.handle_bytes(call.source.as_bytes())) {
                Ok(response) => server.finish(response),
                Err(_) => server.fail(-32603, "The authoring response is not valid JSON."),
            },
        };
        if let Some(reply) = reply {
            output.write_all(reply.to_text().as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}
