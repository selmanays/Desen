//! Actual authored A7 public-shell wire/pixel acceptance, not an App benchmark.
use desen_core::base::archive::{Archive, Entry};
use desen_core::base::json::Json;
use desen_core::engine::{Engine, default_environment};
use desen_frame::*;
use desen_render_cpu::Renderer;
use desen_shell_web::shell::{Core, Reply, Shell};
use desen_shell_web::wire::{Output, ShellRequest, WIRE_VERSION, decode_output};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::rc::Rc;
#[path = "../../desen-shell/tests/fixtures/a7_render.rs"]
mod fixture;
#[path = "support/trace.rs"]
mod trace;
use trace::{Result, bytes_hex, capture, digest, object, settle, step};

type CapturedFrames = Rc<RefCell<Vec<Frame>>>;
type CoreCalls = Rc<Cell<usize>>;
struct RecordedCore {
    engine: Engine,
    frames: Rc<RefCell<Vec<Frame>>>,
    calls: Rc<Cell<usize>>,
}
impl Core for RecordedCore {
    fn send(&mut self, message: Message) -> Reply {
        self.calls.set(self.calls.get() + 1);
        let reply = self.engine.send(message);
        if let Reply::Tick(output) = &reply
            && let Some(frame) = &output.frame
        {
            self.frames.borrow_mut().push(frame.clone());
        }
        reply
    }
}
fn shell() -> (Shell, CapturedFrames, CoreCalls) {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let calls = Rc::new(Cell::new(0));
    (
        Shell::new(
            Box::new(RecordedCore { engine: Engine::new(), frames: frames.clone(), calls: calls.clone() }),
            Box::new(Renderer::new()),
            Box::new(Renderer::new()),
        ),
        frames,
        calls,
    )
}
fn fonts() -> Result<Json> {
    // These same frames independently feed the actual Metal acceptance owner.
    let direct = fixture::frames()?;
    if direct.len() != 3 {
        return Err("three authored font/image frames required".into());
    }
    let archive = fixture::archive()?;
    let archive_sha = digest(&archive);
    let (mut shell, frames, _) = shell();
    let mut steps = Vec::new();
    step(
        &mut shell,
        &mut steps,
        "load",
        Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) },
    )?;
    step(&mut shell, &mut steps, "launch", fixture::launch(2.0))?;
    let mut t = 2.0;
    settle(&mut shell, &mut steps, "initial", &mut t)?;
    fixture::validate_initial(frames.borrow().first().ok_or("actual initial Frame absent")?)?;
    for name in ["b", "x"] {
        t += 1.0;
        step(&mut shell, &mut steps, name, fixture::key(t, name))?;
        settle(&mut shell, &mut steps, name, &mut t)?;
    }
    if frames.borrow().len() != 3 {
        return Err("the actual public shell did not produce all three changed frames".into());
    }
    Ok(object([
        ("design", Json::String("font-image".into())),
        ("archiveSha256", Json::String(archive_sha)),
        ("viewport", Json::Array(vec![Json::Number(360.0), Json::Number(220.0)])),
        ("steps", Json::Array(steps)),
    ]))
}
const MEDIA_SOURCE: &str = r#"page media

thing media
  structure.screen: true
  geometry.size: 64
  state.local: { $source: text? = "https://media.example.test/first.mp4", $mounted = true }
  interaction.keyboard.key("c"): set $source = "https://media.example.test/next.mp4"
  interaction.keyboard.key("x"): set $mounted = false

  thing movie
    existence.mounted: $mounted
    geometry.size: 32
    content.video.source: $source
    content.video.playing: false
    content.video.time: 100ms
    content.video.muted: true
    content.video.volume: 0.5
