//! The Desen App package running headless: an editor of its
//! own package (08 §8.2, §9). Layout is left out, so what needs bounds, the
//! canvas's hit testing and its Add tool, is in the web shell's tests.

use super::runtime_support::*;
use super::{account, compile::playground_package};
use desen_core::base::archive::archive_folder;
use desen_core::leaf;

const ROOT: &str = "screens/playground.dsn#playground";
const SOURCE: &str = "templates/editor-workspace.dsn#editor-workspace";

/// The playground's root as the canvas draws its main example, `empty`
/// (08 §6.2 item 2).
const EMPTY: &str = "templates/editor-workspace.dsn#editor-workspace[empty]";

/// The same root in its `in-use` example, which holds a sample project.
const IN_USE: &str = "templates/editor-workspace.dsn#editor-workspace[in-use]";

/// The editor scope of an actual destination, including older captured fixtures.
fn editor_in(h: &Harness, destination: ThingRef) -> ThingRef {
    let identity = format!("{}/editor", h.rt.identity(destination).unwrap());
    h.rt.children(destination)
        .into_iter()
        .find(|&thing| h.rt.identity(thing).as_deref() == Some(identity.as_str()))
        .unwrap_or(destination)
}

fn editor(h: &Harness) -> ThingRef {
    editor_in(h, h.rt.root().expect("the active Editor destination"))
}

/// A shared template instance's children have private runtime identities.
fn ui_path(h: &Harness, path: &str) -> String {
    let destination = h.rt.root().expect("the active destination");
    let root = editor_in(h, destination);
    let private = if root == destination { "" } else { "." };
    format!("{}/{private}{path}", h.rt.identity(root).unwrap())
}

/// The playground launched as the engine launches it: its archive's
/// entries are what `data.package.files` reads.
pub(crate) fn launch() -> Harness {
    launch_project(true)
}

fn launch_project(choose_editor: bool) -> Harness {
    let dir = crate::source_root();
    let files: Vec<_> =
        archive_folder(&dir).unwrap().into_entries().into_iter().map(|e| (e.path, e.bytes)).collect();
    let package = playground_package();
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(&account::bindings(&package)));
    rt.set_package_files(files.clone());
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    let mut h = Harness { rt, host, time: 1_000.0, launched };
    let startup = h.launched.effects.clone();
    let mut account = account::Fixture::default();
    answer_account_requests(&mut h, startup, &mut account);
    complete_layout(&mut h, &mut account);
    open_project(&mut h, files, &mut account);
    if choose_editor {
        choose_editor_page(&mut h);
    }
    h
}

/// A test package that extends the playground with more files, launched
/// the same way on `host`, which answers the geometry readouts: the editor
/// opens it, extra pages included.
fn launch_on(extra: &[(&str, &str)], mut host: Box<dyn Host>) -> Harness {
    let dir = crate::source_root();
    let mut files: Vec<(String, Vec<u8>)> =
        archive_folder(&dir).unwrap().into_entries().into_iter().map(|e| (e.path, e.bytes)).collect();
    files.extend(extra.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())));
    let (package, diagnostics) = desen_core::syntax::parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let package = package.unwrap();
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(&account::bindings(&package)));
    rt.set_package_files(files.clone());
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    let mut h = Harness { rt, host, time: 1_000.0, launched };
    let startup = h.launched.effects.clone();
    let mut account = account::Fixture::default();
    answer_account_requests(&mut h, startup, &mut account);
    complete_layout(&mut h, &mut account);
    open_project(&mut h, files, &mut account);
    choose_editor_page(&mut h);
    h
}

fn open_project(h: &mut Harness, files: Vec<(String, Vec<u8>)>, account: &mut account::Fixture) {
    use desen_frame::{DataPart, DataReply, Request, StoreOperation};
    let open = h.find("screens/projects.dsn#projects/actions/import");
    let result = press(h, open);
    let request = result
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Request(Request::Store { id, operation: StoreOperation::Open, .. }) => Some(*id),
            _ => None,
        })
        .expect("the folder request");
    let value = account::files(files);
    h.time += 1.0;
    let result = h.rt.data_task(&mut *h.host, h.time, &DataReply { request, part: DataPart::End { value } });
    answer_account_requests(h, result.effects, account);
    complete_layout(h, account);
    assert!(h.diagnostics().is_empty(), "the chosen project opens");
}

/// The headless layout host explicitly reports the active destination's
/// visibility at the same runtime boundary used by the actual engine.
fn complete_layout(h: &mut Harness, account: &mut account::Fixture) {
    for _ in 0..8 {
        let active = h.rt.root();
        h.time += 1.0;
        h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time);
        for root in h.rt.things().into_iter().filter(|thing| thing.parent.is_none()) {
            h.rt.set_on_screen(root.thing, Some(root.thing) == active);
        }
        h.rt.history_layout_complete();
        h.rt.layout_visibility(&mut *h.host);
        h.rt.layout_completed(&mut *h.host);
        let result = h.rt.end_task(&mut *h.host);
        answer_account_requests(h, result.effects, account);
        if h.rt.root() == active {
            return;
        }
    }
    panic!("the chosen project did not settle after layout");
}

fn answer_account_requests(h: &mut Harness, effects: Vec<Effect>, account: &mut account::Fixture) {
    use desen_frame::Request;
    use std::collections::VecDeque;
    let mut pending: VecDeque<_> = effects.into();
    while let Some(effect) = pending.pop_front() {
        let Effect::Request(Request::Http(request)) = effect else { continue };
        for response in account.responses(&request) {
            h.time += 1.0;
            let result = h.rt.response_task(&mut *h.host, h.time, &response);
            pending.extend(result.effects);
        }
    }
}

