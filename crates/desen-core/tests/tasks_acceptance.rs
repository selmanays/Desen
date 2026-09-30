//! Whole Tasks trial acceptance through ordinary shell messages and CPU paint.
//! The package is loaded unchanged; only the app's binding file is swapped.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/tasks_acceptance.rs"]
mod acceptance;
#[path = "support/environment.rs"]
mod test_host;

use desen_core::syntax::parse_package;
use std::path::Path;

#[test]
fn the_tasks_trial_is_backend_independent_through_real_inputs_and_cpu_frames() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/tasks/tasks.desen");
    let files = ["package.dsn", "contract.dsn", "pages/tasks-app.dsn"]
        .into_iter()
        .map(|path| (path.to_string(), std::fs::read(base.join(path)).unwrap()))
        .collect::<Vec<_>>();
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let package = package.unwrap();
    let main = acceptance::run_case(&package, "bindings.json", test_host::environment());
    let alternative = acceptance::run_case(&package, "bindings-alt.json", test_host::environment());
    assert_eq!(main.len(), alternative.len());
    for (index, (main, alternative)) in main.iter().zip(alternative.iter()).enumerate() {
        assert!(main.output == alternative.output, "observable TickOutput differs at step {index}");
        assert!(main.pixels == alternative.pixels, "CPU pixels differ at step {index}");
    }
}
