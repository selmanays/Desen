//! Existing native expand API only. Real authored SVG files supply the
//! two packages' same-stem assets; these are value/owner assertions, not
//! claims that a renderer or decoder has executed.
use crate::syntax::document::Content;
use crate::value::{Record, Value};
use std::rc::Rc;

fn manifest(identity: &str, entry: Option<&str>, uses: &str) -> String {
    let entry = entry.map(|name| format!("  entry: {name}\n")).unwrap_or_default();
    format!("desen 1\n\npackage {identity}\n  version: \"0.1.0\"\n  engine: \"1.0\"\n{entry}{uses}")
}
fn labels(node: &Value, out: &mut Vec<String>) {
    if let Value::Record(node) = node {
        if let Some(Value::Record(properties)) = node.get("properties")
            && let Some(Value::Text(text)) = properties.get("content.text.value")
        {
            out.push(text.to_string());
        }
        if let Some(Value::List(children)) = node.get("children") {
            for child in children.iter() {
                labels(child, out);
            }
        }
    }
}
fn evaluated(files: &[(&str, &str)]) -> Vec<String> {
    let folder = crate::syntax::read_folder(
        files
            .iter()
            .map(|(path, text)| (path.to_string(), Content::from_bytes(path, text.as_bytes().to_vec())))
            .collect(),
        &[],
    );
    assert!(!folder.diagnostics.iter().any(|diagnostic| diagnostic.is_error()), "{:#?}", folder.diagnostics);
    let document = crate::eval::package_map::package_value(&folder);
    let scope = Value::record(
        [
            (Rc::from("environment"), Value::record(Record::new())),
            (Rc::from("modes"), Value::record(Record::new())),
            (Rc::from("arguments"), Value::record(Record::new())),
            (Rc::from("states"), Value::record(Record::new())),
            (Rc::from("data"), Value::record(Record::new())),
            (Rc::from("statuses"), Value::record(Record::new())),
            (Rc::from("forced"), Value::record(Record::new())),
            (Rc::from("now"), Value::Time(0.0)),
            (Rc::from("seed"), Value::Number(7.0)),
        ]
        .into_iter()
        .collect(),
    );
    let (nodes, _) = crate::runtime::expand(&document, "pages/app.dsn#app", &scope).unwrap();
    let Value::List(nodes) = nodes else { panic!("native CanvasNode list") };
    let mut text = Vec::new();
    for node in nodes.iter() {
        labels(node, &mut text);
    }
    text
}

#[test]
fn actual_asset_values_keep_their_package_across_arguments_qualified_refs_and_any() {
    let app = manifest("test/a5-asset-identity", Some("app"), "  uses\n    ui: \"acme/a5-asset-ui@0.1.0\"\n");
    let library = manifest("acme/a5-asset-ui", None, "");
    let first = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 160\n  geometry.size.height: 80\n\n  thing host\n    structure.instance: ui::badge\n    icon: logo\n";
    let badge = "thing badge\n  structure.template: true\n  structure.parameters: { $icon: vector }\n  state.local: { $own: vector = var(pictures.icon) }\n  content.text.value: $own == $icon ? \"same\" : \"distinct\"\n";
    let any = "thing any-badge\n  structure.template: true\n  structure.parameters: { $icon: any }\n  state.local: { $own: vector = var(pictures.icon), $typed: vector = $icon, $word: any = logo }\n  content.text.value: $own == $typed ? \"same\" : \"distinct\"\n\n  thing plain\n    content.text.value: match $word { symbol: \"plain-symbol\", _: \"wrong\" }\n";
    let pictures = "variables pictures: vector\n  icon: logo\n";
    let mut files = vec![
        ("package.dsn", app.as_str()),
        ("pages/app.dsn", first),
        ("variables/pictures.dsn", pictures),
        (
            "assets/vectors/logo.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\" viewBox=\"0 0 1 1\"><path d=\"M0 0H1V1H0Z\" fill=\"#f00\"/></svg>",
        ),
        ("packages/ui/package.dsn", library.as_str()),
        ("packages/ui/templates/badge.dsn", badge),
        ("packages/ui/templates/any-badge.dsn", any),
        ("packages/ui/variables/pictures.dsn", pictures),
        (
            "packages/ui/assets/vectors/logo.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\" viewBox=\"0 0 1 1\"><path d=\"M0 0H1V1H0Z\" fill=\"#00f\"/></svg>",
        ),
    ];
    assert_eq!(
        evaluated(&files),
        vec!["distinct"],
        "the first assertion uses only existing unqualified asset/argument support: the host and library have real different package owners despite equal stems"
    );
    let full = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 160\n  geometry.size.height: 80\n  layout.flow: horizontal\n\n  thing host\n    structure.instance: ui::badge\n    icon: logo\n\n  thing qualified\n    structure.instance: ui::badge\n    icon: ui::logo\n\n  thing variable\n    structure.instance: ui::badge\n    icon: var(pictures.icon)\n\n  thing through-any\n    structure.instance: ui::any-badge\n    icon: var(pictures.icon)\n";
    files[1] = ("pages/app.dsn", full);
    assert_eq!(
        evaluated(&files),
        vec!["distinct", "same", "distinct", "distinct", "plain-symbol"],
        "actual package+stem equality, qualified own asset equality and typed variable provenance through any must coexist"
    );
}

