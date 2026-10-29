//! One folder-aware source validation/resolution boundary for loading and check_files.

use crate::diag::Diagnostic;
use crate::value::Value;

pub(crate) type ResolvedSources =
    Result<(Vec<(String, crate::syntax::document::Package)>, Vec<Diagnostic>), Vec<Diagnostic>>;

/// Documents from the already parsed vendored folders, qualified by the
/// alias path used by the native compiler (02 §6.2–§6.4).
/// This performs no registry access. A host that has publication bytes
/// must still compare those exact bytes with the vendored content.
pub(crate) fn resolve_sources(folder: &crate::syntax::folder::Folder) -> ResolvedSources {
    resolve_sources_mode(folder, true)
}

/// Editable roots keep their semantic errors as diagnostics. Their immutable
/// vendored graph is validated by the same native traversal as loaded roots.
pub(crate) fn resolve_document_sources(folder: &crate::syntax::folder::Folder) -> ResolvedSources {
    resolve_sources_mode(folder, false)
}

fn resolve_sources_mode(folder: &crate::syntax::folder::Folder, check_root: bool) -> ResolvedSources {
    let mut diagnostics = Vec::new();
    validate_sources(folder, "", 0, &mut diagnostics, check_root, true);
    crate::diag::sort_and_dedup(&mut diagnostics);
    if diagnostics.iter().any(Diagnostic::is_error) {
        return Err(diagnostics);
    }
    Ok((dependency_packages(folder), diagnostics))
}

/// Manifest/vendor boundaries remain knowable when an unrelated source
/// file does not parse. This shares the native graph traversal, without a
/// second whole semantic check that would invent missing declarations.
pub(crate) fn boundary_diagnostics(folder: &crate::syntax::folder::Folder) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    validate_sources(folder, "", 0, &mut diagnostics, false, false);
    crate::diag::sort_and_dedup(&mut diagnostics);
    diagnostics
}

/// Enforce the nesting limit before the recursive native folder reader.
/// Hidden entries have already been removed by the archive reader.
pub(crate) fn vendor_depth_diagnostics(files: &[(String, Vec<u8>)]) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for (path, _) in files {
        let mut rest = path.as_str();
        let mut depth = 0;
        loop {
            let next = if let Some(inner) = rest.strip_prefix("packages/") {
                inner.split_once('/').map(|(_, tail)| tail)
            } else if let Some(inner) = rest.strip_prefix("embedded/") {
                inner.split_once('/').and_then(|(_, release)| release.split_once('/')).map(|(_, tail)| tail)
            } else {
                None
            };
            let Some(tail) = next else { break };
            depth += 1;
            if depth > 8 {
                diagnostics.push(
                    Diagnostic::new("D6108", "Vendored packages nest deeper than 8 levels.").in_file(path),
                );
                break;
            }
            rest = tail;
        }
    }
    diagnostics
}

pub(crate) fn dependency_packages(
    folder: &crate::syntax::folder::Folder,
) -> Vec<(String, crate::syntax::document::Package)> {
    let mut out = Vec::new();
    collect_dependencies(folder, "", &mut out);
    out
}

fn collect_dependencies(
    folder: &crate::syntax::folder::Folder,
    scope: &str,
    out: &mut Vec<(String, crate::syntax::document::Package)>,
) {
    for (alias, source) in &folder.dependencies {
        let path = if scope.is_empty() { alias.clone() } else { format!("{scope}/{alias}") };
        out.push((path.clone(), source.folder.package.clone()));
        collect_dependencies(&source.folder, &path, out);
    }
}

