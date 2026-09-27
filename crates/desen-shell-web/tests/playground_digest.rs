//! What scripts/trial-guard.sh compares between the merge base and HEAD
//! (docs/mvp-2.md): a digest of every output of the playground scenario,
//! and the `data.schema` entries with the Properties rows the playground
//! builds from them. The guard builds this file in both trees; the two
//! ignored tests write their text to `$DESEN_GUARD_OUT/digest.txt` and
//! `$DESEN_GUARD_OUT/schema.txt`, or print it when that is unset.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod playground_scenario;

use playground_scenario::{CARD_AT, Session, write_every_kind};

/// The scenario: the every-kind document written through the panel from an
/// empty storage, then a relaunch from what was stored that opens both
/// pages and edits a value and types it back. One line per load reply and
/// per tick output, each naming the step it belongs to.
fn scenario_digest() -> Vec<String> {
    let mut first = Session::launch(Vec::new(), true);
    write_every_kind(&mut first);
    let storage: Vec<([u8; 32], Vec<u8>)> = first.stored.clone().into_iter().collect();
    let mut again = Session::launch(storage, true);
    again.at("relaunch settles");
    again.settle();
    again.at("open the second page");
    let second = again.page_rows()[1];
    again.select_row(second);
    again.at("select its thing");
    let row = again.layer_rows()[0];
    again.select_row(row);
    again.reassign("geometry.size.width", "81");
    again.reassign("geometry.size.width", "80");
    again.at("back to the first page");
    let home = again.page_rows()[0];
    again.select_row(home);
    again.at("select Card");
    let card = again.layer_rows()[0];
    again.select_row(card);
    again.at("scroll the panel");
    again.wheel(1100.0, 400.0, 900.0);
    again.wheel(1100.0, 400.0, -300.0);
    let mut lines: Vec<String> = first.digest().iter().map(|l| format!("first {l}")).collect();
    lines.extend(again.digest().iter().map(|l| format!("relaunch {l}")));
    lines
}

/// Every `data.schema` entry as `entry <path> <class>`, then the playground's
/// Properties rows in panel order as `row <path> <class> <type>`.
fn schema_lines() -> Vec<String> {
    let mut session = Session::start();
    session.add_thing(CARD_AT.0, CARD_AT.1);
    let rows = session.row_paths();
    assert!(rows.len() > 300, "the panel shows its rows: {}", rows.len());
    let entries = desen_core::schema::entries();
    let mut lines: Vec<String> =
        entries.iter().map(|e| format!("entry {} {}", e.path, e.class.as_str())).collect();
    for path in rows {
        lines.push(match entries.iter().find(|e| e.path == path) {
            Some(e) => format!("row {path} {} {}", e.class.as_str(), e.ty.unwrap_or("-")),
            None => format!("row {path} no-entry -"),
        });
    }
    lines
}

/// Writes the lines to `$DESEN_GUARD_OUT/<name>`; without that variable,
/// returns their text for the test to print.
fn emit(name: &str, lines: &[String]) -> Option<String> {
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    match std::env::var_os("DESEN_GUARD_OUT") {
        Some(dir) => {
            std::fs::write(std::path::Path::new(&dir).join(name), text).unwrap();
            None
        }
        None => Some(text),
    }
}

#[test]
#[ignore = "run by scripts/trial-guard.sh"]
fn playground_scenario_digest() {
    if let Some(text) = emit("digest.txt", &scenario_digest()) {
        print!("{text}");
    }
}

#[test]
#[ignore = "run by scripts/trial-guard.sh"]
fn playground_schema_rows() {
    if let Some(text) = emit("schema.txt", &schema_lines()) {
        print!("{text}");
    }
}

/// The guard's comparison means something only if the same build gives
/// the same digest every time (07 §14 item 1).
#[test]
fn the_scenario_digest_is_deterministic() {
    let digest = scenario_digest();
    assert!(digest.len() > 100, "{} lines", digest.len());
    assert_eq!(digest, scenario_digest());
}
