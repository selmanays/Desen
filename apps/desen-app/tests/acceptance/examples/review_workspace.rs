//! Focused development probe using the unchanged full workspace review.
//! This does not filter or replace the normal all-workspace acceptance test.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[path = "../tests/playground_rebuild/driver.rs"]
mod driver;
#[path = "../tests/playground_rebuild/layers.rs"]
mod layers;
#[path = "../tests/playground_rebuild/notes.rs"]
mod notes;
#[path = "../tests/playground_rebuild/oracle.rs"]
mod oracle;
#[path = "../tests/playground_scenario/mod.rs"]
mod playground_scenario;
#[path = "../tests/playground_rebuild/script.rs"]
mod script;
#[path = "../tests/playground_rebuild/ui.rs"]
mod ui;

fn main() -> Result<(), String> {
    let file = std::env::args().nth(1).ok_or("usage: review_workspace <workspace.dsn>")?;
    let bytes = playground_scenario::archive();
    let archive = desen_core::base::archive::Archive::read(&bytes).map_err(|e| format!("{e:?}"))?;
    let files = archive
        .entries()
        .iter()
        .map(|entry| {
            (
                entry.path.clone(),
                desen_core::syntax::document::Content::from_bytes(&entry.path, entry.bytes.clone()),
            )
        })
        .collect();
    let key = script::AnswerKey::new(files);
    if !ui::pages(key.package()).iter().any(|(_, path)| path == &file) {
        return Err(format!("no workspace `{file}` in the supplied source"));
    }
    let mut driver = driver::Driver::launch(bytes);
    driver.pan_canvas(desen_frame::Point { x: 320.0, y: 160.0 });
    let clicked = driver.check_workspace(&key, &file)?;
    println!("workspace review: {file}: {} physical targets; all Layers/Properties checked", clicked.len());
    Ok(())
}