fn validate_sources(
    folder: &crate::syntax::folder::Folder,
    prefix: &str,
    depth: usize,
    diagnostics: &mut Vec<Diagnostic>,
    check_own: bool,
    check_nested: bool,
) {
    let package = &folder.package;
    if check_own && folder.has_manifest {
        diagnostics.extend(crate::runtime::library::source_diagnostics(folder, prefix));
        let context = crate::check::Context::from_folder(folder);
        let (checked, _) = crate::check::checked_with(package, &context);
        diagnostics.extend(checked.iter().cloned().map(|mut diagnostic| {
            if !diagnostic.file.is_empty() {
                diagnostic.file = format!("{prefix}{}", diagnostic.file);
            }
            diagnostic.identity = diagnostic.identity.map(|identity| format!("{prefix}{identity}"));
            for related in &mut diagnostic.related {
                if !related.file.is_empty() {
                    related.file = format!("{prefix}{}", related.file);
                }
                related.identity = related.identity.take().map(|identity| format!("{prefix}{identity}"));
            }
            for edit in diagnostic.fixes.iter_mut().flat_map(|fix| &mut fix.edits) {
                if !edit.target.is_empty() {
                    edit.target = format!("{prefix}{}", edit.target);
                }
                if edit.op == crate::diag::EditOp::RenameFile {
                    edit.name = edit.name.take().map(|name| format!("{prefix}{name}"));
                }
            }
            diagnostic
        }));
    }
    if folder.has_manifest {
        let uses = package.manifest.uses.as_ref().map(|uses| uses.entries.as_slice()).unwrap_or(&[]);
        let mut identities = std::collections::BTreeSet::new();
        for entry in uses {
            if let Some((identity, _)) = entry.pin.split_once('@')
                && !identities.insert(identity)
            {
                diagnostics.push(
                    Diagnostic::new(
                        "D6107",
                        format!("The package `{identity}` is pinned through more than one direct alias."),
                    )
                    .in_file(format!("{prefix}package.dsn")),
                );
            }
        }
        for entry in uses {
            let path = format!("{prefix}packages/{}/", entry.alias);
            match folder.dependencies.get(&entry.alias) {
                Some(source) => {
                    if source.folder.has_manifest {
                        validate_pin(&source.folder.package, &entry.pin, &path, diagnostics);
                    }
                    let library = &source.folder.package;
                    if library.manifest.options.iter().any(|(name, _)| name == "entry")
                        || library.screens().next().is_some()
                        || library.contract.is_some()
                        || !library.samples.is_empty()
                    {
                        diagnostics.push(
                            Diagnostic::new(
                                "D6108",
                                "A uses dependency must be a library without screens, contract or samples.",
                            )
                            .in_file(format!("{path}package.dsn")),
                        );
                    }
                }
                None => diagnostics.push(
                    Diagnostic::new(
                        "D6111",
                        format!("The dependency `{}` has no vendored folder.", entry.alias),
                    )
                    .in_file(format!("{prefix}package.dsn")),
                ),
            }
        }
        for alias in folder.dependencies.keys() {
            if !uses.iter().any(|entry| entry.alias == *alias) {
                diagnostics.push(
                    Diagnostic::new("D6001", "A vendored folder names no uses alias.")
                        .in_file(format!("{prefix}packages/{alias}")),
                );
            }
        }
        let mut embedded = std::collections::BTreeSet::new();
        for (_, tree) in package.source_trees() {
            for thing in &tree.things {
                for (key, member) in &thing.properties {
                    if matches!(key.as_str(), "structure.package" | "structure.package.source")
                        && let Value::Text(pin) = &member.value
                    {
                        embedded.insert(pin.to_string());
                    }
                }
            }
        }
        for pin in &embedded {
            let path = format!("{prefix}embedded/{pin}/");
            match folder.embedded.get(pin) {
                Some(source) if source.folder.has_manifest => {
                    validate_pin(&source.folder.package, pin, &path, diagnostics)
                }
                Some(_) => {}
                None => diagnostics.push(
                    Diagnostic::new("D6111", format!("The embedded source `{pin}` has no vendored folder."))
                        .in_file(format!("{prefix}package.dsn")),
                ),
            }
        }
        let unknown_trees = folder.unparsed.iter().any(|path| {
            path.starts_with("pages/") || path.starts_with("screens/") || path.starts_with("templates/")
        });
        for pin in folder.embedded.keys() {
            if !unknown_trees && !embedded.contains(pin) {
                diagnostics.push(
                    Diagnostic::new(
                        "D6001",
                        "An embedded folder is not named by a structure.package.source.",
                    )
                    .in_file(format!("{prefix}embedded/{pin}")),
                );
            }
        }
    }
    for (path, vendor) in folder
        .dependencies
        .iter()
        .map(|(alias, source)| (format!("packages/{alias}/"), source))
        .chain(folder.embedded.iter().map(|(pin, source)| (format!("embedded/{pin}/"), source)))
    {
        let path = format!("{prefix}{path}");
        let language = vendor.folder.package.language;
        if depth == 8
            || (folder.has_manifest
                && vendor.folder.has_manifest
                && !(language == package.language || language.checked_add(1) == Some(package.language)))
        {
            diagnostics.push(
                Diagnostic::new(
                    "D6108",
                    "The vendored package has an incompatible language or nests deeper than 8 levels.",
                )
                .in_file(format!("{path}package.dsn")),
            );
            continue;
        }
        validate_sources(&vendor.folder, &path, depth + 1, diagnostics, check_nested, check_nested);
    }
}