fn choose_editor_page(h: &mut Harness) {
    let row = h.find(&format!("{}{}/.body/name", templates_prefix(h), key("editor-workspace")));
    press(h, row);
}

/// The canvas nodes of the editor's `$canvas`, in pre-order.
fn drawn_nodes(h: &mut Harness) -> Vec<Value> {
    let root = editor(h);
    let Value::List(nodes) = h.state(root, "nodes") else { panic!("no canvas nodes") };
    nodes.to_vec()
}

fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(r) => r.get(name).cloned().unwrap_or(Value::None),
        _ => Value::None,
    }
}

fn text(value: &str) -> Value {
    Value::text(value)
}

/// A copy key's text in a runtime identity (08 §6.1 item 3, §6.2 item 1).
fn key(identity: &str) -> String {
    let mut out = String::new();
    for c in identity.chars() {
        match c {
            '%' => out.push_str("%25"),
            '/' => out.push_str("%2F"),
            '#' => out.push_str("%23"),
            '@' => out.push_str("%40"),
            ':' => out.push_str("%3A"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            c => out.push(c),
        }
    }
    format!("[\"{out}\"]")
}

/// The mounted things under `prefix` whose identity continues with a copy
/// key and nothing more, in tree order.
fn copies(h: &Harness, prefix: &str) -> Vec<ThingRef> {
    h.rt.things()
        .into_iter()
        .filter(|t| {
            t.identity.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('[') && !rest.contains("]/"))
        })
        .map(|t| t.thing)
        .collect()
}

fn pages_prefix(h: &Harness) -> String {
    ui_path(h, "sidebar/pages-panel/page")
}

fn templates_prefix(h: &Harness) -> String {
    ui_path(h, "sidebar/templates-panel/template")
}

fn layers_prefix(h: &Harness) -> String {
    ui_path(h, "sidebar/layers-panel/layer")
}

/// The Layers row of a document thing.
fn layer(h: &Harness, identity: &str) -> ThingRef {
    let live = h.rt.identity(editor(h)).unwrap();
    let source = identity
        .strip_prefix(&*live)
        .map(|path| {
            let path = path.strip_prefix("/.").map_or_else(|| path.to_string(), |path| format!("/{path}"));
            format!("{SOURCE}{path}")
        })
        .or_else(|| identity.strip_prefix(ROOT).map(|path| format!("{SOURCE}{path}")));
    h.find(&format!("{}{}", layers_prefix(h), key(source.as_deref().unwrap_or(identity))))
}

/// The labels of the Layers rows, in order: each row's name.
fn layer_labels(h: &mut Harness) -> Vec<Value> {
    let rows = copies(h, &layers_prefix(h));
    rows.into_iter()
        .map(|r| {
            let name = h.find(&format!("{}/.name", h.rt.identity(r).unwrap()));
            h.leaf(name, "input.value")
        })
        .collect()
}

/// Presses a row: its click emits `press` (layer-row, page-item).
fn press(h: &mut Harness, row: ThingRef) -> TaskResult {
    let (_, result) = h.click(row);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    result
}

fn selection(h: &mut Harness) -> Value {
    let root = editor(h);
    h.state(root, "selection")
}

/// The text the field of the Properties row for `path` shows.
fn shown(h: &mut Harness, path: &str) -> Value {
    let parent = path.split_once('.').map_or("arguments", |(parent, _)| parent);
    let row = h.find(&ui_path(h, &format!("properties-panel/.group{}/.row{}", key(parent), key(path))));
    assert_eq!(h.leaf(row, "existence.visible"), Value::Boolean(true), "the {parent} accordion is open");
    h.state(row, "text")
}

fn open_group(h: &mut Harness, parent: &str) {
    let header = h.find(&ui_path(h, &format!("properties-panel/.group{}/.header", key(parent))));
    if h.leaf(header, "accessibility.state.expanded") != Value::Boolean(true) {
        let result = press(h, header);
        assert!(result.effects.is_empty(), "opening an accordion writes nothing");
    }
}

/// The canvas node with an id, from the editor's `$nodes`.
fn canvas_node(h: &mut Harness, id: &str) -> Value {
    let root = editor(h);
    let Value::List(nodes) = h.state(root, "nodes") else { panic!("no canvas nodes") };
    nodes
        .iter()
        .find(|n| field(n, "id") == text(id))
        .cloned()
        .unwrap_or_else(|| panic!("no canvas node {id}"))
}

/// The drawn thing whose `identity.id` is a canvas node's id (08 §9.3
/// item 2).
fn drawn(h: &mut Harness, id: &str) -> ThingRef {
    let under = ui_path(h, "stage/workspace/board");
    let things: Vec<ThingRef> =
        h.rt.things().into_iter().filter(|t| t.identity.starts_with(&under)).map(|t| t.thing).collect();
    things
        .into_iter()
        .find(|&t| h.leaf(t, "identity.id") == text(id))
        .unwrap_or_else(|| panic!("nothing drawn for {id}"))
}

