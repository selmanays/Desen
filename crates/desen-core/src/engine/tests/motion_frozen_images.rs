//! Real Engine -> Frame image custody and native placement across unmount.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
use desen_frame::{ImagePart, Resource};
fn image_engine(properties: &str, targets: &str, closing: bool) -> (Engine, TickOutput, TickOutput) {
    let actions = if closing { "[set $picture = blue, set $shown = false]" } else { "set $shown = false" };
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $shown = true, $gone = 0, $picture: image = wide }}\n  interaction.keyboard.key(\"x\"): {actions}\n\n  thing box\n    existence.mounted: $shown\n    geometry.size.width: 100\n    geometry.size.height: 60\n    lifecycle.destroy: increment $gone\n{properties}    motion.transition.exit.to: {{ {targets} }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      geometry.position.x: 10\n      geometry.size: 10\n      appearance.fill.color: #FF9900\n"
    );
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
        Entry { path: "assets/images/wide.png".into(), bytes: WIDE.to_vec() },
        Entry { path: "assets/images/blue.png".into(), bytes: BLUE.to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual package load")
    };
    assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let initial = tick(&mut engine, 3.0);
    assert!(initial.diagnostics.is_empty(), "{:?}", initial.diagnostics);
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    (engine, initial, first)
}
fn image(out: &TickOutput) -> ImagePart {
    frame_parts(out)
        .into_iter()
        .find_map(|part| if let PartKind::Image(image) = part { Some(image) } else { None })
        .expect("real decoded image part")
}
fn child(out: &TickOutput) {
    let rect = frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0xFF9900))) => Some(rect),
            _ => None,
        })
        .expect("unchanged child native span");
    assert_eq!((rect.bounds.x, rect.bounds.width), (10.0, 10.0));
}
fn blue_resource(out: &TickOutput, id: u64) {
    assert!(out.frame.as_ref().unwrap().resources.add.iter().any(|resource|matches!(resource,Resource::Image(image)if image.id==id&&image.width==1&&image.height==1&&image.pixels==[0,0,255,255])),"actual endpoint PNG pixels, not an invented resource");
}
#[test]
fn frozen_content_fit_reuses_native_placement_without_reflowing_children() {
    let (mut engine, initial, first) =
        image_engine("    content.image: wide\n", "content.image.fit: contain", false);
    assert_eq!((image(&initial).dest.width, image(&initial).dest.height), (100.0, 60.0));
    let i = image(&first);
    assert_eq!((i.dest.x, i.dest.y, i.dest.width, i.dest.height), (0.0, 5.0, 100.0, 50.0));
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert!(middle.frame.is_none(), "a discrete fit retains its actual first frame");
    child(&first);
}
#[test]
fn frozen_crop_interpolates_actual_source_pixels_before_the_shared_fit() {
    let (mut engine, _, _) = image_engine(
        "    content.image: wide\n    content.image.fit: stretch\n    content.image.crop: { x: 0, y: 0, width: 1, height: 1 }\n",
        "content.image.crop: { x: 0.5, y: 0, width: 0.5, height: 1 }",
        false,
    );
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let i = image(&middle);
    assert_eq!((i.source.x, i.source.y, i.source.width, i.source.height), (1.0, 0.0, 3.0, 2.0));
    assert_eq!((i.dest.width, i.dest.height), (100.0, 60.0));
    child(&middle);
}
#[test]
fn an_empty_baseline_keeps_real_conditional_placement_and_the_endpoint_pixels() {
    let (_, initial, first) = image_engine(
        "    content.image.fit: contain\n    content.image.alignment: bottom-end\n    content.image.sampling: pixelated\n",
        "content.image.source: wide",
        false,
    );
    assert!(!frame_parts(&initial).iter().any(|part| matches!(part, PartKind::Image(_))));
    let i = image(&first);
    assert_eq!((i.dest.x, i.dest.y, i.dest.width, i.dest.height), (0.0, 10.0, 100.0, 50.0));
    assert_eq!(i.sampling, desen_frame::Sampling::Pixelated);
    child(&first);
    assert!(first.frame.as_ref().unwrap().resources.add.iter().any(|resource|matches!(resource,Resource::Image(image)if image.id==i.image&&image.width==4&&image.height==2&&image.pixels==[255,0,0,255].repeat(8))));
}
#[test]
fn frozen_fill_alignment_uses_the_native_box_and_releases_at_its_real_deadline() {
    let (mut engine, initial, first) = image_engine(
        "    appearance.fill.image: wide\n    appearance.fill.image.fit: contain\n",
        "appearance.fill.image.alignment: bottom-end",
        false,
    );
    assert_eq!(image(&initial).dest.y, 5.0);
    let id = image(&first).image;
    assert_eq!(image(&first).dest.y, 10.0);
    child(&first);
    let ended = tick(&mut engine, 112.0);
    assert!(ended.diagnostics.is_empty(), "{:?}", ended.diagnostics);
    assert!(ended.frame.as_ref().unwrap().resources.remove.contains(&id));
    assert!(!ended.schedule.vsync && ended.schedule.due.is_none());
    let quiet = tick(&mut engine, 122.0);
    assert!(quiet.frame.is_none() && !quiet.schedule.vsync);
}
#[test]
fn the_closing_task_captures_its_actual_final_image_endpoint_before_unmount() {
    let (mut engine, initial, first) = image_engine(
        "    content.image: wide\n    content.image.fit: stretch\n",
        "content.image.source: $picture",
        true,
    );
    let old = image(&initial).image;
    let next = image(&first).image;
    assert_ne!(old, next);
    blue_resource(&first, next);
    child(&first);
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert!(middle.frame.is_none(), "a discrete source retains the actual endpoint frame");
    assert!(middle.requests.is_empty(), "a frozen source never starts a new image request");
}

#[test]
fn frozen_image_placement_keeps_actual_padding_when_the_owner_frame_changes() {
    let (mut engine, initial, _) = image_engine(
        "    content.image: wide\n    content.image.fit: stretch\n    layout.distribution.padding: 4\n",
        "geometry.size.width: 40",
        false,
    );
    let i = image(&initial);
    assert_eq!((i.dest.x, i.dest.y, i.dest.width, i.dest.height), (4.0, 4.0, 92.0, 52.0));
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let i = image(&middle);
    assert_eq!((i.dest.x, i.dest.y, i.dest.width, i.dest.height), (4.0, 4.0, 62.0, 52.0));
}
// Exact existing native PNG fixtures from paint/image_fill_tests.rs.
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