fn validate_pin(
    package: &crate::syntax::document::Package,
    pin: &str,
    path: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let version =
        package.manifest.options.iter().find(|(name, _)| name == "version").and_then(|(_, member)| {
            match &member.value {
                Value::Text(version) => Some(version.as_ref()),
                _ => None,
            }
        });
    let identity = format!("{}/{}", package.manifest.owner, package.manifest.name);
    if !pin
        .split_once('@')
        .is_some_and(|(expected, release)| expected == identity && version == Some(release))
    {
        diagnostics.push(
            Diagnostic::new("D6111", format!("The vendored manifest does not match the pin `{pin}`."))
                .in_file(format!("{path}package.dsn")),
        );
    }
}

/// Direct immutable embedded sources by the compiler's lexical alias scope.
/// A child owns its own source map; embedded entries are never host uses.
pub(crate) type EmbeddedSources =
    std::collections::BTreeMap<(String, String), Vec<(String, crate::syntax::document::Content)>>;

pub(crate) fn embedded_sources(folder: &crate::syntax::folder::Folder) -> EmbeddedSources {
    let mut result = EmbeddedSources::new();
    let mut pending = vec![(String::new(), folder)];
    while let Some((scope, folder)) = pending.pop() {
        for (pin, source) in &folder.embedded {
            result.insert((scope.clone(), pin.clone()), source.files.clone());
        }
        for (alias, source) in &folder.dependencies {
            let scope = if scope.is_empty() { alias.clone() } else { format!("{scope}/{alias}") };
            pending.push((scope, &source.folder));
        }
    }
    result
}

/// Keep the verified archive's exact paths/bytes while sharing existing native
/// file objects. No second byte buffer survives for already parsed assets or
/// vendor payloads. Root source text is converted once, only when retained.
pub(crate) fn source_contents(
    folder: &crate::syntax::folder::Folder,
    files: Vec<(String, Vec<u8>)>,
) -> Vec<(String, crate::syntax::document::Content)> {
    use crate::syntax::document::Content;
    let mut known = std::collections::BTreeMap::new();
    for (alias, vendor) in &folder.dependencies {
        for (path, content) in &vendor.files {
            known.insert(format!("packages/{alias}/{path}"), content.clone());
        }
    }
    for (pin, vendor) in &folder.embedded {
        for (path, content) in &vendor.files {
            known.insert(format!("embedded/{pin}/{path}"), content.clone());
        }
    }
    for (directory, assets) in
        [("images", &folder.images), ("vectors", &folder.vectors), ("fonts", &folder.fonts)]
    {
        for asset in assets {
            let stem = if directory == "fonts" {
                let Some(face) = asset.variant.as_deref() else { continue };
                format!("{}/{face}", asset.name)
            } else {
                format!(
                    "{}{}",
                    asset.name,
                    asset.variant.as_ref().map(|variant| format!("@{variant}")).unwrap_or_default()
                )
            };
            known.insert(
                format!("assets/{directory}/{stem}.{}", asset.format.extension()),
                Content::File(asset.data.clone()),
            );
        }
    }
    files
        .into_iter()
        .map(|(path, bytes)| {
            let content = known
                .remove(&path)
                .filter(|content| content.bytes() == Some(bytes.as_slice()))
                .unwrap_or_else(|| Content::from_bytes(&path, bytes));
            (path, content)
        })
        .collect()
}
