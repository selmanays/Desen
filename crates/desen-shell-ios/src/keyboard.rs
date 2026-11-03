//! The on-screen keyboard a text-input session asks for (09 §6.1,
//! schema/03 `input.keyboard-type`, `input.autocomplete`,
//! `input.secure-entry`) as UIKit's `UITextInputTraits` values.

#![forbid(unsafe_code)]

use desen_frame::{TextInputSession, TextInputType};

/// The traits' raw UIKit values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Traits {
    /// `UIKeyboardType`.
    pub keyboard: isize,
    /// `UITextAutocorrectionType`.
    pub autocorrection: isize,
    /// `UITextAutocapitalizationType`.
    pub autocapitalization: isize,
    /// `UITextSpellCheckingType`.
    pub spell_checking: isize,
    /// `UIReturnKeyType`.
    pub return_key: isize,
    pub secure: bool,
    /// The autofill hint, as UIKit's `UITextContentType`.
    pub content: Option<Content>,
}

/// UIKit's autofill hints for the language's `input.autocomplete`
/// members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    Name,
    GivenName,
    FamilyName,
    EmailAddress,
    Username,
    Password,
    NewPassword,
    OneTimeCode,
    TelephoneNumber,
    OrganizationName,
    FullStreetAddress,
    PostalCode,
    AddressCity,
    CountryName,
    Url,
    Birthdate,
}

impl Content {
    pub fn from_autocomplete(name: &str) -> Option<Content> {
        Some(match name {
            "name" => Content::Name,
            "given-name" => Content::GivenName,
            "family-name" => Content::FamilyName,
            "email" => Content::EmailAddress,
            "username" => Content::Username,
            "current-password" => Content::Password,
            "new-password" => Content::NewPassword,
            "one-time-code" => Content::OneTimeCode,
            "tel" => Content::TelephoneNumber,
            "organization" => Content::OrganizationName,
            "street-address" => Content::FullStreetAddress,
            "postal-code" => Content::PostalCode,
            "city" => Content::AddressCity,
            "country" => Content::CountryName,
            "url" => Content::Url,
            "birthday" => Content::Birthdate,
            _ => return None,
        })
    }
}

/// UIKit's defaults: what the platform's settings decide.
const DEFAULT: isize = 0;
const NO: isize = 1;
const CAPITALIZE_NONE: isize = 0;
const CAPITALIZE_SENTENCES: isize = 2;
const RETURN_DEFAULT: isize = 0;
const RETURN_SEARCH: isize = 6;
const RETURN_DONE: isize = 9;

/// The traits of `session`. `numeric`, `decimal`, `phone`, `email` and
/// `url` turn off autocorrect and automatic capitalization, as does a
/// secure input; `default` and `search` keep the platform's settings. A
/// line input's Return is Done, a multiline one's a line break; a
/// search's Return is Search.
pub fn traits(session: &TextInputSession) -> Traits {
    let (keyboard, plain) = match session.keyboard_type.as_str() {
        "numeric" => (4, true), // UIKeyboardTypeNumberPad
        "decimal" => (8, true), // UIKeyboardTypeDecimalPad
        "phone" => (5, true),   // UIKeyboardTypePhonePad
        "email" => (7, true),   // UIKeyboardTypeEmailAddress
        "url" => (3, true),     // UIKeyboardTypeURL
        _ => (DEFAULT, false),  // default, search
    };
    let off = plain || session.secure;
    let return_key = match (session.keyboard_type.as_str(), session.input_type) {
        ("search", _) => RETURN_SEARCH,
        (_, TextInputType::Line) => RETURN_DONE,
        (_, TextInputType::Multiline) => RETURN_DEFAULT,
    };
    Traits {
        keyboard,
        autocorrection: if off { NO } else { DEFAULT },
        autocapitalization: if off { CAPITALIZE_NONE } else { CAPITALIZE_SENTENCES },
        spell_checking: if off { NO } else { DEFAULT },
        return_key,
        secure: session.secure,
        content: session.autocomplete.as_deref().and_then(Content::from_autocomplete),
    }
}

#[cfg(test)]
mod tests {
    use desen_frame::{Rect, TextInputPhase, TextRange};

    use super::*;

    fn session(
        keyboard: &str,
        input_type: TextInputType,
        secure: bool,
        autocomplete: Option<&str>,
    ) -> TextInputSession {
        TextInputSession {
            target: None,
            phase: TextInputPhase::Open,
            caret: Rect::new(0.0, 0.0, 1.0, 16.0),
            value: String::new(),
            selection: TextRange { start: 0, end: 0 },
            preedit: None,
            input_type,
            keyboard_type: keyboard.into(),
            autocomplete: autocomplete.map(Into::into),
            secure,
            readonly: false,
            editable: true,
            reset: false,
        }
    }

    #[test]
    fn plain_keyboards_turn_off_correction_and_capitals() {
        let email = traits(&session("email", TextInputType::Line, false, Some("email")));
        assert_eq!(
            (email.keyboard, email.autocorrection, email.autocapitalization, email.spell_checking),
            (7, NO, CAPITALIZE_NONE, NO)
        );
        assert_eq!((email.return_key, email.content), (RETURN_DONE, Some(Content::EmailAddress)));
        for (name, raw) in [("numeric", 4), ("decimal", 8), ("phone", 5), ("url", 3)] {
            let t = traits(&session(name, TextInputType::Line, false, None));
            assert_eq!(
                (t.keyboard, t.autocorrection, t.autocapitalization),
                (raw, NO, CAPITALIZE_NONE),
                "{name}"
            );
        }
    }

    #[test]
    fn default_and_search_keep_the_platform_settings() {
        let notes = traits(&session("default", TextInputType::Multiline, false, None));
        assert_eq!(
            (notes.keyboard, notes.autocorrection, notes.autocapitalization, notes.return_key),
            (DEFAULT, DEFAULT, CAPITALIZE_SENTENCES, RETURN_DEFAULT)
        );
        let search = traits(&session("search", TextInputType::Line, false, None));
        assert_eq!(
            (search.keyboard, search.autocorrection, search.return_key),
            (DEFAULT, DEFAULT, RETURN_SEARCH)
        );
    }

    #[test]
    fn a_secure_input_corrects_nothing() {
        let password = traits(&session("default", TextInputType::Line, true, Some("current-password")));
        assert!(password.secure);
        assert_eq!(
            (password.autocorrection, password.autocapitalization, password.spell_checking),
            (NO, CAPITALIZE_NONE, NO)
        );
        assert_eq!(password.content, Some(Content::Password));
    }

    #[test]
    fn every_autocomplete_member_has_a_hint() {
        for name in [
            "name",
            "given-name",
            "family-name",
            "email",
            "username",
            "current-password",
            "new-password",
            "one-time-code",
            "tel",
            "organization",
            "street-address",
            "postal-code",
            "city",
            "country",
            "url",
            "birthday",
        ] {
            assert!(Content::from_autocomplete(name).is_some(), "{name}");
        }
        assert_eq!(Content::from_autocomplete("none"), None);
    }
}
