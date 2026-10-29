//! `run-command(document, command, selection, page)` (spec 05 §15.9, 08
//! §8.1 item 1): how an editor written in Desen runs one editor command.
//! The editor keeps the document in its state and changes it only through
//! this function, so every change is a command of 08 §8.3 with its validity
//! (§8.4), placement, canonical position and normal form. It is [`Editor`]
//! on a document value: nothing here implements a command again.
//!
//! `selection` is the selected document thing, by its identity (08 §8.2
//! item 3); one that names no thing of the document counts as `none`.
//! `page` is the open page, by its file; `none`, or a file that is no page
//! of the document, is the launch page (08 §8.2 item 2). The result is
//! `{ document, page, selection, refusal, diagnostics }`: the document
//! after the command, the page open after it, the selection it leaves (08
//! §8.2 item 5), and for a refused command, which changes nothing (08 §8.4
//! item 1), why and with which diagnostics. A command, or a kind of target,
//! that this engine build does not implement is refused, and the refusal
//! says so. `create` and `rename` without a name take the engine's name
//! (08 §8.7 item 2).

use std::cell::RefCell;
use std::rc::Rc;

use super::{
    CanvasPlacement, Command, CreateKind, Editor, IdentityMap, LineRef, Page, Placement, Rejection, Target,
    ThingRef, names,
};
use crate::eval::package_map::{Unfit, has_snapshot, with_package_assets_from, written_value};
use crate::eval::{EvalError, EvalResult, diagnostic_value};
use crate::syntax::document::Package;
use crate::types::{Type, TypeName};
use crate::value::{Record, Value};

/// Prepared immutable documents, most recently used first.
const PREPARED_SIZE: usize = 4;

thread_local! {
    static PREPARED: RefCell<Vec<Prepared>> = const { RefCell::new(Vec::new()) };
}

/// Empties this thread's prepared documents.
#[cfg(test)]
pub(crate) fn clear_cache() {
    PREPARED.with(|cache| cache.borrow_mut().clear());
}

#[derive(Clone)]
struct Prepared {
    input: Rc<Record>,
    editor: Editor,
    /// The writer's source before normalization, owned by this prepared entry.
    source: Option<Rc<Package>>,
    builder: Rc<RefCell<super::builder::LanguageCache>>,
}

