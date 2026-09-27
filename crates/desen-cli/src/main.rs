//! The `desen` command line (spec 09 §11).

#![forbid(unsafe_code)]
// Printing is this crate's job; the core never prints.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::process::ExitCode;

mod serve;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("help") | Some("--help") => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some("serve") => match serve::parse_args(&args[1..]).and_then(|options| serve::run(&options)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("desen serve: {message}");
                eprintln!("usage: {}", serve::USAGE);
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("desen: unknown command `{other}`");
            print_usage();
            ExitCode::from(2)
        }
    }
}

fn print_usage() {
    println!("usage: desen <command>");
    println!("  {}", serve::USAGE);
}
