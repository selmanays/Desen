//! Model instructions use the consumer's pinned, published SDK reference.

use super::{Failure, FailureKind};

const API: &str = include_str!("../../.desen/sdk/docs/authoring-api.md");
const EDITOR: &str = include_str!("../../.desen/sdk/docs/language/08-document-editor.md");
const THINGS: &str = include_str!("../../.desen/sdk/docs/language/03-things.md");

pub(super) const POLICY: &str = "Use only the advertised Desen authoring tool. Call capabilities and inspect first; the private document is already open, so never call open. Use only the supported methods and command kinds. Copy the current authoring revision into expected_revision for edits and use each returned revision thereafter. Preserve the designer's source, assets and notes. Use the documented $desen wrapper for Desen source values, including symbols/enums, units, expressions and actions; JSON strings in any-valued slots are text. Use $type for type source. Group compatible literal property assignments on a newly authored thing in structure.spread, respecting its exclusions and explicit-line precedence. For identities not yet present, preview an ordered command prefix, read the candidate's actual identities, then extend that same prefix at the unchanged accepted revision; previews do not add nodes to the accepted document. Apply the final finite atomic transaction. Batch related edits atomically. Accepted changes must be applied inside this PRIVATE authoring Session before finishing; the human's Desen App Apply action is separate and happens later. Final prose alone does not edit a design. Finish with check and inspect after the requested design is complete. Never put credentials in a document or tool request.";

pub(super) fn instructions() -> Result<String, Failure> {
    let identities = section(EDITOR, "### 6.1 Belge identity'leri", "### 6.2 Runtime identity'leri")?;
    let commands = section(EDITOR, "### 8.3 Komutlar", "### 8.4 Geçerlilik")?;
    let spread = section(THINGS, "## 9. `structure.spread`", "## 10. Recursion")?;
    Ok(format!(
        "{POLICY}\n\nPublished reference from the pinned Desen SDK follows. The actual advertised capabilities define the supported subset.\n\n{API}\n\n{identities}\n\n{commands}\n\n{spread}\n\n{POLICY}"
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
