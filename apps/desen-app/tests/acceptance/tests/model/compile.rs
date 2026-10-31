use desen_core::compile::*;
use desen_core::leaf;
use desen_core::schema::Leaf;
use desen_core::syntax::document::Package;
use desen_core::syntax::node::Node;
use desen_core::syntax::parse_package;
use desen_core::value::Value;
use std::rc::Rc;
pub(crate) fn playground_package() -> Package {
    let root = crate::source_root();
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dsn") {
                let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                files.push((relative, std::fs::read(&path).unwrap()));
            }
        }
    }
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    package.unwrap()
}

fn find(program: &Program, path: &str) -> DefId {
    program
        .defs
        .iter()
        .find(|d| program.identity(d.id) == path)
        .map(|d| d.id)
        .unwrap_or_else(|| panic!("no def {path}"))
}

#[test]
fn lowers_the_playground() {
    let program = Program::new(&playground_package()).unwrap();
    assert_eq!((&*program.owner, &*program.name), ("desen", "playground"));
    let entry = program.entry.unwrap();
    assert_eq!(program.identity(entry), "pages/login.dsn#login");

    let editor = program.def(find(&program, "pages/playground.dsn#playground/editor")).unwrap();
    assert_eq!(
        program.identity(editor.instance_of.unwrap()),
        "templates/editor-workspace.dsn#editor-workspace"
    );
    assert_eq!(
        editor.arguments.iter().map(|(name, _)| &**name).collect::<Vec<_>>(),
        [
            "aiAuthBusy",
            "aiAuthCancelling",
            "aiAuthError",
            "aiAuthNotice",
            "aiAuthPending",
            "aiBusy",
            "aiCleanupError",
            "aiConnection",
            "aiConnections",
            "aiEditor",
            "aiEnabled",
            "aiError",
            "aiJob",
            "aiLogin",
            "aiModel",
            "aiPending",
            "aiTranscript",
            "documentRevision",
            "initialDocument",
            "interactionEnabled",
            "mergeBlocked",
            "mergeError",
            "mergeReview",
            "resetHistory",
            "resetWorkspace",
        ]
    );
    let change = editor
        .layer
        .handlers
        .iter()
        .find(|handler| matches!(&handler.kind, HandlerKind::On { name, .. } if &**name == "change"))
        .expect("the editor's document change event is handled");
    let HandlerKind::On { name, event } = &change.kind else { panic!() };
    assert_eq!(&**name, "change");
    assert_eq!(
        program.identity(program.event(event.unwrap()).unwrap().def),
        "templates/editor-workspace.dsn#editor-workspace"
    );
    assert_eq!(
        change.value,
        desen_core::syntax::parse_value("events.on.change", "set $document = event.document").unwrap()
    );

    let page = find(&program, "templates/editor-workspace.dsn#editor-workspace/sidebar/pages-panel/page");
    let def = program.def(page).unwrap();
    assert_eq!(program.identity(def.instance_of.unwrap()), "templates/page-item.dsn#page-item");
    let names: Vec<&str> = def.arguments.iter().map(|(n, _)| &**n).collect();
    assert_eq!(names, ["current", "label", "refusal", "removable"]);
    let repeat = def.repeat.as_ref().unwrap();
    assert_eq!((&*repeat.item, repeat.index.as_deref()), ("item", Some("index")));
    assert!(repeat.key.is_some(), "a page is keyed by its name");

    // The instance's `events.on.press` resolves to the template's interface.
    let HandlerKind::On { name, event } = &def.layer.handlers[0].kind else { panic!() };
    assert_eq!(&**name, "press");
    let event = program.event(event.unwrap()).unwrap();
    assert_eq!(program.identity(event.def), "templates/page-item.dsn#page-item");

    // The board draws each independent canvas root, explicitly keyed by its node id.
    let board = find(&program, "templates/editor-workspace.dsn#editor-workspace/stage/workspace/board");
    let repeat = program.def(board).unwrap().repeat.as_ref().unwrap();
    assert!(repeat.key.is_some(), "drawings keep the identity of their canvas node");

    // Account operations belong to the Screen; the shared template owns
    // the editor's ordinary local state and command history.
    let root = program.def(find(&program, "pages/playground.dsn#playground")).unwrap();
    let locals: Vec<&str> = root.layer.locals.iter().map(|l| &*l.name).collect();
    assert_eq!(
        locals,
        [
            "document",
            "sourceDocument",
            "sourceRevision",
            "resetWorkspace",
            "resetHistory",
            "identity",
            "account",
            "aiUsageOpen",
            "aiUsageRequest",
            "aiUsageAccount",
            "aiUsage",
            "aiUsageError",
            "aiProviders",
            "aiConnections",
            "aiLogin",
            "aiAuthProvider",
            "aiAuthenticating",
            "aiAuthChecking",
            "aiAuthCheckLogin",
            "aiAuthCancelling",
            "aiAuthCancelLogin",
            "aiDisconnecting",
            "aiDisconnectConnection",
            "aiAuthError",
            "aiAuthNotice",
            "aiCatalog",
            "aiCatalogError",
            "aiProviderError",
            "aiConnection",
            "aiModel",
            "aiJob",
            "aiLease",
            "aiRenewAfter",
            "aiIntent",
            "aiLoading",
            "aiOpening",
            "aiStarting",
            "aiStartEditor",
            "aiRenewing",
            "aiRenewEditor",
            "aiRequest",
            "aiRequestEditor",
            "aiClosing",
            "aiCloseEditor",
            "aiCleanupError",
            "aiError",
            "cloud",
            "checking",
            "creating",
            "importing",
            "exportFile",
            "newProjectOpen",
            "projectError",
            "savedDocument",
            "mergeReading",
            "mergeProject",
            "mergeBase",
            "mergeOurs",
            "mergeReview",
            "mergeError",
            "saveAfter",
            "writingDocument",
            "writing",
            "reading",
            "cloudReading",
            "listing",
            "exporting",
            "restoring",
            "historyOpen",
            "historyRows",
            "saveError",
            "publishOpen",
            "publishRevision",
            "publishing",
            "publicationSource",
            "published",
            "publishError",
            "publishTargets",
            "targeting",
            "archiveFile",
            "archiving",
            "aiAuthPollAfter",
            "aiApplying",
            "aiApplyingJob",
            "aiCheckpoint",
            "aiWritingCheckpoint",
            "aiReceiptSequence",
            "aiReleasing",
            "aiReleaseJob",
            "aiLastTranscript",
            "aiCheckpointFiles",
        ]
    );
    assert!(root.layer.locals.iter().all(|l| l.persist.is_none()));
    let handlers: Vec<&HandlerKind> = root.layer.handlers.iter().map(|h| &h.kind).collect();
    assert!(root.layer.history.is_none());
    let event = |def: &Def, name: &str| {
        Some(
            def.layer
                .events
                .iter()
                .copied()
                .find(|id| &*program.event(*id).unwrap().name == name)
                .expect("the definition declares its custom event"),
        )
    };
    assert_eq!(
        handlers,
        [
            &HandlerKind::Event {
                path: "interaction.keyboard.key",
                filters: vec![
                    (Rc::from("name"), Value::text("Escape")),
                    (Rc::from("phase"), Value::symbol("press")),
                ],
            },
            &HandlerKind::Event {
                path: "interaction.keyboard.shortcut",
                filters: vec![(Rc::from("chord"), Value::text("mod+shift+z"))],
            },
            &HandlerKind::Event {
                path: "interaction.keyboard.shortcut",
                filters: vec![(Rc::from("chord"), Value::text("mod+y"))],
            },
            &HandlerKind::Event {
                path: "interaction.keyboard.shortcut",
                filters: vec![(Rc::from("chord"), Value::text("mod+z"))],
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr(
                    "$aiAuthPollAfter != none and now(16ms) >= $aiAuthPollAfter"
                )
                .unwrap(),
                changes: false,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr(
                    "$aiLease != none and $aiRenewAfter != none and now(16ms) >= $aiRenewAfter",
                )
                .unwrap(),
                changes: false,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("$aiLogin.phase == pending and $aiAuthChecking == none")
                    .unwrap(),
                changes: true,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("$cloud.revision").unwrap(),
                changes: true
            },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$document").unwrap(), changes: true },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("$mergeOurs != none and $document != $mergeOurs")
                    .unwrap(),
                changes: true,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("$saveAfter != none and now(16ms) >= $saveAfter")
                    .unwrap(),
                changes: false,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("$saveSource != none ? $currentFiles : none").unwrap(),
                changes: true
            },
            &HandlerKind::On { name: Rc::from("ai-auth-close"), event: event(root, "ai-auth-close") },
            &HandlerKind::On { name: Rc::from("ai-auth-result"), event: event(root, "ai-auth-result") },
            &HandlerKind::On { name: Rc::from("ai-close"), event: event(root, "ai-close") },
            &HandlerKind::On { name: Rc::from("ai-disconnect-now"), event: event(root, "ai-disconnect-now") },
            &HandlerKind::On { name: Rc::from("ai-usage-close"), event: event(root, "ai-usage-close") },
            &HandlerKind::On { name: Rc::from("ai-usage-open"), event: event(root, "ai-usage-open") },
            &HandlerKind::On { name: Rc::from("ai-usage-refresh"), event: event(root, "ai-usage-refresh") },
            &HandlerKind::On { name: Rc::from("merge-close"), event: event(root, "merge-close") },
            &HandlerKind::On { name: Rc::from("merge-open"), event: event(root, "merge-open") },
            &HandlerKind::On { name: Rc::from("project-files"), event: event(root, "project-files") },
            &HandlerKind::On { name: Rc::from("session-ended"), event: event(root, "session-ended") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiApplying") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiAuthCancelling") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiAuthChecking") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiAuthenticating") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiCatalog") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiClosing") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiDisconnecting") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiLoading") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiOpening") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiReleasing") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiRenewing") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiRequest") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiStarting") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("aiUsageRequest") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("archiving") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("checking") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("cloudReading") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("creating") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("exporting") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("listing") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("mergeReading") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("publishing") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("reading") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("targeting") },
            &HandlerKind::Handle { path: "network.response", name: Rc::from("writing") },
            &HandlerKind::Event { path: "lifecycle.appear", filters: Vec::new() },
            &HandlerKind::Event { path: "lifecycle.disappear", filters: Vec::new() },
            &HandlerKind::Event { path: "lifecycle.destroy", filters: Vec::new() },
        ]
    );

    let root = program.def(editor.instance_of.unwrap()).unwrap();
    let locals: Vec<&str> = root.layer.locals.iter().map(|local| &*local.name).collect();
    assert_eq!(
        locals,
        [
            "document",
            "programPreview",
            "aiSequence",
            "aiPollAfter",
            "aiBaseRevision",
            "aiBaseFiles",
            "aiBasePage",
            "aiBaseSelection",
            "aiApplyError",
            "opened",
            "page",
            "pending",
            "refusal",
            "selection",
            "pressed",
            "clickable",
            "hoverReady",
            "hoverPosition",
            "templatePositions",
            "expandedLayers",
            "exampleContext",
            "rotating",
            "resizing",
            "completedResize",
            "moving",
            "tool",
            "aiChatOpen",
            "aiSetupOpen",
            "aiMenuOpen",
            "aiPrompt",
            "aiAppliedJob",
            "aiAppliedSequence",
            "aiSentCheckpoint",
            "aiPendingCheckpoint",
            "tokensOpen",
            "aiPendingRevision",
        ]
    );
    assert!(root.layer.locals.iter().all(|local| local.persist.is_none()));
    assert_eq!(
        root.layer.history.as_ref().unwrap().iter().map(|name| &**name).collect::<Vec<_>>(),
        ["document", "templatePositions"]
    );
    let completion = HandlerKind::When {
        test: desen_core::syntax::parse_expr(
            "$completedResize != none and (count(keys($documentFiles)) == 0 or $documentFiles != format-package($completedResize.document).files)",
        )
        .unwrap(),
        changes: false,
    };
    let handlers: Vec<&HandlerKind> = root.layer.handlers.iter().map(|handler| &handler.kind).collect();
    assert_eq!(
        handlers,
        [
            &HandlerKind::Event { path: "interaction.pointer.move", filters: Vec::new() },
            &HandlerKind::Event {
                path: "interaction.keyboard.key",
                filters: vec![
                    (Rc::from("name"), Value::text("Escape")),
                    (Rc::from("phase"), Value::symbol("press")),
                ],
            },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$aiCheckpointReady").unwrap(), changes: true },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$aiPendingCheckpoint != none and $aiJob != none and $aiJob.applied >= $aiPendingCheckpoint.sequence").unwrap(), changes: false },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$aiPendingCheckpoint != none and $aiJob.id != $aiPendingCheckpoint.job").unwrap(), changes: false },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$aiPendingCheckpoint != none and $aiJob.id == $aiPendingCheckpoint.job and $aiSentCheckpoint != $aiPendingCheckpoint.sequence and $aiRevision != $aiPendingCheckpoint.expected and not $aiBusy").unwrap(), changes: true },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$aiPendingCheckpoint != none and $aiPendingRevision != none and $aiPendingRevision != $aiRevision").unwrap(), changes: true },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$aiPolling").unwrap(), changes: true },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr(
                    "$aiPolling and $aiPollAfter != none and not $aiBusy and now(16ms) >= $aiPollAfter",
                )
                .unwrap(),
                changes: false,
            },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$aiStale").unwrap(), changes: true },
            &completion,
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$document").unwrap(), changes: true },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("$hoverPointer == none").unwrap(),
                changes: false,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("$selection.id").unwrap(),
                changes: true
            },
            &HandlerKind::When {
                test: desen_core::syntax::node::expr(Node::Var { name: Rc::from("source") }),
                changes: true,
            },
            &HandlerKind::When { test: desen_core::syntax::parse_expr("$tool").unwrap(), changes: true },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr("@workspace.scroll.active").unwrap(),
                changes: true,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr(
                    "{ document: $initialDocument, revision: $documentRevision }",
                )
                .unwrap(),
                changes: true,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr(
                    "{ files: $documentFiles, page: $open.file, selection: $source }",
                )
                .unwrap(),
                changes: true,
            },
            &HandlerKind::When {
                test: desen_core::syntax::parse_expr(
                    "{ offset: @workspace.scroll.offset, zoom: @workspace.scroll.zoom.value }",
                )
                .unwrap(),
                changes: true,
            },
            &HandlerKind::On { name: Rc::from("delete-selection"), event: event(root, "delete-selection") },
            &HandlerKind::On { name: Rc::from("edit-example"), event: event(root, "edit-example") },
            &HandlerKind::On { name: Rc::from("rename-label"), event: event(root, "rename-label") },
            &HandlerKind::On { name: Rc::from("rename-thing"), event: event(root, "rename-thing") },
            &HandlerKind::On { name: Rc::from("rename-workspace"), event: event(root, "rename-workspace") },
            &HandlerKind::Event { path: "lifecycle.layout", filters: Vec::new() },
            &HandlerKind::Event { path: "lifecycle.destroy", filters: Vec::new() },
        ]
    );
    assert_eq!(
        root.layer
            .handlers
            .iter()
            .find(|handler| handler.kind
                == HandlerKind::When {
                    test: desen_core::syntax::parse_expr("$document").unwrap(),
                    changes: true,
                })
            .expect("the document change handler")
            .value,
        desen_core::syntax::parse_value(
            "logic.when($document, changes)",
            "[emit change { document: $document }, if $programPreview != none then set $programPreview = none]"
        )
        .unwrap()
    );
}

