//! URLs of `bindings.json` (spec 04 §11.2, §12.1; 09 §5.4 item 7): the
//! accepted URL form, the `https` rule, `{param}` placeholders, joining an
//! entry's path to `api`, and percent-encoding.
//!
//! An absolute URL here is `scheme://host[:port][/path][?query]`: no user
//! information, which a request could not carry, no fragment, which a
//! server never sees, and no whitespace or control character. `api` is
//! such a URL without a query, and an entry's method value is one, or a
//! path under `api` starting with `/` that is just as plain.

use crate::syntax::lexer::is_name;

/// An absolute URL, split at its authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Absolute<'t> {
    pub scheme: &'t str,
    pub host: &'t str,
    /// Where the authority ends in the text: the path and query follow.
    pub authority_end: usize,
}

/// Whether a URL's text holds no fragment, which a server never sees, and
/// no whitespace or control character, which a URL never holds.
pub(crate) fn plain(text: &str) -> bool {
    !text.chars().any(|c| c == '#' || c.is_whitespace() || c.is_control())
}

/// Splits `text` as an absolute URL; `None` when it is not one.
pub(crate) fn absolute(text: &str) -> Option<Absolute<'_>> {
    let (scheme, after) = text.split_once("://")?;
    let mut scheme_chars = scheme.chars();
    let scheme_ok = scheme_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !scheme_ok || !plain(text) {
        return None;
    }
    let length = after.find(['/', '?']).unwrap_or(after.len());
    let authority = after.get(..length)?;
    if authority.is_empty() || authority.contains(['@', '\\']) {
        return None;
    }
    let (host, port) = if authority.starts_with('[') {
        let close = authority.find(']')?;
        (authority.get(..=close)?, authority.get(close + 1..)?)
    } else {
        match authority.find(':') {
            Some(colon) => (authority.get(..colon)?, authority.get(colon..)?),
            None => (authority, ""),
        }
    };
    let port_ok = port.is_empty()
        || port
            .strip_prefix(':')
            .is_some_and(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    if host.is_empty() || !port_ok {
        return None;
    }
    Some(Absolute { scheme, host, authority_end: scheme.len() + 3 + length })
}

/// D4512: `https`, or `http` for `localhost`, `127.0.0.1` and `[::1]` only.
pub(crate) fn secure(url: &Absolute<'_>) -> bool {
    if url.scheme.eq_ignore_ascii_case("https") {
        return true;
    }
    url.scheme.eq_ignore_ascii_case("http")
        && (url.host.eq_ignore_ascii_case("localhost") || url.host == "127.0.0.1" || url.host == "[::1]")
}

/// A piece of a method value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Piece<'t> {
    Text(&'t str),
    /// A `{param}` placeholder, and the byte offset of its `{`.
    Param(&'t str, usize),
}

/// Splits a method value into text and `{param}` placeholders. `Err` holds
/// the offset of a brace that opens no placeholder: an unclosed `{`, a
/// `}` alone, or braces around something that is not a NAME.
pub(crate) fn pieces(text: &str) -> Result<Vec<Piece<'_>>, usize> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while let Some(offset) = text.get(at..).and_then(|rest| rest.find(['{', '}'])) {
        let brace = at + offset;
        if text.get(brace..brace + 1) == Some("}") {
            return Err(brace);
        }
        let close = text.get(brace..).and_then(|rest| rest.find('}')).ok_or(brace)? + brace;
        let name = text.get(brace + 1..close).ok_or(brace)?;
        if !is_name(name) {
            return Err(brace);
        }
        if start < brace {
            out.push(Piece::Text(text.get(start..brace).unwrap_or_default()));
        }
        out.push(Piece::Param(name, brace));
        start = close + 1;
        at = start;
    }
    if start < text.len() {
        out.push(Piece::Text(text.get(start..).unwrap_or_default()));
    }
    Ok(out)
}