/// 08 §8.2 items 1–2: after opening the package its entry screen's page is open. Pages
/// and independent templates are listed separately by their workspace names. The
/// canvas draws the editor's own design from `expand`; nothing is selected
/// and nothing is stored.
#[test]
fn opening_the_app_package_lists_its_entry_page_and_templates() {
    let mut h = launch_project(false);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(
        matches!(
            h.launched.effects.as_slice(),
            [Effect::Request(desen_frame::Request::Navigation {
                operation: desen_frame::NavigationOperation::Replace,
                url: Some(url),
                input: None,
            })] if url == "/login"
        ),
        "launch sets the entry address; the session check starts after layout"
    );
    assert!(h.rt.storage_snapshot().is_empty());
    let rows: Vec<ThingRef> = copies(&h, &pages_prefix(&h))
        .into_iter()
        .map(|r| h.find(&format!("{}/.body/name", h.rt.identity(r).unwrap())))
        .collect();
    let labels: Vec<Value> = rows.iter().map(|&r| h.leaf(r, "accessibility.label")).collect();
    assert_eq!(labels, [text("demo"), text("login"), text("playground"), text("projects")]);
    let current: Vec<Value> = rows.iter().map(|&r| h.leaf(r, "accessibility.state.current")).collect();
    assert_eq!(
        current,
        [Value::Boolean(false), Value::Boolean(true), Value::Boolean(false), Value::Boolean(false)],
        "the entry screen's page is open"
    );
    let templates: Vec<ThingRef> = copies(&h, &templates_prefix(&h))
        .into_iter()
        .map(|r| h.find(&format!("{}/.body/name", h.rt.identity(r).unwrap())))
        .collect();
    let labels: Vec<Value> = templates.iter().map(|&r| h.leaf(r, "accessibility.label")).collect();
    let names = [
        "ai-panel",
        "ai-usage",
        "color-picker",
        "declaration-editor",
        "document-merge",
        "editor-workspace",
        "example-editor",
        "example-name",
        "layer-actions",
        "layer-row",
        "node-view",
        "page-item",
        "project-history",
        "project-new",
        "project-publish",
        "properties-panel",
        "property-group",
        "property-row",
        "selection-handle",
        "selection-mark",
        "token-field",
        "token-manager",
        "token-metadata",
        "token-transfer",
        "token-value-cell",
        "tool-button",
        "toolbar",
        "value-builder-panel",
    ];
    assert_eq!(labels, names.map(text));
    assert!(templates.iter().all(|&r| h.leaf(r, "accessibility.state.current") == Value::Boolean(false)));
    assert_eq!(selection(&mut h), Value::None);
    assert!(h.rt.find(&ui_path(&h, "properties-panel")).is_none(), "nothing is selected at launch");
    let login = drawn(&mut h, "pages/login.dsn#login[default]/form/title");
    assert_eq!(h.leaf(login, "content.text.value"), text("Welcome to Desen"));
    choose_editor_page(&mut h);
    // The canvas's root is the page file's root thing, drawn on the board
    // in its main example.
    let root = canvas_node(&mut h, EMPTY);
    assert_eq!((field(&root, "source"), field(&root, "template")), (text(SOURCE), Value::None));
    let board = h.find(&ui_path(&h, &format!("stage/workspace/board{}", key(EMPTY))));
    assert_eq!(h.leaf(board, "identity.id"), text(EMPTY));
    // The authored in-use example carries the editor's panels and toolbar.
    for (id, label) in [
        ("sidebar/pages-panel/header/title", "Pages"),
        ("sidebar/layers-panel/title", "Layers"),
        ("stage/toolbar/.select/.label", "Select"),
    ] {
        let id = format!("{IN_USE}/{id}");
        let node = canvas_node(&mut h, &id);
        let Value::Record(properties) = field(&node, "properties") else { panic!() };
        assert_eq!(properties.get("content.text.value"), Some(&text(label)), "{id}");
        let thing = drawn(&mut h, &id);
        assert_eq!(h.leaf(thing, "content.text.value"), text(label), "{id} is drawn");
        assert_eq!(h.leaf(thing, "existence.enabled"), Value::Boolean(false), "{id} is inert");
    }
}

/// Opening a project is an act of the running editor (08 §8.11): the
/// editor explicitly opens its own package, and nothing runs on the
/// canvas (08 §9.1 item 3), so the editor drawn there opens none. In its
/// main example, `empty`, its Pages and Layers list nothing and its board
/// draws nothing. Its `in-use` example shows a sample project held in its
/// state, a presentation that opens nothing (03 §6 item 8): its Pages list
/// the sample's one page and one independent template, and its board draws the
/// sample's screen. No node reports a diagnostic, R7213 (07 §16
/// EMBED_DEPTH) among them.
#[test]
fn the_drawn_editor_opens_no_project() {
    let mut h = launch();
    let root = editor(&h);
    let document = h.state(root, "document");
    assert_eq!(
        field(&field(&document, "manifest"), "name"),
        text("playground"),
        "the running editor's project"
    );
    assert_eq!(copies(&h, &pages_prefix(&h)).len(), 4);
    assert_eq!(copies(&h, &templates_prefix(&h)).len(), crate::authored_template_count());
    let nodes = drawn_nodes(&mut h);
    let ids: Vec<String> = nodes
        .iter()
        .map(|n| match field(n, "id") {
            Value::Text(id) => id.to_string(),
            other => panic!("{other:?}"),
        })
        .collect();
    let under = |root: &str, path: &str| -> Vec<String> {
        let prefix = format!("{root}/{path}[");
        ids.iter()
            .filter_map(|id| id.strip_prefix(&prefix))
            .filter(|k| !k.contains('/'))
            .map(String::from)
            .collect()
    };
    assert_eq!(under(EMPTY, "sidebar/pages-panel/page"), ["\"page-1\"]"], "the empty draft's page");
    for (path, what) in [
        ("sidebar/templates-panel/template", "the drawn editor lists no template"),
        ("sidebar/layers-panel/layer", "the drawn editor lists no layer"),
        ("stage/workspace/board", "the drawn editor's board draws nothing"),
    ] {
        assert_eq!(under(EMPTY, path), Vec::<String>::new(), "{what}");
    }
    assert_eq!(under(IN_USE, "sidebar/pages-panel/page"), ["\"home\"]"]);
    assert_eq!(under(IN_USE, "sidebar/templates-panel/template"), ["\"card\"]"]);
    let board = under(IN_USE, "stage/workspace/board");
    assert_eq!(board, ["\"pages%2Fhome.dsn%23home\"]"], "the sample's screen");
    let reported: Vec<Value> = nodes
        .iter()
        .flat_map(|n| match field(n, "diagnostics") {
            Value::List(items) => items.to_vec(),
            _ => Vec::new(),
        })
        .collect();
    assert_eq!(reported, Vec::<Value>::new(), "no node reports a diagnostic, R7213 among them");
    assert_eq!(h.diagnostics(), Vec::<String>::new());
}

