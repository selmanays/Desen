//! Native document merge. The caller owns one live assignment and history
//! step; this adapter has no I/O, account, store or App-specific state.
use super::merge::{self, Conflict, Files, Side};
use crate::{
    diag::Diagnostic,
    eval::{
        env::{EvalError, EvalResult},
        limits::{self, ByteWork, ValueWork},
        package_map::{Unfit, package_value, written_value},
    },
    syntax::{self, document::Content},
    value::Value,
};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Debug, Clone)]
pub struct DocumentMerge {
    pub document: Option<Value>,
    pub conflicts: Vec<Conflict>,
    pub diagnostics: Vec<Diagnostic>,
}

fn input_error(error: Unfit) -> EvalError {
    match error {
        Unfit::Type(place) => EvalError::new("R7006", format!("The merge input does not fit: {place}")),
        Unfit::Unprintable => EvalError::new("R7005", "A merge input has no normal form."),
    }
}
fn unfit(error: EvalError) -> Unfit {
    if error.code == "R7005" { Unfit::Unprintable } else { Unfit::Type(error.message) }
}

fn source(document: &Value, bytes: &mut ByteWork<'_, '_>) -> EvalResult<Files> {
    // ValueWork has already validated/charged the full logical input DAG.
    let mut written = written_value(document).map_err(input_error)?;
    let mut failure = None;
    let printed =
        syntax::lines::print_package_with(&written.package, &mut |chunk| match bytes.write(chunk) {
            Ok(()) => true,
            Err(error) => {
                failure = Some(error);
                false
            }
        });
    if let Some(error) = failure {
        return Err(error);
    }
    let printed = printed.ok_or_else(|| input_error(Unfit::Unprintable))?;
    let mut files = Files::new();
    for (path, content) in &written.files {
        let available = content.bytes().ok_or_else(|| {
            EvalError::new("R7303", format!("The merge source file `{path}` has no available bytes."))
        })?;
        bytes.write_bytes(available)?;
        files.insert(path.clone(), available.to_vec());
    }
    files.extend(printed.files.into_iter().map(|(p, text)| (p, text.into_bytes())));
    // Compare with derived metadata, using the already-read native package
    // and the existing authoritative immutable vendor-source context. Do not
    // clone/reparse every source/asset snapshot solely to update one option.
    let context = crate::check::document_context(document, &written.files);
    if super::requirements::refresh_package(&mut written.package, &context) {
        let file = syntax::document::File::Package {
            language: written.package.language,
            manifest: written.package.manifest,
        };
        let mut failure = None;
        let text = syntax::printer::format_file_with(&file, &mut |chunk| match bytes.write(chunk) {
            Ok(()) => true,
            Err(error) => {
                failure = Some(error);
                false
            }
        });
        if let Some(error) = failure {
            return Err(error);
        }
        let text = text.ok_or_else(|| input_error(Unfit::Unprintable))?;
        files.insert("package.dsn".to_string(), text.into_bytes());
    }
    Ok(files)
}

fn merge_sources(
    base: &Files,
    ours: &Files,
    theirs: &Files,
    choices: &BTreeMap<String, Side>,
    bytes: &mut ByteWork<'_, '_>,
) -> EvalResult<merge::Merged> {
    merge::merge_guarded(base, ours, theirs, choices, &mut |event: merge::MergeWork<'_>| match event {
        merge::MergeWork::Bytes(chunk) => bytes.write_bytes(chunk),
        merge::MergeWork::Collection(count) => limits::check_entries(count),
    })
}

