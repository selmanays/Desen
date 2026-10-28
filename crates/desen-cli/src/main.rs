//! The `desen` command line (spec 09 §11).

#![forbid(unsafe_code)]
// Printing is this crate's job; the core never prints.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::process::ExitCode;

mod api;
mod host;
mod mcp;
mod package;
mod run;
mod serve;
mod tokens;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("help") | Some("--help") => {
            print_usage();
            ExitCode::SUCCESS
        }
        // Product delivery and language compatibility have separate versions.
        Some("--version") => {
            println!("desen {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--engine-version") => {
            let (major, minor, patch) = desen_core::engine::load::ENGINE_VERSION;
            println!("desen-engine {major}.{minor}.{patch}");
            ExitCode::SUCCESS
        }
        Some("merge") => host::merge_command(&args[1..]),
        Some("api") => api::command(&args[1..]),
        Some("mcp") => mcp::command(&args[1..]),
        Some("tokens") => tokens::command(&args[1..]),
        Some(command @ ("check" | "fmt")) => package_command(command, &args[1..]),
        Some(command @ ("pull" | "register")) => distribution_command(command, &args[1..]),
        Some("run") => {
            if args[1..] == ["--help"] {
                println!("usage: {}", run::USAGE);
                return ExitCode::SUCCESS;
            }
            match run::parse_args(&args[1..]) {
                Err(message) => {
                    eprintln!("desen run: {message}\nusage: {}", run::USAGE);
                    ExitCode::from(2)
                }
                Ok(options) => match run::run(&options) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => {
                        eprintln!("desen run: {error}");
                        ExitCode::from(error.exit_code)
                    }
                },
            }
        }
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

fn distribution_command(command: &str, args: &[String]) -> ExitCode {
    use desen_cli::distribution;
    let usage = if command == "pull" { distribution::PULL_USAGE } else { distribution::REGISTER_USAGE };
    if args == ["--help"] {
        println!("usage: {usage}");
        return ExitCode::SUCCESS;
    }
    let options = match distribution::parse_args(command, args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("desen {command}: {error}\nusage: {usage}");
            return ExitCode::from(2);
        }
    };
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(error) => {
            eprintln!("desen {command}: {error}");
            return ExitCode::from(2);
        }
    };
    match distribution::run(command, &options, &cwd) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("desen {command}: {error}");
            ExitCode::from(error.exit_code())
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
    println!("  --version (product), --engine-version (language compatibility)");
    println!("  {}", api::USAGE);
    println!("  {}", mcp::USAGE);
    println!("  {}", package::CHECK_USAGE);
    println!("  {}", package::FMT_USAGE);
    println!("  {}", desen_cli::distribution::PULL_USAGE);
    println!("  {}", desen_cli::distribution::REGISTER_USAGE);
    println!("  {}", run::USAGE);
    println!("  {}", serve::USAGE);
    println!("  {}", tokens::USAGE);
}
