//! What an agent reads before it designs: one ontology-first policy, the
//! text of each work mode, the usage of the authoring tool, and a published
//! reference cut from the SDK's own documents.
//!
//! The policy, the modes and the usage make the MCP instructions; the
//! policy, the usage and the host's note make the tool's description, so a
//! client that does not forward the instructions still reads the rules. The
//! reference is for a host's own system prompt; the MCP lifecycle does not
//! serve it.
//!
//! The documents are compiled in from `docs/`, which the SDK archive keeps
//! beside `crates/`, so a host reads the reference of the SDK it was built
//! with. Each section lies between two headings that must each occur
//! exactly once, and each property row must occur exactly once; a renamed
//! or repeated heading fails closed instead of sending a wrong excerpt.

use std::fmt;

use desen_core::authoring::{DeclarationKind, ScopeMode};

/// The policy every agent follows, whichever host serves it.
pub const POLICY: &str = "You design in Desen through the authoring tool, desen_authoring. \
Use only the methods and command kinds its capabilities advertise. \
Read before you edit: call capabilities, then outline for the pages, templates, variables collections, types and contract members, and subtree for the exact lines of a node; use inspect, options and value-controls when you need more. \
Edit with preview, then apply that proposal with expected_revision copied from the latest response; batch related commands into one atomic transaction and use each returned revision thereafter. A preview adds nothing to the accepted document. \
A thing's name identifies it; it creates no built-in widget, appearance, text, input or behavior. \
Author every property as an explicit ontology property row, such as layout.flow or content.text.value. \
Never collect literal properties into structure.spread: spread is the general language behavior for data-driven maps, and the checker warns about a spread map of constants (D2113) and about a spread key an explicit line always overrides (D2114). \
Every add, create and rename gives a meaningful English name: things in kebab-case (login-form), types capitalized, VAR names without hyphens (01 §4.1); an engine name such as thing-3 never stays. \
Visible text, such as a button's label, is in the language of the designer's request. \
Keep identities stable: edit, move and rename what exists; never delete a thing to create it again. \
A repeated part becomes one template whose instances carry their differences as parameters and slots; review blocks repeated structures and subtrees that copy a template's structure without being its instances. \
An interactive thing carries real interaction handlers and accessibility rows. \
A Screen root has an authored size and layout; its size is never fill. \
Design values come from tokens: in new work first create colour, spacing, radius and typography collections (create kind collection with a type, then set variables/<c>.dsn#<c>/scope to {strict:true,paths:[...]} and set #<c>/entry:<path> values); type template parameters var(c); use the var(c.e) tokens that options and value-controls offer, and never write a literal on a path a collection's scope covers. \
Never weaken the token policy the session opened with (policy-weakened): keep strict scopes, the paths they cover, collection types, used entries and parameter ranges and var(c) limits. \
Import tokens with tokens-import only from DTCG text the designer supplied, then apply its proposal; never fabricate token files. \
Finish only when changes reports the work in closed checkpoints with nothing pending (review clean, runnable) and check is clean (valid and runnable); prose alone edits nothing. \
Never put credentials in a document or a tool request.";

/// What every work scope shares, before the text of its mode.
pub const SCOPE: &str = "The session enforces the work scope it was opened with, on every preview and apply, by the structural difference of each candidate; this text describes the scope and grants nothing. \
A refused candidate (out-of-scope or policy-weakened) changes nothing and never widens the scope. \
What the session itself added since open, it owns: later edits may change anything inside it, its own collections and parameters included. \
Collections are edited with the general commands on variables/<c>.dsn identities: create kind collection, set and remove #<c>/type, #<c>/axis, #<c>/scope, #<c>/entry:<path> and #<c>/entry:<path>/mode:<m>, rename and delete.";