#[test]
fn transitive_asset_storage_keeps_exact_loaded_owner_and_legacy_references() {
    use crate::base::archive::{Archive, Entry};
    use crate::base::sha256::sha256;
    use crate::compile::Program;
    use crate::runtime::{LaunchOptions, NoHost, Runtime, persist};
    use crate::types::{Type, TypeEnv};
    use crate::value::AssetKind;

    fn source(
        include_nested: bool,
    ) -> (
        crate::syntax::folder::Folder,
        Vec<(String, crate::syntax::document::Package)>,
        crate::check::Context,
        Program,
        crate::base::sha256::Digest,
    ) {
        let root = manifest("test/asset-store", Some("home"), "  uses\n    ui: \"acme/asset-outer@0.1.0\"\n");
        let outer = manifest("acme/asset-outer", None, "  uses\n    icons: \"acme/asset-icons@0.1.0\"\n");
        let inner = manifest("acme/asset-icons", None, "");
        let mut files = vec![
            ("package.dsn".to_string(), root.into_bytes()),
            ("pages/home.dsn".to_string(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $saved: any }\n  state.persistence: { $saved key \"icon\" }\n".to_vec()),
            ("packages/ui/package.dsn".to_string(), outer.into_bytes()),
            ("packages/ui/templates/panel.dsn".to_string(), b"thing panel\n  structure.template: true\n".to_vec()),
            ("packages/ui/packages/icons/package.dsn".to_string(), inner.into_bytes()),
            ("assets/vectors/logo.svg".to_string(), b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\" viewBox=\"0 0 1 1\"><path d=\"M0 0H1V1H0Z\" fill=\"#f00\"/></svg>".to_vec()),
            ("packages/ui/assets/vectors/direct.svg".to_string(), b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\" viewBox=\"0 0 1 1\"><path d=\"M0 0H1V1H0Z\" fill=\"#0f0\"/></svg>".to_vec()),
        ];
        if include_nested {
            files.push(("packages/ui/packages/icons/assets/vectors/logo.svg".to_string(), b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\" viewBox=\"0 0 1 1\"><path d=\"M0 0H1V1H0Z\" fill=\"#00f\"/></svg>".to_vec()));
        }
        let archive = Archive::from_entries(
            files.iter().map(|(path, bytes)| Entry { path: path.clone(), bytes: bytes.clone() }).collect(),
        )
        .unwrap();
        let hash = sha256(&archive.to_bytes());
        let folder = crate::syntax::read_folder(
            files
                .into_iter()
                .map(|(path, bytes)| {
                    let content = Content::from_bytes(&path, bytes);
                    (path, content)
                })
                .collect(),
            &[],
        );
        assert!(
            !folder.diagnostics.iter().any(|diagnostic| diagnostic.is_error()),
            "{:#?}",
            folder.diagnostics
        );
        let (dependencies, diagnostics) = crate::runtime::library_sources::resolve_sources(&folder).unwrap();
        assert!(!diagnostics.iter().any(|diagnostic| diagnostic.is_error()), "{diagnostics:#?}");
        let context = crate::check::Context::from_folder(&folder);
        let program = Program::for_canvas_in(&folder.package, &dependencies, &context);
        (folder, dependencies, context, program, hash)
    }

    let (folder, dependencies, context, program, hash) = source(true);
    let panel = *program.templates.get("ui::panel").expect("actual native library definition");
    let lexical = program.asset_types(Some(panel));
    let asset = lexical.asset(AssetKind::Vector, "icons::logo").expect("actual nested source asset");
    assert_eq!(asset.package(), Some("acme/asset-icons@0.1.0"));
    let value = Value::record(
        [(Rc::from("nested"), Value::list(vec![Value::Asset(asset.clone())]))].into_iter().collect(),
    );
    let encoded = persist::encode_with_assets(&value, &|asset| program.persistent_asset_reference(asset));
    assert!(encoded.is_ok(), "a real loaded transitive asset must not become unstorable: {encoded:?}");
    let encoded = encoded.unwrap();
    assert!(
        encoded.contains("\"vec\":{\"package\":\"acme/asset-icons@0.1.0\",\"stem\":\"logo\"}"),
        "{encoded}"
    );
    assert!(!encoded.contains("ui/icons::logo"), "no fabricated alias spelling: {encoded}");
    let decoded = persist::decode(encoded.as_bytes()).expect("native tagged reference decoder");
    let rebound = crate::eval::convert(decoded, &Type::Any, &program.asset_types(None)).unwrap();
    assert_eq!(rebound, value, "any aggregates keep the exact owner and stem");
    let host_asset = program.asset_types(None).asset(AssetKind::Vector, "logo").unwrap();
    assert_ne!(asset, host_asset, "equal stems from real different packages remain distinct");
    for reference in ["logo", "ui::direct"] {
        let asset = program.asset_types(None).asset(AssetKind::Vector, reference).unwrap();
        let value = Value::Asset(asset);
        let encoded =
            persist::encode_with_assets(&value, &|asset| program.persistent_asset_reference(asset)).unwrap();
        assert_eq!(encoded, format!("{{\"desen\":1,\"v\":{{\"vec\":\"{reference}\"}}}}"));
        let decoded = persist::decode(encoded.as_bytes()).unwrap();
        assert_eq!(crate::eval::convert(decoded, &Type::Any, &program.asset_types(None)).unwrap(), value);
    }
    let address = persist::address("test", "asset-store", "icon", &[]);
    let mut runtime = Runtime::with_dependencies(&folder.package, &dependencies, &context, hash).unwrap();
    let mut host = NoHost;
    let mut launch = LaunchOptions::headless(7, 1000.0);
    launch.storage = vec![(address, encoded.as_bytes().to_vec())];
    runtime.launch(&mut host, launch);
    let home = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(runtime.state(&mut host, home, "saved"), Some(value.clone()));
    assert!(!runtime.take_diagnostics().iter().any(|diagnostic| diagnostic.code == "R7009"));
    let (folder, dependencies, context, absent, hash) = source(false);
    let decoded = persist::decode(encoded.as_bytes()).unwrap();
    assert!(
        crate::eval::convert(decoded, &Type::Any, &absent.asset_types(None)).is_err(),
        "the receiving loaded registry must verify the actual kind/stem"
    );
    let changed_pin = encoded.replace("acme/asset-icons@0.1.0", "acme/asset-icons@0.2.0");
    assert!(
        crate::eval::convert(
            persist::decode(changed_pin.as_bytes()).unwrap(),
            &Type::Any,
            &program.asset_types(None)
        )
        .is_err(),
        "an owner pin cannot be guessed or redirected"
    );
    let changed_kind = encoded.replace("\"vec\":", "\"img\":");
    assert!(
        crate::eval::convert(
            persist::decode(changed_kind.as_bytes()).unwrap(),
            &Type::Any,
            &program.asset_types(None)
        )
        .is_err(),
        "an SVG cannot satisfy image provenance"
    );
    let mut stale = Runtime::with_dependencies(&folder.package, &dependencies, &context, hash).unwrap();
    let mut launch = LaunchOptions::headless(7, 1000.0);
    launch.storage = vec![(address, encoded.into_bytes())];
    stale.launch(&mut host, launch);
    let home = stale.find("screens/home.dsn#home").unwrap();
    assert_eq!(stale.state(&mut host, home, "saved"), Some(Value::None));
    assert!(
        stale.take_diagnostics().iter().any(|diagnostic| diagnostic.code == "R7009"),
        "a removed actual asset must take the existing persisted-value diagnostic path"
    );
}
