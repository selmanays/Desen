//! Local trial archive preparation and inspection use the actual core codec.

use std::io::{self, Write};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 2 && args[0] == "--inspect" {
        let bytes = std::fs::read(&args[1])?;
        let archive = desen_core::base::archive::Archive::read(&bytes).map_err(|error| error.to_string())?;
        let files =
            archive.into_entries().into_iter().map(|entry| (entry.path, entry.bytes)).collect::<Vec<_>>();
        let (package, diagnostics) = desen_core::check::check_files(&files);
        for diagnostic in diagnostics.iter().filter(|diagnostic| diagnostic.is_error()) {
            writeln!(io::stderr().lock(), "{} {}", diagnostic.code, diagnostic.message)?;
        }
        if diagnostics.iter().any(|diagnostic| diagnostic.is_error()) {
            return Err("the archive contains an invalid design".into());
        }
        let package = package.ok_or("the archive has no design package")?;
        writeln!(io::stdout().lock(), "{}/{}", package.manifest.owner, package.manifest.name)?;
        return Ok(());
    }
    if args.len() != 1 {
        return Err("usage: archive <package folder> | --inspect <archive file>".into());
    }
    let archive =
        desen_core::base::archive::archive_folder(Path::new(&args[0])).map_err(|error| error.to_string())?;
    io::stdout().lock().write_all(&archive.to_bytes())?;
    Ok(())
}
