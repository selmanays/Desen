//! Export the native public WebShell oracle for the six architecture fixtures.
//! Developer-only: no new product feature, C ABI or private counter export.

use std::cell::RefCell;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use desen_core::base::archive::{Archive, Entry};
use desen_core::base::json::Json;
use desen_core::base::sha256::{Sha256, to_hex};
use desen_core::engine::{Engine, default_environment};
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, Launch, Load, Message, MessageBody, Modifiers, Point, PointerButton, PointerInput,
    PointerPhase, PointerType, Viewport,
};
use desen_render_cpu::Renderer;
use desen_shell_web::shell::{Core, Reply, Shell};
use desen_shell_web::wire::{Output, WIRE_VERSION, decode_output, encode_message};

#[path = "../../desen-core/src/engine/tests/metrics/fixtures.rs"]
mod fixtures;

#[derive(Clone)]
struct SharedCore(Rc<RefCell<Engine>>);
impl Core for SharedCore {
    fn send(&mut self, message: Message) -> Reply {
        self.0.borrow_mut().send(message)
    }
}

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Design = fn(usize) -> Vec<(String, String)>;

fn object<const N: usize>(fields: [(&str, Json); N]) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.to_string(), value)).collect())
}

fn digest(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    to_hex(&hash.finish())
}

fn bytes_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

fn step(shell: &mut Shell, steps: &mut Vec<Json>, stage: &str, message: Message) -> Result<Output> {
    let input = encode_message(&message);
    let encoded = shell.send_encoded(&input).to_vec();
    let output = decode_output(&encoded)?;
    match &output {
        Output::Load(result) if !result.ok || !result.diagnostics.is_empty() => {
            return Err(format!("load failed: {result:?}").into());
        }
        Output::Tick(tick) if !tick.diagnostics.is_empty() => {
            return Err(format!("runtime diagnostics: {:?}", tick.diagnostics).into());
        }
        Output::Rejected(reason) => return Err(format!("wire rejected: {reason}").into()),
        _ => {}
    }
    let size = shell.size();
    let pixels = if size.width > 0 && size.height > 0 {
        let expected = (size.width as usize)
            .checked_mul(size.height as usize)
            .and_then(|count| count.checked_mul(4))
            .ok_or("pixel length overflow")?;
        if shell.pixels().len() != expected {
            return Err("native shell has no complete current pixel buffer".into());
        }
        object([
            ("width", Json::Number(f64::from(size.width))),
            ("height", Json::Number(f64::from(size.height))),
            ("sha256", Json::String(digest(shell.pixels()))),
        ])
    } else {
        Json::Null
    };
    steps.push(object([
        ("stage", Json::String(stage.to_string())),
        ("input", Json::String(bytes_hex(&input))),
        ("output", Json::String(bytes_hex(&encoded))),
        ("pixels", pixels),
    ]));
    Ok(output)
}

fn settle(shell: &mut Shell, steps: &mut Vec<Json>, stage: &str, t: &mut f64) -> Result<bool> {
    let mut painted = false;
    for _ in 0..16 {
        *t += 16.0;
        let output = step(shell, steps, stage, Message { t: *t, body: MessageBody::Tick })?;
        let Output::Tick(output) = output else {
            return Err("tick must answer with a tick".into());
        };
        if output.frame.is_none() {
            return Ok(painted);
        }
        painted = true;
    }
    Err("the frames did not settle within 16 ticks".into())
}

fn press(t: f64, id: u64, phase: PointerPhase, x: f32, y: f32) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Pointer(PointerInput {
                kind: phase,
                pointer: 1,
                pointer_type: PointerType::Mouse,
                button: Some(PointerButton::Primary),
                buttons: if phase == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() },
                position: Point { x, y },
                pressure: 0.0,
                modifiers: Modifiers::default(),
            }),
        }),
    }
}

fn written(engine: &mut Engine, change: usize) -> Result<()> {
    if engine.state(fixtures::HOME, "gen") != Some(Value::Number((change + 1) as f64)) {
        return Err("the click did not increment its actual counter".into());
    }
    match engine.state(fixtures::HOME, "items") {
        Some(Value::List(items)) => {
            let title = match items.get(items.len() / 2) {
                Some(Value::Record(record)) => record.get("title").cloned(),
                _ => None,
            };
            if title != Some(Value::text(&format!("Edited {change}"))) {
                return Err("the middle card's actual title was not written".into());
            }
        }
        _ => {
            let Some(Value::List(values)) = engine.state(fixtures::HOME, "values") else {
                return Err("expected a list or derived design".into());
            };
            if values.first() != Some(&Value::Number((change + 1) as f64)) {
                return Err("the actual first derived number was not written".into());
            }
        }
    }
    Ok(())
}