#[cfg(test)]
thread_local! {
    pub(super) static PREPARATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn unprintable() -> EvalError {
    EvalError::new("R7005", "The document has a node with no normal form (D6204).")
}

/// Only the exact immutable input can reuse its validation and normal form.
fn prepared(document: &Value) -> EvalResult<(Editor, Option<Rc<Package>>)> {
    prepared_with(document, &mut |_, _| Ok(()))
}

fn prepared_with(
    document: &Value,
    before: &mut dyn FnMut(&Package, Option<u64>) -> EvalResult<()>,
) -> EvalResult<(Editor, Option<Rc<Package>>)> {
    if let Value::Record(input) = document
        && let Some(editor) = PREPARED.with(|cache| {
            let mut cache = cache.borrow_mut();
            let at = cache.iter().position(|entry| Rc::ptr_eq(&entry.input, input))?;
            let entry = cache.remove(at);
            let editor = (entry.editor.clone(), entry.source.clone());
            cache.insert(0, entry);
            Some(editor)
        })
    {
        before(editor.0.document(), editor.0.canonical_bytes())?;
        return Ok(editor);
    }
    #[cfg(test)]
    PREPARATIONS.with(|n| n.set(n.get() + 1));
    let written = match written_value(document) {
        Ok(written) => written,
        Err(Unfit::Unprintable) => return Err(unprintable()),
        Err(Unfit::Type(place)) => {
            return Err(EvalError::new(
                "R7006",
                format!("The document does not fit `desen::Package`: {place}."),
            ));
        }
    };
    before(&written.package, None)?;
    let context = crate::check::document_context(document, &written.files);
    let editor = Editor::with_context(&written.package, context).with_asset_files(&written.files);
    editor.canonical_bytes().ok_or_else(unprintable)?;
    let source = match document {
        Value::Record(input) if has_snapshot(input) => Some(Rc::new(written.package)),
        _ => None,
    };
    remember(document, &editor, source.clone());
    Ok((editor, source))
}

/// The builder shares run-command's real immutable document owner and cache.
pub(super) fn prepared_builder(
    document: &Value,
    work: &mut crate::eval::limits::ValueWork<'_>,
) -> EvalResult<(Editor, Rc<RefCell<super::builder::LanguageCache>>, u64)> {
    let before = work.total();
    let (editor, _) = prepared_with(document, &mut |package, cached_bytes| {
        if let Some(bytes) = cached_bytes {
            return work.charge(bytes.div_ceil(16));
        }
        let mut source = crate::eval::limits::ByteWork::new(work);
        for (_, file) in crate::syntax::lines::files_of(package).ok_or_else(unprintable)? {
            let mut failure = None;
            let printed =
                crate::syntax::printer::format_file_with(&file, &mut |chunk| match source.write(chunk) {
                    Ok(()) => true,
                    Err(error) => {
                        failure = Some(error);
                        false
                    }
                });
            if let Some(error) = failure {
                return Err(error);
            }
            if printed.is_none() {
                return Err(unprintable());
            }
        }
        Ok(())
    })?;
    let cost = work.total() - before;
    let Value::Record(input) = document else {
        return Err(EvalError::new("R7006", "The document does not fit `desen::Package`."));
    };
    let builder = PREPARED
        .with(|cache| {
            cache
                .borrow()
                .iter()
                .find(|entry| Rc::ptr_eq(&entry.input, input))
                .map(|entry| entry.builder.clone())
        })
        .ok_or_else(|| EvalError::new("R7005", "The prepared document owner was lost."))?;
    Ok((editor, builder, cost))
}

/// A prepared document never carries a caller's page or selection.
fn remember(document: &Value, editor: &Editor, source: Option<Rc<Package>>) {
    let Value::Record(input) = document else { return };
    let mut editor = editor.clone();
    editor.page = super::initial_page(editor.document());
    editor.selection = None;
    PREPARED.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|entry| !Rc::ptr_eq(&entry.input, input));
        cache.insert(
            0,
            Prepared {
                input: input.clone(),
                editor,
                source,
                builder: Rc::new(RefCell::new(super::builder::LanguageCache::default())),
            },
        );
        cache.truncate(PREPARED_SIZE);
    });
}

/// One command of a run as it left the candidate: the document before and
/// after it, how it moved identities (08 §6.1), the page open before and
/// after it, and the selection it leaves. `run-commands` checks only its
/// final candidate (08 §8.4 item 6), so a command of an accepted
/// transaction may be one that does not run alone; what it did is read
/// here, from the run that accepted it.
pub(crate) struct Ran<'a> {
    pub(crate) before: &'a Package,
    pub(crate) after: &'a Package,
    pub(crate) moves: &'a IdentityMap,
    pub(crate) page_before: Option<&'a Page>,
    pub(crate) page: Option<&'a Page>,
    pub(crate) selection: Option<&'a ThingRef>,
}

/// `run-command`'s result and the bytes of canonical text it checked: the
/// given document's, and the resulting one's when the command changed the
/// document (05 §14.8 item 1).
pub fn run_command(
    document: &Value,
    command: &Value,
    selection: Option<&Value>,
    page: Option<&Value>,
) -> EvalResult<(Value, u64)> {
    run_command_traced(document, command, selection, page, &mut |_, _| {})
        .map(|(result, bytes, _)| (result, bytes))
}

