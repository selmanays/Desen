//! Git invokes the driver with three immutable scratch inputs and the real
//! package-relative source path. It expects output in the ours scratch file.

use desen_core::editor::merge_driver::{RenderError, merge_driver};
use std::fs;
use std::process::ExitCode;

pub fn command(args: &[String]) -> ExitCode {
    if args.len() != 4 || !args[3].ends_with(".dsn") || !super::folder::safe_path(&args[3]) {
        eprintln!("usage: desen merge <base> <ours> <theirs> <path>");
        return ExitCode::from(2);
    }
    let read = || -> Result<_, String> {
        Ok((
            fs::read(&args[0]).map_err(|e| format!("{}: {e}", args[0]))?,
            fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?,
            fs::read(&args[2]).map_err(|e| format!("{}: {e}", args[2]))?,
        ))
    };
    let (base, ours, theirs) = match read() {
        Ok(files) => files,
        Err(message) => {
            eprintln!("desen merge: {message}");
            return ExitCode::FAILURE;
        }
    };
    let output = match merge_driver(&args[3], &base, &ours, &theirs) {
        Ok(output) => output,
        Err(RenderError::MissingFragment(id)) => {
            eprintln!("desen merge: no unique native source fragment exists for {id}; ours was not written");
            return ExitCode::FAILURE;
        }
        Err(RenderError::Unprintable) => {
            eprintln!("desen merge: merged document has no normal form; ours was not written");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = fs::write(&args[1], &output.bytes) {
        eprintln!("desen merge: {}: {error}", args[1]);
        return ExitCode::FAILURE;
    }
    if output.conflicted { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
