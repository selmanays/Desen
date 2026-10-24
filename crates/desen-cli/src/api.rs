//! The local authoring protocol uses one JSON request and response per line.
//! With `--package`, the session is the IDE host's (`host.rs`): a line
//! whose top-level JSON object has a `host` member is the host's request,
//! such as its save, also when the shared reader refuses it; every other
//! line is the session's, unchanged.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use desen_core::authoring::{MAX_REQUEST_BYTES, Session};

use crate::host;

pub const USAGE: &str = "desen api [--package <dir> --mode new|existing|selection [--root <identity>]...]";

pub fn command(args: &[String]) -> ExitCode {
    if args == ["--help"] {
        println!(
            "usage: {USAGE}\nRead authoring requests from stdin; write JSON responses to stdout.\n{} Its save is the line {{\"host\":1,\"method\":\"save\",\"expected_sequence\":N}}.",
            host::HELP
        );
        return ExitCode::SUCCESS;
    }
    let options = match host::parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("desen api: {message}\nusage: {USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut session = Session::new();
    let package = match options.map(|options| host::Package::open(&options, &mut session)).transpose() {
        Ok(package) => package,
        Err(refusal) => {
            eprintln!("desen api: {}", refusal.message);
            return ExitCode::from(refusal.exit);
        }
    };
    match run(io::stdin().lock(), io::stdout().lock(), session, package) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("desen api: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    mut input: impl BufRead,
    mut output: impl Write,
    mut session: Session,
    mut package: Option<host::Package>,
) -> io::Result<()> {
    let mut request = Vec::new();
    while read_request(&mut input, &mut request, MAX_REQUEST_BYTES)? {
        let response = match package.as_mut() {
            Some(package) => package.line(&mut session, &request),
            None => session.handle_bytes(&request),
        };
        output.write_all(response.as_bytes())?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}

/// Drain oversized records before reading the next one, retaining only enough
/// bytes for the shared protocol to report its own size error.
pub(crate) fn read_request(
    input: &mut impl BufRead,
    request: &mut Vec<u8>,
    limit: usize,
) -> io::Result<bool> {
    request.clear();
    loop {
        let bytes = input.fill_buf()?;
        if bytes.is_empty() {
            return Ok(!request.is_empty());
        }
        let newline = bytes.iter().position(|byte| *byte == b'\n');
        let used = newline.map_or(bytes.len(), |at| at + 1);
        let content = newline.unwrap_or(bytes.len());
        let retained = content.min((limit + 1).saturating_sub(request.len()));
        request.extend_from_slice(&bytes[..retained]);
        input.consume(used);
        if newline.is_some() {
            return Ok(true);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn oversized_request_is_drained_before_the_next_record() {
        let mut input = io::BufReader::with_capacity(3, &b"123456789\nok\nlast"[..]);
        let mut request = Vec::new();
        assert!(read_request(&mut input, &mut request, 4).unwrap());
        assert_eq!(request, b"12345");
        assert!(read_request(&mut input, &mut request, 4).unwrap());
        assert_eq!(request, b"ok");
        assert!(read_request(&mut input, &mut request, 4).unwrap());
        assert_eq!(request, b"last");
        assert!(!read_request(&mut input, &mut request, 4).unwrap());
    }

    #[test]
    fn framing_excludes_newline_and_preserves_invalid_utf8_for_protocol_validation() {
        let mut input = &b"abcd\n\xff\n\n"[..];
        let mut request = Vec::new();
        assert!(read_request(&mut input, &mut request, 4).unwrap());
        assert_eq!(request, b"abcd");
        assert!(read_request(&mut input, &mut request, 4).unwrap());
        assert_eq!(request, b"\xff");
        assert!(read_request(&mut input, &mut request, 4).unwrap());
        assert!(request.is_empty());
        assert!(!read_request(&mut input, &mut request, 4).unwrap());
    }
}