/// 08 §8.11 item 3: New project opens a new Editor with the smallest draft
/// under the identity chosen in its dialog: its manifest and empty
/// `pages/page-1.dsn`, with no thing and no entry screen. The covered Editor
/// keeps its document and history; the new Editor has no selection or reason.
#[test]
fn new_project_holds_only_the_manifest_and_an_empty_page() {
    fn subtree(h: &Harness, root: ThingRef) -> Vec<ThingRef> {
        let mut pending = vec![root];
        let mut things = Vec::new();
        while let Some(thing) = pending.pop() {
            things.push(thing);
            pending.extend(h.rt.children(thing).into_iter().rev());
        }
        things
    }
    fn find(h: &Harness, root: ThingRef, identity: &str) -> ThingRef {
        subtree(h, root)
            .into_iter()
            .find(|&thing| h.rt.identity(thing).as_deref() == Some(identity))
            .unwrap_or_else(|| panic!("no active thing {identity}"))
    }
    fn replay(h: &mut Harness, owner: ThingRef, redo: bool) {
        h.time += 16.0;
        h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: true }, h.time);
        h.rt.history_input(HistoryInput::Keyboard);
        assert!(h.rt.history_undo(&mut *h.host, owner, redo));
        h.rt.end_task(&mut *h.host);
        assert!(h.diagnostics().is_empty());
    }
    let mut h = launch();
    let previous = h.rt.root().expect("the active Editor");
    let previous_editor = editor_in(&h, previous);
    let before = h.state(previous, "document");
    let add_page = find(&h, previous, &ui_path(&h, "sidebar/pages-panel/header/create-page"));
    press(&mut h, add_page);
    let edited = h.state(previous, "document");
    assert_ne!(edited, before, "the real Page command creates an undoable edit");
    assert_eq!(h.rt.history_nearest(previous_editor, false), Some(previous_editor));
    replay(&mut h, previous_editor, false);
    assert_eq!(h.state(previous, "document"), before);
    assert_eq!(h.rt.history_nearest(previous_editor, true), Some(previous_editor));
    let projects_path = if previous_editor == previous {
        ui_path(&h, "sidebar/project-panel/projects")
    } else {
        format!("{}/project-controls/projects", h.rt.identity(previous_editor).unwrap())
    };
    let projects = find(&h, previous, &projects_path);
    assert_eq!(h.leaf(projects, "existence.enabled"), Value::Boolean(true));
    press(&mut h, projects);
    let mut account = account::Fixture::default();
    complete_layout(&mut h, &mut account);
    let project_screen = h.rt.root().expect("the active Projects destination");
    let project_root = "screens/projects.dsn#projects";
    assert_eq!(h.rt.identity(project_screen).as_deref(), Some(project_root));
    let new = find(&h, project_screen, &format!("{project_root}/actions/new"));
    press(&mut h, new);
    assert_eq!(h.state(previous, "document"), before, "opening the dialog keeps the covered project");
    let package = find(&h, project_screen, &format!("{project_root}/new-project/.package/text"));
    press(&mut h, package);
    assert_eq!(h.leaf(package, "accessibility.label"), text("Package (owner/name)"));
    assert_eq!(h.rt.builtin_write(&mut *h.host, package, leaf!("input.value"), text("")), Ok(true));
    assert_eq!(
        h.rt.builtin_write(&mut *h.host, package, leaf!("input.value"), text("desen/playground")),
        Ok(true)
    );
    let create = find(&h, project_screen, &format!("{project_root}/new-project/.actions/create"));
    let result = press(&mut h, create);
    answer_account_requests(&mut h, result.effects, &mut account);
    complete_layout(&mut h, &mut account);
    let root = h.rt.root().expect("the new active Editor destination");
    let current_editor = editor_in(&h, root);
    assert_ne!(root, previous, "each project has an independent Editor mount");
    assert_eq!(h.rt.identity(root).as_deref(), Some(ROOT));
    assert!(h.rt.is_mounted(previous), "the previous Editor remains covered");
    assert_eq!(h.state(previous, "document"), before);
    assert_eq!(h.rt.history_nearest(previous_editor, true), Some(previous_editor));
    assert_eq!(h.rt.history_nearest(current_editor, false), None, "the new document has no Undo step");
    assert_eq!(h.rt.history_nearest(current_editor, true), None, "the new document has no Redo step");
    let document = h.state(root, "document");
    let written =
        desen_core::eval::package_map::written_value(&document).unwrap_or_else(|_| panic!("a document"));
    let printed = desen_core::syntax::lines::print_package(&written.package).expect("a normal form");
    let manifest = "desen 1\n\npackage desen/playground\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";
    assert_eq!(
        printed.files,
        [
            ("package.dsn".to_string(), manifest.to_string()),
            ("pages/page-1.dsn".to_string(), "page page-1\n".to_string()),
        ]
    );
    assert!(written.files.is_empty(), "no asset or vendored file");
    assert_eq!(desen_core::check::check_package(&written.package), Vec::new(), "it checks clean");
    assert_eq!(h.state(current_editor, "page"), Value::None);
    assert_eq!(h.state(current_editor, "selection"), Value::None);
    assert_eq!(h.state(root, "projectError"), Value::None);
    let active = subtree(&h, root);
    assert_eq!(copies(&h, &pages_prefix(&h)).into_iter().filter(|thing| active.contains(thing)).count(), 1);
    assert!(copies(&h, &layers_prefix(&h)).into_iter().all(|thing| !active.contains(&thing)));
    assert_eq!(h.state(current_editor, "nodes"), Value::list(Vec::new()));
    assert!(written.package.manifest.options.iter().all(|(key, _)| key != "entry"));
    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: false }, h.time);
    assert!(h.rt.history_back(&mut *h.host, "/projects"));
    let result = h.rt.end_task(&mut *h.host);
    answer_account_requests(&mut h, result.effects, &mut account);
    complete_layout(&mut h, &mut account);
    assert_eq!(h.rt.root(), Some(project_screen));
    assert!(!h.rt.is_mounted(root), "Back pops the new Editor");
    let back = find(&h, project_screen, &format!("{project_root}/header/back"));
    let result = press(&mut h, back);
    answer_account_requests(&mut h, result.effects, &mut account);
    complete_layout(&mut h, &mut account);
    assert_eq!(h.rt.root(), Some(previous), "Back returns to the same previous Editor mount");
    assert_eq!(h.state(previous, "document"), before);
    replay(&mut h, previous_editor, true);
    assert_eq!(h.state(previous, "document"), edited, "the previous edit's Redo was preserved");
    replay(&mut h, previous_editor, false);
    assert_eq!(h.state(previous, "document"), before, "Undo restores that Editor's baseline");
}

