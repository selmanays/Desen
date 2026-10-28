//! Git-driver rendering from exact native node fragments. It never widens an
//! inline identity conflict into a whole member, owner or file conflict.

use super::merge::{self, Files, Side};
use crate::syntax::{self, document::File, lines::FragmentFile};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    Unprintable,
    /// A conflict identity has no unique native fragment, or two sibling
    /// fragments overlap. Refuse before the caller writes any output.
    MissingFragment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverOutput {
    pub bytes: Vec<u8>,
    pub conflicted: bool,
}

fn block(ours: &[u8], theirs: &[u8]) -> Vec<u8> {
    let mut out = b"<<<<<<< ours\n".to_vec();
    out.extend_from_slice(ours);
    if !ours.is_empty() && ours.last() != Some(&b'\n') {
        out.push(b'\n');
    }
    out.extend_from_slice(b"=======\n");
    out.extend_from_slice(theirs);
    if !theirs.is_empty() && theirs.last() != Some(&b'\n') {
        out.push(b'\n');
    }
    out.extend_from_slice(b">>>>>>> theirs");
    out
}

fn parsed(path: &str, bytes: &[u8]) -> Option<File> {
    let (file, diagnostics) = syntax::parse_file(path, bytes);
    if diagnostics.is_empty() { file } else { None }
}

fn fragment<'a>(printed: &'a FragmentFile, id: &str) -> Option<&'a [u8]> {
    let Some(node) = printed.nodes.get(id) else {
        return Some(&[]);
    };
    printed.text.as_bytes().get(node.start..node.end)
}

/// Source path is the actual `.dsn` path supplied by Git, never its temporary
/// input filename. All source reads, identities, containers and fragments
/// come from the existing native parser/normalizer/printer/identity walker.
pub fn merge_driver(
    path: &str,
    base: &[u8],
    ours: &[u8],
    theirs: &[u8],
) -> Result<DriverOutput, RenderError> {
    let maps = |bytes: &[u8]| Files::from([(path.to_string(), bytes.to_vec())]);
    let (base_map, ours_map, theirs_map) = (maps(base), maps(ours), maps(theirs));
    let result = merge::merge(&base_map, &ours_map, &theirs_map, &BTreeMap::new());
    let raw = || {
        let mut bytes = block(ours, theirs);
        bytes.push(b'\n');
        DriverOutput { bytes, conflicted: true }
    };
    if path.starts_with("packages/") || path.starts_with("embedded/") {
        return Ok(if result.conflicts.is_empty() {
            DriverOutput {
                bytes: result.files.get(path).cloned().ok_or(RenderError::Unprintable)?,
                conflicted: false,
            }
        } else {
            raw()
        });
    }
    let (Some(_), Some(ours_file), Some(theirs_file)) =
        (parsed(path, base), parsed(path, ours), parsed(path, theirs))
    else {
        return Ok(raw());
    };
    if result.conflicts.iter().any(|c| c.identity == path) {
        return Ok(raw());
    }
    if result.conflicts.is_empty() {
        let file = result.files.get(path).and_then(|b| parsed(path, b)).ok_or(RenderError::Unprintable)?;
        let canonical = syntax::printer::format_file(&file).ok_or(RenderError::Unprintable)?;
        return Ok(DriverOutput { bytes: canonical.into_bytes(), conflicted: false });
    }
    let ids: BTreeSet<_> = result.conflicts.iter().map(|c| c.identity.clone()).collect();
    let op = syntax::lines::conflict_fragments(path, &ours_file, &ids).ok_or(RenderError::Unprintable)?;
    let tp = syntax::lines::conflict_fragments(path, &theirs_file, &ids).ok_or(RenderError::Unprintable)?;
    // Select a real existing source node for every placeholder. A node ours
    // deleted is placed from theirs; a missing side remains an empty block.
    let placeholders = ids
        .iter()
        .map(|id| (id.clone(), if op.nodes.contains_key(id) { Side::Ours } else { Side::Theirs }))
        .collect();
    let provisional = merge::merge(&base_map, &ours_map, &theirs_map, &placeholders);
    let merged_file =
        provisional.files.get(path).and_then(|b| parsed(path, b)).ok_or(RenderError::Unprintable)?;
    let merged =
        syntax::lines::conflict_fragments(path, &merged_file, &ids).ok_or(RenderError::Unprintable)?;
    let mut edits = Vec::new();
    for id in &ids {
        let range = merged.nodes.get(id).ok_or_else(|| RenderError::MissingFragment(id.clone()))?;
        let ours = fragment(&op, id).ok_or(RenderError::Unprintable)?;
        let theirs = fragment(&tp, id).ok_or(RenderError::Unprintable)?;
        if let Some((start, end)) = range.context {
            let prefix = merged.text.as_bytes().get(start..range.start).ok_or(RenderError::Unprintable)?;
            let suffix = merged.text.as_bytes().get(range.end..end).ok_or(RenderError::Unprintable)?;
            let contextual = |side: &[u8]| {
                let mut source = Vec::with_capacity(prefix.len() + side.len() + suffix.len());
                source.extend_from_slice(prefix);
                source.extend_from_slice(side);
                source.extend_from_slice(suffix);
                source
            };
            // Repeating unchanged native syntax context makes either side
            // parse as a complete source. Only this node's own bytes differ;
            // merged sibling/parent content comes from the common result.
            edits.push((start, end, id, block(&contextual(ours), &contextual(theirs))));
        } else {
            edits.push((range.start, range.end, id, block(ours, theirs)));
        }
    }
    edits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    let source = merged.text.as_bytes();
    let mut bytes = Vec::new();
    let mut cursor = 0;
    let mut outer_end = 0;
    for (start, end, id, replacement) in edits {
        if start < cursor {
            if end <= outer_end {
                continue;
            } // An outer conflict owns its subtree.
            return Err(RenderError::MissingFragment(id.clone()));
        }
        bytes.extend_from_slice(source.get(cursor..start).ok_or(RenderError::Unprintable)?);
        if !bytes.is_empty() && bytes.last() != Some(&b'\n') {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice(&replacement);
        // Preserve the canonical suffix without an extra blank line. An
        // inline scalar/key has a suffix on its original physical line;
        // the marker still ends at column zero before that suffix resumes.
        if source.get(end) != Some(&b'\n') {
            bytes.push(b'\n');
        }
        cursor = end;
        outer_end = end;
    }
    bytes.extend_from_slice(source.get(cursor..).ok_or(RenderError::Unprintable)?);
    if bytes.last() != Some(&b'\n') {
        bytes.push(b'\n');
    }
    Ok(DriverOutput { bytes, conflicted: true })
}
