//! Real public Engine HTTP responses update retained native image owners.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
use desen_frame::{Resource, Response, ResponsePart};
const URL: &str = "https://images.example/frozen.png";
const NEXT: &str = "https://images.example/next-frozen.png";
fn start(pending: bool, two: bool) -> (Engine, TickOutput) {
    let mut source = format!(
        "thing app\n  geometry.size: 100\n  state.local: {{ $shown = true, $gone = 0, $target: text = {URL:?} }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n  interaction.keyboard.key(\"y\"): [set $target = {NEXT:?}, set $shown = true]\n"
    );
    for (name, duration) in if two { vec![("a", 50), ("b", 100)] } else { vec![("box", 100)] } {
        let initial = if pending { format!("    content.image.source: {URL:?}\n") } else { String::new() };
        source.push_str(&format!("\n  thing {name}\n    existence.mounted: $shown\n    geometry.size: 16\n    appearance.fill.color: #336699\n    content.image.fit: stretch\n    lifecycle.destroy: increment $gone\n{initial}    motion.transition.exit.to: {{ content.image.source: $target }}\n    motion.transition.exit.duration: {duration}ms\n"));
    }
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual load")
    };
    assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
    engine.send(launch(2.0, 100.0, 100.0));
    let out = clean(&mut engine, 3.0);
    (engine, out)
}
fn clean(engine: &mut Engine, t: f64) -> TickOutput {
    let out = tick(engine, t);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}
