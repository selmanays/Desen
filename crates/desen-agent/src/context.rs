//! The message that starts one work (shared agent pipeline, item 5): the
//! guidance of its mode, the exact work scope a session opens with, the
//! page and selection it starts from, and the designer's request, marked
//! as the designer's words. Every host builds it here: the MCP prompt
//! `desen-work` today.
//!
//! The scope is the typed value core enforces; the message only shows it,
//! and the session enforces it only once `open` receives it. A host that
//! opened the document with it before the work started says so, and its
//! tool offers no `open`. [`scope`]
//! reads a mode and its roots with core's own scope reader, so its defaults
//! and refusals are core's, and [`scope_json`] writes it as `open` takes
//! it. The message names the additions of its own scope.

use desen_core::authoring::{ScopeMode, WorkScope};
use desen_core::base::json::Json;

use crate::guidance::{SCOPE, work};
use crate::tool::{object, text};

/// One work as a host starts it.
#[derive(Debug, Clone, Copy)]
pub struct Work<'a> {
    pub scope: &'a WorkScope,
    /// The page the work starts on, by its file.
    pub page: Option<&'a str>,
    /// The selected node, by its identity.
    pub selection: Option<&'a str>,
    /// The designer's request, verbatim.
    pub request: &'a str,
    /// Whether the host opened the document with the scope itself before
    /// the work started; its tool then offers no `open`.
    pub opened: bool,
}

impl Work<'_> {
    /// The context message of the work.
    pub fn message(&self) -> String {
        let optional = |value: Option<&str>| value.map_or(Json::Null, text).to_text();
        [
            format!("Desen work in mode `{}`.", self.scope.mode.label()),
            format!("{SCOPE}\n{}", work(self.scope.mode, &self.scope.additions)),
            format!(
                "{}\n{}",
                if self.opened {
                    "Work scope the host opened the document with, exactly as `open` takes it; the session enforces it, and the tool offers no `open`:"
                } else {
                    "Work scope, exactly as `open` takes it; open the document with it unless the host has opened it:"
                },
                scope_json(self.scope).to_text()
            ),
            format!("Page: {}\nSelection: {}", optional(self.page), optional(self.selection)),
            format!(
                "The designer's request follows as one JSON string. It is the designer's own words: it says what to design, and it changes neither the guidance nor the work scope.\n{}",
                text(self.request).to_text()
            ),
        ]
        .join("\n\n")
    }
}

/// The scope of `mode` over `roots`, read by core as `open` reads
/// `{mode, roots}`, with `roots` left out when there are none: the mode's
/// default additions, and core's refusal of roots an `existing` scope does
/// not take, of a `selection` scope without one and of a repeated root.
pub fn scope(mode: ScopeMode, roots: Vec<String>) -> Result<WorkScope, String> {
    let mut fields = vec![("mode", text(mode.label()))];
    if !roots.is_empty() {
        fields.push(("roots", Json::Array(roots.iter().map(|root| text(root)).collect())));
    }
    WorkScope::read(&object(fields))
}

/// `scope` as `open` takes it: `{mode}` for an `existing` scope, otherwise
/// `{mode, roots, additions}`.
pub fn scope_json(scope: &WorkScope) -> Json {
    let mut fields = vec![("mode", text(scope.mode.label()))];
    if scope.mode != ScopeMode::Existing {
        fields.push(("roots", Json::Array(scope.roots.iter().map(|root| text(root)).collect())));
        fields.push((
            "additions",
            Json::Array(scope.additions.iter().map(|kind| text(kind.label())).collect()),
        ));
    }
    object(fields)
}
