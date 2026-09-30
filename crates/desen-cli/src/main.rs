//! The `desen` command line (spec 09 §11).

#![forbid(unsafe_code)]
// Printing is this crate's job; the core never prints.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::process::ExitCode;

mod choose;
mod package;
mod serve;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("help") | Some("--help") => {
            print_usage();
            ExitCode::SUCCESS
        }
        // The CLI's engine version (09 §11 item 6).
        Some("--version") => {
            let (major, minor, patch) = desen_core::engine::load::ENGINE_VERSION;
            println!("desen {major}.{minor}.{patch}");
            ExitCode::SUCCESS
        }
        Some(command @ ("check" | "fmt")) => package_command(command, &args[1..]),
        Some("choose") => match choose::run(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("desen choose: {message}");
                ExitCode::FAILURE
            }
        },
        Some("serve") => match serve::parse_args(&args[1..]) {
            // A usage error exits with 2, a failure to serve with 1 (09 §11 item 5).
            Err(message) => {
                eprintln!("desen serve: {message}");
                eprintln!("usage: {}", serve::USAGE);
                ExitCode::from(2)
            }
            Ok(options) => match serve::run(&options) {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("desen serve: {message}");
                    ExitCode::FAILURE
                }
            },
        },
        Some(other) => {
            eprintln!("desen: unknown command `{other}`");
            print_usage();
            ExitCode::from(2)
        }
    }
}

fn package_command(command: &str, args: &[String]) -> ExitCode {
    let check = command == "check";
    let usage = if check { package::CHECK_USAGE } else { package::FMT_USAGE };
    let options = match package::parse_args(args, check) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("desen {command}: {message}");
            eprintln!("usage: {usage}");
            return ExitCode::from(2);
        }
    };
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => {
            eprintln!("desen {command}: {e}");
            return ExitCode::from(2);
        }
    };
    let (output, exit) = if check { package::check(&options, &cwd) } else { package::fmt(&options, &cwd) };
    match exit {
        package::Exit::Ok => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        package::Exit::Failed => {
            print!("{output}");
            ExitCode::from(1)
        }
        package::Exit::Usage => {
            eprint!("{output}");
            eprintln!("usage: {usage}");
            ExitCode::from(2)
        }
    }
}

fn print_usage() {
    println!("usage: desen <command>");
    println!("  {}", package::CHECK_USAGE);
    println!("  {}", package::FMT_USAGE);
    println!("  {}", serve::USAGE);
    println!("  {}", choose::USAGE);
}