fn press(engine: &mut Engine, t: f64, name: &str) {
    engine.send(key(t, t as u64, name, false));
}
fn fetch(out: &TickOutput, url: &str) -> u64 {
    let ids: Vec<_> = out
        .requests
        .iter()
        .filter_map(|request| {
            if let Request::ImageFetch { id, url: actual } = request {
                (actual == url).then_some(*id)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(ids.len(), 1, "one actual protocol request: {:?}", out.requests);
    ids[0]
}
fn cancelled(out: &TickOutput, id: u64) -> usize {
    out.requests
        .iter()
        .filter(|request| matches!(request,Request::HttpCancel{id:actual}if *actual==id))
        .count()
}
fn response(engine: &mut Engine, t: f64, id: u64, part: ResponsePart) {
    engine.send(Message { t, body: MessageBody::Response(Response { request: id, part }) });
}
fn complete(engine: &mut Engine, t: f64, id: u64, png: &[u8]) {
    response(engine, t, id, ResponsePart::Head { status: 200, headers: vec![] });
    response(engine, t + 1.0, id, ResponsePart::Chunk { bytes: png.to_vec() });
    response(engine, t + 2.0, id, ResponsePart::End);
}
fn image_parts(out: &TickOutput) -> Vec<desen_frame::ImagePart> {
    frame_parts(out)
        .into_iter()
        .filter_map(|part| if let PartKind::Image(image) = part { Some(image) } else { None })
        .collect()
}
fn actual_resource(out: &TickOutput, blue: bool) -> u64 {
    let frame = out.frame.as_ref().expect("terminal HTTP response paints the inert frozen owner");
    let resource = frame
        .resources
        .add
        .iter()
        .find_map(|resource| match resource {
            Resource::Image(image)
                if if blue {
                    image.width == 1 && image.height == 1 && image.pixels == [0, 0, 255, 255]
                } else {
                    image.width == 4 && image.height == 2 && image.pixels == [255, 0, 0, 255].repeat(8)
                } =>
            {
                Some(image.id)
            }
            _ => None,
        })
        .expect("actual decoded response pixels");
    assert!(image_parts(out).iter().any(|part| part.image == resource));
    resource
}
#[test]
fn a_fresh_exit_url_completes_after_unmount_without_polling_or_a_source_thing() {
    let (mut engine, initial) = start(false, false);
    assert!(!initial.requests.iter().any(|request| matches!(request, Request::ImageFetch { .. })));
    press(&mut engine, 10.0, "x");
    let first = clean(&mut engine, 12.0);
    let id = fetch(&first, URL);
    assert!(engine.find("screens/app.dsn#app/box").is_none());
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
    assert_eq!(cancelled(&first, id), 0);
    assert!(!first.schedule.vsync);
    assert!(image_parts(&first).is_empty());
    complete(&mut engine, 20.0, id, WIDE);
    let arrived = clean(&mut engine, 23.0);
    let resource = actual_resource(&arrived, false);
    assert!(!arrived.schedule.vsync);
    assert_eq!(cancelled(&arrived, id), 0);
    let ended = clean(&mut engine, 112.0);
    assert!(image_parts(&ended).is_empty());
    assert!(ended.frame.as_ref().unwrap().resources.remove.contains(&resource));
    assert_eq!(cancelled(&ended, id), 0, "completed HTTP needs no abort");
}
#[test]
fn an_already_pending_source_transfers_the_same_http_ticket_to_its_frozen_exit() {
    let (mut engine, initial) = start(true, false);
    let id = fetch(&initial, URL);
    press(&mut engine, 10.0, "x");
    let first = clean(&mut engine, 12.0);
    assert_eq!(cancelled(&first, id), 0);
    assert!(!first.requests.iter().any(|request| matches!(request, Request::ImageFetch { .. })));
    assert!(!first.schedule.vsync);
    assert!(engine.find("screens/app.dsn#app/box").is_none());
    complete(&mut engine, 20.0, id, WIDE);
    let arrived = clean(&mut engine, 23.0);
    actual_resource(&arrived, false);
    assert!(!arrived.schedule.vsync);
}
#[test]
fn shared_pending_exit_fetch_cancels_once_only_after_its_last_real_scope_releases() {
    let (mut engine, _) = start(false, true);
    press(&mut engine, 10.0, "x");
    let first = clean(&mut engine, 12.0);
    let id = fetch(&first, URL);
    assert!(!first.schedule.vsync);
    let one = clean(&mut engine, 62.0);
    assert_eq!(cancelled(&one, id), 0);
    assert!(!one.schedule.vsync);
    let last = clean(&mut engine, 112.0);
    assert_eq!(cancelled(&last, id), 1);
    assert!(image_parts(&last).is_empty());
    complete(&mut engine, 120.0, id, WIDE);
    let stale = clean(&mut engine, 123.0);
    assert!(image_parts(&stale).is_empty());
    assert_eq!(cancelled(&stale, id), 0);
    assert!(!stale.schedule.vsync);
}
#[test]
fn old_cancelled_response_cannot_replace_a_new_url_and_same_time_revision_repaints() {
    let (mut engine, _) = start(false, false);
    press(&mut engine, 10.0, "x");
    let old = fetch(&clean(&mut engine, 12.0), URL);
    assert_eq!(cancelled(&clean(&mut engine, 112.0), old), 1);
    press(&mut engine, 120.0, "y");
    clean(&mut engine, 122.0);
    press(&mut engine, 130.0, "x");
    let fresh = clean(&mut engine, 132.0);
    let next = fetch(&fresh, NEXT);
    assert_ne!(old, next);
    assert!(!fresh.schedule.vsync);
    complete(&mut engine, 140.0, old, WIDE);
    let stale = clean(&mut engine, 142.0);
    assert!(image_parts(&stale).is_empty());
    response(&mut engine, 143.0, next, ResponsePart::Head { status: 200, headers: vec![] });
    response(&mut engine, 144.0, next, ResponsePart::Chunk { bytes: BLUE.to_vec() });
    let waiting = clean(&mut engine, 146.0);
    assert!(image_parts(&waiting).is_empty());
    assert!(!waiting.schedule.vsync);
    response(&mut engine, 146.0, next, ResponsePart::End);
    let arrived = clean(&mut engine, 146.0);
    actual_resource(&arrived, true);
    assert!(!arrived.schedule.vsync);
}

// Exact existing native PNG fixtures.
const WIDE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2, 8, 6, 0, 0, 0, 127,
    168, 125, 99, 0, 0, 0, 18, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 25, 51, 160, 11, 0, 0,
    15, 33, 15, 241, 4, 55, 198, 159, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const BLUE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31,
    21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 96, 96, 248, 255, 31, 0, 3, 2, 1, 255, 230, 119,
    11, 174, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