/// [`run_command`], and how the command moved identities (08 §6.1); a
/// refused command moves none. An accepted command is shown to `observe`,
/// as the command 0 of its run.
pub(crate) fn run_command_traced(
    document: &Value,
    command: &Value,
    selection: Option<&Value>,
    page: Option<&Value>,
    observe: &mut dyn FnMut(usize, Ran<'_>),
) -> EvalResult<(Value, u64, IdentityMap)> {
    let (editor, source) = prepared(document)?;
    let Value::Record(original) = document else {
        return Err(EvalError::new("R7006", "The document does not fit `desen::Package`."));
    };
    let mut bytes = editor.canonical_bytes().ok_or_else(unprintable)?;
    let command = command_record(command)?;
    bytes += import_work(&editor, &command);
    let selection = optional_text(selection, "selection")?;
    let page = optional_text(page, "page")?;
    let editor = selected(opened(editor, page), selection);
    let applied =
        read(&command, editor.document()).and_then(|command| Ok((editor.apply_traced(&command)?, command)));
    let (document, page, selection, refusal, moves) = match applied {
        Ok(((next, moves), command)) => {
            observe(
                0,
                Ran {
                    before: editor.document(),
                    after: next.document(),
                    moves: &moves,
                    page_before: editor.page(),
                    page: next.page(),
                    selection: next.selection(),
                },
            );
            let document =
                if matches!(command, Command::Open(_) | Command::Select(_) | Command::SelectNode(_)) {
                    document.clone()
                } else {
                    // The editor writes only nodes with a normal form (08 §8.4).
                    bytes += next.canonical_bytes().unwrap_or(0);
                    let document = document_value(original, source.as_deref(), &editor, &next);
                    remember(&document, &next, Some(next.document.clone()));
                    document
                };
            (document, next.page().cloned(), next.selected_node().cloned(), None, moves)
        }
        Err(refusal) => {
            let (page, selection) = (editor.page().cloned(), editor.selected_node().cloned());
            (document.clone(), page, selection, Some(refusal), IdentityMap::default())
        }
    };
    let (message, diagnostics) = match refusal {
        Some(Rejection { message, diagnostics }) => (Value::text(&message), diagnostics),
        None => (Value::None, Vec::new()),
    };
    let fields = [
        ("document", document),
        ("page", page.map_or(Value::None, |page| Value::text(&page.file()))),
        ("selection", selection.map_or(Value::None, |node| Value::text(&node.identity()))),
        ("refusal", message),
        ("diagnostics", Value::list(diagnostics.iter().map(diagnostic_value).collect())),
    ];
    Ok((Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect::<Record>()), bytes, moves))
}

/// The page and selection that `run-command` and `run-commands` start from
/// on `document` with `selection` and `page` (08 §8.2 items 2 and 3): the
/// open page's file and the selected thing's identity.
pub(crate) fn command_context(
    document: &Value,
    selection: Option<&Value>,
    page: Option<&Value>,
) -> EvalResult<(Option<String>, Option<String>)> {
    let (editor, _) = prepared(document)?;
    let page = optional_text(page, "page")?;
    let editor = selected(opened(editor, page), optional_text(selection, "selection")?);
    Ok((editor.page().map(Page::file), editor.selection_identity()))
}

/// A command transaction uses ordinary edits in order and checks only its final
/// candidate. A refused transaction returns the original document; a checker
/// refusal also returns the candidate separately for an editor's draft controls.
pub fn run_commands(
    document: &Value,
    commands: &Value,
    selection: Option<&Value>,
    page: Option<&Value>,
) -> EvalResult<(Value, u64)> {
    run_commands_traced(document, commands, selection, page, &mut |_, _| {})
        .map(|(result, bytes, _)| (result, bytes))
}

