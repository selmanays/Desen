//! Script runs (UAX #24) and the OpenType script tag that selects each
//! run's language system in the font.
//!
//! A grapheme takes the Script of its first character. Common and Inherited
//! graphemes take the script of the grapheme before them, or at the start
//! of the text the first specific script after them. Script_Extensions and
//! paired brackets are not considered.

use crate::text::font::Tag;
use crate::unicode::{Script, script};

use super::shaping::Grapheme;

/// The tag of a resolved script. Text with no specific script shapes as
/// Latin, the engine's default (see `ShapeOptions::default`); a script with
/// no tag of its own uses the font's default language system.
fn tag(script: Script) -> Tag {
    match script {
        Script::Latin | Script::Common | Script::Inherited => Tag(*b"latn"),
        Script::Greek => Tag(*b"grek"),
        Script::Cyrillic => Tag(*b"cyrl"),
        Script::Other => Tag(*b"DFLT"),
    }
}

/// One tag per grapheme.
pub(super) fn script_tags(text: &str, graphemes: &[Grapheme]) -> Vec<Tag> {
    let own: Vec<Script> = graphemes
        .iter()
        .map(|g| {
            text.get(g.start..g.end).and_then(|s| s.chars().next()).map_or(Script::Common, |c| {
                match script(c) {
                    Script::Inherited => Script::Common,
                    s => s,
                }
            })
        })
        .collect();
    let first_specific = own.iter().copied().find(|&s| s != Script::Common).unwrap_or(Script::Common);
    let mut current = first_specific;
    own.iter()
        .map(|&s| {
            if s != Script::Common {
                current = s;
            }
            tag(current)
        })
        .collect()
}
