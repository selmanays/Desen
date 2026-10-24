//! The one table between DTCG types and Desen collection types (02 §8.12,
//! readers.json §3), read in both directions: import writes the Desen type
//! of a DTCG type, export accepts a collection whose type is in the table
//! and names its DTCG type. Nothing here guesses: a type outside the table
//! is refused with its code, and no value, palette or font is invented.

use super::format::TokenType;
use super::{NO_DTCG_FORM, UNREPRESENTED_VALUE};
use crate::syntax::document::{Collection, Scope};

/// The path a font-weight `number` collection is scoped to; export writes
/// `fontWeight` for a `number` collection whose scope names only it.
pub const WEIGHT_PATH: &str = "content.text.weight";

/// A Desen collection type of the table, by its canonical type text (the
/// lowered type's `Display`, so a package's spelling does not matter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Color,
    Length,
    Font,
    Number,
    Duration,
    Easing,
    Stroke,
    Border,
    Shadow,
    Shadows,
    Stops,
    Typography,
    Transition,
}

/// `(DTCG type, Desen kind, Desen type source)`, both directions. A DTCG
/// type may appear twice (number, shadow); the first row is its import
/// default and the reader picks the other by the rule beside it.
pub const TABLE: [(TokenType, Kind, &str); 14] = [
    (TokenType::Color, Kind::Color, "color"),
    (TokenType::Dimension, Kind::Length, "length"),
    (TokenType::FontFamily, Kind::Font, "font"),
    // A new fontWeight collection is a number collection scoped to
    // `content.text.weight` (non-strict).
    (TokenType::FontWeight, Kind::Number, "number"),
    (TokenType::Duration, Kind::Duration, "duration"),
    (TokenType::CubicBezier, Kind::Easing, "desen::Easing"),
    (TokenType::Number, Kind::Number, "number"),
    (TokenType::StrokeStyle, Kind::Stroke, "solid | dashed | dotted"),
    (TokenType::Border, Kind::Border, "desen::Border"),
    // A group whose shadows are all single objects; otherwise `Shadows`.
    (TokenType::Shadow, Kind::Shadow, "desen::Shadow"),
    (TokenType::Shadow, Kind::Shadows, "list<desen::Shadow>"),
    (TokenType::Gradient, Kind::Stops, "list<desen::Stop>"),
    (TokenType::Typography, Kind::Typography, "desen::Typography"),
    (TokenType::Transition, Kind::Transition, "desen::Transition"),
];

/// The Desen kind and type source a DTCG type imports as; `list` picks
/// `list<desen::Shadow>` for a shadow collection with a list value.
pub fn import_type(ty: TokenType, list: bool) -> Result<(Kind, &'static str), (&'static str, String)> {
    let want = if ty == TokenType::Shadow && list { Kind::Shadows } else { kind_default(ty) };
    TABLE
        .iter()
        .find(|(t, k, _)| *t == ty && *k == want)
        .map(|(_, k, source)| (*k, *source))
        .ok_or_else(|| (UNREPRESENTED_VALUE, format!("`{}` has no Desen collection type.", ty.name())))
}

fn kind_default(ty: TokenType) -> Kind {
    TABLE.iter().find(|(t, _, _)| *t == ty).map_or(Kind::Number, |(_, k, _)| *k)
}

/// The kind of a Desen type text, `None` outside the table.
pub fn kind_of(type_text: &str) -> Option<Kind> {
    TABLE.iter().find(|(_, _, source)| *source == type_text).map(|(_, k, _)| *k)
}

/// The DTCG type a collection exports as, or why it has none (D4612). The
/// type text is the collection's lowered type.
pub fn export_type(collection: &Collection, type_text: &str) -> Result<(TokenType, Kind), String> {
    let kind = kind_of(type_text).ok_or_else(|| {
        format!("The collection `{}` has the type `{type_text}`, which has no DTCG type.", collection.name)
    })?;
    let ty = match kind {
        Kind::Number if weight_scoped(collection.scope.as_ref()) => TokenType::FontWeight,
        Kind::Shadows => TokenType::Shadow,
        _ => TABLE.iter().find(|(_, k, _)| *k == kind).map_or(TokenType::Number, |(t, _, _)| *t),
    };
    Ok((ty, kind))
}

/// Whether an authored scope names only the font-weight path.
pub fn weight_scoped(scope: Option<&Scope>) -> bool {
    scope.is_some_and(|scope| !scope.paths.is_empty() && scope.paths.iter().all(|p| p == WEIGHT_PATH))
}

/// The code of an export refusal.
pub const EXPORT_REFUSAL: &str = NO_DTCG_FORM;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_table_type_imports_and_exports_back() {
        for ty in TokenType::ALL {
            let (kind, source) = import_type(ty, false).unwrap_or_else(|e| panic!("{}: {e:?}", ty.name()));
            assert_eq!(kind_of(source), Some(kind), "{source}");
        }
        assert_eq!(import_type(TokenType::Shadow, true).map(|(k, _)| k), Ok(Kind::Shadows));
    }
}
