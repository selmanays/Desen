//! Real value/codec/catalog contracts. Root must execute these with the
//! Engine regressions; no worker execution is claimed.
use super::*;
use crate::runtime::persist;
use crate::value::{AssetRef, ImageRef};

#[test]
fn original_content_equality_hash_and_lazy_pixel_ownership() {
    let a = ImageRef::from_encoded(BLACK.to_vec()).unwrap();
    let b = ImageRef::from_encoded(BLACK.to_vec()).unwrap();
    assert_eq!(a, b);
    assert_ne!(a, ImageRef::from_encoded(WHITE.to_vec()).unwrap());
    assert_eq!(a.encoded(), BLACK);
    assert_eq!((a.width(), a.height()), (1, 1));
    let hash = |image| {
        use std::hash::Hasher;
        let mut state = std::hash::DefaultHasher::new();
        Value::Image(image).hash_deep(&mut state);
        state.finish()
    };
    assert_eq!(hash(a.clone()), hash(b));
    let mut catalog = Catalog::default();
    let first = catalog.file_image(&FileRef::new("one.png", "image/png", BLACK.to_vec())).unwrap();
    assert_eq!(first, a);
    assert_eq!(
        catalog.retained_pixel_bytes(),
        0,
        "an immutable value validates without keeping decoded RGBA"
    );
    assert_eq!(catalog.decode_count(), 0);
    let image = Value::Image(first);
    let leaf = crate::leaf!("content.image.source");
    let resolved = catalog.resolve(1, leaf, &image, 1.0).unwrap().unwrap();
    assert_eq!(resolved.pixels.rgba(), [0, 0, 0, 255]);
    assert_eq!(catalog.decode_count(), 1);
    drop(resolved);
    catalog.finish_paint(&[]);
    assert_eq!(
        catalog.retained_pixel_bytes(),
        0,
        "an externally retained/history image cannot retain decoder pixels"
    );
    assert_eq!(persist::decode(persist::encode(&image).unwrap().as_bytes()), Some(image));
}
#[test]
fn encoded_image_restore_keeps_legacy_asset_tags_and_rejects_false_sources() {
    let image = Value::Image(ImageRef::from_encoded(BLACK.to_vec()).unwrap());
    assert_eq!(
        persist::encode(&image).unwrap(),
        format!("{{\"desen\":1,\"v\":{{\"image\":\"{}\"}}}}", crate::base::base64::encode(BLACK))
    );
    for (tag, kind) in [("img", AssetKind::Image), ("vec", AssetKind::Vector), ("font", AssetKind::Font)] {
        let value = Value::Asset(AssetRef::pending(kind, "ui::art"));
        let blob = format!("{{\"desen\":1,\"v\":{{\"{tag}\":\"ui::art\"}}}}");
        assert_eq!(persist::encode(&value).unwrap(), blob);
        assert_eq!(persist::decode(blob.as_bytes()), Some(value));
    }
    for payload in
        ["\"\"", "\"Zg\"", "\"Zh==\"", "\"R0lGODlhAQABAAAAACwAAAAAAQABAAA=\"", "{\"width\":1,\"height\":1}"]
    {
        let blob = format!("{{\"desen\":1,\"v\":{{\"image\":{payload}}}}}");
        assert_eq!(persist::decode(blob.as_bytes()), None, "{blob}");
    }
    let mut corrupt = BLACK.to_vec();
    corrupt[29] ^= 1;
    assert!(ImageRef::from_encoded(corrupt.clone()).is_err());
    let blob = format!("{{\"desen\":1,\"v\":{{\"image\":\"{}\"}}}}", crate::base::base64::encode(&corrupt));
    assert_eq!(persist::decode(blob.as_bytes()), None);
    let oversized = vec![0; crate::raster::MAX_ENCODED_BYTES + 1];
    assert_eq!(ImageRef::from_encoded(oversized.clone()).unwrap_err(), DecodeError::Limit);
    assert_eq!(Pixels::decode(&oversized).unwrap_err(), DecodeError::Limit);
}
#[test]
fn actual_bound_asset_owner_and_density_select_the_real_namespace() {
    use crate::syntax::document::Content;
    use crate::types::TypeEnv;
    let manifest = |name: &str, entry: &str, uses: &str| {
        format!("desen 1\n\npackage {name}\n  version: \"0.1.0\"\n  engine: \"1.0\"\n{entry}{uses}")
    };
    let files = vec![
        (
            "package.dsn",
            manifest("test/image-owner", "  entry: app\n", "  uses\n    ui: \"test/image-library@0.1.0\"\n")
                .into_bytes(),
        ),
        ("pages/app.dsn", b"page app\n\nthing app\n  structure.screen: true\n".to_vec()),
        ("assets/images/art.png", BLACK.to_vec()),
        ("packages/ui/package.dsn", manifest("test/image-library", "", "").into_bytes()),
        ("packages/ui/templates/panel.dsn", b"thing panel\n  structure.template: true\n".to_vec()),
        ("packages/ui/assets/images/art.png", WHITE.to_vec()),
        ("packages/ui/assets/images/art@2x.png", GRAY2.to_vec()),
    ];
    let folder = crate::syntax::read_folder(
        files.into_iter().map(|(path, bytes)| (path.to_string(), Content::from_bytes(path, bytes))).collect(),
        &[],
    );
    assert!(!folder.diagnostics.iter().any(crate::diag::Diagnostic::is_error), "{:#?}", folder.diagnostics);
    let (dependencies, _) = crate::runtime::library_sources::resolve_sources(&folder).unwrap();
    let context = crate::check::Context::from_folder(&folder);
    let program = crate::compile::Program::for_canvas_in(&folder.package, &dependencies, &context);
    let types = program.asset_types(None);
    let host = types.asset(AssetKind::Image, "art").unwrap();
    let library = types.asset(AssetKind::Image, "ui::art").unwrap();
    assert_ne!(host, library);
    let mut catalog = Catalog::from_folder(&folder);
    assert!(catalog.validate(&folder).is_empty());
    let leaf = crate::leaf!("content.image.source");
    let black = catalog.resolve(1, leaf, &Value::Asset(host), 1.0).unwrap().unwrap();
    assert_eq!(black.pixels.rgba(), [0, 0, 0, 255]);
    let white = catalog.resolve(2, leaf, &Value::Asset(library.clone()), 1.0).unwrap().unwrap();
    assert_eq!(white.pixels.rgba(), [255, 255, 255, 255]);
    let gray = catalog.resolve(2, leaf, &Value::Asset(library), 2.0).unwrap().unwrap();
    assert_eq!((gray.pixels.width, gray.pixels.height), (2, 2));
    assert_eq!(gray.pixels.rgba(), [128, 128, 128, 255].repeat(4));
    assert_eq!((gray.natural_width, gray.natural_height), (1.0, 1.0));
    assert!(
        catalog.resolve(3, leaf, &Value::symbol("art"), 1.0).is_err(),
        "a plain symbol is not a bound package asset"
    );
    assert!(
        catalog.resolve(3, leaf, &Value::Asset(AssetRef::pending(AssetKind::Image, "art")), 1.0).is_err(),
        "unbound persisted references require the actual receiving registry"
    );
}
const BLACK: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 58,
    126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const WHITE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 58,
    126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 248, 15, 0, 1, 1, 1, 0, 177, 56, 246, 20, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const GRAY2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 0, 0, 0, 0, 87,
    221, 82, 248, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 104, 104, 96, 104, 104, 0, 0, 6, 6, 2, 1, 44,
    193, 80, 215, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
