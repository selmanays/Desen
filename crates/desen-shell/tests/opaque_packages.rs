//! Package selection and update checks cannot import or inspect language models.

use std::path::Path;

#[test]
fn shell_package_policies_keep_source_and_bindings_opaque() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for relative in ["src/update.rs", "../desen-shell-native/src/app_package.rs"] {
        let path = root.join(relative);
        let source = std::fs::read_to_string(&path)?;
        let product = source.split("\n#[cfg(test)]").next().unwrap_or_default();
        for forbidden in [
            "desen_core::syntax",
            "desen_core::value",
            "desen_core::binding",
            "desen_core::diag",
            "load_document",
            "parse_file(",
            "\"package.dsn\"",
        ] {
            assert!(
                !product.contains(forbidden),
                "{} crosses the opaque package boundary through {forbidden}",
                path.display()
            );
        }
    }
    Ok(())
}