/// The tool's usage: how each method is called.
pub const USAGE: &str = "Call desen_authoring with request {\"api\":1,\"method\":\"capabilities\"} first; the tool forwards the shared Desen authoring API, and its method enum lists the methods this host offers, as capabilities does. Every request carries api and method. \
Open with {api:1,method:\"open\",files:{\"package.dsn\":\"...\",\"pages/home.dsn\":\"...\"},scope:{mode,roots?}} unless the host has opened the document; a session opened with a scope opens no other. \
inspect, check, format, review, outline, changes and change-set need only api and method. \
outline is a bounded summary of pages, templates, collections, types and contract members; subtree takes target, a node identity or .dsn path. \
changes takes after? and returns {sequence,acknowledged,checkpoints,pending}: the verified checkpoints after that sequence and what still waits; after defaults to acknowledged, the last checkpoint a host saved and acknowledged (0 before one), and an earlier one is acknowledged-checkpoint. change-set composes the checkpoints held after the last acknowledged save, or after open before one. An apply the journal cannot hold is refused with journal-full before it is accepted: its message says whether a host's save frees room or the transaction must be smaller. \
options takes query:{name,target?,level?,kind?}; value-controls takes target. \
preview/apply take expected_revision from the latest response and commands:[{op,target?,value?,name?,...}]; every add, create and rename takes a non-empty name. \
preview returns a proposal token; apply that exact token with expected_revision and no command fields. \
Complete free inputs with complete:{query,input,text,expected_revision}. \
Typed drafts use builder-start:{target,expected_revision}, builder-answer:{builder,choice,text?,expected_revision}, builder-finish:{builder,expected_revision}. \
Browse references with builder-references:{builder,path:[],expected_revision}; append only returned entry IDs to path to open that prefix's fields. Browsing changes no draft. builder-use-reference:{builder,path,expected_revision} uses a terminal only when usable is true and returns the next builder token. \
Reference operations are offered IDs too: builder-reference-operation:{builder,path,operation,expected_revision} asks an index/selector operand or a concrete call argument pack through builder-answer. Calls use only their offered signature and typed parameter questions; no argument is implicitly authored from a completion witness. Keep its fresh token. When answered, builder-references with path:[] starts at that private prefix, whose members can be opened before Use. Selector values are independently typed and compared by overlap, not required to assign to the field type. builder-reference-back:{builder,path,expected_revision} returns to the parent; builder-reference-cancel:{builder,expected_revision} preserves the main draft. Neither accepts raw expression text. \
Copy returned revisions and opaque builder/choice/proposal identifiers exactly. \
Source values can use {\"$desen\":\"...\"} and type nodes {\"$type\":\"...\"}; JSON strings in any-valued slots are text. \
Unsupported language and runtime features are not promised; check the actual capabilities and errors. \
The prompt desen-work gives a work's mode, its exact scope and the designer's request.";

/// The rule of one work mode's roots, which the session enforces. What a
/// scope may add outside them is [`additions`]'s: [`work`] gives both.
pub fn mode(mode: ScopeMode) -> &'static str {
    match mode {
        ScopeMode::New => {
            "Mode `new` (new work): the roots are what the host opened for the work, the opening skeleton (manifest and first page) of an empty project, or none for new work in an existing project. \
A change is allowed inside a root, inside what the session added, or as a new declaration the scope may add; a declaration the opened document already had changes only within a root."
        }
        ScopeMode::Existing => {
            "Mode `existing` (an existing project): the root is the whole package, so every change is within the scope; it takes no roots and no additions."
        }
        ScopeMode::Selection => {
            "Mode `selection` (the selected area): the roots are the selected identities. \
A change is allowed inside a root, inside what the session added, or as a new declaration the scope may add. \
Renaming, moving or deleting outside the selection is refused, and so is a rename's reference rewrite or a move's destination outside it; selecting an instance does not cover its template's definition."
        }
    }
}

