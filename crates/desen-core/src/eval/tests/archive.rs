//! General package-file codecs preserve the existing DSNPKG1 byte format.

use super::*;
use crate::base::archive::{Archive, Entry};
use crate::value::FileRef;

fn call(vars: &[(&str, Value)], source: &str) -> EvalResult<Value> {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert((*name).into(), value.clone());
    }
    run_in(&mut env, source)
}

fn file(value: &Value) -> &FileRef {
    let Value::File(file) = value else { panic!("expected a file, got {value:?}") };
    file
}

fn decoded(value: &Value) -> &Record {
    let Value::Record(files) = value else { panic!("expected files, got {value:?}") };
    files
}

#[test]
fn archive_files_matches_the_existing_codec_without_rewriting_content() {
    let source = record(&[
        (
            "packages/vendor/ui/1.0.0/assets/fonts/brand/400.ttf",
            Value::File(FileRef::new("original.ttf", "font/ttf", vec![0, 255, 7])),
        ),
        ("pages/work.dsn", text("page work\n")),
        (
            "embedded/test/child/1.0.0/package.dsn",
            text("desen 1\n\npackage test/child\n  version: \"1.0.0\"\n  engine: \"1.0\"\n"),
        ),
    ]);
    let result = call(&[("files", source)], "archive-files($files, \"chosen.dsnpkg\")");
    assert!(result.is_ok(), "archive-files is a real library function: {result:?}");
    let result = result.unwrap();
    let actual = file(&result);
    assert_eq!(actual.name(), "chosen.dsnpkg");
    assert_eq!(actual.mime_type(), "");
    let expected = Archive::from_entries(vec![
        Entry { path: "pages/work.dsn".into(), bytes: b"page work\n".to_vec() },
        Entry { path: "packages/vendor/ui/1.0.0/assets/fonts/brand/400.ttf".into(), bytes: vec![0, 255, 7] },
        Entry {
            path: "embedded/test/child/1.0.0/package.dsn".into(),
            bytes: b"desen 1\n\npackage test/child\n  version: \"1.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        },
    ])
    .unwrap();
    assert_eq!(actual.bytes().unwrap(), expected.to_bytes());
}

#[test]
fn unarchive_files_preserves_nfc_text_binary_vendor_and_embedded_entries() {
    let archive = Archive::from_entries(vec![
        Entry { path: "pages/work.dsn".into(), bytes: b"page work\n".to_vec() },
        Entry { path: "pages/decomposed.dsn".into(), bytes: "// e\u{301}\n".as_bytes().to_vec() },
        Entry { path: "packages/a/b/1.0.0/assets/vectors/shape.svg".into(), bytes: b"<svg/>".to_vec() },
        Entry {
            path: "embedded/a/c/1.0.0/assets/images/pixel.png".into(),
            bytes: vec![137, 80, 78, 71, 0, 255],
        },
        Entry { path: "data.bin".into(), bytes: vec![0, 255, 1] },
    ])
    .unwrap();
    let input = Value::File(FileRef::new("input.dsnpkg", "", archive.to_bytes()));
    let result = call(&[("archive", input)], "unarchive-files($archive)");
    assert!(result.is_ok(), "unarchive-files reads actual archive bytes: {result:?}");
    let result = result.unwrap();
    let files = decoded(&result);
    assert_eq!(files.get("pages/work.dsn"), Some(&text("page work\n")));
    assert_eq!(file(files.get("pages/decomposed.dsn").unwrap()).bytes().unwrap(), "// e\u{301}\n".as_bytes());
    let image = file(files.get("embedded/a/c/1.0.0/assets/images/pixel.png").unwrap());
    assert_eq!(image.name(), "pixel.png");
    assert_eq!(image.mime_type(), "image/png");
    let rebuilt = call(&[("files", result)], "archive-files($files, \"again.dsnpkg\")").unwrap();
    assert_eq!(file(&rebuilt).bytes().unwrap(), archive.to_bytes());
}

#[test]
fn malformed_archives_and_invalid_paths_are_not_silently_repaired() {
    for bytes in [vec![], b"not an archive".to_vec(), b"DSNPKG1\nentry\0".to_vec()] {
        let input = Value::File(FileRef::new("input", "", bytes));
        let result = call(&[("archive", input)], "unarchive-files($archive)");
        assert_eq!(result, Ok(Value::None));
    }
    for path in ["../escape", "/absolute", ".hidden", "a//b", "a/./b"] {
        let result =
            call(&[("files", record(&[(path, text("unchanged"))]))], "archive-files($files, \"chosen\")");
        assert_eq!(result.unwrap_err().code, "R7005", "{path}");
    }
}

#[test]
fn codec_type_errors_and_byte_costs_use_the_shared_function_rules() {
    for source in [
        "archive-files({ path: 1 }, \"chosen\")",
        "archive-files({}, 1)",
        "unarchive-files(\"not file bytes\")",
    ] {
        assert_eq!(call(&[], source).unwrap_err().code, "R7006", "{source}");
    }
    let mut env = FakeEnv::new();
    env.vars.insert(
        "files".into(),
        record(&[("payload.bin", Value::File(FileRef::new("payload.bin", "", vec![42; 4096])))]),
    );
    let result = run_in(&mut env, "archive-files($files, \"chosen\")");
    assert!(result.is_ok(), "the codec participates in evaluation: {result:?}");
    let result = result.unwrap();
    assert!(env.steps >= (file(&result).bytes().unwrap().len() as u64).div_ceil(16));
    env.vars.insert("archive".into(), result);
    env.steps = 0;
    let result = run_in(&mut env, "unarchive-files($archive)");
    assert!(result.is_ok(), "{result:?}");
    assert!(env.steps >= 4096 / 16);
}

#[test]
fn opaque_files_cannot_be_archived_or_decoded_as_empty_bytes() {
    let file = FileRef::from_shell(&desen_frame::File {
        reference: 42,
        name: "opaque.dsnpkg".into(),
        mime_type: String::new(),
        size: 100,
        bytes: None,
    });
    let file = Value::File(file);
    let error = call(
        &[("input", record(&[("assets/opaque.bin", file.clone())]))],
        "archive-files($input, \"copy.dsnpkg\")",
    )
    .unwrap_err();
    assert_eq!(error.code, "R7005");
    assert_eq!(call(&[("input", file)], "unarchive-files($input)").unwrap(), Value::None);
}
