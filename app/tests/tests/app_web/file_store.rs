//! The App authors its store workflow through normal actions and templates.
//! Disk receipts are supplied at the public shell boundary, never by changing state.
use super::*;
use desen_core::base::archive::{Archive, Entry};
use desen_core::value::Value;
use desen_frame::{DataErrorKind, DataPart, DataReply, ReplyValue, Request, StoreFile, StoreOperation};

const FIRST: &str = "r0000000000000001";
const SECOND: &str = "r0000000000000002";
const THIRD: &str = "r0000000000000003";
const STORE: &str = "granted-test-store";
const SAVE: &str = "sidebar/project-panel/storage-actions/save";
const HISTORY: &str = "sidebar/project-panel/storage-actions/history";
const EXPORT: &str = "sidebar/project-panel/storage-actions/export";

fn project() -> Vec<u8> {
    Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/chosen\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        },
        Entry {
            path: "pages/home.dsn".into(),
            bytes: b"page home\n\nthing card\n  geometry.size: 80\n  appearance.fill.color: #123456\n"
                .to_vec(),
        },
    ])
    .unwrap()
    .to_bytes()
}

fn start() -> Direct {
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.open_project(&project());
    p
}

pub(super) fn click(p: &mut Direct, path: &str) -> desen_frame::TickOutput {
    let button = part(p, path);
    p.reveal_sidebar_control(button);
    let (x, y) = p.center(button);
    p.click(x, y)
}

pub(super) fn request(out: &desen_frame::TickOutput, expected: StoreOperation) -> Request {
    out.requests
        .iter()
        .find(|request| matches!(request, Request::Store { operation, .. } if *operation == expected))
        .unwrap_or_else(|| panic!("expected {expected:?}, got {:?}", out.requests))
        .clone()
}

fn id(request: &Request) -> u64 {
    let Request::Store { id, .. } = request else { panic!("a store request") };
    *id
}

pub(super) fn files(request: &Request) -> Vec<StoreFile> {
    let Request::Store { files, .. } = request else { panic!("a store request") };
    files.clone()
}

pub(super) fn source_archive(files: &[StoreFile]) -> Vec<u8> {
    Archive::from_entries(
        files.iter().map(|file| Entry { path: file.path.clone(), bytes: file.bytes.clone() }).collect(),
    )
    .unwrap()
    .to_bytes()
}

pub(super) fn receipt(revision: &str) -> ReplyValue {
    ReplyValue::Record(vec![
        ("store".into(), ReplyValue::Text(STORE.into())),
        ("location".into(), ReplyValue::Text("Device folder: chosen".into())),
        ("prefix".into(), ReplyValue::Text("desen.package".into())),
        ("revision".into(), ReplyValue::Text(revision.into())),
        ("time".into(), ReplyValue::Number(1700000000000.0)),
        ("label".into(), ReplyValue::None),
    ])
}

pub(super) fn read_result(revision: &str, archive: &[u8]) -> ReplyValue {
    let DataPart::End { value: files } = support::project::directory_reply(0, archive).part else {
        panic!("directory files")
    };
    let ReplyValue::Record(mut fields) = receipt(revision) else { panic!("a receipt") };
    fields.push(("files".into(), files));
    ReplyValue::Record(fields)
}

fn reply(p: &mut Direct, request: &Request, part: DataPart) -> desen_frame::TickOutput {
    p.t += 1.0;
    p.engine.send(Message { t: p.t, body: MessageBody::Data(DataReply { request: id(request), part }) });
    p.tick()
}

pub(super) fn end(p: &mut Direct, request: &Request, value: ReplyValue) -> desen_frame::TickOutput {
    reply(p, request, DataPart::End { value })
}

fn status(p: &Direct) -> String {
    p.tree().node(&format!("{ROOT}/sidebar/project-panel/save-status")).name.clone()
}

fn store_revision(p: &mut Direct) -> String {
    let Some(Value::Record(fields)) = p.engine.state(ROOT, "store") else { panic!("a granted store") };
    let Some(Value::Text(revision)) = fields.get("revision") else { panic!("a revision") };
    revision.to_string()
}

pub(super) fn save(p: &mut Direct) -> Request {
    let request = request(&click(p, SAVE), StoreOperation::Create);
    end(p, &request, receipt(FIRST));
    assert_eq!(status(p), "Saved");
    request
}

pub(super) fn add(p: &mut Direct) -> Request {
    let out = click(p, "sidebar/layers-panel/add-root");
    if out
        .requests
        .iter()
        .any(|request| matches!(request, Request::Store { operation: StoreOperation::Write, .. }))
    {
        return request(&out, StoreOperation::Write);
    }
    p.t += 550.0;
    request(&p.tick(), StoreOperation::Write)
}

