//! Document identities (spec 08 §6.1): a node's file, `#` and its path in
//! the file. The checker names diagnostics with them, the editor names its
//! targets with them and `format-package` maps them to lines (08 §6.3).

/// Escapes a key text, entry name, rename path or copy key for an identity
/// (08 §6.1 item 3).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '%' => out.push_str("%25"),
            '/' => out.push_str("%2F"),
            '#' => out.push_str("%23"),
            '@' => out.push_str("%40"),
            ':' => out.push_str("%3A"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            c => out.push(c),
        }
    }
    out
}

/// `file#a/b/c`, the identity of a thing.
pub fn thing_identity(file: &str, path: &[&str]) -> String {
    format!("{file}#{}", path.join("/"))
}

/// The identity of an argument or property of a thing.
pub fn member_identity(thing: &str, key: &str) -> String {
    format!("{thing}@{}", escape(key))
}

/// The identity of a declaration entry of a member; a VAR entry is written
/// with its `$`.
pub fn entry_identity(member: &str, name: &str, var: bool) -> String {
    if var { format!("{member}:${}", escape(name)) } else { format!("{member}:{}", escape(name)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_escape_their_parts() {
        let thing = thing_identity("screens/drafts.dsn", &["drafts", "save"]);
        assert_eq!(thing, "screens/drafts.dsn#drafts/save");
        assert_eq!(
            member_identity(&thing, "interaction.keyboard.shortcut(\"mod+s\")"),
            "screens/drafts.dsn#drafts/save@interaction.keyboard.shortcut(\"mod+s\")"
        );
        assert_eq!(member_identity("f#a", "logic.when($a, changes)"), "f#a@logic.when($a, changes)");
        assert_eq!(entry_identity("f#a@state.local", "title", true), "f#a@state.local:$title");
        assert_eq!(escape("a/b:c[d]#e@f%"), "a%2Fb%3Ac%5Bd%5D%23e%40f%25");
    }
}
