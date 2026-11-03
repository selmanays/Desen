//! Native test observation: the legacy Runtime subtotal remains intact.
//! NotObserved is a neutral BASE observer boundary, not an empty Engine future.
use super::*;
use crate::runtime::{OracleObservation, OracleValue};

#[derive(Debug, PartialEq)]
pub(crate) struct EngineObservation {
    pub runtime: Option<OracleObservation>,
    pub future: EngineFuture,
    pub pending_output: PendingOutputObservation,
}
#[derive(Debug, PartialEq)]
pub(crate) struct PendingOutputObservation {
    pub dropped_inputs: Vec<u64>,
    // Diagnostics are pure owned records. Time bits are carried separately
    // so only the observation copy is normalized, never the real queue.
    pub diagnostics: Vec<(crate::diag::Diagnostic, Option<u64>)>,
}
#[derive(Debug, PartialEq)]
pub(crate) enum EngineFuture {
    Owned { stream: StreamObservation, controls: OracleValue, children: Vec<ChildObservation> },
}
#[derive(Debug)]
pub(crate) struct StreamObservation {
    pub pending: Vec<super::stream::Queued>,
    pub last_time: Option<u64>,
}
#[derive(Debug, PartialEq)]
pub(crate) struct ChildObservation {
    pub owner_identity: Option<String>,
    // ThingId is a never-reused logical mount serial, not an arena index.
    pub owner_mount: u64,
    pub generation: u64,
    pub engine: Box<EngineObservation>,
}

impl Engine {
    pub(crate) fn oracle_observation(&self) -> EngineObservation {
        let aliases = crate::runtime::oracle::OracleAliases::default();
        self.oracle_observation_with_aliases(&aliases)
    }
    pub(crate) fn oracle_observation_with_aliases<'a>(
        &'a self,
        aliases: &crate::runtime::oracle::OracleAliases<'a>,
    ) -> EngineObservation {
        let input_values = self.input.oracle_values();
        let borrowed_values: Vec<_> = input_values.iter().map(|(_, _, v)| *v).collect();
        let borrowed_focus: Vec<_> = self.input.oracle_focus_operands();
        let (runtime, held_values, held_focus) =
            self.program.oracle_observation_with_input(aliases, &borrowed_values, &borrowed_focus);
        let mut thing = |id| self.oracle_thing(id);
        let controls = record([
            ("input-controls", self.input.oracle_controls(&mut thing)),
            (
                "input-held-values",
                sequence(input_values.iter().zip(held_values).map(|((kind, owner, _), v)| {
                    record([("kind", text(kind)), ("owner", thing(*owner)), ("value", v)])
                })),
            ),
            ("pending-focus-operands", sequence(held_focus)),
            ("window-class", uint(aliases.window_class(&self.input.window))),
            ("phase", tag(self.phase)),
            ("embedded-depth", uint(self.embedded_depth as u64)),
            ("environment", environment(&self.environment)),
            ("cursors", sequence(self.cursors.iter().map(tag))),
            (
                "source-contacts",
                sequence(self.source_contacts.iter().map(|(pointer, owner)| {
                    record([("pointer", uint(*pointer)), ("owner", source_owner(*owner, &mut thing))])
                })),
            ),
            ("source-drop", optional(self.source_drop, |owner| source_owner(owner, &mut thing))),
        ]);
        let children = self
            .embedded
            .semantic_views()
            .into_iter()
            .map(|view| ChildObservation {
                owner_identity: self.program.oracle_identity(view.owner.thing),
                owner_mount: view.owner.thing,
                generation: view.owner.generation,
                engine: Box::new(view.engine.oracle_observation_with_aliases(aliases)),
            })
            .collect();
        EngineObservation {
            runtime,
            future: EngineFuture::Owned { stream: self.stream.oracle_observation(), controls, children },
            pending_output: PendingOutputObservation {
                dropped_inputs: self.dropped.clone(),
                diagnostics: self
                    .diagnostics
                    .iter()
                    .map(|diagnostic| {
                        let mut copy = diagnostic.clone();
                        let time_bits = copy.time.take().map(f64::to_bits);
                        (copy, time_bits)
                    })
                    .collect(),
            },
        }
    }
    fn oracle_thing(&self, id: ThingId) -> OracleValue {
        record([
            ("logical-mount", uint(id)),
            ("identity", optional(self.program.oracle_identity(id), |s| text(&s))),
        ])
    }
}