/// [`run_commands`], and how the accepted transaction moved identities,
/// its commands' moves composed in order (08 §6.1); a refused transaction
/// moves none. Each command that runs is shown to `observe` with its index
/// as it leaves the candidate, before the final candidate is checked.
pub(crate) fn run_commands_traced(
    document: &Value,
    commands: &Value,
    selection: Option<&Value>,
    page: Option<&Value>,
    observe: &mut dyn FnMut(usize, Ran<'_>),
) -> EvalResult<(Value, u64, IdentityMap)> {
    let (editor, source) = prepared(document)?;
    let Value::Record(original) = document else {
        return Err(EvalError::new("R7006", "The document does not fit `desen::Package`."));
    };
    let Value::List(commands) = commands else {
        return Err(EvalError::new("R7006", "`run-commands` needs a list of commands."));
    };
    let records = commands.iter().map(command_record).collect::<EvalResult<Vec<_>>>()?;
    let selection = optional_text(selection, "selection")?;
    let page = optional_text(page, "page")?;
    let editor = selected(opened(editor, page), selection);
    let mut candidate = editor.clone();
    let mut map = IdentityMap::default();
    let mut written = Vec::<String>::new();
    let mut refusal = None;
    let mut asset_work = 0_u64;
    for (index, record) in records.into_iter().enumerate() {
        asset_work += import_work(&candidate, &record);
        let outcome = read(&record, candidate.document()).and_then(|command| candidate.run(&command));
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(error) => {
                refusal = Some(error);
                break;
            }
        };
        written = written.into_iter().filter_map(|identity| outcome.map.map(&identity)).collect();
        written.extend(outcome.written);
        map.then(&outcome.map);
        let before = candidate.document.clone();
        candidate.context = candidate.asset_context(&outcome.assets);
        candidate.assets = outcome.assets;
        if let Some(document) = outcome.document {
            candidate.document = Rc::new(document);
        }
        let page_before = std::mem::replace(&mut candidate.page, outcome.page);
        candidate.selection = outcome.selection;
        candidate.source_nodes = outcome.source_nodes;
        observe(
            index,
            Ran {
                before: &before,
                after: &candidate.document,
                moves: &outcome.map,
                page_before: page_before.as_ref(),
                page: candidate.page.as_ref(),
                selection: candidate.selection(),
            },
        );
    }
    let mut bytes = editor.canonical_bytes().ok_or_else(unprintable)? + asset_work;
    let mut draft = Value::None;
    if refusal.is_none() {
        candidate.errors = super::validity::Errors::of(candidate.document(), &candidate.context);
        bytes += candidate.canonical_bytes().unwrap_or(0);
        let diagnostics = candidate
            .errors
            .new_since(&editor.errors, &map)
            .into_iter()
            .filter(|diagnostic| diagnostic.code != "D6203" && super::validity::wrote(&written, diagnostic))
            .cloned()
            .collect::<Vec<_>>();
        if !diagnostics.is_empty() {
            draft = document_value(original, source.as_deref(), &editor, &candidate);
            refusal =
                Some(Rejection { message: "The command transaction would add errors.".into(), diagnostics });
        }
    }
    let (next_document, next, moves) = if refusal.is_none() {
        if Rc::ptr_eq(&candidate.document, &editor.document)
            && super::assets::same(&candidate.assets, &editor.assets)
        {
            (document.clone(), &candidate, map)
        } else {
            let document = document_value(original, source.as_deref(), &editor, &candidate);
            remember(&document, &candidate, Some(candidate.document.clone()));
            (document, &candidate, map)
        }
    } else {
        (document.clone(), &editor, IdentityMap::default())
    };
    let (message, diagnostics) =
        refusal.map_or((Value::None, Vec::new()), |error| (Value::text(&error.message), error.diagnostics));
    let fields = [
        ("document", next_document),
        ("draft", draft),
        ("page", next.page().map_or(Value::None, |page| Value::text(&page.file()))),
        ("selection", next.selection_identity().map_or(Value::None, |identity| Value::text(&identity))),
        ("refusal", message),
        ("diagnostics", Value::list(diagnostics.iter().map(diagnostic_value).collect())),
    ];
    Ok((
        Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect::<Record>()),
        bytes,
        moves,
    ))
}

fn import_work(editor: &Editor, command: &Record) -> u64 {
    if symbol(command, "op").as_deref() != Some("add-asset") {
        return 0;
    }
    let file_bytes = match command.get("file") {
        Some(Value::File(file)) => file.bytes().map_or(0, |bytes| bytes.len() as u64),
        _ => 0,
    };
    // Charge actual source input even when import is refused. Existing
    // canonical-check charges remain in the caller, as for every command.
    file_bytes
        + editor.assets.as_ref().map_or(0, |assets| assets.validated_bytes())
        + editor.canonical_bytes().unwrap_or(0)
}