"#;
fn open_request(output: &Output) -> Result<MediaOpen> {
    let Output::Tick(tick) = output else {
        return Err("real Tick output required".into());
    };
    let mut opens = tick.requests.iter().filter_map(|r| match r {
        ShellRequest::MediaOpen(q) => Some(&**q),
        _ => None,
    });
    let request = opens.next().ok_or("authored MediaOpen absent")?.clone();
    if opens.next().is_some() {
        return Err("one actual MediaOpen required".into());
    }
    if request.kind != MediaKind::Video
        || request.settings.playing
        || !request.settings.muted
        || request.settings.time != Some(100.0)
        || request.settings.volume != 0.5
    {
        return Err(format!("actual media settings: {request:?}").into());
    }
    Ok(request)
}
fn ready(t: f64, id: u64) -> Message {
    Message {
        t,
        body: MessageBody::Data(DataReply {
            request: id,
            part: DataPart::Update {
                value: ReplyValue::Record(vec![
                    ("status".into(), ReplyValue::Text("ready".into())),
                    ("time".into(), ReplyValue::Number(750.0)),
                    ("duration".into(), ReplyValue::Number(5000.0)),
                    (
                        "natural-size".into(),
                        ReplyValue::Record(vec![
                            ("width".into(), ReplyValue::Number(4.0)),
                            ("height".into(), ReplyValue::Number(4.0)),
                        ]),
                    ),
                ]),
            },
        }),
    }
}
fn has_image(layer: &Layer, id: u64) -> bool {
    layer.parts.iter().any(|part| match &part.kind {
        PartKind::Image(i) => i.image == id,
        PartKind::Layer(child) => has_image(child, id),
        _ => false,
    })
}
fn closed(output: &Output, id: u64) -> bool {
    matches!(output,Output::Tick(t) if t.requests.iter().any(|q|matches!(q,ShellRequest::MediaClose{id:old} if *old==id)))
}
fn paint_media(
    shell: &mut Shell,
    steps: &mut Vec<Json>,
    calls: &Cell<usize>,
    id: u64,
    color: [u8; 4],
    retired: bool,
) -> Result<()> {
    let bytes = color.repeat(16);
    let before = shell.pixels().to_vec();
    let count = calls.get();
    let encoded = shell.media(ImageResource { id, width: 4, height: 4, pixels: bytes.clone() }).to_vec();
    if calls.get() != count {
        return Err("decoder pixels called Core".into());
    }
    let output = decode_output(&encoded)?;
    if retired {
        if !matches!(output, Output::Media { frame: None }) || shell.pixels() != before {
            return Err("retired actual media identity repainted".into());
        }
    } else {
        let Output::Media { frame: Some(report) } = output else {
            return Err("actual admitted decoder frame absent".into());
        };
        if report.width != 64 || report.height != 64 || report.damage.is_empty() {
            return Err("actual media repaint dimensions/damage".into());
        }
        let inner = (64 + 1) * 4;
        let outer = (63 * 64 + 63) * 4;
        if shell.pixels()[inner..inner + 4] != color || shell.pixels()[outer..outer + 4] != [0; 4] {
            return Err("actual authored media compositing pixels differ".into());
        }
    }
    capture(
        shell,
        steps,
        if retired { "retired-media" } else { "current-media" },
        object([
            ("operation", Json::String("media".into())),
            ("id", Json::String(id.to_string())),
            ("width", Json::Number(4.0)),
            ("height", Json::Number(4.0)),
            ("rgba", Json::String(bytes_hex(&bytes))),
            ("retired", Json::Bool(retired)),
        ]),
        &encoded,
    )?;
    Ok(())
}
fn media() -> Result<Json> {
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/a7-media\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: media\n"
                    .to_vec(),
        },
        Entry { path: "pages/media.dsn".into(), bytes: MEDIA_SOURCE.as_bytes().to_vec() },
    ])
    .map_err(|e| e.to_string())?
    .to_bytes();
    let archive_sha = digest(&archive);
    let (mut shell, frames, calls) = shell();
    let mut steps = Vec::new();
    step(
        &mut shell,
        &mut steps,
        "load",
        Message {
            t: 1.0,
            body: MessageBody::Load(Load {
                archive,
                hash: None,
                bindings: Some(
                    br#"{"desen":1,"package":"test/a7-media","media":["https://media.example.test"]}"#
                        .to_vec(),
                ),
            }),
        },
    )?;
    let mut environment = default_environment();
    environment.viewport.width = 64.0;
    environment.viewport.height = 64.0;
    environment.density = 1.0;
    step(
        &mut shell,
        &mut steps,
        "launch",
        Message {
            t: 2.0,
            body: MessageBody::Launch(Launch {
                seed: 7,
                environment,
                storage: vec![],
                deep_link: None,
                cursors: vec![],
            }),
        },
    )?;
    let opened = step(&mut shell, &mut steps, "open", Message { t: 3.0, body: MessageBody::Tick })?;
    let first = open_request(&opened)?;
    if first.source != MediaSource::Url("https://media.example.test/first.mp4".into()) {
        return Err("wrong actual first source".into());
    }
    step(&mut shell, &mut steps, "ready-data", ready(4.0, first.id))?;
    step(&mut shell, &mut steps, "ready", Message { t: 5.0, body: MessageBody::Tick })?;
    let has_resource = frames.borrow().iter().any(|frame| {
        has_image(&frame.root, first.id)
            && frame
                .resources
                .add
                .iter()
                .any(|r| matches!(r,Resource::Media(m) if m.id==first.id&&m.width==4&&m.height==4))
    });
    if !has_resource {
        return Err("actual authored MediaResource/ImagePart link absent".into());
    }
    let mut t = 5.0;
    settle(&mut shell, &mut steps, "ready-settle", &mut t)?;
    paint_media(&mut shell, &mut steps, &calls, first.id, [0, 0, 255, 255], false)?;
    t += 1.0;
    step(&mut shell, &mut steps, "replace-key", fixture::key(t, "c"))?;
    t += 1.0;
    let replaced = step(&mut shell, &mut steps, "replace", Message { t, body: MessageBody::Tick })?;
    let next = open_request(&replaced)?;
    if next.id == first.id
        || next.source != MediaSource::Url("https://media.example.test/next.mp4".into())
        || !closed(&replaced, first.id)
    {
        return Err("actual source replacement/close failed".into());
    }
    settle(&mut shell, &mut steps, "replace-settle", &mut t)?;
    if shell.pixels().len() != 64 * 64 * 4 || shell.pixels().iter().any(|byte| *byte != 0) {
        return Err("replace-settle retained old media pixels".into());
    }
    paint_media(&mut shell, &mut steps, &calls, first.id, [255, 0, 0, 255], true)?;
    t += 1.0;
    step(&mut shell, &mut steps, "next-ready-data", ready(t, next.id))?;
    t += 1.0;
    step(&mut shell, &mut steps, "next-ready", Message { t, body: MessageBody::Tick })?;
    settle(&mut shell, &mut steps, "next-ready-settle", &mut t)?;
    paint_media(&mut shell, &mut steps, &calls, next.id, [0, 255, 0, 255], false)?;
    t += 1.0;
    step(&mut shell, &mut steps, "unmount-key", fixture::key(t, "x"))?;
    t += 1.0;
    let unmounted = step(&mut shell, &mut steps, "unmount", Message { t, body: MessageBody::Tick })?;
    if !closed(&unmounted, next.id) {
        return Err("actual unmount MediaClose absent".into());
    }
    settle(&mut shell, &mut steps, "unmount-settle", &mut t)?;
    if shell.pixels().len() != 64 * 64 * 4 || shell.pixels().iter().any(|byte| *byte != 0) {
        return Err("unmount-settle retained old media pixels".into());
    }
    paint_media(&mut shell, &mut steps, &calls, next.id, [255, 0, 0, 255], true)?;
    Ok(object([
        ("design", Json::String("media".into())),
        ("archiveSha256", Json::String(archive_sha)),
        ("viewport", Json::Array(vec![Json::Number(64.0), Json::Number(64.0)])),
        ("steps", Json::Array(steps)),
    ]))
}
fn main() -> Result<()> {
    let path = std::env::args_os().nth(1).ok_or("usage: a7_trace <new-output.json>")?;
    let path = Path::new(&path);
    if path.exists() {
        return Err("trace output must be new".into());
    }
    let output=object([("format",Json::Number(1.0)),("wireVersion",Json::Number(f64::from(WIRE_VERSION))),("seed",Json::Number(7.0)),("scope",Json::String("Actual authored font/image rendering and decoder-boundary media transport; real AV decode is a separate native proof, not browser codec acceptance".into())),("cases",Json::Array(vec![fonts()?,media()?]))]);
    fs::write(path, output.to_pretty_text())?;
    Ok(())
}
