//! The local authoring protocol uses one JSON request and response per line.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use desen_core::authoring::{MAX_REQUEST_BYTES, Session};

pub const USAGE: &str = "desen api";

pub fn command(args: &[String]) -> ExitCode {
    if args == ["--help"] {
        println!("usage: {USAGE}\nRead authoring requests from stdin; write JSON responses to stdout.");
        return ExitCode::SUCCESS;
    }
    if !args.is_empty() {
        eprintln!("desen api: unexpected arguments\nusage: {USAGE}");
        return ExitCode::from(2);
    }
    match run(io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("desen api: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut session = Session::new();
    let mut request = Vec::new();
    while read_request(&mut input, &mut request, MAX_REQUEST_BYTES)? {
        let response = session.handle_bytes(&request);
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