#[test]
fn covers_leaves_through_groups_aliases_and_composites() {
    let program = Program::new(&playground_package()).unwrap();
    let stage = find(&program, "templates/editor-workspace.dsn#editor-workspace/stage");
    let size = program.def(stage).unwrap().layer.props.iter().find(|l| &*l.key == "geometry.size").unwrap();
    assert_eq!(size.whole, [leaf!("geometry.size.width"), leaf!("geometry.size.height")]);
    assert_eq!(size.coverage, 2);
    let title =
        find(&program, "templates/editor-workspace.dsn#editor-workspace/sidebar/pages-panel/header/title");
    let padding = program
        .def(title)
        .unwrap()
        .layer
        .props
        .iter()
        .find(|l| &*l.key == "layout.distribution.padding.horizontal")
        .unwrap();
    assert!(padding.covers(leaf!("layout.distribution.padding.start")));
    assert!(padding.covers(leaf!("layout.distribution.padding.end")));
    assert!(!padding.covers(leaf!("layout.distribution.padding.top")));
}

fn sources_by_scan(program: &Program, def: &Def, leaf: Leaf) -> Vec<Source> {
    let mut out = Vec::new();
    let template = def.instance_of.and_then(|t| program.def(t));
    for (kind, d) in [(LayerKind::Own, Some(def)), (LayerKind::Template, template)] {
        let Some(d) = d else { continue };
        let mut lines: Vec<(u32, usize)> = d
            .layer
            .props
            .iter()
            .enumerate()
            .filter(|(_, l)| l.covers(leaf))
            .map(|(i, l)| (l.coverage, i))
            .collect();
        lines.sort();
        out.extend(lines.into_iter().map(|(_, i)| Source::Line(kind, i)));
        let spread_takes = !leaf.path().starts_with("structure.") && leaf.path() != "existence.mounted";
        if d.layer.spread.is_some() && spread_takes {
            out.push(Source::Spread(kind));
        }
    }
    out
}

