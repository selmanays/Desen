//! A test harness for the page glue, not an engine: a core that echoes every
//! message as an info diagnostic and draws a few rectangles, with a
//! rectangle-only raster. It lets `web/` be exercised in a browser before
//! `desen_core::Engine` exists.
//!
//! cargo build -p desen-shell-web --example echo --target wasm32-unknown-unknown --release
//! then open web/index.html?wasm=echo.wasm&package=index.html (any file
//! works as the "archive").

#![forbid(unsafe_code)]

use desen_frame::*;
use desen_shell_web::shell::{Core, Raster, Reply, Shell};

const COUNTER_KEY: [u8; 32] = [0x42; 32];
const TEXT_BOX: Rect = Rect { x: 20.0, y: 20.0, width: 300.0, height: 40.0 };

#[derive(Default)]
struct Echo {
    viewport: (f64, f64),
    density: f64,
    pointer: Option<Point>,
    clicks: u32,
    text: Option<String>,
    cursor: Option<Cursor>,
    diagnostics: Vec<RuntimeDiagnostic>,
    requests: Vec<Request>,
    inputs: Vec<InputResult>,
    dirty: bool,
}

fn inside(p: Point, r: Rect) -> bool {
    p.x >= r.x && p.y >= r.y && p.x < r.x + r.width && p.y < r.y + r.height
}

impl Echo {
    fn note(&mut self, message: String) {
        self.diagnostics.push(RuntimeDiagnostic {
            code: "echo".into(),
            severity: Severity::Info,
            message,
            subject: None,
        });
    }

    fn session(&self, phase: TextInputPhase) -> Request {
        let value = self.text.clone().unwrap_or_default();
        let end = value.chars().count() as u32;
        let caret_x = TEXT_BOX.x + 8.0 + end as f32 * 8.0;
        Request::TextInput(TextInputSession {
            phase,
            caret: Rect::new(caret_x, TEXT_BOX.y + 8.0, 1.0, 24.0),
            value,
            selection: TextRange { start: end, end },
            preedit: None,
            input_type: TextInputType::Line,
            keyboard_type: "default".into(),
            autocomplete: None,
            secure: false,
            readonly: false,
            editable: true,
            reset: false,
        })
    }

    fn edit(&mut self, event: &TextEvent) {
        let Some(text) = self.text.as_mut() else { return };
        match event {
            TextEvent::Insert { text: t }
            | TextEvent::ComposeEnd { text: t }
            | TextEvent::Replace { text: t, .. } => text.push_str(t),
            TextEvent::Delete { .. } => {
                text.pop();
            }
            _ => return,
        }
        let update = self.session(TextInputPhase::Update);
        self.requests.push(update);
    }

    fn input(&mut self, input: Input) {
        let mut consumed = true;
        match &input.kind {
            InputKind::Pointer(p) => {
                self.pointer = Some(p.position);
                let cursor = if inside(p.position, TEXT_BOX) { Cursor::IBeam } else { Cursor::Crosshair };
                if self.cursor != Some(cursor) {
                    self.cursor = Some(cursor);
                    self.requests.push(Request::Cursor { kind: cursor, image: None });
                }
                if p.kind == PointerPhase::Down {
                    self.clicks += 1;
                    self.requests.push(Request::StorageWrite {
                        key: COUNTER_KEY,
                        value: self.clicks.to_le_bytes().to_vec(),
                    });
                    if inside(p.position, TEXT_BOX) {
                        if self.text.is_none() {
                            self.text = Some(String::new());
                            let open = self.session(TextInputPhase::Open);
                            self.requests.push(open);
                        }
                    } else if self.text.take().is_some() {
                        let close = self.session(TextInputPhase::Close);
                        self.requests.push(close);
                    }
                }
            }
            InputKind::Wheel(w) => consumed = !(w.modifiers.ctrl || w.modifiers.cmd),
            InputKind::Key(k) => {
                consumed = !(k.modifiers.ctrl || k.modifiers.cmd);
                if k.kind == KeyPhase::Down {
                    if let Some(t) = &k.text {
                        self.edit(&TextEvent::Insert { text: t.clone() });
                    } else if k.key == "Backspace" {
                        self.edit(&TextEvent::Delete {
                            direction: DeleteDirection::Backward,
                            unit: DeleteUnit::Grapheme,
                        });
                    }
                }
            }
            InputKind::Clipboard(c) if c.command == ClipboardCommand::Copy => {
                let text = self.text.clone().unwrap_or_default();
                self.requests.push(Request::ClipboardWrite { text });
            }
            InputKind::Clipboard(c) => {
                if let Some(t) = &c.text {
                    self.edit(&TextEvent::Insert { text: t.clone() });
                }
            }
            InputKind::Text(event) => self.edit(event),
            _ => {}
        }
        self.inputs.push(InputResult { id: input.id, consumed });
        self.note(format!("{:?}", input.kind));
        self.dirty = true;
    }

