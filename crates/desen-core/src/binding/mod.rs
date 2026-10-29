//! The binding adapter (spec 04 §10–§13): it reads the app's
//! `bindings.json`, never the language, and maps contract calls to HTTP.
//!
//! - [`deploy_check`] checks a `bindings.json` against a package: D4501–
//!   D4513, located in the file's text (04 §13, 10 §2.2).
//! - [`Adapter`] binds a package's contract through one `bindings.json`:
//!   [`Adapter::request`] builds the `http` request of a call (04 §12.1,
//!   09 §5.4) and [`Adapter::respond`] turns its response into the result
//!   value or a [`Failure`], the `desen::Error` with its runtime diagnostic
//!   (04 §12.2; R7301 `shape`, R7302 `unbound`, R7303 `network`).
//! - Typed JSON (04 §10) with the `fields` renames (04 §11.3) is `codec`;
//!   JSON Pointers are [`Pointer`].
//!
//! The adapter is pure: it sends nothing and keeps no state between calls,
//! so the runtime drives it and the tests replay it. A member is bound only
//! when the file breaks no rule, its entry breaks none, and the entry uses
//! only what this engine build runs: not `page`, `stream`, a `multipart`
//! body, `store` or `clear`. Any
//! other member fails with `unbound` (R7302); an invalid file never stops
//! the load (09 §7.3 item 6).

mod adapter;
mod codec;
mod contract;
mod file;
mod page;
mod pointer;
mod response;
pub(crate) mod stream;
pub(crate) mod tree;
mod url;

#[cfg(test)]
mod tests;

pub use adapter::{Adapter, CredentialHeader, HttpRequest, Unbound};
pub use contract::{Contract, ContractMember, MemberKind, Param};
pub use file::{Credential, Method};
pub use page::{PagePosition, PageReply};
pub use pointer::Pointer;
pub use response::{Failure, NETWORK, RESPONSE_SIZE, ResponseBody, SHAPE, UNBOUND, UNKNOWN};

use crate::base::json::line_column;
use crate::diag::{Diagnostic, Location, sort_and_dedup};
use crate::syntax::document::Package;
use crate::types::{Type, TypeEnv};
use file::{Bindings, Finding};

/// The deploy check (04 §13): the D45xx diagnostics of `bindings`, the
/// bytes of a `bindings.json`, for `package`. The file's format and its
/// `package` are always checked, and so are its top-level values, which
/// every entry depends on; entries only for the members a screen uses
/// (04 §8.5 item 4). A file that is not a JSON object has no entries to
/// check. Diagnostics are in `bindings.json`, sorted (10 §2.5).
pub fn deploy_check(bindings: &[u8], package: &Package) -> Vec<Diagnostic> {
    let contract = Contract::of(package);
    let file = Bindings::read(bindings, &contract);
    let mut findings = file.findings.clone();
    if file.has_entries() {
        for member in contract.members().iter().filter(|m| contract.is_used(&m.name)) {
            findings.extend(file.entry(&contract, member).0);
        }
    }
    let text = match std::str::from_utf8(bindings) {
        Ok(text) => text,
        Err(error) => {
            std::str::from_utf8(bindings.get(..error.valid_up_to()).unwrap_or_default()).unwrap_or_default()
        }
    };
    let mut out: Vec<Diagnostic> = findings.into_iter().map(|f| diagnostic(text, f)).collect();
    sort_and_dedup(&mut out);
    out
}

fn diagnostic(text: &str, finding: Finding) -> Diagnostic {
    let mut d = Diagnostic::new(finding.code, finding.message).in_file("bindings.json");
    if let Some((start, end)) = finding.span {
        let place = |offset: usize| {
            let (line, column) = line_column(text, offset);
            (u32::try_from(line).unwrap_or(u32::MAX), u32::try_from(column).unwrap_or(u32::MAX))
        };
        let ((line, column), (end_line, end_column)) = (place(start), place(end));
        d = d.at(Location { line, column, end_line, end_column });
    }
    if let Some(identity) = finding.identity {
        d = d.with_identity(identity);
    }
    d
}

/// A type with its names expanded (05 §3.3 item 4); `any` for a name that
/// does not resolve or a chain of aliases that never ends (D2408).
pub(crate) fn expand(ty: &Type, env: &dyn TypeEnv) -> Type {
    let mut ty = ty.clone();
    for _ in 0..64 {
        let Type::Named(name) = &ty else { return ty };
        match env.named(name) {
            Some(def) => ty = def.definition.clone(),
            None => return Type::Any,
        }
    }
    Type::Any
}

/// An HTTP header name: an RFC 9110 token.
pub(crate) fn is_header_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Remote image/media GETs have no loopback HTTP exception (09 §12.4).
pub(crate) fn image_url(source: &str) -> bool {
    let source = source.split_once('#').map_or(source, |(url, _)| url);
    url::absolute(source).is_some_and(|url| url.scheme.eq_ignore_ascii_case("https"))
}