#[test]
fn leaf_sources_are_what_a_scan_of_both_layers_finds() {
    for package in [playground_package()] {
        let program = Program::new(&package).unwrap();
        for def in &program.defs {
            for leaf in Leaf::all() {
                let scanned = sources_by_scan(&program, def, leaf);
                let identity = program.identity(def.id);
                assert_eq!(def.leaves.of(leaf), scanned.as_slice(), "{identity} {}", leaf.path());
                let slot = def.leaves.slot(leaf);
                assert_eq!(
                    slot.is_some(),
                    !scanned.is_empty() || leaf.is_bind(),
                    "{identity} {}",
                    leaf.path()
                );
                if let Some(slot) = slot {
                    assert_eq!(def.leaves.leaves().get(slot), Some(&leaf));
                    assert_eq!(def.leaves.sources(slot), scanned.as_slice());
                }
            }
        }
    }
}

#[test]
fn resolves_names_statically() {
    let program = Program::new(&playground_package()).unwrap();
    let overlay = find(&program, "templates/editor-workspace.dsn#editor-workspace/stage/workspace/overlay");
    let path = program.resolve_name(overlay, "workspace").unwrap();
    assert_eq!(path.up, 1);
    assert_eq!(
        program.identity(path.target),
        "templates/editor-workspace.dsn#editor-workspace/stage/workspace"
    );
    assert!(path.down.is_empty(), "the workspace is the label overlay's parent");
}

#[test]
fn the_published_app_is_supported_by_this_engine() {
    assert!(Program::new(&playground_package()).is_ok());
}
