//! What scripts/trial-guard.sh compares between the merge base and HEAD
//! (apps/desen-app/docs/version-2.md): a digest of every output of the playground scenario,
//! and the `data.schema` entries with the Properties rows the playground
//! builds from them. The guard builds this file in both trees; the two
//! ignored tests write their text to `$DESEN_GUARD_OUT/digest.txt` and
//! `$DESEN_GUARD_OUT/schema.txt`, or print it when that is unset.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod playground_scenario;

use playground_scenario::{Session, browse, thing};

/// The scenario: the editor browsed from launch (`browse`). One line per
/// load reply and per tick output, each naming the step it belongs to.
fn scenario_digest() -> Vec<String> {
    let mut session = Session::launch(Vec::new(), true);
    browse(&mut session);
    assert!(session.stored.is_empty(), "the editor stores nothing");
    session.digest().to_vec()
}

/// Every `data.schema` entry as `entry <path> <class>`, then the playground's
/// Properties rows in panel order as `row <path> <class> <type>`.
fn schema_lines() -> Vec<String> {
    let mut session = Session::start();
    let row = session.layer_row(&thing(""));
    session.select_row(row);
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