/// A screen of a test package whose root fills its window and shows the
/// viewport it reads.
const FILLING: (&str, &str) = (
    "pages/probe.dsn",
    "page probe\n\nthing probe\n  structure.screen: true\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  \
     content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height}\"\n",
);

/// 08 §9.2, §9.3 item 6: a drawn screen reads its settled local bounds
/// as its viewport and follows new bounds after layout. The board reads
/// the root's own numeric expressions, and a template root's own size.
#[test]
fn a_drawn_screen_reads_its_own_settled_bounds() {
    let laid_out =
        |width: f64, height: f64| -> Box<dyn Host> { Box::new(BoxHost { x: 40.0, y: 40.0, width, height }) };
    let mut h = launch_on(&[FILLING], laid_out(960.0, 720.0));
    let row = h.find(&format!("{}[\"probe\"]/.body/name", pages_prefix(&h)));
    press(&mut h, row);
    let probe = "pages/probe.dsn#probe";
    let shown = |h: &mut Harness| {
        let node = canvas_node(h, probe);
        let Value::Record(properties) = field(&node, "properties") else { panic!() };
        (properties.get("content.text.value").cloned(), properties.get("geometry.size.width").cloned())
    };
    assert_eq!(shown(&mut h), (Some(text("960x720")), Some(Value::Number(960.0))));
    let board = drawn(&mut h, probe);
    let size = |h: &mut Harness, board: ThingRef| {
        (h.leaf(board, "geometry.size.width"), h.leaf(board, "geometry.size.height"))
    };
    assert_eq!(size(&mut h, board), (Value::Number(960.0), Value::Number(720.0)));
    // Layout reports the root's new bounds.
    h.host = laid_out(1400.0, 900.0);
    h.rt.mark_layout_changed(&mut *h.host);
    assert_eq!(shown(&mut h).0, Some(text("1400x900")));
    // The tool button's own height stays, and its width fits its label.
    let row = h.find(&format!("{}[\"tool-button\"]/.body/name", templates_prefix(&h)));
    press(&mut h, row);
    let board = drawn(&mut h, "templates/tool-button.dsn#tool-button[inactive]");
    assert_eq!(size(&mut h, board), (Value::symbol("fit"), Value::Number(32.0)));
}