/// An entry's URL under `api`: `api` without its trailing `/`s, then the
/// path, which starts with `/`.
pub(crate) fn join(api: &str, path: &str) -> String {
    let mut out = api.trim_end_matches('/').to_string();
    out.push_str(path);
    out
}

/// Appends `text` percent-encoded as a URL component: every byte of its
/// UTF-8 but the unreserved `A–Z a–z 0–9 - . _ ~` is `%XX`, so a value can
/// never add a `/`, `?`, `&`, `=` or `#` to the URL.
pub(crate) fn encode_component(text: &str, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0xF)]));
        }
    }
}

/// A secure network origin, with the default HTTPS port normalized.
pub(crate) fn origin(text: &str) -> Option<String> {
    let url = absolute(text)?;
    if !url.scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = text.get(url.scheme.len() + 3..url.authority_end)?.to_ascii_lowercase();
    let authority = authority.strip_suffix(":443").unwrap_or(&authority);
    Some(format!("https://{authority}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn reads_absolute_urls() {
        let url = absolute("http://127.0.0.1:8787/api").unwrap();
        assert_eq!((url.scheme, url.host, url.authority_end), ("http", "127.0.0.1", 21));
        assert_eq!(absolute("https://api.acme.com").unwrap().host, "api.acme.com");
        assert_eq!(absolute("http://[::1]:80/x?y=1").unwrap().host, "[::1]");
        for text in [
            "/tasks",
            "api.acme.com/v1",
            "https://",
            "https://user@acme.com",
            "https://acme.com:port",
            "https://acme.com/x#top",
            "https://acme.com/a b",
            "https://acme.com/a\tb",
            "1http://acme.com",
            "https://ac me.com",
        ] {
            assert_eq!(absolute(text), None, "{text}");
        }
    }

    #[test]
    fn http_is_only_for_loopback() {
        for text in [
            "https://acme.com",
            "HTTPS://acme.com",
            "http://localhost",
            "http://127.0.0.1:8787",
            "http://[::1]",
        ] {
            assert!(secure(&absolute(text).unwrap()), "{text}");
        }
        for text in [
            "http://acme.com",
            "http://127.0.0.2",
            "http://localhost.acme.com",
            "ftp://acme.com",
            "ws://localhost",
        ] {
            assert!(!secure(&absolute(text).unwrap()), "{text}");
        }
    }

    #[test]
    fn splits_placeholders() {
        assert_eq!(
            pieces("/folders/{folder}/threads?since={since-date}").unwrap(),
            [
                Piece::Text("/folders/"),
                Piece::Param("folder", 9),
                Piece::Text("/threads?since="),
                Piece::Param("since-date", 32),
            ]
        );
        assert_eq!(pieces("{id}").unwrap(), [Piece::Param("id", 0)]);
        assert_eq!(pieces("/a").unwrap(), [Piece::Text("/a")]);
        assert_eq!(pieces("/a/{id"), Err(3));
        assert_eq!(pieces("/a/id}"), Err(5));
        assert_eq!(pieces("/a/{}"), Err(3));
        assert_eq!(pieces("/a/{a b}"), Err(3));
    }

    #[test]
    fn joins_paths_under_api() {
        assert_eq!(join("http://127.0.0.1:8787/api", "/tasks"), "http://127.0.0.1:8787/api/tasks");
        assert_eq!(join("https://acme.com/v1/", "/tasks"), "https://acme.com/v1/tasks");
    }

    #[test]
    fn encodes_components() {
        let encoded = |text: &str| {
            let mut out = String::new();
            encode_component(text, &mut out);
            out
        };
        assert_eq!(encoded("a-Z_0.~"), "a-Z_0.~");
        assert_eq!(encoded("../x?y=1&z#w"), "..%2Fx%3Fy%3D1%26z%23w");
        assert_eq!(encoded("a b+é"), "a%20b%2B%C3%A9");
    }
}
