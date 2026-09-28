//! Persistence compatibility of the playground (docs/mvp-2.md): a stored
//! document written by an earlier engine must still load. A document that
//! no longer fits `Document` loads as the default with R7009, and the next
//! write replaces the stored blob, which would lose the designer's work
//! (04 §3.3). The committed fixture is the blob the playground of
//! 2026-09-27 stored after `write_every_kind`: every kind of value the
//! Properties panel stores, on two pages, the second without a name.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod playground_scenario;
mod support;

use std::collections::BTreeSet;
use std::path::PathBuf;

use desen_core::base::json::{self, Json};
use desen_core::runtime::persist;
use playground_scenario::{Session, W, document_address, write_every_kind};

fn fixture_path() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/playground-every-kind.json")
}

fn fixture() -> Vec<u8> {
    std::fs::read(fixture_path()).unwrap()
}

/// The kinds of stored values in a blob (04 §3.5): the JSON types and the
/// tags, and the ops of its expr nodes.
fn kinds(blob: &[u8]) -> (BTreeSet<String>, BTreeSet<String>) {
    fn walk(json: &Json, kinds: &mut BTreeSet<String>, ops: &mut BTreeSet<String>) {
        match json {
            Json::Null => {
                kinds.insert("none".into());
            }
            Json::Bool(_) => {
                kinds.insert("boolean".into());
            }
            Json::Number(_) => {
                kinds.insert("number".into());
            }
            Json::String(_) => {
                kinds.insert("text".into());
            }
            Json::Array(items) => {
                kinds.insert("list".into());
                items.iter().for_each(|item| walk(item, kinds, ops));
            }
            Json::Object(members) => {
                let [(tag, inner)] = members.as_slice() else {
                    panic!("a stored value has one tag: {json:?}")
                };
                kinds.insert(tag.clone());
                if tag == "e" {
                    let op = inner.get("m").and_then(|m| match m {
                        Json::Array(fields) => fields.first().cloned(),
                        _ => None,
                    });
                    match op {
                        Some(Json::Array(pair)) if pair.first() == Some(&Json::String("op".into())) => {
                            if let Some(Json::String(op)) = pair.get(1) {
                                ops.insert(op.clone());
                            }
                        }
                        other => panic!("an expr node starts with its op: {other:?}"),
                    }
                }
                match (tag.as_str(), inner) {
                    ("m", Json::Array(pairs)) => {
                        for pair in pairs {
                            let Json::Array(pair) = pair else { panic!("a map entry is a pair") };
                            walk(&pair[1], kinds, ops);
                        }
                    }
                    ("e", inner) => walk(inner, kinds, ops),
                    _ => {}
                }
            }
        }
    }
    let json = json::parse_bytes(blob).unwrap();
    let mut kinds = BTreeSet::new();
    let mut ops = BTreeSet::new();
    walk(json.get("v").unwrap(), &mut kinds, &mut ops);
    (kinds, ops)
}

/// The labels (`identity.metadata`'s `label`) in a blob's text.
fn labels(blob: &[u8]) -> Vec<String> {
    let text = String::from_utf8(blob.to_vec()).unwrap();
    let marker = "[\"label\",\"";
    text.match_indices(marker)
        .map(|(at, _)| {
            let rest = &text[at + marker.len()..];
            rest[..rest.find('"').unwrap()].to_string()
        })
        .collect()
}

/// Asserts that a stored blob is the expected one, byte for byte. Blobs are
/// JSON text, so a failure shows the text around the first byte that
/// differs rather than two arrays of numbers.
#[track_caller]
fn assert_same_blob(actual: &[u8], expected: &[u8], what: &str) {
    if actual == expected {
        return;
    }
    let at =
        actual.iter().zip(expected).position(|(a, e)| a != e).unwrap_or(actual.len().min(expected.len()));
    let around = |blob: &[u8]| {
        let before = String::from_utf8_lossy(&blob[at.saturating_sub(80)..at]);
        let after = String::from_utf8_lossy(&blob[at..(at + 80).min(blob.len())]);
        format!("…{before}[>]{after}…")
    };
    panic!(
        "{what}: the bytes differ from byte {at} on ({} bytes, expected {}); [>] marks it\n  actual:   {}\n  expected: {}",
        actual.len(),
        expected.len(),
        around(actual),
        around(expected),
    );
}

/// Writes the last frame to `target/engine-tests/<name>.png` for looking at.
fn save(session: &Session, name: &str) {
    support::png::write(name, W, playground_scenario::H, &session.pixels);
}

/// The pixel of the last frame at a viewport point.
fn pixel(session: &Session, x: f32, y: f32) -> [u8; 4] {
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    session.pixels[i..i + 4].try_into().unwrap()
}

