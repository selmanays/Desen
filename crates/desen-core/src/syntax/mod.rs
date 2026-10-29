//! The language front end: lexer, parser, the document model, note
//! attachment, normal form, the canonical printer, package folders and
//! document identities with their line map (spec 01, 02 §1–§2, 08 §1–§6).

pub mod document;
pub mod folder;
pub mod identity;
pub(crate) mod lexer;
pub mod lines;
pub mod node;
pub mod normal;
pub(crate) mod notes;
pub(crate) mod order;
pub(crate) mod parser;
pub mod printer;
pub(crate) mod source;
pub(crate) mod svg_path;
mod zero;
pub(crate) use zero::document_zero;

use crate::diag::{Diagnostic, Edit, Fix, Location, Related};
use crate::value::Value;
use document::{File, FileKind, Package};
pub(crate) use folder::stem_error;
pub use folder::{parse_folder, parse_package, read_folder};
pub use lexer::is_pkgref;
pub use printer::{
    Span, SpanKind, format_file, format_file_spans, format_type, format_value, format_value_spans, span_addr,
};
pub(crate) use printer::{format_interpolation_part, format_pattern};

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
        File::Page(page) => Some(page.name.clone()),
        File::Sample(s) => Some(s.name.clone()),
        File::Thing(tree) => tree.root().map(|t| t.name.clone()),
        _ => None,
    }
}

/// `format-package` (08 §5.4): the canonical `.dsn` files of a document,
/// by path. Empty when any node has no normal form (08 §5.2).
pub fn format_package(package: &Package) -> Vec<(String, String)> {
    lines::print_package(package).map(|printed| printed.files).unwrap_or_default()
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

/// Reads a declaration type using the same grammar as contract results and fields.
pub fn parse_type(source: &str) -> Result<Value, Vec<Diagnostic>> {
    match single(source, parser::Single::Type)? {
        parser::SingleResult::Value(value) => Ok(value),
        parser::SingleResult::Key(_) => Err(Vec::new()),
    }
}
