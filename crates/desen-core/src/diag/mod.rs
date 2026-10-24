//! Diagnostics and the code registry (spec 10).
//!
//! Every stage reports problems as `Diagnostic` values. The registry is
//! generated from the spec, so a code's severity and stage come from one
//! place; messages are written by the stage that knows the names involved
//! (10 §2.3).

#[rustfmt::skip]
mod registry;

use registry::REGISTRY;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Parse,
    Check,
    Deploy,
    Publish,
    /// DTCG token import and export (02 §8.12).
    Tokens,
    Runtime,
}

/// One registry row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeInfo {
    pub code: &'static str,
    pub severity: Severity,
    pub stage: Stage,
    /// The registry's one-line meaning of the code (not a message).
    pub meaning: &'static str,
}

/// Looks up a registry code such as `"D0003"`.
pub fn code_info(code: &str) -> Option<&'static CodeInfo> {
    REGISTRY.binary_search_by(|info| info.code.cmp(code)).ok().and_then(|index| REGISTRY.get(index))
}

/// Every registry code, sorted.
pub fn registry() -> &'static [CodeInfo] {
    REGISTRY
}

/// A place in a text: 1-based line and column, column counted in Unicode
/// scalar values; the end is exclusive (10 §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Location {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

impl Location {
    /// A zero-width location.
    pub fn point(line: u32, column: u32) -> Self {
        Location { line, column, end_line: line, end_column: column }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditOp {
    Replace,
    Remove,
    Insert,
    Rename,
    ReplaceText,
    RenameFile,
    RemoveFile,
}

/// A `desen::Edit` (10 §3.2). Parse-stage fixes use only the text edits;
/// check-stage document edits carry their node value as canonical text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub op: EditOp,
    pub target: String,
    pub value: Option<String>,
    pub field: Option<String>,
    pub index: Option<u32>,
    pub name: Option<String>,
    pub location: Option<Location>,
}

impl Edit {
    /// Replaces a range of `file`'s text (`""` for a single-value source).
    pub fn replace_text(file: &str, location: Location, text: &str) -> Self {
        Edit {
            op: EditOp::ReplaceText,
            target: file.to_string(),
            value: Some(text.to_string()),
            field: None,
            index: None,
            name: None,
            location: Some(location),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    pub label: String,
    pub edits: Vec<Edit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    pub message: String,
    pub file: String,
    pub location: Option<Location>,
    pub identity: Option<String>,
}

/// A `desen::Diagnostic` (10 §2.1). `task` and `time` are set only for
/// runtime diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    /// Package-relative path, or `""` when no file applies.
    pub file: String,
    pub location: Option<Location>,
    pub identity: Option<String>,
    pub related: Vec<Related>,
    pub fixes: Vec<Fix>,
    pub task: Option<u64>,
    pub time: Option<f64>,
}

impl Diagnostic {
    /// The heap bytes it holds: its texts, related places and fixes.
    pub(crate) fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        let text = |t: &Option<String>| t.as_ref().map_or(0, String::capacity);
        self.message.capacity()
            + self.file.capacity()
            + text(&self.identity)
            + self.related.capacity() * size_of::<Related>()
            + self
                .related
                .iter()
                .map(|r| r.message.capacity() + r.file.capacity() + text(&r.identity))
                .sum::<usize>()
            + self.fixes.capacity() * size_of::<Fix>()
            + self
                .fixes
                .iter()
                .map(|fix| {
                    fix.label.capacity()
                        + fix.edits.capacity() * size_of::<Edit>()
                        + fix
                            .edits
                            .iter()
                            .map(|e| e.target.capacity() + text(&e.value) + text(&e.field) + text(&e.name))
                            .sum::<usize>()
                })
                .sum::<usize>()
    }

    /// A diagnostic with the registry severity of `code`.
    ///
    /// An unregistered code is a bug in the engine; it is reported as an
    /// error rather than panicking, and a registry test keeps every code the
    /// engine uses registered.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        let severity = code_info(code).map_or(Severity::Error, |info| info.severity);
        Diagnostic {
            code,
            severity,
            message: message.into(),
            file: String::new(),
            location: None,
            identity: None,
            related: Vec::new(),
            fixes: Vec::new(),
            task: None,
            time: None,
        }
    }

    pub fn in_file(mut self, file: impl Into<String>) -> Self {
        self.file = file.into();
        self
    }

    pub fn at(mut self, location: Location) -> Self {
        self.location = Some(location);
        self
    }

    pub fn with_identity(mut self, identity: impl Into<String>) -> Self {
        self.identity = Some(identity.into());
        self
    }

    pub fn with_related(mut self, related: Related) -> Self {
        self.related.push(related);
        self
    }

    pub fn with_fix(mut self, fix: Fix) -> Self {
        self.fixes.push(fix);
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// The sort key of 10 §2.5: file, line (none first), column, code,
    /// identity, message.
    pub fn sort_key(&self) -> (&str, Option<u32>, Option<u32>, &str, Option<&str>, &str) {
        (
            self.file.as_str(),
            self.location.map(|l| l.line),
            self.location.map(|l| l.column),
            self.code,
            self.identity.as_deref(),
            self.message.as_str(),
        )
    }
}

/// Sorts diagnostics by 10 §2.5 and drops exact duplicates.
pub fn sort_and_dedup(diagnostics: &mut Vec<Diagnostic>) {
    diagnostics.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    diagnostics.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_sorted_and_unique() {
        let codes: Vec<&str> = registry().iter().map(|info| info.code).collect();
        let mut sorted = codes.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(codes, sorted);
    }

    #[test]
    fn looks_up_codes() {
        let info = code_info("D0003").unwrap();
        assert_eq!(info.severity, Severity::Error);
        assert_eq!(info.stage, Stage::Parse);
        assert_eq!(code_info("R7001").unwrap().severity, Severity::Warning);
        assert!(code_info("D9999").is_none());
    }

    #[test]
    fn sorts_by_file_then_place() {
        let mut list = vec![
            Diagnostic::new("D0003", "b").in_file("b.dsn").at(Location::point(1, 1)),
            Diagnostic::new("D0003", "a").in_file("a.dsn").at(Location::point(2, 1)),
            Diagnostic::new("R7401", "c"),
            Diagnostic::new("D0003", "a").in_file("a.dsn").at(Location::point(2, 1)),
        ];
        sort_and_dedup(&mut list);
        let files: Vec<&str> = list.iter().map(|d| d.file.as_str()).collect();
        assert_eq!(files, ["", "a.dsn", "b.dsn"]);
    }
}