pub(crate) use crate::runtime::oracle::{boolean, optional, real, record, sequence, text, uint};
pub(crate) fn tag(value: impl std::fmt::Debug) -> OracleValue {
    text(&format!("{value:?}"))
}
pub(crate) fn point(value: desen_frame::Point) -> OracleValue {
    record([("x-bits", uint(u64::from(value.x.to_bits()))), ("y-bits", uint(u64::from(value.y.to_bits())))])
}
pub(crate) fn modifiers(v: desen_frame::Modifiers) -> OracleValue {
    record([
        ("shift", boolean(v.shift)),
        ("alt", boolean(v.alt)),
        ("ctrl", boolean(v.ctrl)),
        ("cmd", boolean(v.cmd)),
    ])
}

fn source_owner(
    owner: crate::runtime::library_live::SourceOwner,
    thing: &mut impl FnMut(ThingId) -> OracleValue,
) -> OracleValue {
    record([("thing", thing(owner.thing)), ("generation", uint(owner.generation))])
}
fn viewport(v: &desen_frame::Viewport) -> OracleValue {
    record([
        ("width", real(v.width)),
        ("height", real(v.height)),
        (
            "safe-area",
            record([
                ("top", real(v.safe_area.top)),
                ("right", real(v.safe_area.right)),
                ("bottom", real(v.safe_area.bottom)),
                ("left", real(v.safe_area.left)),
            ]),
        ),
    ])
}
fn environment(v: &desen_frame::EnvironmentValues) -> OracleValue {
    record([
        ("viewport", viewport(&v.viewport)),
        ("density", real(v.density)),
        ("pointer", tag(v.pointer)),
        ("touch", boolean(v.touch)),
        ("hover", boolean(v.hover)),
        ("keyboard", boolean(v.keyboard)),
        ("modality", tag(v.modality)),
        ("os", tag(v.os)),
        ("shell", tag(v.shell)),
        ("color-scheme", tag(v.color_scheme)),
        ("locale", text(&v.locale)),
        ("direction", tag(v.direction)),
        ("time-zone", text(&v.time_zone)),
        ("reduced-motion", boolean(v.reduced_motion)),
        ("reduced-transparency", boolean(v.reduced_transparency)),
        ("contrast", tag(v.contrast)),
        ("text-scale", real(v.text_scale)),
        ("window-focused", boolean(v.window_focused)),
        ("fullscreen", boolean(v.fullscreen)),
        ("multi-click", optional(v.multi_click, real)),
        (
            "key-repeat",
            optional(v.key_repeat, |r| record([("delay", real(r.delay)), ("interval", real(r.interval))])),
        ),
        ("caret-blink", optional(v.caret_blink, real)),
        ("scroll-line", optional(v.scroll_line, real)),
        ("suspended", boolean(v.suspended)),
        ("clipboard-formats", optional(v.clipboard_formats.as_ref(), |v| sequence(v.iter().map(tag)))),
        (
            "permissions",
            record([
                ("camera", tag(v.permissions.camera)),
                ("microphone", tag(v.permissions.microphone)),
                ("notifications", tag(v.permissions.notifications)),
            ]),
        ),
    ])
}

