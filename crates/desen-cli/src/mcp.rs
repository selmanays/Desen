//! MCP over stdin/stdout for one authoring session. The lifecycle, the
//! tool, the guidance and the work prompt are the shared agent pipeline's
//! (`desen_agent::mcp`); this transport frames lines and runs each tool
//! call in its session. Without `--package` the client supplies the files
//! and the process owns no files; with it, the IDE host (`host.rs`) has
//! opened its folder with the work scope before the first message, the
//! prompt is bound to that scope and the host adds its save tool. It owns
//! no network requests, accounts or credentials.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use desen_agent::context;
use desen_agent::mcp::{Server, Step, VERSIONS};
use desen_core::authoring::{MAX_REQUEST_BYTES, Methods, Session, WorkScope};
use desen_core::base::json;

use crate::host;

pub const USAGE: &str = "desen mcp [--package <dir> --mode new|existing|selection [--root <identity>]...]";

/// What this host adds to the shared instructions and the tool's description.
const NOTE: &str = "Files are supplied by the client; this server never reads paths or saves files. \
    This process retains one document until stdin closes; it is independent of a running App editor. \
    Revision guards protect only edits routed through this same session.";

/// The note of the host that opened its package folder with `scope`.
fn package_note(scope: &WorkScope) -> String {
    format!(
        "This host read the package folder given with --package before this conversation and opened it with the work scope {}; the session enforces it, and the tool offers no open. \
        Edits stay in this process until desen_save writes the change set, up to its last checkpoint, back into that folder: only while the folder holds what this host read or last saved, and never pending transactions. \
        Call desen_save with the change set's sequence when the work is finished. \
        Revision guards protect only edits routed through this same session.",
        context::scope_json(scope).to_text()
    )
}

pub fn command(args: &[String]) -> ExitCode {
    if args == ["--help"] {
        println!(
            "usage: {USAGE}\nServe MCP {} (also {}) over stdin/stdout; retain one in-memory document.\n{} Its save is the tool {}.",
            VERSIONS[0],
            VERSIONS[1],
            host::HELP,
            host::SAVE
        );
        return ExitCode::SUCCESS;
    }
    let options = match host::parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("desen mcp: {message}\nusage: {USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut session = Session::new();
    let package = match options.map(|options| host::Package::open(&options, &mut session)).transpose() {
        Ok(package) => package,
        Err(refusal) => {
            eprintln!("desen mcp: {}", refusal.message);
            return ExitCode::from(refusal.exit);
        }
    };
    let server = match &package {
        None => Ok(Server::new(&Methods::all(), NOTE)),
        Some(package) => Server::new(package.methods(), &package_note(package.scope()))
            .bound(package.scope().clone())
            .with_tool(host::save_descriptor()),
    };
    let server = match server {
        Ok(server) => server,
        Err(message) => {
            eprintln!("desen mcp: {message}");
            return ExitCode::FAILURE;
        }
    };
    match run(io::stdin().lock(), io::stdout().lock(), server, session, package) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("desen mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    mut input: impl BufRead,
    mut output: impl Write,
    mut server: Server,
    mut session: Session,
    mut package: Option<host::Package>,
) -> io::Result<()> {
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
            Step::Host { name, arguments, .. } => match package.as_mut() {
                Some(package) if name == host::SAVE => {
                    server.finish(package.save_call(&mut session, &arguments))
                }
                _ => server.fail(-32603, "This host runs no tool of that name."),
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
