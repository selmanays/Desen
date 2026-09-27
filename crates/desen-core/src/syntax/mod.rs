//! The language front end: lexer, parser, the document model, note
//! attachment, normal form and the canonical printer (spec 01, 08 §1–§5).

pub mod document;
pub(crate) mod lexer;
pub mod node;
pub mod normal;
pub(crate) mod notes;
pub(crate) mod order;
pub(crate) mod parser;
pub mod printer;

use std::collections::BTreeMap;

use crate::diag::{Diagnostic, Edit, Fix, Location, Related, sort_and_dedup};
use crate::value::Value;
use document::{File, FileKind, Package, ThingTree};
pub use printer::{
    Span, SpanKind, format_file, format_file_spans, format_value, format_value_spans, span_addr,
};

/// Builder methods for a boxed diagnostic; the front end boxes its errors
/// because a parse error is rare and `Diagnostic` is large.
pub(crate) trait BoxedDiagnostic {
    fn with_fix(self, fix: Fix) -> Self;
    fn with_related(self, related: Related) -> Self;
}

impl BoxedDiagnostic for Box<Diagnostic> {
    fn with_fix(mut self, fix: Fix) -> Self {
        self.fixes.push(fix);
        self
    }

    fn with_related(mut self, related: Related) -> Self {
        self.related.push(related);
        self
    }
}

/// The major version of the language this engine reads (09 §8).
pub const LANGUAGE: u32 = 1;

/// The largest `.dsn` file (02 §2.6).
const MAX_DSN_BYTES: usize = 1 << 20;

/// Decodes UTF-8 up to the first invalid byte; the flag says the text was
/// cut short there (D0010 is reported when the lexer reaches that point).
fn decode(bytes: &[u8]) -> (Vec<char>, bool) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.chars().collect(), false),
        Err(error) => {
            let valid = bytes.get(..error.valid_up_to()).unwrap_or(&[]);
            let text = std::str::from_utf8(valid).unwrap_or_default();
            (text.chars().collect(), true)
        }
    }
}

/// The fixed header mini-reader (01 §7.14): the first line of
/// `package.dsn` is exactly `desen N` and a line end. Returns the major and
/// the number of characters the header takes.
fn read_header(chars: &[char], invalid_utf8: bool, file: &str) -> Result<(u32, usize), Box<Diagnostic>> {
    let line_end = chars.iter().position(|&c| c == '\n');
    let line: &[char] = match line_end {
        Some(end) => chars.get(..end).unwrap_or(&[]),
        None => chars,
    };
    let text: String = line.iter().collect();
    let body = text.strip_suffix('\r').unwrap_or(&text);
    let width = line.len() as u32;
    let malformed = || {
        Box::new(
            Diagnostic::new("D0114", "The first line of `package.dsn` must be `desen N`, like `desen 1`.")
                .in_file(file)
                .at(Location { line: 1, column: 1, end_line: 1, end_column: width + 1 }),
        )
    };
    if line_end.is_none() && invalid_utf8 {
        return Err(Box::new(
            Diagnostic::new("D0010", "The file is not valid UTF-8.")
                .in_file(file)
                .at(Location::point(1, width + 1)),
        ));
    }
    if chars.first() == Some(&'\u{FEFF}') {
        let location = Location { line: 1, column: 1, end_line: 1, end_column: 2 };
        return Err(Box::new(
            Diagnostic::new("D0010", "A byte-order mark is only allowed inside a text.")
                .in_file(file)
                .at(location)
                .with_fix(Fix {
                    label: "Delete the byte-order mark".to_string(),
                    edits: vec![Edit::replace_text(file, location, "")],
                }),
        ));
    }
    let Some(digits) = body.strip_prefix("desen ") else {
        return Err(malformed());
    };
    let well_formed = line_end.is_some()
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));
    if !well_formed {
        return Err(malformed());
    }
    let major = digits.parse::<u32>().ok();
    match major {
        Some(LANGUAGE) => Ok((LANGUAGE, line.len() + 1)),
        _ => Err(Box::new(
            Diagnostic::new("D6009", format!("This engine runs language {LANGUAGE}, not language {digits}."))
                .in_file(file)
                .at(Location { line: 1, column: 7, end_line: 1, end_column: width + 1 }),
        )),
    }
}

/// The D6001 of a package entry that is not a regular file (02 §2.2).
pub fn not_regular_entry(path: &str) -> Diagnostic {
    Diagnostic::new("D6001", format!("`{path}` is not a regular file.")).in_file(path)
}