fn document(
    base: &Value,
    ours: &Value,
    theirs: &Value,
    choices: &BTreeMap<String, Side>,
    work: &mut ValueWork<'_>,
) -> EvalResult<DocumentMerge> {
    let merged = {
        // One shared byte owner spans every actual input, validation preview
        // and produced candidate, including identity checks and metadata.
        let mut bytes = ByteWork::new(work);
        let (base, ours, theirs) =
            (source(base, &mut bytes)?, source(ours, &mut bytes)?, source(theirs, &mut bytes)?);
        if choices.is_empty() {
            merge_sources(&base, &ours, &theirs, choices, &mut bytes)?
        } else {
            let preview = merge_sources(&base, &ours, &theirs, &BTreeMap::new(), &mut bytes)?;
            if choices.keys().any(|id| !preview.conflicts.iter().any(|c| &c.identity == id)) {
                return Err(input_error(Unfit::Type(
                    "A resolution names no conflict of this merge.".to_string(),
                )));
            }
            merge_sources(&base, &ours, &theirs, choices, &mut bytes)?
        }
    };
    if !merged.conflicts.is_empty() {
        return Ok(DocumentMerge { document: None, conflicts: merged.conflicts, diagnostics: Vec::new() });
    }
    let contents = merged
        .files
        .into_iter()
        .map(|(p, bytes)| {
            let c = Content::from_bytes(&p, bytes);
            (p, c)
        })
        .collect();
    let mut folder = syntax::read_folder(contents, &[]);
    if !folder.has_manifest || !folder.diagnostics.is_empty() {
        return Ok(DocumentMerge { document: None, conflicts: Vec::new(), diagnostics: folder.diagnostics });
    }
    let context = crate::check::Context::from_folder(&folder);
    super::requirements::refresh_package(&mut folder.package, &context);
    // This consumes the actual writer's borrowed field projection, before
    // package_value can allocate its nested runtime lists/maps.
    crate::eval::package_map::validate_folder(&folder, work)?;
    let (diagnostics, _) = crate::check::checked_with(&folder.package, &context);
    let document = package_value(&folder);
    Ok(DocumentMerge { document: Some(document), conflicts: Vec::new(), diagnostics: diagnostics.to_vec() })
}

pub fn merge_document(
    base: &Value,
    ours: &Value,
    theirs: &Value,
    choices: &BTreeMap<String, Side>,
) -> Result<DocumentMerge, Unfit> {
    let mut step = |_| Ok(());
    let mut work = ValueWork::new(&mut step);
    for input in [base, ours, theirs] {
        work.validate(input).map_err(unfit)?;
    }
    document(base, ours, theirs, choices, &mut work).map_err(unfit)
}

fn validate_diagnostic(d: &Diagnostic) -> EvalResult<()> {
    // These exact source collections are checked before the existing native
    // diagnostic writer allocates any of their result vectors.
    limits::check_entries(d.related.len())?;
    limits::check_entries(d.fixes.len())?;
    for t in [d.code, &d.message, &d.file] {
        limits::check_text(t)?;
    }
    for t in d.identity.iter() {
        limits::check_text(t)?;
    }
    for related in &d.related {
        for t in [&related.message, &related.file] {
            limits::check_text(t)?;
        }
        for t in related.identity.iter() {
            limits::check_text(t)?;
        }
    }
    for fix in &d.fixes {
        limits::check_text(&fix.label)?;
        limits::check_entries(fix.edits.len())?;
        for edit in &fix.edits {
            limits::check_text(&edit.target)?;
            for t in edit.value.iter().chain(&edit.field).chain(&edit.name) {
                limits::check_text(t)?;
            }
        }
    }
    Ok(())
}