/// 08 §9.1 item 3: the canvas depends only on the environment fields its
/// drawing reads. The editor's own page reads none, so a switch of the
/// input modality, as when the designer starts typing in a Properties row,
/// does not draw it again; a drawn screen that reads the modality follows
/// it.
#[test]
fn the_canvas_draws_again_for_the_modality_only_when_its_drawing_reads_it() {
    let modality = |h: &mut Harness, modality: desen_frame::message::Modality| {
        h.time += 16.0;
        let update = EnvironmentUpdate { modality: Some(modality), ..Default::default() };
        h.rt.environment_task(&mut *h.host, h.time, &update);
    };
    let reading = (
        "pages/probe.dsn",
        "page probe\n\nthing probe\n  structure.screen: true\n  content.text.value: \"{self.responsive.input.modality}\"\n",
    );
    let mut h = launch_on(&[reading], Box::new(NoHost));
    let root = editor(&h);
    let canvas = h.state(root, "canvases");
    modality(&mut h, desen_frame::message::Modality::Keyboard);
    assert_eq!(h.state(root, "canvases"), canvas);
    assert!(h.state(root, "canvases").same(&canvas), "unread modality keeps the cached drawings");
    let row = h.find(&format!("{}[\"probe\"]/.body/name", pages_prefix(&h)));
    press(&mut h, row);
    let probe = "pages/probe.dsn#probe";
    let shown = |h: &mut Harness| field(&field(&canvas_node(h, probe), "properties"), "content.text.value");
    assert_eq!(shown(&mut h), text("keyboard"));
    modality(&mut h, desen_frame::message::Modality::Pointer);
    assert_eq!(shown(&mut h), text("pointer"));
}

/// 08 §9.4 item 4: Layers keeps the authored tree root first and includes
/// every instance's runtime descendants in tree order. The design's stage,
/// workspace and board are things like any other; example copies each keep
/// their own descendants.
#[test]
fn layers_show_the_open_page_tree_root_first() {
    let mut h = launch();
    let names = [
        "editor-workspace",
        "empty",
        "sidebar",
        "project-panel",
        "project",
        "entry",
        "name",
        "field",
        "text",
        "choose",
        "swatch",
        "pick-color",
        "color-picker",
        "build",
        "show-entries",
        "declaration-entries",
        "options",
        "hint",
        "error",
        "declarations",
        "header",
        "label",
        "body",
        "pages-panel",
        "header",
        "title",
        "create-page",
        "label",
        "page",
        "body",
        "name",
        "label",
        "remove",
        "error",
        "templates-panel",
        "header",
        "title",
        "create-template",
        "label",
        "template",
        "layers-panel",
        "title",
        "preview-diagnostic",
        "run-preview",
        "label",
        "add-root",
        "label",
        "add-example",
        "layer",
        "layer-actions",
        "order",
        "earlier",
        "label",
        "later",
        "label",
        "choose",
        "label",
        "destinations",
        "error",
        "stage",
        "program-preview",
        "program",
        "stop-preview",
        "workspace",
        "board",
        "hover",
        "instance-child-mark",
        "selection",
        "overlay",
        "caption-space",
        "name",
        "toolbar",
        "add",
        "label",
        "select",
        "label",
        "delete",
        "label",
        "tokens",
        "label",
        "prompt",
        "field",
        "text",
        "model",
        "setup",
        "chat",
        "stop",
        "models",
        "choice",
        "connection",
        "title",
        "chatgpt",
        "claude",
        "starting",
        "continue",
        "code",
        "hint",
        "cancel",
        "error",
        "notice",
        "account",
        "label",
        "disconnect",
        "reconnect-hint",
        "job-hint",
        "chat",
        "properties-panel",
        "merge-backdrop",
        "merge-review",
        "tokens",
        "in-use",
    ];
    assert_eq!(layer_labels(&mut h), names.map(text));
    let depth = |h: &mut Harness, id: &str| {
        let row = layer(h, id);
        h.leaf(row, "layout.distribution.padding.start")
    };
    assert_eq!(depth(&mut h, SOURCE), Value::Number(24.0));
    let board_source = format!("{SOURCE}/stage/workspace/board");
    assert_eq!(depth(&mut h, &board_source), Value::Number(24.0 + 4.0 * 12.0));
    let label = format!("{EMPTY}/sidebar/project-panel/entry/.field/text");
    assert_eq!(depth(&mut h, &label), Value::Number(24.0 + 6.0 * 12.0));
    let nested_label = format!("{EMPTY}/stage/toolbar/.add/.label");
    assert_eq!(depth(&mut h, &nested_label), Value::Number(24.0 + 5.0 * 12.0));
    let branch = h.find(&format!("{}{}/.expand", layers_prefix(&h), key(&format!("{SOURCE}@example:1"))));
    press(&mut h, branch);
    let nested_label = format!("{IN_USE}/stage/toolbar/.add/.label");
    assert_eq!(depth(&mut h, &nested_label), Value::Number(24.0 + 5.0 * 12.0));

    let account = h.find(&format!("{}{}/.body/name", pages_prefix(&h), key("playground")));
    press(&mut h, account);
    let message = "pages/playground.dsn#playground/session-status/message";
    assert_eq!(depth(&mut h, message), Value::Number(24.0 + 2.0 * 12.0));
    let project_label = "pages/playground.dsn#playground[empty]/editor/project-controls/header/new/.label";
    assert_eq!(depth(&mut h, project_label), Value::Number(24.0 + 8.0 * 12.0));
}