/// A new declaration of `kind`, as the scope texts name it.
pub fn addition(kind: DeclarationKind) -> &'static str {
    match kind {
        DeclarationKind::Page => "a new page",
        DeclarationKind::Template => "a new template",
        DeclarationKind::Type => "a new type",
        DeclarationKind::Collection => "a new variables collection",
        DeclarationKind::Token => "a new token entry of an existing collection",
    }
}

/// What a scope whose additions are `kinds` may add outside its roots,
/// and only that.
pub fn additions(kinds: &[DeclarationKind]) -> String {
    if kinds.is_empty() {
        return "Outside the roots it may add no new declaration.".to_string();
    }
    let added: Vec<&str> = kinds.iter().map(|kind| addition(*kind)).collect();
    format!("Outside the roots it may add only: {}.", added.join(", "))
}

/// The text of a work in `mode` whose scope adds `kinds`: the mode's rule
/// and what it may add. An `existing` scope's root is the whole package,
/// so it names no additions.
pub fn work(mode: ScopeMode, kinds: &[DeclarationKind]) -> String {
    match mode {
        ScopeMode::Existing => self::mode(mode).to_string(),
        ScopeMode::New | ScopeMode::Selection => format!("{} {}", self::mode(mode), additions(kinds)),
    }
}

/// The instructions an MCP server gives at `initialize`: the policy, every
/// work mode with the additions core gives it when `open` lists none, the
/// tool's usage, and the host's `note`.
pub fn instructions(note: &str) -> String {
    let modes: Vec<String> =
        ScopeMode::ALL.into_iter().map(|mode| work(mode, &mode.default_additions())).collect();
    let scope = format!(
        "{SCOPE}\nEach mode names what it may add when `open` lists no additions.\n{}",
        modes.join("\n")
    );
    paragraphs(&[POLICY, &scope, USAGE, note])
}

/// The tool's description: the policy first, then the usage and the host's
/// `note`, from the same texts as the instructions.
pub fn description(note: &str) -> String {
    paragraphs(&[POLICY, USAGE, note])
}

fn paragraphs(parts: &[&str]) -> String {
    parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join("\n\n")
}

/// One document the reference reads, by its path below `docs/`.
#[derive(Clone, Copy)]
pub(crate) struct Document {
    pub(crate) path: &'static str,
    pub(crate) text: &'static str,
}

const API: Document =
    Document { path: "authoring-api.md", text: include_str!("../../../docs/authoring-api.md") };
const THINGS: Document =
    Document { path: "language/03-things.md", text: include_str!("../../../docs/language/03-things.md") };
const EDITOR: Document = Document {
    path: "language/08-document-editor.md",
    text: include_str!("../../../docs/language/08-document-editor.md"),
};
const GEOMETRY: Document = Document {
    path: "language/schema/01-geometry-layout.md",
    text: include_str!("../../../docs/language/schema/01-geometry-layout.md"),
};
const APPEARANCE: Document = Document {
    path: "language/schema/02-appearance-content.md",
    text: include_str!("../../../docs/language/schema/02-appearance-content.md"),
};
const INPUT: Document = Document {
    path: "language/schema/03-interaction-input.md",
    text: include_str!("../../../docs/language/schema/03-interaction-input.md"),
};
const STRUCTURE: Document = Document {
    path: "language/schema/05-motion-responsive-system-structure.md",
    text: include_str!("../../../docs/language/schema/05-motion-responsive-system-structure.md"),
};

/// The reference's sections: a document and the headings that start and
/// end each one. Things and their names, templates, instances, parameters,
/// slots, spread and screens come from 03; identities, commands and names
/// from 08.
pub(crate) const SECTIONS: [(Document, &str, &str); 8] = [
    (THINGS, "## 1. Thing", "### 1.4 Site"),
    (THINGS, "## 2. Template", "## 5. Handler birleşimi"),
    (THINGS, "## 7. Slot'lar", "## 8. `structure.each`"),
    (THINGS, "## 9. `structure.spread`", "## 10. Recursion"),
    (THINGS, "## 12. Screen'ler", "## 13. Entry"),
    (EDITOR, "### 6.1 Belge identity'leri", "### 6.2 Runtime identity'leri"),
    (EDITOR, "### 8.3 Komutlar", "### 8.4 Geçerlilik"),
    (EDITOR, "### 8.7 Adlar", "### 8.8 History"),
];