/// Parses one `.dsn` file of a package; the grammar is chosen by `path`
/// (01 §6.2). The declaration name must equal the file stem (D6004).
pub fn parse_file(path: &str, text: &[u8]) -> (Option<File>, Vec<Diagnostic>) {
    let Some((kind, stem)) = FileKind::of_path(path) else {
        return (
            None,
            vec![Diagnostic::new("D6001", format!("`{path}` is not a file of a package.")).in_file(path)],
        );
    };
    if text.len() > MAX_DSN_BYTES {
        return (None, vec![Diagnostic::new("D6008", "A `.dsn` file is at most 1 MiB.").in_file(path)]);
    }
    let (chars, invalid) = decode(text);
    let result = if kind == FileKind::Package {
        read_header(&chars, invalid, path).and_then(|(major, skip)| {
            let rest = chars.get(skip..).unwrap_or(&[]);
            parser::parse_chars(rest, invalid, path, kind, 2).map(|file| match file {
                File::Package { manifest, .. } => File::Package { language: major, manifest },
                other => other,
            })
        })
    } else {
        parser::parse_chars(&chars, invalid, path, kind, 1)
    };
    match result {
        Ok(file) => match declaration_name(&file) {
            Some(name)
                if kind != FileKind::Package
                    && kind != FileKind::Contract
                    && kind != FileKind::Types
                    && name != stem =>
            {
                let d = Diagnostic::new(
                    "D6004",
                    format!("The declaration `{name}` must be in a file named `{name}.dsn`."),
                )
                .in_file(path)
                .with_fix(Fix {
                    label: format!("Rename the file to `{name}.dsn`"),
                    edits: vec![Edit {
                        op: crate::diag::EditOp::RenameFile,
                        target: path.to_string(),
                        value: None,
                        field: None,
                        index: None,
                        name: Some(match path.rsplit_once('/') {
                            Some((folder, _)) => format!("{folder}/{name}.dsn"),
                            None => format!("{name}.dsn"),
                        }),
                        location: None,
                    }],
                });
                (None, vec![d])
            }
            _ => (Some(file), Vec::new()),
        },
        Err(d) => (None, vec![*d]),
    }
}

fn declaration_name(file: &File) -> Option<String> {
    match file {
        File::Variables(c) => Some(c.name.clone()),
        File::Sample(s) => Some(s.name.clone()),
        File::Thing(tree) => tree.root().map(|t| t.name.clone()),
        _ => None,
    }
}

fn is_hidden(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

const WINDOWS_DEVICES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9",
    "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// What is wrong with `stem` as the name of a declaration file at `path`,
/// apart from a letter-case clash with another file (02 §2): D6001 for a
/// stem that is not a NAME, D6005 for one no file system can hold.
pub(crate) fn stem_error(path: &str, stem: &str) -> Option<Diagnostic> {
    if !lexer::is_name(stem) {
        return Some(Diagnostic::new("D6001", format!("`{stem}` is not a name.")).in_file(path));
    }
    let folded = stem.to_ascii_lowercase();
    if stem.len() > 64 || WINDOWS_DEVICES.contains(&folded.as_str()) {
        return Some(Diagnostic::new("D6005", format!("`{stem}` cannot be a file name.")).in_file(path));
    }
    None
}

/// `parse-package` (08 §1.1): parses a package's files into its document.
/// Files under `assets/`, `packages/` and `embedded/` are not read by this
/// front end. A file that fails to parse is left out of the document; the
/// document is `None` only when `package.dsn` is missing or does not parse.
pub fn parse_package(files: &[(String, Vec<u8>)]) -> (Option<Package>, Vec<Diagnostic>) {
    parse_folder(files, &[])
}

/// `parse_package` for a package folder that also holds `not_regular`
/// entries (symbolic links, devices), which no reader follows or reads.
/// Each is D6001 wherever it is (02 §2.2) and, like a file that does not
/// parse, is left out of the document; a non-regular `package.dsn` is not
/// also reported missing (10 §2.5 item 4).
pub fn parse_folder(
    files: &[(String, Vec<u8>)],
    not_regular: &[String],
) -> (Option<Package>, Vec<Diagnostic>) {
    let mut diagnostics: Vec<Diagnostic> =
        not_regular.iter().filter(|path| !is_hidden(path)).map(|path| not_regular_entry(path)).collect();
    let mut parsed: BTreeMap<String, File> = BTreeMap::new();
    let mut stems: BTreeMap<(u8, String), String> = BTreeMap::new();
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, bytes) in sorted {
        if is_hidden(path) || ["assets/", "packages/", "embedded/"].iter().any(|p| path.starts_with(p)) {
            continue;
        }
        if let Some((kind, stem)) = FileKind::of_path(path)
            && !matches!(kind, FileKind::Package | FileKind::Contract | FileKind::Types)
        {
            if let Some(d) = stem_error(path, stem) {
                diagnostics.push(d);
                continue;
            }
            let group = match kind {
                FileKind::Screen | FileKind::Template => 0,
                FileKind::Variables => 1,
                _ => 2,
            };
            let folded = stem.to_ascii_lowercase();
            if let Some(first) = stems.get(&(group, folded.clone())) {
                diagnostics.push(
                    Diagnostic::new("D6005", format!("`{stem}` differs from `{first}` only in letter case."))
                        .in_file(path.as_str()),
                );
                continue;
            }
            stems.insert((group, folded), stem.to_string());
        }
        let (file, mut found) = parse_file(path, bytes);
        diagnostics.append(&mut found);
        if let Some(file) = file {
            parsed.insert(path.clone(), file);
        }
    }
    if !files.iter().any(|(path, _)| path == "package.dsn") && !not_regular.iter().any(|p| p == "package.dsn")
    {
        diagnostics
            .push(Diagnostic::new("D6007", "The package has no `package.dsn`.").in_file("package.dsn"));
    }
    sort_and_dedup(&mut diagnostics);
    let Some(File::Package { language, manifest }) = parsed.remove("package.dsn") else {
        return (None, diagnostics);
    };
    let mut package = Package {
        language,
        manifest,
        contract: None,
        types: None,
        variables: BTreeMap::new(),
        screens: BTreeMap::new(),
        templates: BTreeMap::new(),
        samples: BTreeMap::new(),
    };
    for (path, file) in parsed {
        let kind = FileKind::of_path(&path).map(|(kind, _)| kind);
        match (kind, file) {
            (_, File::Contract(contract)) => package.contract = Some(contract),
            (_, File::Types(types)) => package.types = Some(types),
            (_, File::Variables(collection)) => {
                package.variables.insert(collection.name.clone(), collection);
            }
            (_, File::Sample(sample)) => {
                package.samples.insert(sample.name.clone(), sample);
            }
            (Some(FileKind::Screen), File::Thing(tree)) => insert_tree(&mut package.screens, tree),
            (_, File::Thing(tree)) => insert_tree(&mut package.templates, tree),
            (_, File::Package { .. }) => {}
        }
    }
    (Some(package), diagnostics)
}