fn run(name: &str, design: Design, n: usize) -> Result<Json> {
    let files = design(n);
    let mut entries =
        vec![Entry { path: "package.dsn".to_string(), bytes: fixtures::MANIFEST.as_bytes().to_vec() }];
    entries.extend(files.into_iter().map(|(path, text)| Entry { path, bytes: text.into_bytes() }));
    let archive = Archive::from_entries(entries).map_err(|error| error.to_string())?.to_bytes();
    let archive_sha = digest(&archive);
    let engine = Rc::new(RefCell::new(Engine::new()));
    let mut shell = Shell::new(
        Box::new(SharedCore(engine.clone())),
        Box::new(Renderer::new()),
        Box::new(Renderer::new()),
    );
    let mut steps = Vec::new();
    let output = step(
        &mut shell,
        &mut steps,
        "load",
        Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) },
    )?;
    if !matches!(output, Output::Load(_)) {
        return Err("load must produce its actual result".into());
    }
    let mut environment = default_environment();
    environment.viewport =
        Viewport { width: 800.0, height: 600.0, safe_area: environment.viewport.safe_area };
    environment.density = 1.0;
    let mut t = 2.0;
    step(
        &mut shell,
        &mut steps,
        "launch",
        Message {
            t,
            body: MessageBody::Launch(Launch {
                seed: 7,
                environment,
                storage: Vec::new(),
                deep_link: None,
                cursors: Vec::new(),
            }),
        },
    )?;
    if !settle(&mut shell, &mut steps, "launch", &mut t)? {
        return Err("the launch must paint".into());
    }
    let (x, y) = {
        let engine = engine.borrow();
        let control = engine.find(&format!("{}/bump", fixtures::HOME)).ok_or("missing actual control")?;
        let rect = engine.bounds(control).ok_or("control is not actually laid out")?;
        ((rect.x + rect.width / 2.0) as f32, (rect.y + rect.height / 2.0) as f32)
    };
    for change in 0..10 {
        t += 100.0;
        let stage = format!("change-{change}");
        step(&mut shell, &mut steps, &stage, press(t, 2 * change as u64 + 1, PointerPhase::Down, x, y))?;
        step(&mut shell, &mut steps, &stage, press(t + 0.1, 2 * change as u64 + 2, PointerPhase::Up, x, y))?;
        settle(&mut shell, &mut steps, &stage, &mut t)?;
        written(&mut engine.borrow_mut(), change)?;
    }
    t += 16.0;
    let quiet = step(&mut shell, &mut steps, "quiet", Message { t, body: MessageBody::Tick })?;
    if !matches!(quiet, Output::Tick(ref out) if out.frame.is_none() && out.diagnostics.is_empty()) {
        return Err("a quiet tick must paint and report nothing".into());
    }
    Ok(object([
        ("design", Json::String(name.to_string())),
        ("n", Json::Number(n as f64)),
        ("archiveSha256", Json::String(archive_sha)),
        ("nativeStateAssertions", Json::Number(10.0)),
        ("steps", Json::Array(steps)),
    ]))
}

fn main() -> Result<()> {
    let out = std::env::args_os().nth(1).ok_or("usage: architecture_trace NEW_OUTPUT_DIRECTORY")?;
    let out = Path::new(&out);
    if out.exists() {
        return Err("output directory must be new; old evidence is immutable".into());
    }
    fs::create_dir_all(out)?;
    let designs: [(&str, Design, &[usize]); 3] = [
        ("list", fixtures::list, &[1_000, 10_000]),
        ("rich-list", fixtures::rich_list, &[1_000, 10_000]),
        ("derived", fixtures::derived, &[10_000, 100_000]),
    ];
    let mut cases = Vec::new();
    for (name, design, scales) in designs {
        for &n in scales {
            let case = run(name, design, n)?;
            fs::write(out.join(format!("{name}-{n}.json")), case.to_text())?;
            cases.push(case);
        }
    }
    let manifest = object([
        ("format", Json::Number(1.0)),
        ("wireVersion", Json::Number(f64::from(WIRE_VERSION))),
        ("seed", Json::Number(7.0)),
        ("viewport", Json::Array(vec![Json::Number(800.0), Json::Number(600.0)])),
        ("cases", Json::Array(cases)),
    ]);
    fs::write(out.join("trace.json"), manifest.to_text())?;
    Ok(())
}