fn document_value(original: &Record, previous: Option<&Package>, before: &Editor, next: &Editor) -> Value {
    let assets = (!super::assets::same(&before.assets, &next.assets))
        .then(|| next.assets.as_ref().map(|assets| assets.values()))
        .flatten();
    let document = with_package_assets_from(original, previous, next.document(), assets);
    crate::check::remember_folder(&document, &next.context);
    document
}

/// The command as a `desen::Command`: a record with every field the type
/// declares, the ones left out `none` (05 §3.8 item 2).
fn command_record(command: &Value) -> EvalResult<Rc<Record>> {
    let types = crate::check::engine_types();
    let ty = Type::Named(TypeName::engine("Command"));
    match crate::eval::convert(command.clone(), &ty, &types) {
        Ok(Value::Record(record)) => Ok(record),
        _ => Err(EvalError::new("R7006", "The command does not fit `desen::Command`.")),
    }
}

/// An optional text argument: `None` for `none`.
fn optional_text<'v>(value: Option<&'v Value>, what: &str) -> EvalResult<Option<&'v str>> {
    match value {
        None => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text)),
        Some(_) => Err(EvalError::new("R7006", format!("`run-command` needs the {what} as a text."))),
    }
}

/// The editor with `page` open, when it names a page of the document;
/// otherwise with the launch page open (08 §8.2 item 2).
fn opened(editor: Editor, page: Option<&str>) -> Editor {
    let Some(page) = page.and_then(Page::from_file) else { return editor };
    match editor.apply(&Command::Open(page)) {
        Ok(opened) => opened,
        Err(_) => editor,
    }
}

/// The editor with an existing native source node selected; an invalid
/// context identity leaves nothing selected.
fn selected(editor: Editor, selection: Option<&str>) -> Editor {
    let Some(identity) = selection else {
        return editor;
    };
    match editor.apply(&Command::SelectNode(identity.to_string())) {
        Ok(selected) => selected,
        Err(_) => editor,
    }
}

fn text(command: &Record, field: &str) -> Option<String> {
    match command.get(field) {
        Some(Value::Text(text)) => Some(text.to_string()),
        _ => None,
    }
}

fn symbol(record: &Record, field: &str) -> Option<Rc<str>> {
    match record.get(field) {
        Some(Value::Symbol(name)) => Some(name.clone()),
        _ => None,
    }
}

fn needs(op: &str, what: &str) -> Rejection {
    Rejection::new(format!("`{op}` needs {what}."))
}

fn not_implemented(construct: &str) -> Rejection {
    Rejection::new(format!("{construct} is not implemented by this engine build."))
}

/// The nodes only tools write (08 §8.3 item 3): the manifest's `version`,
/// `engine` and `renames`, and every vendored node.
fn read_only(identity: &str) -> bool {
    let manifest =
        |rest: &str| identity.strip_prefix("package.dsn#manifest/").is_some_and(|r| r.starts_with(rest));
    manifest("option:version")
        || manifest("option:engine")
        || manifest("renames")
        || identity.starts_with("packages/")
        || identity.starts_with("embedded/")
}

/// Whether `text` is written as an identity of 08 §6.1: a node's file, `#`
/// and its path in the file, or a file's own path.
fn is_identity(text: &str) -> bool {
    match text.split_once('#') {
        Some((file, path)) => file.contains('.') && !path.is_empty(),
        None => text.contains('/') && text.contains('.'),
    }
}

/// Why `op` does not take `target`: a read-only node, a kind of node this
/// engine build does not edit, or no identity at all.
fn unsupported(op: &str, target: &str) -> Rejection {
    if read_only(target) {
        Rejection::new(format!("`{target}` is read-only."))
    } else if is_identity(target) {
        not_implemented(&format!("`{op}` on `{target}`"))
    } else {
        Rejection::new(format!("`{target}` is not the identity of a node."))
    }
}

fn target(command: &Record, op: &str) -> Result<String, Rejection> {
    text(command, "target").ok_or_else(|| needs(op, "a target"))
}

