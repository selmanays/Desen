#![forbid(unsafe_code)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use desen_registry::http::{Options, Server};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let options = match Options::parse(&args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!(
                "desen-registry: {message}\nusage: desen-registry --root DIR --token-file FILE [--web DIR] [--cli-releases DIR] [--package DIR] [--port N] [--public-url HTTPS_URL] [--origin ORIGIN]"
            );
            return ExitCode::from(2);
        }
    };
    let server = match Server::bind(&options) {
        Ok(server) => server,
        Err(error) => {
            eprintln!("desen-registry: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Ok(address) = server.local_addr() {
        println!("desen-registry: http://{address}/");
    }
    match server.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("desen-registry: {error}");
            ExitCode::FAILURE
        }
    }
}