/// 08 §9.4 item 4: a Layers row shows an instance's template by its name,
/// as `format-value` writes it, beside the thing's name; a thing that is
/// no instance shows none. A row whose thing no example of the page draws
/// a mounted node of is dimmed: the hover mark and Properties panel have
/// no node in the empty example; its authored empty draft has one Page row.
/// Account controls keep their templates and dimmed error in the account Page.
#[test]
fn layers_name_templates_and_dim_what_no_example_draws() {
    let mut h = launch();
    let part = |h: &mut Harness, path: &str, part: &str| {
        let row = layer(h, &format!("{ROOT}/{path}"));
        let identity = h.rt.identity(row).unwrap();
        h.rt.find(&format!("{identity}/.{part}"))
    };
    for (path, template) in [
        ("sidebar/pages-panel/header/create-page", Some("tool-button")),
        ("sidebar/project-panel/entry", Some("property-row")),
        ("sidebar/pages-panel/page", Some("page-item")),
        ("sidebar/layers-panel/layer", Some("layer-row")),
        ("stage/workspace/board", Some("node-view")),
        ("stage/workspace/hover", Some("selection-mark")),
        ("stage/workspace/selection", Some("selection-mark")),
        ("properties-panel", Some("properties-panel")),
        ("sidebar", None),
        ("stage/toolbar", Some("toolbar")),
    ] {
        let shown = part(&mut h, path, "template").map(|t| h.leaf(t, "content.text.value"));
        assert_eq!(shown, template.map(text), "{path}");
    }
    let color = |r: u8, g: u8, b: u8| Value::Color(desen_core::value::Color { r, g, b, a: 255 });
    for (path, fill) in [
        ("stage/workspace/hover", color(0x9A, 0x9A, 0x9A)),
        ("sidebar/templates-panel/template", color(0x9A, 0x9A, 0x9A)),
        ("sidebar/pages-panel/page", color(0x1E, 0x1E, 0x1E)),
        ("properties-panel", color(0x9A, 0x9A, 0x9A)),
    ] {
        let name = part(&mut h, path, "name").unwrap();
        assert_eq!(h.leaf(name, "content.text.fill"), fill, "{path}");
    }
    let account = h.find(&format!("{}{}/.body/name", pages_prefix(&h), key("playground")));
    press(&mut h, account);
    for (path, template, fill) in [
        ("editor/project-controls/header/new", Some("tool-button"), color(0x1E, 0x1E, 0x1E)),
        ("editor/project-controls/error", None, color(0x9A, 0x9A, 0x9A)),
        ("new-project", Some("project-new"), color(0x9A, 0x9A, 0x9A)),
    ] {
        let row = layer(&h, &format!("pages/playground.dsn#playground/{path}"));
        let identity = h.rt.identity(row).unwrap();
        let shown =
            h.rt.find(&format!("{identity}/.template")).map(|node| h.leaf(node, "content.text.value"));
        assert_eq!(shown, template.map(text), "{path}");
        let name = h.find(&format!("{identity}/.name"));
        assert_eq!(h.leaf(name, "content.text.fill"), fill, "{path}");
    }
}

/// 08 §8.2 items 4–5, §8.9: a Layers row selects the thing's first canvas
/// node; Properties shows the lines of its source as canonical text,
/// expressions included, and every row is writable.
#[test]
fn a_layer_row_selects_the_first_canvas_node_and_shows_its_lines() {
    let mut h = launch();
    let title = ui_path(&h, "sidebar/pages-panel/header/title");
    let row = layer(&h, &title);
    let result = press(&mut h, row);
    assert!(result.effects.is_empty(), "selecting writes nothing");
    let drawn = format!("{EMPTY}/sidebar/pages-panel/header/title");
    assert_eq!(selection(&mut h), record(&[("id", text(&drawn)), ("canvas", Value::Boolean(true))]));
    let row = layer(&h, &title);
    assert_eq!(h.leaf(row, "accessibility.state.selected"), Value::Boolean(true), "Layers highlights it");
    assert_eq!(shown(&mut h, "content.text.value"), text("\"Pages\""));
    assert_eq!(shown(&mut h, "content.text.weight"), text("var(ui-font-weight.semibold)"));
    let rendered = canvas_node(&mut h, &drawn);
    assert_eq!(
        field(&field(&rendered, "properties"), "content.text.weight"),
        Value::Number(600.0),
        "the actual rendered weight is retained"
    );
    open_group(&mut h, "appearance");
    assert_eq!(shown(&mut h, "appearance.fill.color"), text(""), "an unwritten line is empty");
    let field =
        h.find(&ui_path(&h, "properties-panel/.group[\"content\"]/.row[\"content.text.value\"]/.field/text"));
    assert_eq!(h.leaf(field, "input.readonly"), Value::Boolean(false));
    // The main example's authored draft has one empty page. Its row is
    // the source's first canvas node (08 §8.2 item 5); Properties shows
    // the thing's own lines.
    let page = ui_path(&h, "sidebar/pages-panel/page");
    let row = layer(&h, &page);
    press(&mut h, row);
    let first = format!("{EMPTY}/sidebar/pages-panel/page[\"page-1\"]");
    assert_eq!(selection(&mut h), record(&[("id", text(&first)), ("canvas", Value::Boolean(true))]));
    assert_eq!(shown(&mut h, "structure.each"), text("$pages as $item key $item.name"));
    assert_eq!(shown(&mut h, "structure.instance"), text("page-item"));
    open_group(&mut h, "content");
    assert_eq!(shown(&mut h, "content.text.value"), text(""), "the thing's own line, not its template's");
    // The design's canvas is an ordinary thing with its real lines.
    let workspace = ui_path(&h, "stage/workspace");
    let row = layer(&h, &workspace);
    press(&mut h, row);
    let drawn = format!("{EMPTY}/stage/workspace");
    assert_eq!(selection(&mut h), record(&[("id", text(&drawn)), ("canvas", Value::Boolean(true))]));
    assert_eq!(shown(&mut h, "scroll.zoom.max"), text("8"));
    let Value::Text(click) = shown(&mut h, "interaction.pointer.click") else { panic!() };
    assert!(
        click.starts_with("if $tool == add and $open != none then [set $moving = none, let $point = event.position(viewport), "),
        "{click}"
    );
    assert_eq!(h.diagnostics(), Vec::<String>::new());
    assert!(h.rt.storage_snapshot().is_empty());
}