#[test]
fn one_open_action_reads_plain_folders_without_inventing_saved_history() {
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    let opening = request(&click(&mut p, "sidebar/project-panel/open"), StoreOperation::Open);
    let DataPart::End { value: plain_files } = support::project::directory_reply(0, &project()).part else {
        panic!("plain folder files")
    };
    end(&mut p, &opening, ReplyValue::Record(vec![("files".into(), plain_files)]));
    assert_eq!(open_page(&p), "pages/home.dsn");
    assert_eq!(layer_names(&p), ["card"]);
    assert_eq!(p.engine.state(ROOT, "store"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(Value::None));
    assert_eq!(status(&p), "Not saved yet");
    save(&mut p);
    let opening = request(&click(&mut p, "sidebar/project-panel/open"), StoreOperation::Open);
    end(&mut p, &opening, read_result(SECOND, &project()));
    assert_eq!(store_revision(&mut p), SECOND);
    assert_eq!(status(&p), "Saved");
    let opening = request(&click(&mut p, "sidebar/project-panel/open"), StoreOperation::Open);
    let DataPart::End { value: plain_files } = support::project::directory_reply(0, &project()).part else {
        panic!("plain folder files")
    };
    end(&mut p, &opening, ReplyValue::Record(vec![("files".into(), plain_files)]));
    assert_eq!(p.engine.state(ROOT, "store"), Some(Value::None));
    assert_eq!(status(&p), "Not saved yet");
    let editing = click(&mut p, "sidebar/layers-panel/add-root");
    assert!(!editing.requests.iter().any(|request| matches!(request, Request::Store { .. })));
    p.t += 550.0;
    assert!(!p.tick().requests.iter().any(|request| matches!(request, Request::Store { .. })));
}

#[test]
fn saving_a_project_sends_canonical_files_and_waits_for_the_durable_receipt() {
    let mut p = start();
    assert_eq!(status(&p), "Not saved yet");
    assert!(!click(&mut p, EXPORT).requests.iter().any(|r| matches!(r, Request::Store { .. })));
    let saving = request(&click(&mut p, SAVE), StoreOperation::Create);
    let Request::Store { store, prefix, revision, files: written, .. } = &saving else { panic!("store") };
    assert_eq!(store, &None);
    assert_eq!(prefix.as_deref(), Some("desen.package"));
    assert_eq!(revision, &None);
    assert_eq!(
        written.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
        ["package.dsn", "pages/home.dsn"]
    );
    for file in written {
        let (parsed, _) = desen_core::syntax::parse_file(&file.path, &file.bytes);
        let canonical = desen_core::syntax::format_file(&parsed.unwrap()).unwrap();
        assert_eq!(file.bytes, canonical.as_bytes(), "{} is canonical", file.path);
    }
    let (_, diagnostics) = desen_core::check::check_folder(
        &written.iter().map(|file| (file.path.clone(), file.bytes.clone())).collect::<Vec<_>>(),
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(status(&p), "Saving…");
    assert_eq!(p.engine.state(ROOT, "store"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(Value::None));
    end(&mut p, &saving, receipt(FIRST));
    assert_eq!(status(&p), "Saved");
    assert_eq!(store_revision(&mut p), FIRST);
    assert_eq!(p.engine.state(ROOT, "savedDocument"), p.engine.state(ROOT, "document"));
    let export = request(&click(&mut p, EXPORT), StoreOperation::Export);
    assert!(matches!(export, Request::Store { store: Some(ref token), .. } if token == STORE));
}

#[test]
fn autosaving_preserves_edits_made_while_the_previous_snapshot_is_writing() {
    let mut p = start();
    save(&mut p);
    let first_write = add(&mut p);
    let first_document = p.engine.state(ROOT, "document").unwrap();
    assert!(matches!(first_write, Request::Store { revision: Some(ref base), .. } if base == FIRST));
    let pending = p.engine.state(ROOT, "writing").unwrap();
    let later = click(&mut p, "sidebar/layers-panel/add-root");
    assert!(!later.requests.iter().any(|r| matches!(r, Request::Store { .. })));
    let newer_document = p.engine.state(ROOT, "document").unwrap();
    assert_ne!(first_document, newer_document);
    assert_eq!(p.engine.state(ROOT, "writing"), Some(pending));
    let out = end(&mut p, &first_write, receipt(SECOND));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(first_document));
    assert_eq!(p.engine.state(ROOT, "document"), Some(newer_document.clone()));
    let next_write = if out
        .requests
        .iter()
        .any(|r| matches!(r, Request::Store { operation: StoreOperation::Write, .. }))
    {
        request(&out, StoreOperation::Write)
    } else {
        p.t += 550.0;
        request(&p.tick(), StoreOperation::Write)
    };
    assert!(matches!(next_write, Request::Store { revision: Some(ref base), .. } if base == SECOND));
    end(&mut p, &next_write, receipt(THIRD));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(newer_document));
    assert_eq!(status(&p), "Saved");
}

#[test]
fn failed_and_cancelled_store_writes_keep_the_unsaved_draft_and_last_saved_head() {
    let mut p = start();
    let document = p.engine.state(ROOT, "document").unwrap();
    let first = request(&click(&mut p, SAVE), StoreOperation::Create);
    reply(&mut p, &first, DataPart::Cancelled);
    assert_eq!(p.engine.state(ROOT, "document"), Some(document));
    assert_eq!(p.engine.state(ROOT, "store"), Some(Value::None));
    assert_eq!(status(&p), "Not saved yet");
    save(&mut p);
    let writing = add(&mut p);
    let edited = p.engine.state(ROOT, "document").unwrap();
    let saved = p.engine.state(ROOT, "savedDocument").unwrap();
    reply(
        &mut p,
        &writing,
        DataPart::Error { kind: DataErrorKind::Denied, message: "permission lost".into() },
    );
    assert_eq!(p.engine.state(ROOT, "document"), Some(edited));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(saved));
    assert_eq!(store_revision(&mut p), FIRST);
    assert_eq!(status(&p), "Save failed");
    p.t += 2000.0;
    assert!(
        !p.tick().requests.iter().any(|r| matches!(r, Request::Store { .. })),
        "failure cannot produce autosave success"
    );
}