    fn frame(&self) -> Frame {
        let d = self.density as f32;
        let size = Size {
            width: (self.viewport.0 * self.density).round() as u32,
            height: (self.viewport.1 * self.density).round() as u32,
        };
        let rect = |id: u64, r: Rect, color: Rgba8| Part {
            id,
            kind: PartKind::Rect(RectPart {
                bounds: Rect::new(r.x * d, r.y * d, r.width * d, r.height * d),
                radii: NO_RADII,
                fill: Some(Paint::Solid(color)),
                borders: Borders::none(),
                shadows: Vec::new(),
            }),
        };
        let mut root = Layer::plain(1);
        root.parts.push(rect(
            1,
            Rect::new(0.0, 0.0, size.width as f32 / d, size.height as f32 / d),
            Rgba8::new(240, 240, 245, 255),
        ));
        let box_color =
            if self.text.is_some() { Rgba8::new(255, 255, 255, 255) } else { Rgba8::new(220, 220, 230, 255) };
        root.parts.push(rect(2, TEXT_BOX, box_color));
        if let Some(text) = &self.text {
            let width = text.chars().count() as f32 * 8.0;
            root.parts.push(rect(
                3,
                Rect::new(TEXT_BOX.x + 8.0, TEXT_BOX.y + 14.0, width, 12.0),
                Rgba8::new(40, 40, 40, 255),
            ));
        }
        root.parts.push(rect(
            4,
            Rect::new(20.0, 70.0, self.clicks as f32 * 10.0, 10.0),
            Rgba8::new(52, 199, 89, 255),
        ));
        if let Some(p) = self.pointer {
            root.parts.push(rect(
                5,
                Rect::new(p.x - 5.0, p.y - 5.0, 10.0, 10.0),
                Rgba8::new(0, 122, 255, 160),
            ));
        }
        let full = Rect::new(0.0, 0.0, size.width as f32, size.height as f32);
        Frame { size, root, resources: Resources::default(), damage: vec![full] }
    }
}

impl Core for Echo {
    fn send(&mut self, message: Message) -> Reply {
        match message.body {
            MessageBody::Load(load) => {
                self.note(format!("load: {} bytes", load.archive.len()));
                Reply::Load(LoadResult { hash: [0; 32], ok: true, reason: None, diagnostics: Vec::new() })
            }
            MessageBody::Launch(launch) => {
                let env = &launch.environment;
                self.viewport = (env.viewport.width, env.viewport.height);
                self.density = env.density;
                self.clicks = launch
                    .storage
                    .iter()
                    .find(|(key, _)| *key == COUNTER_KEY)
                    .and_then(|(_, value)| value.get(..4)?.try_into().ok())
                    .map_or(0, u32::from_le_bytes);
                self.note(format!(
                    "launch: seed {:#x}, {:?}, cursors {:?}",
                    launch.seed, env, launch.cursors
                ));
                self.dirty = true;
                Reply::None
            }
            MessageBody::Input(input) => {
                self.input(input);
                Reply::None
            }
            MessageBody::Environment(update) => {
                if let Some(v) = update.viewport {
                    self.viewport = (v.width, v.height);
                }
                if let Some(d) = update.density {
                    self.density = d;
                }
                self.note(format!("environment: {update:?}"));
                self.dirty = true;
                Reply::None
            }
            MessageBody::Response(_) | MessageBody::Data(_) => Reply::None,
            MessageBody::Tick => {
                let frame = std::mem::take(&mut self.dirty).then(|| self.frame());
                Reply::Tick(Box::new(TickOutput {
                    frame,
                    semantics: None,
                    requests: std::mem::take(&mut self.requests),
                    inputs: std::mem::take(&mut self.inputs),
                    schedule: Schedule::default(),
                    diagnostics: std::mem::take(&mut self.diagnostics),
                }))
            }
        }
    }
}

/// Fills solid rect parts of the root layer, clipped to the damage.
struct RectRaster;

impl Raster for RectRaster {
    fn render(&mut self, frame: &Frame, pixels: &mut [u8]) {
        let w = frame.size.width as usize;
        for part in &frame.root.parts {
            let PartKind::Rect(RectPart { bounds, fill: Some(Paint::Solid(c)), .. }) = &part.kind else {
                continue;
            };
            let a = u16::from(c.a);
            let pre = |v: u8| ((u16::from(v) * a + 127) / 255) as u8;
            let color = [pre(c.r), pre(c.g), pre(c.b), c.a];
            let x0 = bounds.x.max(0.0) as usize;
            let y0 = bounds.y.max(0.0) as usize;
            let x1 = ((bounds.x + bounds.width).max(0.0) as usize).min(w);
            let y1 = ((bounds.y + bounds.height).max(0.0) as usize).min(frame.size.height as usize);
            for y in y0..y1 {
                for x in x0..x1 {
                    let Some(px) = pixels.get_mut((y * w + x) * 4..(y * w + x) * 4 + 4) else { continue };
                    let inv = 255 - u16::from(color[3]);
                    for i in 0..4 {
                        px[i] = (u16::from(color[i]) + (u16::from(px[i]) * inv + 127) / 255).min(255) as u8;
                    }
                }
            }
        }
    }
}

desen_shell_web::export_create!(Shell::new(
    Box::new(Echo::default()),
    Box::new(RectRaster),
    Box::new(RectRaster)
));
