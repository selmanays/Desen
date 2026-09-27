//! `format-shortcut(shortcut)` (spec 05 §15.3): a chord written the way the
//! platform shows it. It reads the platform and the owner's effective
//! writing direction through the owner's capabilities
//! (`responsive.platform.os`, `layout.direction`).

use std::rc::Rc;

use super::{Args, domain, kind_error};
use crate::eval::env::EvalResult;
use crate::eval::expr::Eval;
use crate::interaction::keys::{KeyName, NamedKey, parse_chord};
use crate::text::EngineUnicode;
use crate::unicode::simple_uppercase;
use crate::value::Value;

/// Reads a capability path of the owner.
fn owner_read(ev: &mut Eval<'_>, path: &str) -> EvalResult<Value> {
    let owner = ev.env.self_thing()?;
    let names: Vec<Rc<str>> = path.split('.').map(Rc::from).collect();
    ev.read_path(owner, &names)
}

/// The written form of a named key: Apple symbols or the short names of the
/// other platforms (05 §15.3).
fn named_key(key: NamedKey, apple: bool) -> &'static str {
    match (key, apple) {
        (NamedKey::Enter, true) => "↩",
        (NamedKey::Escape, true) => "⎋",
        (NamedKey::Tab, true) => "⇥",
        (NamedKey::Backspace, true) => "⌫",
        (NamedKey::Delete, true) => "⌦",
        (NamedKey::ArrowLeft, true) => "←",
        (NamedKey::ArrowUp, true) => "↑",
        (NamedKey::ArrowRight, true) => "→",
        (NamedKey::ArrowDown, true) => "↓",
        (NamedKey::Home, true) => "↖",
        (NamedKey::End, true) => "↘",
        (NamedKey::PageUp, true) => "⇞",
        (NamedKey::PageDown, true) => "⇟",
        (NamedKey::Escape, false) => "Esc",
        (NamedKey::Delete, false) => "Del",
        (NamedKey::ArrowLeft, false) => "Left",
        (NamedKey::ArrowUp, false) => "Up",
        (NamedKey::ArrowRight, false) => "Right",
        (NamedKey::ArrowDown, false) => "Down",
        (NamedKey::PageUp, false) => "PgUp",
        (NamedKey::PageDown, false) => "PgDn",
        (NamedKey::Insert, _) => "Ins",
        // Enter, Tab, Space, Backspace, Home, End, F1–F12 and Menu keep
        // their names.
        (other, _) => other.name(),
    }
}

pub(super) fn call(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    a.arity(1, 1)?;
    let shortcut = a.text(0)?;
    let chord = parse_chord(shortcut, &EngineUnicode, &EngineUnicode)
        .map_err(|_| domain(format!("`{shortcut}` is not a shortcut chord.")))?;
    let os = match owner_read(ev, "responsive.platform.os")? {
        Value::Symbol(os) => os,
        other => return Err(kind_error(a.name, "a platform symbol", &other)),
    };
    let apple = matches!(&*os, "macos" | "ios");
    let rtl = matches!(owner_read(ev, "layout.direction")?, Value::Symbol(d) if &*d == "rtl");
    let m = chord.modifiers;
    let key = match &chord.key {
        KeyName::Named(NamedKey::ArrowStart) => {
            named_key(if rtl { NamedKey::ArrowRight } else { NamedKey::ArrowLeft }, apple).to_string()
        }
        KeyName::Named(NamedKey::ArrowEnd) => {
            named_key(if rtl { NamedKey::ArrowLeft } else { NamedKey::ArrowRight }, apple).to_string()
        }
        KeyName::Named(key) => named_key(*key, apple).to_string(),
        KeyName::Plus => "+".to_string(),
        KeyName::Char(text) => text.chars().map(simple_uppercase).collect(),
    };
    // Each modifier is written once, whichever way the chord names it.
    let text = if apple {
        let mut out = String::new();
        for (on, symbol) in [(m.ctrl, "⌃"), (m.alt, "⌥"), (m.shift, "⇧"), (m.cmd || m.mod_key, "⌘")] {
            if on {
                out.push_str(symbol);
            }
        }
        out.push_str(&key);
        out
    } else {
        let command = if &*os == "windows" { "Win" } else { "Super" };
        let parts = [(m.ctrl || m.mod_key, "Ctrl"), (m.alt, "Alt"), (m.shift, "Shift"), (m.cmd, command)];
        let mut out: Vec<&str> = parts.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
        out.push(&key);
        out.join("+")
    };
    Ok(Value::text(&text))
}