impl PartialEq for StreamObservation {
    fn eq(&self, other: &Self) -> bool {
        self.last_time == other.last_time
            && self.pending.len() == other.pending.len()
            && self
                .pending
                .iter()
                .zip(&other.pending)
                .all(|(a, b)| a.input_ids == b.input_ids && protocol_equal(&a.message, &b.message))
    }
}
// Message is a pure public protocol tree, including numeric File grants and
// owned bytes. It contains NO native FileRef/SourceRef/HandleRef. Cloning it
// for observation cannot change a runtime capability's liveness or queue.
// Compare all float bits (including NaN payloads/-0) separately; zeroing only
// the ephemeral comparison copies is canonical encoding, never source data.
fn protocol_equal(a: &desen_frame::Message, b: &desen_frame::Message) -> bool {
    let (mut a, mut b) = (a.clone(), b.clone());
    let (mut af, mut bf) = (Vec::new(), Vec::new());
    normalize_message(&mut a, &mut af);
    normalize_message(&mut b, &mut bf);
    af == bf && a == b
}
fn n64(v: &mut f64, b: &mut Vec<u64>) {
    b.push(v.to_bits());
    *v = 0.0;
}
fn n32(v: &mut f32, b: &mut Vec<u64>) {
    b.push(u64::from(v.to_bits()));
    *v = 0.0;
}
fn np(v: &mut desen_frame::Point, b: &mut Vec<u64>) {
    n32(&mut v.x, b);
    n32(&mut v.y, b);
}
fn nv(v: &mut desen_frame::Viewport, b: &mut Vec<u64>) {
    n64(&mut v.width, b);
    n64(&mut v.height, b);
    for v in [&mut v.safe_area.top, &mut v.safe_area.right, &mut v.safe_area.bottom, &mut v.safe_area.left] {
        n64(v, b);
    }
}
fn ne(v: &mut desen_frame::EnvironmentValues, b: &mut Vec<u64>) {
    nv(&mut v.viewport, b);
    n64(&mut v.density, b);
    n64(&mut v.text_scale, b);
    if let Some(v) = &mut v.multi_click {
        n64(v, b);
    }
    if let Some(v) = &mut v.key_repeat {
        n64(&mut v.delay, b);
        n64(&mut v.interval, b);
    }
    if let Some(v) = &mut v.caret_blink {
        n64(v, b);
    }
    if let Some(v) = &mut v.scroll_line {
        n64(v, b);
    }
}
fn nu(v: &mut desen_frame::EnvironmentUpdate, b: &mut Vec<u64>) {
    if let Some(v) = &mut v.viewport {
        nv(v, b);
    }
    if let Some(v) = &mut v.density {
        n64(v, b);
    }
    if let Some(v) = &mut v.text_scale {
        n64(v, b);
    }
    if let Some(Some(v)) = &mut v.multi_click {
        n64(v, b);
    }
    if let Some(Some(v)) = &mut v.key_repeat {
        n64(&mut v.delay, b);
        n64(&mut v.interval, b);
    }
    if let Some(Some(v)) = &mut v.caret_blink {
        n64(v, b);
    }
    if let Some(Some(v)) = &mut v.scroll_line {
        n64(v, b);
    }
}
fn nr(v: &mut desen_frame::ReplyValue, b: &mut Vec<u64>) {
    use desen_frame::ReplyValue;
    match v {
        ReplyValue::Number(v) => n64(v, b),
        ReplyValue::List(v) => {
            for v in v {
                nr(v, b)
            }
        }
        ReplyValue::Record(v) => {
            for (_, v) in v {
                nr(v, b)
            }
        }
        ReplyValue::None | ReplyValue::Bool(_) | ReplyValue::Text(_) | ReplyValue::File(_) => {}
    }
}
fn normalize_message(v: &mut desen_frame::Message, b: &mut Vec<u64>) {
    use desen_frame::{DataPart, InputKind, MessageBody, ResponsePart};
    n64(&mut v.t, b);
    match &mut v.body {
        MessageBody::Load(_) | MessageBody::Tick => {}
        MessageBody::Launch(v) => ne(&mut v.environment, b),
        MessageBody::Environment(v) => nu(v, b),
        MessageBody::Input(v) => match &mut v.kind {
            InputKind::Pointer(v) => {
                np(&mut v.position, b);
                n32(&mut v.pressure, b)
            }
            InputKind::Wheel(v) => {
                np(&mut v.position, b);
                np(&mut v.delta, b)
            }
            InputKind::Gesture(v) => {
                np(&mut v.position, b);
                n32(&mut v.scale, b);
                n32(&mut v.angle, b)
            }
            InputKind::Swipe(v) => np(&mut v.position, b),
            InputKind::Drop(v) => np(&mut v.position, b),
            InputKind::Key(_)
            | InputKind::Text(_)
            | InputKind::Clipboard(_)
            | InputKind::SelectAll { .. }
            | InputKind::Assist(_)
            | InputKind::AssistCursor(_)
            | InputKind::Back
            | InputKind::DeepLink { .. }
            | InputKind::HistoryBack { .. } => {}
        },
        MessageBody::Response(v) => match &mut v.part {
            ResponsePart::Progress { value } => n64(value, b),
            ResponsePart::Head { .. }
            | ResponsePart::Chunk { .. }
            | ResponsePart::End
            | ResponsePart::Error { .. } => {}
        },
        MessageBody::Data(v) => match &mut v.part {
            DataPart::Update { value } | DataPart::End { value } => nr(value, b),
            DataPart::Error { .. } | DataPart::Cancelled => {}
        },
    }
}

pub(crate) fn point64(v: crate::layout::Point) -> OracleValue {
    record([("x", real(v.x)), ("y", real(v.y))])
}
pub(crate) fn rect64(v: crate::layout::Rect) -> OracleValue {
    record([("x", real(v.x)), ("y", real(v.y)), ("width", real(v.width)), ("height", real(v.height))])
}
pub(crate) fn frame_rect(v: desen_frame::Rect) -> OracleValue {
    record([
        ("x-bits", uint(u64::from(v.x.to_bits()))),
        ("y-bits", uint(u64::from(v.y.to_bits()))),
        ("width-bits", uint(u64::from(v.width.to_bits()))),
        ("height-bits", uint(u64::from(v.height.to_bits()))),
    ])
}