/// A thing's argument or property line, the target of `set` and `remove`.
fn line(command: &Record, op: &str) -> Result<LineRef, Rejection> {
    let target = target(command, op)?;
    LineRef::from_identity(&target).ok_or_else(|| unsupported(op, &target))
}

/// A thing or a page, the target of `delete` and `rename`.
fn thing_or_page(command: &Record, op: &str) -> Result<Target, Rejection> {
    let target = target(command, op)?;
    if let Some(page) = Page::from_file(&target) {
        return Ok(Target::Page(page));
    }
    ThingRef::from_identity(&target).map(Target::Thing).ok_or_else(|| unsupported(op, &target))
}

/// `area(page)`, `inside(T)`, `before(S)` or `after(S)` (08 §8.3 item 4).
fn placement(command: &Record, op: &str) -> Result<Placement, Rejection> {
    let Some(Value::Record(placement)) = command.get("placement") else {
        return Err(needs(op, "a placement"));
    };
    let at = symbol(placement, "at").unwrap_or_else(|| Rc::from(""));
    let target = text(placement, "target").unwrap_or_default();
    let thing = || ThingRef::from_identity(&target).ok_or_else(|| unsupported(op, &target));
    match &*at {
        "area" => Page::from_file(&target).map(Placement::Area).ok_or_else(|| {
            Rejection::new(format!(
                "`{target}` is not a page; `area` names an authoring workspace by its file."
            ))
        }),
        "inside" => Ok(Placement::Inside(thing()?)),
        "before" => Ok(Placement::Before(thing()?)),
        "after" => Ok(Placement::After(thing()?)),
        _ => Err(needs(op, "a placement")),
    }
}

fn coordinates(command: &Record, op: &str) -> Result<CanvasPlacement, Rejection> {
    let number = |field: &str| match command.get(field) {
        Some(Value::Number(value)) if value.is_finite() => Ok(*value),
        _ => Err(needs(op, &format!("a finite `{field}` coordinate"))),
    };
    Ok(CanvasPlacement { x: number("x")?, y: number("y")? })
}

/// `create(kind, name, type)` makes an authoring source or declaration.
/// Without a name it takes the engine's (08 §8.7 item 2).
fn create(command: &Record, document: &Package) -> Result<Command, Rejection> {
    let kind = match symbol(command, "kind").as_deref() {
        Some("page") => CreateKind::Page,
        Some("template") => CreateKind::Template,
        Some("type") => CreateKind::Type,
        Some("contract-type") => CreateKind::ContractType,
        Some("action-member") => CreateKind::ActionMember,
        Some("data-member") => CreateKind::DataMember,
        Some("collection") => CreateKind::Collection,
        Some(other) => return Err(not_implemented(&format!("`create` of a `{other}`"))),
        None => return Err(needs("create", "a kind")),
    };
    let name = text(command, "name").unwrap_or_else(|| names::create_name(document, kind, None));
    if matches!(kind, CreateKind::ActionMember | CreateKind::DataMember | CreateKind::Collection) {
        let ty =
            command.get("type").filter(|ty| !ty.is_none()).ok_or_else(|| needs("create", "a type node"))?;
        return Ok(Command::CreateTyped(kind, name, ty.clone()));
    }
    if command.get("type").is_some_and(|ty| !ty.is_none()) {
        return Err(Rejection::new(format!("A `{}` is created without a type.", kind.label())));
    }
    Ok(Command::Create(kind, name))
}

