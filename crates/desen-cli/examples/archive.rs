//! Writes a package archive for local trial preparation, without opening a port.

use std::io::{self, Write};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 1 {
        return Err("usage: archive <package folder>".into());
    }
    let archive =
        desen_core::base::archive::archive_folder(Path::new(&args[0])).map_err(|error| error.to_string())?;
    io::stdout().lock().write_all(&archive.to_bytes())?;
    Ok(())
}