/// The fill of a drawn thing, sampled near its bottom end corner, where
/// neither its text nor a child in its flow sits.
fn fill_of(session: &Session, thing: u64) -> [u8; 4] {
    let b = session.engine.bounds(thing).expect("laid out");
    pixel(session, (b.x + b.width - 4.0) as f32, (b.y + b.height - 4.0) as f32)
}

#[test]
fn the_fixture_holds_every_kind_the_panel_stores() {
    let blob = fixture();
    let (kinds, ops) = kinds(&blob);
    let expected =
        ["a", "boolean", "c", "d", "e", "fr", "l", "list", "m", "none", "number", "p", "s", "text"];
    assert_eq!(kinds, expected.iter().map(|k| k.to_string()).collect(), "{}", String::from_utf8_lossy(&blob));
    let expected_ops = [
        "binary",
        "call",
        "cond",
        "declarations",
        "emit",
        "event-declarations",
        "list",
        "match",
        "member",
        "self",
        "set",
        "t-builtin",
        "t-record",
        "text",
        "var",
        "wild",
    ];
    assert_eq!(ops, expected_ops.iter().map(|op| op.to_string()).collect(), "the expr nodes' ops");
    assert_eq!(labels(&blob), ["Home", "Card", "Nested", "Logic", "Second page thing"]);
    // The persistence encoding reads it and writes it back byte for byte.
    let value = persist::decode(&blob).expect("the blob decodes");
    assert_same_blob(persist::encode(&value).unwrap().as_bytes(), &blob, "the fixture encoded again");
}

/// The playground relaunched from the fixture: no R7009, both pages draw,
/// and a write after an edit that is undone by hand stores the same bytes.
#[test]
fn a_stored_document_of_every_kind_loads_renders_and_writes_back_the_same_bytes() {
    let blob = fixture();
    let mut s = Session::launch(vec![(document_address(), blob.clone())], false);
    s.settle();
    save(&s, "playground-compat-home");
    let r7009: Vec<_> = s.diagnostics.iter().filter(|d| d.code == "R7009").collect();
    assert!(r7009.is_empty(), "the stored document no longer fits: {r7009:#?}");
    for write in &s.writes {
        assert_same_blob(write, &blob, "a write at launch");
    }
    // The first page: its Layers rows and its drawn things.
    let rows = s.layer_rows();
    assert_eq!(rows.len(), 3, "Card, Nested and Logic");
    let drawn = s.drawn();
    assert_eq!(drawn.len(), 3, "Card, Nested and Logic are drawn");
    assert_eq!(fill_of(&s, drawn[0]), [0x0D, 0x99, 0xFF, 0xFF], "Card's fill");
    // The second page.
    let pages = s.page_rows();
    assert_eq!(pages.len(), 2);
    s.select_row(pages[1]);
    s.settle();
    save(&s, "playground-compat-second");
    assert_eq!(s.layer_rows().len(), 1);
    let drawn = s.drawn();
    assert_eq!(drawn.len(), 1, "the second page's thing is drawn");
    assert_eq!(fill_of(&s, drawn[0]), [0xF2, 0x48, 0x22, 0xFF], "its fill");
    // An edit, then the old value typed back: the document is the stored
    // one again, and so are its bytes.
    let row = s.layer_rows()[0];
    s.select_row(row);
    let before = s.writes.len();
    s.reassign("geometry.size.width", "81");
    assert_ne!(s.writes.last().unwrap(), &blob, "the edit is stored");
    s.reassign("geometry.size.width", "80");
    assert!(s.writes.len() >= before + 2, "both edits are stored");
    assert_same_blob(s.writes.last().unwrap(), &blob, "the document written back");
    let warnings: Vec<_> = s.diagnostics.iter().filter(|d| d.code == "R7009").collect();
    assert!(warnings.is_empty(), "{warnings:#?}");
}

/// Writes the fixture from today's playground when
/// `DESEN_WRITE_PLAYGROUND_FIXTURE=1`. The committed fixture is what the
/// playground of 2026-09-27 stored, before pages were born with their
/// names: it stays so, as the document an earlier engine left behind.
/// Rewrite it only for a deliberate format change.
/// `DESEN_WRITE_PLAYGROUND_FIXTURE=1 cargo test -p desen-shell-web --test playground_persistence -- --ignored`
#[test]
#[ignore = "writes the fixture"]
fn write_the_every_kind_fixture() {
    if std::env::var("DESEN_WRITE_PLAYGROUND_FIXTURE").as_deref() != Ok("1") {
        eprintln!("set DESEN_WRITE_PLAYGROUND_FIXTURE=1 to write the fixture");
        return;
    }
    let mut s = Session::start();
    write_every_kind(&mut s);
    let blob = s.stored.get(&document_address()).expect("the document is stored").clone();
    std::fs::create_dir_all(fixture_path().parent().unwrap()).unwrap();
    std::fs::write(fixture_path(), &blob).unwrap();
}
