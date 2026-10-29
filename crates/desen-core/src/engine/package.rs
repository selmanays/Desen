//! Opaque package inspection for loading and update policy (09 §7.3–§7.4).
//!
//! Hosts supply archive/bindings bytes and expected publication metadata.
//! Parsing, document access and the deploy check stay here; only an opaque
//! package identity or a validation result leaves the core. These functions
//! perform no I/O and neither create nor change a running engine.

use desen_frame::Load;

use crate::base::archive::Archive;
use crate::base::json::{self, Json};
use crate::base::sha256::{Digest, sha256};
use crate::binding::deploy_check;
use crate::diag::Diagnostic;
use crate::syntax::document::File;
use crate::syntax::{is_pkgref, parse_file};
use crate::value::Value;

use super::load::load_document;

/// The publication a host expects, from its distribution protocol.
#[derive(Debug, Clone, Copy)]
pub struct Publication<'a> {
    pub identity: &'a str,
    pub version: &'a str,
    pub engine: &'a str,
    pub hash: Digest,
}

/// Whether deployment data names a valid package identity (01 §5 PKGREF).
pub fn valid_identity(identity: &str) -> bool {
    is_pkgref(identity)
}

/// The package named by bindings. Malformed JSON is an error; a missing or
/// invalid identity tells the host nothing and does not reject a normal load.
pub fn bindings_identity(bindings: &[u8]) -> Result<Option<String>, String> {
    let value = json::parse_bytes(bindings).map_err(|error| error.to_string())?;
    Ok(match value.get("package") {
        Some(Json::String(identity)) if valid_identity(identity) => Some(identity.clone()),
        _ => None,
    })
}

/// The identity a readable archive manifest names. This is inspection for
/// selecting storage/fallbacks, not proof that the whole package loads.
pub fn archive_identity(archive: &[u8]) -> Option<String> {
    let archive = Archive::read(archive).ok()?;
    match parse_file("package.dsn", archive.get("package.dsn")?).0? {
        File::Package { manifest, .. } => Some(format!("{}/{}", manifest.owner, manifest.name)),
        _ => None,
    }
}

/// Checks a publication's hash, load steps through parse, identity/version/
/// engine and deploy compatibility with the host's exact bindings. A later
/// normal load still performs the engine's full check and compile.
pub fn check_publication(archive: &[u8], bindings: &[u8], expected: Publication<'_>) -> Result<(), String> {
    if sha256(archive) != expected.hash {
        return Err("the archive does not match the released hash".into());
    }
    let document =
        load_document(&Load { archive: archive.to_vec(), hash: Some(expected.hash), bindings: None })
            .map_err(|error| format!("the archive does not load: {:?}", error.reason))?;
    let manifest = &document.package.manifest;
    let option = |name: &str| {
        manifest.options.iter().find(|(key, _)| key == name).and_then(|(_, member)| match &member.value {
            Value::Text(text) => Some(text.as_ref()),
            _ => None,
        })
    };
    if format!("{}/{}", manifest.owner, manifest.name) != expected.identity {
        return Err("the archive is another package".into());
    }
    if option("version") != Some(expected.version) || option("engine") != Some(expected.engine) {
        return Err("the archive is not the released version".into());
    }
    if deploy_check(bindings, &document.package).iter().any(Diagnostic::is_error) {
        return Err("the archive does not pass the build's bindings".into());
    }
    Ok(())
}

/// The loader and native file checker use the same source resolver.
pub(crate) fn resolve_sources(
    folder: &crate::syntax::folder::Folder,
) -> crate::runtime::library_sources::ResolvedSources {
    crate::runtime::library_sources::resolve_sources(folder)
}

pub(crate) fn vendor_depth_diagnostics(files: &[(String, Vec<u8>)]) -> Vec<Diagnostic> {
    crate::runtime::library_sources::vendor_depth_diagnostics(files)
}