/// The reference's property rows, each table with its document's header.
pub(crate) const ROWS: [(Document, &[&str]); 4] = [
    (GEOMETRY, &["geometry.size.width", "geometry.size.height", "layout.flow"]),
    (APPEARANCE, &["appearance.fill.color", "content.text.value"]),
    (
        INPUT,
        &[
            "interaction.pointer.click",
            "interaction.gesture.tap",
            "input",
            "input.value",
            "input.type",
            "input.placeholder",
        ],
    ),
    (
        STRUCTURE,
        &[
            "structure.screen",
            "structure.template",
            "structure.parameters",
            "structure.spread",
            "accessibility.role",
            "accessibility.label",
        ],
    ),
];

/// A heading or row the reference needs that a document does not have
/// exactly once, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceError {
    /// The document, by its path below `docs/`.
    pub document: &'static str,
    /// The heading or row.
    pub marker: String,
}

impl fmt::Display for ReferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "docs/{} does not have `{}` exactly once, in order", self.document, self.marker)
    }
}

impl std::error::Error for ReferenceError {}

/// The published reference of the SDK this crate was built with: the
/// authoring API, the sections of the language an agent writes, and the
/// property rows it uses most. It fails rather than send an excerpt whose
/// headings or rows moved.
pub fn reference() -> Result<String, ReferenceError> {
    let mut parts = vec![
        "Published reference from the Desen SDK follows. The actual advertised capabilities define the supported subset.",
        API.text,
    ];
    for (document, start, end) in SECTIONS {
        parts.push(section(document, start, end)?);
    }
    let rows =
        ROWS.iter().map(|(document, keys)| self::rows(*document, keys)).collect::<Result<Vec<_>, _>>()?;
    let mut reference = parts.join("\n\n");
    reference.push_str(
        "\n\nSelected published property rows follow (geometry and layout, appearance and content, interaction and input, structure and accessibility).",
    );
    for table in rows {
        reference.push_str("\n\n");
        reference.push_str(&table);
    }
    Ok(reference)
}

fn missing(document: Document, marker: &str) -> ReferenceError {
    ReferenceError { document: document.path, marker: marker.to_string() }
}

/// The text from the heading `start` up to the heading `end`.
pub(crate) fn section(document: Document, start: &str, end: &str) -> Result<&'static str, ReferenceError> {
    let at = |marker: &str| match document.text.match_indices(marker).collect::<Vec<_>>()[..] {
        [(index, _)] => Ok(index),
        _ => Err(missing(document, marker)),
    };
    let (first, last) = (at(start)?, at(end)?);
    if first >= last {
        return Err(missing(document, end));
    }
    document.text.get(first..last).ok_or_else(|| missing(document, start))
}

/// The table rows of `keys` under the document's first table header.
pub(crate) fn rows(document: Document, keys: &[&str]) -> Result<String, ReferenceError> {
    let mut lines = document.text.lines();
    let header =
        lines.find(|line| line.starts_with("| path |")).ok_or_else(|| missing(document, "| path |"))?;
    let separator = lines
        .next()
        .filter(|line| line.starts_with("|---") || line.starts_with("| ---"))
        .ok_or_else(|| missing(document, "|---"))?;
    let mut selected = vec![header, separator];
    for key in keys {
        let prefix = format!("| `{key}` |");
        match document.text.lines().filter(|line| line.starts_with(prefix.as_str())).collect::<Vec<_>>()[..] {
            [row] => selected.push(row),
            _ => return Err(missing(document, &prefix)),
        }
    }
    Ok(selected.join("\n"))
}