fn insert_tree(map: &mut BTreeMap<String, ThingTree>, tree: ThingTree) {
    if let Some(name) = tree.root().map(|t| t.name.clone()) {
        map.insert(name, tree);
    }
}

/// `format-package` (08 §5.4): the canonical files of a document, by path.
/// Empty when any node has no normal form (08 §5.2).
pub fn format_package(package: &Package) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut add = |path: String, file: File| -> bool {
        match format_file(&file) {
            Some(text) => {
                files.push((path, text));
                true
            }
            None => false,
        }
    };
    let mut ok = add(
        "package.dsn".to_string(),
        File::Package { language: package.language, manifest: package.manifest.clone() },
    );
    if let Some(contract) = &package.contract {
        ok &= add("contract.dsn".to_string(), File::Contract(contract.clone()));
    }
    if let Some(types) = &package.types {
        ok &= add("types.dsn".to_string(), File::Types(types.clone()));
    }
    for (name, collection) in &package.variables {
        ok &= collection.name == *name
            && add(format!("variables/{name}.dsn"), File::Variables(collection.clone()));
    }
    for (folder, map) in [("screens", &package.screens), ("templates", &package.templates)] {
        for (name, tree) in map {
            ok &= tree.root().is_some_and(|t| t.name == *name)
                && add(format!("{folder}/{name}.dsn"), File::Thing(tree.clone()));
        }
    }
    for (name, sample) in &package.samples {
        ok &= sample.name == *name && add(format!("samples/{name}.dsn"), File::Sample(sample.clone()));
    }
    if !ok {
        return Vec::new();
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

fn single(source: &str, what: parser::Single<'_>) -> Result<parser::SingleResult, Vec<Diagnostic>> {
    parser::parse_single(source, what).map_err(|d| vec![*d])
}

/// `parse-value(key, source)` (01 §7.17 item 1): reads `source` as the value
/// of a line with `key`; a one-segment key reads an argument value.
pub fn parse_value(key: &str, source: &str) -> Result<Value, Vec<Diagnostic>> {
    match single(source, parser::Single::Value(key))? {
        parser::SingleResult::Value(value) => Ok(value),
        parser::SingleResult::Key(_) => Err(Vec::new()),
    }
}

/// `parse-key(source)` (01 §7.17 item 2): the canonical key text.
pub fn parse_key(source: &str) -> Result<String, Vec<Diagnostic>> {
    match single(source, parser::Single::Key)? {
        parser::SingleResult::Key(key) => Ok(key),
        parser::SingleResult::Value(_) => Err(Vec::new()),
    }
}

/// `parse-expr(source)` (01 §7.17 item 3).
pub fn parse_expr(source: &str) -> Result<Value, Vec<Diagnostic>> {
    match single(source, parser::Single::Expr)? {
        parser::SingleResult::Value(value) => Ok(value),
        parser::SingleResult::Key(_) => Err(Vec::new()),
    }
}
