//! Immutable source inspection. This borrows an authoritative state cell;
//! it never evaluates a lazy source, schedules work or copies its fields.

use super::{LayerKind, Runtime, world::Site};
use crate::types::Type;
use crate::value::{Record, SourceRef, Value};

/// A declaration in one actual mount lifetime. Graph slots and allocation
/// addresses are deliberately absent from this cross-run identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceIdentity<'a> {
    pub thing: &'a str,
    pub layer: LayerKind,
    pub declaration: &'a str,
    pub mount_sequence: u64,
}

/// A canvas source is a lazy expression over its real sample/arguments.
/// Without evaluating it there is no authoritative stored state record;
/// Deferred is explicit, never an empty or guessed payload.
#[derive(Debug, PartialEq)]
pub enum SourcePayload<'a> {
    Stored(&'a Record),
    Deferred,
}

#[derive(Debug, PartialEq)]
pub struct SourceSnapshot<'a> {
    pub identity: SourceIdentity<'a>,
    pub result_type: &'a Type,
    pub payload: SourcePayload<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceSnapshotError {
    Foreign,
    Retired,
    MissingDeclaration,
    MissingState,
}

impl Runtime {
    /// Inspect a real source without a host, a graph pull or reference clone.
    /// A foreign registry owner or retired slot generation is never read,
    /// even when another live node happens to use the same arena index.
    pub fn source_snapshot<'a>(
        &'a self,
        source: &'a SourceRef,
    ) -> Result<SourceSnapshot<'a>, SourceSnapshotError> {
        let sources = &self.w.requests.sources;
        if sources.is_foreign(source) {
            return Err(SourceSnapshotError::Foreign);
        }
        let node = sources.checked_node(source).map_err(|_| SourceSnapshotError::Retired)?;
        if self.g.version(node).is_none() {
            return Err(SourceSnapshotError::Retired);
        }
        let (site, index) =
            sources.declaration(&self.w, node).ok_or(SourceSnapshotError::MissingDeclaration)?;
        let Site::Thing(reference, layer) = site else {
            return Err(SourceSnapshotError::MissingDeclaration);
        };
        let thing = self.w.thing(reference).ok_or(SourceSnapshotError::Retired)?;
        let declaration = self
            .w
            .site_def(site)
            .and_then(|def| self.w.program.def(def))
            .and_then(|def| def.layer.sources.get(index))
            .ok_or(SourceSnapshotError::MissingDeclaration)?;
        let payload = match self.g.stored_cell(node) {
            Some(Value::Record(fields)) => SourcePayload::Stored(fields),
            Some(_) => return Err(SourceSnapshotError::MissingState),
            None if self.w.canvas.is_some() => SourcePayload::Deferred,
            None => return Err(SourceSnapshotError::MissingState),
        };
        Ok(SourceSnapshot {
            identity: SourceIdentity {
                thing: &thing.identity,
                layer,
                declaration: &declaration.name,
                mount_sequence: thing.mount_seq,
            },
            result_type: source.result_type(),
            payload,
        })
    }
}