/// The editor command a `desen::Command` names (08 §8.3), on `document`.
fn read(command: &Record, document: &Package) -> Result<Command, Rejection> {
    let op = symbol(command, "op").unwrap_or_else(|| Rc::from(""));
    if &*op == "rename" {
        let identity = target(command, "rename")?;
        if super::state::recognizes(&identity) {
            return Ok(Command::RenameDeclaration(
                identity,
                text(command, "name").ok_or_else(|| needs("rename", "a name"))?,
            ));
        }
    }
    if matches!(&*op, "set" | "remove" | "delete" | "rename") {
        let identity = target(command, &op)?;
        if super::declaration::recognizes(&identity) || super::collection::recognizes(&identity) {
            return match &*op {
                "set" => Ok(Command::SetDeclaration(
                    identity,
                    command.get("value").cloned().unwrap_or(Value::None),
                )),
                "remove" => Ok(Command::RemoveDeclaration(identity)),
                "delete" => Ok(Command::DeleteDeclaration(identity)),
                "rename" => Ok(Command::RenameDeclaration(
                    identity,
                    text(command, "name").ok_or_else(|| needs("rename", "a name"))?,
                )),
                _ => Err(not_implemented(&format!("The command `{op}`"))),
            };
        }
    }
    match &*op {
        "add-asset" => {
            let folder = symbol(command, "folder").ok_or_else(|| needs("add-asset", "a folder"))?;
            let name = text(command, "name").ok_or_else(|| needs("add-asset", "an explicit asset name"))?;
            let variant = text(command, "variant");
            let Some(Value::File(file)) = command.get("file") else {
                return Err(needs("add-asset", "the actual supplied file"));
            };
            Ok(Command::AddAsset { folder: folder.to_string(), name, variant, file: file.clone() })
        }
        "open" => {
            let target = target(command, "open")?;
            Page::from_file(&target).map(Command::Open).ok_or_else(|| {
                Rejection::new(format!(
                    "`{target}` is not a page; `open` names an authoring workspace by its file."
                ))
            })
        }
        "select" => match text(command, "target") {
            None => Ok(Command::Select(None)),
            Some(target) => Ok(Command::SelectNode(target)),
        },
        "add" => {
            let placement = placement(command, "add")?;
            let position = if ["x", "y"].iter().any(|field| command.get(field).is_some_and(|v| !v.is_none()))
            {
                Some(coordinates(command, "add")?)
            } else {
                None
            };
            Ok(match (text(command, "name"), position) {
                (Some(name), position) => Command::AddNamed(placement, name, position),
                (None, Some(position)) => Command::AddPlaced(placement, position),
                (None, None) => Command::Add(placement),
            })
        }
        "set" => {
            Ok(Command::Set(line(command, "set")?, command.get("value").cloned().unwrap_or(Value::None)))
        }
        "remove" => Ok(Command::Remove(line(command, "remove")?)),
        "move" => {
            let target = target(command, "move")?;
            if super::collection::recognizes(&target) {
                let Some(Value::Record(placement)) = command.get("placement") else {
                    return Err(needs("move", "a placement"));
                };
                let before = match symbol(placement, "at").as_deref() {
                    Some("before") => true,
                    Some("after") => false,
                    _ => {
                        return Err(Rejection::new(
                            "An entry moves `before` or `after` another entry of its collection.",
                        ));
                    }
                };
                let sibling = text(placement, "target").unwrap_or_default();
                return Ok(Command::MoveDeclaration(target, before, sibling));
            }
            let thing = ThingRef::from_identity(&target).ok_or_else(|| unsupported("move", &target))?;
            Ok(Command::Move(thing, placement(command, "move")?))
        }
        "delete" => Ok(Command::Delete(thing_or_page(command, "delete")?)),
        "rename" => {
            let target = thing_or_page(command, "rename")?;
            let name = match text(command, "name") {
                Some(name) => name,
                None => names::engine_name(document, &target)
                    .ok_or_else(|| Rejection::new(format!("There is no `{}`.", target.identity())))?,
            };
            Ok(Command::Rename(target, name))
        }
        "create" => create(command, document),
        "set-entry" => Ok(Command::SetEntry(text(command, "target"))),
        "place" => {
            let target = target(command, "place")?;
            let thing = ThingRef::from_identity(&target).ok_or_else(|| unsupported("place", &target))?;
            Ok(Command::Place(thing, coordinates(command, "place")?))
        }
        // duplicate, add-asset, fix, undo and redo
        other => Err(not_implemented(&format!("The command `{other}`"))),
    }
}
