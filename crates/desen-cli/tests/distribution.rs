#![allow(clippy::unwrap_used)]

use desen_core::base::json::{self, Json};

#[test]
fn wasm_host_reads_the_actual_engine_version_from_the_shared_cli() {
    let result = json::parse_bytes(&desen_cli::files::execute(br#"{"operation":"version"}"#)).unwrap();
    let (major, minor, patch) = desen_core::engine::load::ENGINE_VERSION;
    assert_eq!(result.get("exit"), Some(&Json::Number(0.0)));
    assert_eq!(result.get("version"), Some(&Json::String(format!("{major}.{minor}.{patch}"))));
}