/// A screen of a test package with a closed panel: its title has no canvas
/// node.
const CLOSED: (&str, &str) = (
    "pages/closed.dsn",
    "page closed\n\nthing closed\n  structure.screen: true\n\n  thing panel\n    existence.mounted: false\n\n    thing title\n      \
     content.text.value: \"Hidden\"\n",
);

/// 08 §8.2 item 3: a thing with no canvas node, here under a closed panel,
/// is selected as a document thing.
#[test]
fn a_thing_without_a_canvas_node_is_selected_as_a_document_thing() {
    let mut h = launch_on(&[CLOSED], Box::new(NoHost));
    let row = h.find(&format!("{}[\"closed\"]/.body/name", pages_prefix(&h)));
    press(&mut h, row);
    let title = "pages/closed.dsn#closed/panel/title";
    let row = layer(&h, title);
    press(&mut h, row);
    assert_eq!(selection(&mut h), record(&[("id", text(title)), ("canvas", Value::Boolean(false))]));
    assert_eq!(shown(&mut h, "content.text.value"), text("\"Hidden\""));
    let row = layer(&h, title);
    assert_eq!(h.leaf(row, "accessibility.state.selected"), Value::Boolean(true));
    // The panel itself has a canvas node that is not mounted.
    let panel = canvas_node(&mut h, "pages/closed.dsn#closed/panel");
    assert_eq!(field(&panel, "mounted"), Value::Boolean(false));
    let row = layer(&h, "pages/closed.dsn#closed/panel");
    press(&mut h, row);
    assert_eq!(field(&selection(&mut h), "canvas"), Value::Boolean(true));
    assert_eq!(shown(&mut h, "existence.mounted"), text("false"));
}

/// 08 §8.3 open, §8.2 item 1: a template row opens the definition and
/// clears the selection; its workspace draws it alone from its examples,
/// the main one first.
#[test]
fn opening_a_template_clears_the_selection_and_draws_its_examples() {
    let mut h = launch();
    let row = layer(&h, &ui_path(&h, "sidebar"));
    press(&mut h, row);
    assert!(h.rt.find(&ui_path(&h, "properties-panel")).is_some());
    for (template, step, child, path, value) in [
        ("layer-row", "[thing]", Some("name"), "input.value", text("sidebar")),
        ("node-view", "", None, "geometry.size.width", Value::Number(100.0)),
        ("page-item", "[page]", Some("body/name/label"), "input.value", text("home")),
        ("property-row", "[written]", Some("name"), "content.text.value", text("appearance.fill.color")),
        ("tool-button", "[inactive]", Some("label"), "content.text.value", text("Button")),
    ] {
        let row = h.find(&format!("{}[\"{template}\"]/.body/name", templates_prefix(&h)));
        let root = editor(&h);
        let document_before = h.state(root, "document");
        let storage_before = h.rt.storage_snapshot();
        let result = press(&mut h, row);
        assert!(
            result.effects.iter().all(|effect| matches!(effect, Effect::Exit(_))),
            "{template}: opening only retires the previous scene, without external or writing effects"
        );
        assert_eq!(h.state(root, "document"), document_before, "opening preserves the entire document");
        assert_eq!(h.rt.storage_snapshot(), storage_before, "opening preserves durable storage");
        assert_eq!(selection(&mut h), Value::None, "{template}");
        assert!(h.rt.find(&ui_path(&h, "properties-panel")).is_none());
        let row = h.find(&format!("{}[\"{template}\"]/.body/name", templates_prefix(&h)));
        assert_eq!(h.leaf(row, "accessibility.state.current"), Value::Boolean(true));
        let identity = format!("templates/{template}.dsn#{template}{step}");
        let root = canvas_node(&mut h, &identity);
        assert_eq!(field(&root, "mounted"), Value::Boolean(true), "{template}");
        assert_eq!(field(&root, "diagnostics"), Value::list(Vec::new()), "{template}");
        let at = match child {
            Some(child) => canvas_node(&mut h, &format!("{identity}/{child}")),
            None => root,
        };
        let Value::Record(properties) = field(&at, "properties") else { panic!() };
        assert_eq!(properties.get(path), Some(&value), "{template}");
        let labels = layer_labels(&mut h);
        assert_eq!(labels.first(), Some(&text(template)), "the template's root is listed first");
    }
    // The example has no children, so node-view's `child` has no canvas
    // node and is selected as a document thing.
    let row = h.find(&format!("{}[\"node-view\"]/.body/name", templates_prefix(&h)));
    press(&mut h, row);
    let child = "templates/node-view.dsn#node-view/child";
    let row = layer(&h, child);
    press(&mut h, row);
    assert_eq!(selection(&mut h), record(&[("id", text(child)), ("canvas", Value::Boolean(false))]));
    assert_eq!(shown(&mut h, "structure.each"), text("$node.children as $child"));
    assert!(h.rt.storage_snapshot().is_empty(), "nothing in the editor writes storage");
}