/// The live native VM callback is consulted during input DAG validation,
/// source emission/copy, and result preflight. It is never deferred until
/// after merge/format completes. Cache warmth cannot discount logical work.
pub fn merge_value_budgeted(
    base: &Value,
    ours: &Value,
    theirs: &Value,
    resolutions: &Value,
    step: &mut dyn FnMut(u64) -> EvalResult<()>,
) -> EvalResult<Value> {
    let mut work = ValueWork::new(step);
    for input in [base, ours, theirs, resolutions] {
        work.validate(input)?;
    }
    let Value::Record(resolutions) = resolutions else {
        return Err(input_error(Unfit::Type(
            "resolutions must be a map of conflict identities to ours or theirs".to_string(),
        )));
    };
    let mut choices = BTreeMap::new();
    for (identity, value) in resolutions.iter() {
        let side = match value {
            Value::Symbol(side) if &**side == "ours" => Side::Ours,
            Value::Symbol(side) if &**side == "theirs" => Side::Theirs,
            _ => {
                return Err(input_error(Unfit::Type(format!(
                    "resolution {identity} must be ours or theirs"
                ))));
            }
        };
        choices.insert(identity.to_string(), side);
    }
    // The actual result record has these three fields. Count their logical
    // work before constructing it; document is separately preflighted at
    // its real enclosing depth by the native field writer above.
    work.charge(3)?;
    for key in ["document", "conflicts", "diagnostics"] {
        crate::eval::package_map::validate_text(key, &mut work)?;
    }
    let result = document(base, ours, theirs, &choices, &mut work)?;
    limits::check_entries(result.conflicts.len())?;
    work.charge(result.conflicts.len() as u64)?;
    let mut conflicts = Vec::with_capacity(result.conflicts.len());
    for conflict in result.conflicts {
        use super::merge::Reason;
        let reason = match conflict.reason {
            Reason::Content => "content",
            Reason::DeleteModify => "delete-modify",
            Reason::AddAdd => "add-add",
            Reason::Order => "order",
            Reason::Unparsed => "unparsed",
            Reason::WholeFile => "whole-file",
        };
        crate::eval::package_map::validate_text(&conflict.identity, &mut work)?;
        let value = Value::record(
            [
                (Rc::from("identity"), Value::text(&conflict.identity)),
                (Rc::from("reason"), Value::symbol(reason)),
            ]
            .into_iter()
            .collect(),
        );
        // Identity text was preflighted before allocation; charge the other
        // actual fields without charging that text occurrence twice.
        work.charge(2)?;
        for text in ["identity", "reason", reason] {
            crate::eval::package_map::validate_text(text, &mut work)?;
        }
        conflicts.push(value);
    }
    limits::check_entries(result.diagnostics.len())?;
    work.charge(result.diagnostics.len() as u64)?;
    let mut diagnostics = Vec::with_capacity(result.diagnostics.len());
    for d in &result.diagnostics {
        validate_diagnostic(d)?;
        let value = crate::check::diagnostic_value(d);
        if 2 + limits::nesting(&value) > limits::VALUE_NESTING {
            return Err(limits::too_deep());
        }
        work.validate(&value)?;
        diagnostics.push(value);
    }
    let value = Value::record(
        [
            (Rc::from("document"), result.document.unwrap_or(Value::None)),
            (Rc::from("conflicts"), Value::list(conflicts)),
            (Rc::from("diagnostics"), Value::list(diagnostics)),
        ]
        .into_iter()
        .collect(),
    );
    limits::check_nesting(&value)?;
    Ok(value)
}

pub fn merge_value_costed(
    base: &Value,
    ours: &Value,
    theirs: &Value,
    resolutions: &Value,
) -> Result<(Value, u64), Unfit> {
    let mut cost: u64 = 0;
    let value = merge_value_budgeted(base, ours, theirs, resolutions, &mut |steps| {
        cost = cost.checked_add(steps).ok_or_else(|| EvalError::new("R7201", "The merge cost overflows."))?;
        Ok(())
    })
    .map_err(unfit)?;
    Ok((value, cost))
}
pub fn merge_value(base: &Value, ours: &Value, theirs: &Value, resolutions: &Value) -> Result<Value, Unfit> {
    merge_value_costed(base, ours, theirs, resolutions).map(|(value, _)| value)
}

// The derived manifest must use the canonical source producer's live byte observer.
#[cfg(test)]
mod a3_metadata_work_tests {
    use super::*;
    #[test]
    fn a3_refreshed_manifest_uses_the_same_live_byte_work_before_emission() {
        let raw = "desen 1\n\npackage acme/metadata\n  version: \"0.0.0\"\n  engine: \"1.1234\"\n";
        let contents =
            vec![("package.dsn".to_string(), Content::from_bytes("package.dsn", raw.as_bytes().to_vec()))];
        let folder = syntax::read_folder(contents, &[]);
        assert!(folder.has_manifest && folder.diagnostics.is_empty());
        let document = package_value(&folder);
        let written = written_value(&document).unwrap();
        let canonical = syntax::lines::print_package(&written.package).unwrap();
        let raw_bytes = canonical.files.iter().map(|(_, s)| s.len() as u64).sum::<u64>();
        let budget = raw_bytes.div_ceil(16);
        let mut spent = 0;
        let mut step = |cost| {
            spent += cost;
            if spent > budget {
                Err(EvalError::new("R7201", "The native test budget is spent."))
            } else {
                Ok(())
            }
        };
        let mut work = ValueWork::new(&mut step);
        let mut bytes = ByteWork::new(&mut work);
        let result = source(&document, &mut bytes);
        assert!(result.is_err(), "the real refreshed-manifest producer must consult the spent live budget");
        let failure = result.unwrap_err();
        assert_eq!(failure.code, "R7201", "the authored source fits; its actual refreshed manifest does not");
    }
}
