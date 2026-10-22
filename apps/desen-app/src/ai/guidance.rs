//! Model instructions use the consumer's pinned, published SDK reference.

use super::{Failure, FailureKind};

const API: &str = include_str!("../../.desen/sdk/docs/authoring-api.md");
const EDITOR: &str = include_str!("../../.desen/sdk/docs/language/08-document-editor.md");
const THINGS: &str = include_str!("../../.desen/sdk/docs/language/03-things.md");
const GEOMETRY: &str = include_str!("../../.desen/sdk/docs/language/schema/01-geometry-layout.md");
const APPEARANCE: &str = include_str!("../../.desen/sdk/docs/language/schema/02-appearance-content.md");
const INPUT: &str = include_str!("../../.desen/sdk/docs/language/schema/03-interaction-input.md");

pub(super) const POLICY: &str = "Use only the advertised Desen authoring tool. Call capabilities and inspect first; the private document is already open, so never call open. Use only the supported methods and command kinds. Copy the current authoring revision into expected_revision for edits and use each returned revision thereafter. Preserve the designer's source, assets and notes. Thing names identify nodes; they do not create built-in widgets, appearance, text, input or behavior. Author the requested properties or reuse an existing inspected template. Use the documented $desen wrapper for Desen source values, including symbols/enums, units, expressions and actions; JSON strings in any-valued slots are text. Use $type for type source. Group compatible literal property assignments on a newly authored thing in structure.spread, respecting its exclusions and explicit-line precedence. For identities not yet present, preview an ordered command prefix, read the candidate's actual identities, then extend that same prefix at the unchanged accepted revision; previews do not add nodes to the accepted document. Apply the final finite atomic transaction. Batch related edits atomically. Accepted changes must be applied inside this PRIVATE authoring Session before finishing; the human's Desen App Apply action is separate and happens later. Final prose alone does not edit a design. Finish with check and inspect after the requested design is complete. Before finishing, inspect the accepted source against the requested visible content, layout and interactions; valid/runnable alone does not mean that the requested design is complete. Never put credentials in a document or tool request.";

pub(super) fn instructions() -> Result<String, Failure> {
    let things = section(THINGS, "## 1. Thing", "### 1.4 Site")?;
    let identities = section(EDITOR, "### 6.1 Belge identity'leri", "### 6.2 Runtime identity'leri")?;
    let commands = section(EDITOR, "### 8.3 Komutlar", "### 8.4 Geçerlilik")?;
    let spread = section(THINGS, "## 9. `structure.spread`", "## 10. Recursion")?;
    let geometry = rows(GEOMETRY, &["geometry.size.width", "geometry.size.height", "layout.flow"])?;
    let appearance = rows(APPEARANCE, &["appearance.fill.color", "content.text.value"])?;
    let input = rows(INPUT, &["input", "input.value", "input.type", "input.placeholder"])?;
    Ok(format!(
        "{POLICY}\n\nPublished reference from the pinned Desen SDK follows. The actual advertised capabilities define the supported subset.\n\n{API}\n\n{things}\n\n{identities}\n\n{commands}\n\n{spread}\n\nSelected published property rows follow (geometry/layout, appearance/content, input).\n\n{geometry}\n\n{appearance}\n\n{input}\n\n{POLICY}"
    ))
}

fn section<'a>(reference: &'a str, start: &str, end: &str) -> Result<&'a str, Failure> {
    let invalid = || Failure::new(FailureKind::InvalidState);
    if reference.matches(start).count() != 1 || reference.matches(end).count() != 1 {
        return Err(invalid());
    }
    let first = reference.find(start).ok_or_else(invalid)?;
    let last = reference.find(end).ok_or_else(invalid)?;
    if first >= last {
        return Err(invalid());
    }
    reference.get(first..last).ok_or_else(invalid)
}

fn rows(reference: &str, keys: &[&str]) -> Result<String, Failure> {
    let invalid = || Failure::new(FailureKind::InvalidState);
    let mut lines = reference.lines();
    let header = lines.find(|line| line.starts_with("| path |")).ok_or_else(invalid)?;
    let separator = lines
        .next()
        .filter(|line| line.starts_with("|---") || line.starts_with("| ---"))
        .ok_or_else(invalid)?;
    let mut selected = vec![header, separator];
    for key in keys {
        let prefix = format!("| `{key}` |");
        let mut matches = reference.lines().filter(|line| line.starts_with(prefix.as_str()));
        let row = matches.next().ok_or_else(invalid)?;
        if matches.next().is_some() {
            return Err(invalid());
        }
        selected.push(row);
    }
    Ok(selected.join("\n"))
}
