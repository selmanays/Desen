//! The engine's Unicode data behind the interaction components'
//! [`Segmenter`] and [`CharData`] traits: UAX #29 graphemes and words, NFC
//! and simple case mapping at Unicode 16.0.0 (spec 07 §14.10).

use crate::interaction::{CharData, Segmenter};
use crate::unicode;

/// The engine's Unicode segmentation and character data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EngineUnicode;

impl Segmenter for EngineUnicode {
    fn next_grapheme(&self, text: &str, offset: usize) -> usize {
        unicode::next_grapheme_boundary(text, offset).unwrap_or(text.len())
    }

    fn prev_grapheme(&self, text: &str, offset: usize) -> usize {
        unicode::prev_grapheme_boundary(text, offset).unwrap_or(0)
    }

    fn next_word_boundary(&self, text: &str, offset: usize) -> usize {
        unicode::next_word_boundary(text, offset).unwrap_or(text.len())
    }

    fn prev_word_boundary(&self, text: &str, offset: usize) -> usize {
        unicode::prev_word_boundary(text, offset).unwrap_or(0)
    }

    fn is_word_like(&self, segment: &str) -> bool {
        unicode::words(segment).any(|w| w.word_like)
    }
}

impl CharData for EngineUnicode {
    fn nfc(&self, text: &str) -> String {
        unicode::nfc(text)
    }

    fn simple_lowercase(&self, c: char) -> char {
        unicode::simple_lowercase(c)
    }

    fn simple_uppercase(&self, c: char) -> char {
        unicode::simple_uppercase(c)
    }
}

#[cfg(test)]
mod tests {
    use desen_frame::Os;

    use super::*;
    use crate::interaction::text_edit::{Case, InputConfig, InputKind, InsertSource, TextInput};

    const U: EngineUnicode = EngineUnicode;

    #[test]
    fn segments_graphemes_and_words() {
        let text = "e\u{301}l\u{1F1F9}\u{1F1F7} Şırnak'ın";
        assert_eq!(U.next_grapheme(text, 0), 3);
        assert_eq!(U.next_grapheme(text, 4), 12, "a flag is one grapheme");
        assert_eq!(U.prev_grapheme(text, 12), 4);
        assert_eq!(U.prev_grapheme(text, 0), 0);
        assert_eq!(U.next_grapheme(text, text.len()), text.len());
        assert_eq!(U.next_word_boundary(text, 13), text.len(), "Şırnak'ın is one word (WB6, WB7)");
        assert_eq!(U.prev_word_boundary(text, text.len()), 13);
        assert!(U.is_word_like("Şırnak'ın"));
        assert!(U.is_word_like("42"));
        assert!(!U.is_word_like("  "));
        assert!(!U.is_word_like("…"));
    }

    #[test]
    fn character_data() {
        assert_eq!(U.nfc("e\u{301}"), "é");
        assert_eq!(U.simple_uppercase('ı'), 'I');
        assert_eq!(U.simple_lowercase('İ'), 'i');
        assert_eq!(U.simple_uppercase('ß'), 'ß');
    }

    #[test]
    fn the_input_pipeline_uses_simple_case_mapping_and_nfc() {
        let config = InputConfig {
            kind: InputKind::Line,
            editable: true,
            readonly: false,
            secure: false,
            case: Some(Case::Upper),
            max_length: None,
            own_undo: true,
            rtl: false,
            os: Os::Macos,
        };
        let mut input = TextInput::new("", config);
        input.focus_gained(0.0, false);
        input.insert_text("ığdır straße e\u{301}", InsertSource::Paste, 0.0, &U);
        assert_eq!(input.value(), "IĞDIR STRAßE É");
    }
}