#[test]
fn project_history_is_a_designed_template_and_named_points_carry_the_entered_label() {
    let mut p = start();
    save(&mut p);
    let listing = request(&click(&mut p, HISTORY), StoreOperation::History);
    assert!(p.engine.find(&format!("{ROOT}/project-history")).is_some());
    end(
        &mut p,
        &listing,
        ReplyValue::List(vec![ReplyValue::Record(vec![
            ("revision".into(), ReplyValue::Text(FIRST.into())),
            ("time".into(), ReplyValue::Number(1700000000000.0)),
            ("label".into(), ReplyValue::None),
        ])]),
    );
    p.save("app-project-history");
    let field = p.engine.find(&format!("{ROOT}/project-history/.name/text")).unwrap();
    p.commit(field, "Checkout complete");
    let named = request(&click(&mut p, "project-history/.checkpoint"), StoreOperation::Write);
    assert!(
        matches!(named, Request::Store { label: Some(ref label), revision: Some(ref base), .. } if label == "Checkout complete" && base == FIRST)
    );
    assert_eq!(status(&p), "Saving…");
    end(&mut p, &named, receipt(SECOND));
    assert_eq!(store_revision(&mut p), SECOND);
}

#[test]
fn restoring_a_revision_keeps_the_current_head_and_creates_a_new_undoable_edit() {
    let mut p = start();
    let initial = save(&mut p);
    let edited = add(&mut p);
    let newer = p.engine.state(ROOT, "document").unwrap();
    end(&mut p, &edited, receipt(SECOND));
    let listing = request(&click(&mut p, HISTORY), StoreOperation::History);
    end(
        &mut p,
        &listing,
        ReplyValue::List(vec![ReplyValue::Record(vec![
            ("revision".into(), ReplyValue::Text(FIRST.into())),
            ("time".into(), ReplyValue::Number(1700000000000.0)),
            ("label".into(), ReplyValue::Text("First draft".into())),
        ])]),
    );
    let restore = request(
        &click(&mut p, &format!("project-history/.revisions/revision{}/restore", key(FIRST))),
        StoreOperation::Read,
    );
    assert!(matches!(restore, Request::Store { revision: Some(ref rev), .. } if rev == FIRST));
    let old_files = source_archive(&files(&initial));
    let out = end(&mut p, &restore, read_result(FIRST, &old_files));
    assert_eq!(
        store_revision(&mut p),
        SECOND,
        "reading an old revision cannot move the durable head backward"
    );
    assert_ne!(p.engine.state(ROOT, "document"), Some(newer.clone()));
    let writing = if out
        .requests
        .iter()
        .any(|r| matches!(r, Request::Store { operation: StoreOperation::Write, .. }))
    {
        request(&out, StoreOperation::Write)
    } else {
        p.t += 550.0;
        request(&p.tick(), StoreOperation::Write)
    };
    assert!(matches!(writing, Request::Store { revision: Some(ref base), .. } if base == SECOND));
    end(&mut p, &writing, receipt(THIRD));
    click(&mut p, "project-history/.header/close");
    p.select_root_caption("pages/home.dsn#card");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(newer), "restoration is undoable in the session");
}

#[test]
fn opening_a_saved_project_sets_a_fresh_session_baseline_without_losing_durable_identity() {
    let mut p = start();
    save(&mut p);
    let writing = add(&mut p);
    end(&mut p, &writing, receipt(SECOND));
    let opening = request(&click(&mut p, "sidebar/project-panel/open"), StoreOperation::Open);
    end(&mut p, &opening, read_result(FIRST, &project()));
    let opened = p.engine.state(ROOT, "document").unwrap();
    assert_eq!(store_revision(&mut p), FIRST);
    assert_eq!(status(&p), "Saved");
    p.select_root_caption("pages/home.dsn#card");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(opened), "undo stops at this opening");
}
