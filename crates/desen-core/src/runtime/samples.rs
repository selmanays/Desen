//! Explicit sampled execution (04 §9), independent of transport bindings.
//! Every request evaluates its own options with the running clock/uid stream.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::evaluate;
use super::scope::{Cx, Scope};
use super::world::{G, Site};
use crate::binding::{ContractMember, MemberKind, PagePosition, PageReply};
use crate::eval::{EvalError, EvalResult, Locals};
use crate::types::Type;
use crate::value::{Record, Value};

/// Values already evaluated by the embedding/preview host. They apply to
/// native requests. Live changes reconfigure existing plans without
/// evaluating request-time expressions again. No URL or credential is read.
#[derive(Debug, Clone, Default)]
pub struct SampleOptions {
    pub data: Record,
    pub statuses: Record,
}

/// The actual sampled action invocation, retained until its first answer.
#[derive(Debug, Clone)]
pub struct SampleInvocation {
    pub member: Rc<str>,
    pub arguments: Record,
}
impl SampleInvocation {
    fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        crate::base::bytes::Count::Most.text(&self.member, seen) + self.arguments.heap_bytes(seen)
    }
}

#[derive(Debug, Clone)]
pub struct SourceRequest {
    pub request: Value,
    pub arguments: Record,
    pub activation: bool,
}
#[derive(Debug, Clone)]
pub enum SourceNotification {
    Invoked(SampleInvocation),
    Requested(SourceRequest),
}
impl SourceNotification {
    fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        match self {
            Self::Invoked(invocation) => invocation.heap_bytes(seen),
            Self::Requested(request) => request.request.heap_bytes(seen) + request.arguments.heap_bytes(seen),
        }
    }
}
#[derive(Debug)]
enum Undo {
    Job(u64, Option<Plan>),
    Notice,
    Options(SampleOptions),
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Data(Result<PageReply, Value>),
    Complete { status: &'static str, result: Value, error: Value },
    Chunk(Value),
    Streaming,
    Progress(f64),
}

#[derive(Debug, Clone)]
enum Mode {
    Once(Event),
    Stream { chunks: Value, index: usize, interval: f64, keep_open: bool },
    Held,
}

#[derive(Debug, Clone)]
struct Recipe {
    member: Rc<str>,
    result: Type,
    is_data: bool,
    is_stream: bool,
    progress: bool,
    missing: bool,
    evaluated: Record,
    position: PagePosition,
}
impl Recipe {
    fn mode(
        &self,
        options: &SampleOptions,
        types: &crate::compile::ProgramTypes,
        due: f64,
        delivered: usize,
    ) -> EvalResult<Mode> {
        let interval = duration(self.evaluated.get("interval"), 100.0)?;
        let forced = match options.statuses.get(&self.member) {
            Some(Value::Symbol(status)) => Some(&**status),
            _ => None,
        };
        let result = types.unfold(&self.result);
        let is_data = self.is_data;
        let held = matches!((is_data, forced), (true, Some("loading")) | (false, Some("pending")));
        let failure = evaluate::convert(
            self.evaluated.get("error").cloned().unwrap_or_else(|| error("unknown", "")),
            &Type::Named(crate::types::TypeName::engine("Error")),
            types,
        )?;
        let mode = if held {
            Mode::Held
        } else if forced == Some("error") {
            if is_data {
                Mode::Once(Event::Data(Err(failure)))
            } else {
                Mode::Once(Event::Complete { status: "error", result: Value::None, error: failure })
            }
        } else if !is_data && forced == Some("cancelled") {
            Mode::Once(Event::Complete { status: "cancelled", result: Value::None, error: Value::None })
        } else if is_data {
            let value_type = match &result {
                Type::List(_) | Type::Map(_) | Type::Optional(_) => result.clone(),
                other => Type::optional(other.clone()),
            };
            let (value, more, next) = if forced == Some("empty") {
                (empty(&result), false, None)
            } else if let Some(value) = options.data.get(&self.member) {
                (value.clone(), false, None)
            } else if let Some(Value::List(pages)) = self.evaluated.get("pages") {
                let index = match &self.position {
                    PagePosition::Start => 0,
                    PagePosition::Number(number) => usize::try_from(number.saturating_sub(1))
                        .map_err(|_| EvalError::new("R7301", "The sampled page index is out of range."))?,
                    _ => return Err(EvalError::new("R7011", "A sampled page has no numeric position.")),
                };
                let value = pages.get(index).cloned().unwrap_or_else(|| empty(&result));
                let more = index.saturating_add(1) < pages.len();
                (value, more, more.then_some(PagePosition::Number(index as u64 + 2)))
            } else {
                (self.evaluated.get("value").cloned().unwrap_or_else(|| empty(&result)), false, None)
            };
            let value = evaluate::convert(value, &value_type, types)?;
            Mode::Once(Event::Data(Ok(PageReply { value, more, next })))
        } else if self.missing {
            if result == Type::None {
                Mode::Once(Event::Complete { status: "success", result: Value::None, error: Value::None })
            } else {
                Mode::Once(Event::Complete {
                    status: "error",
                    result: Value::None,
                    error: error("unbound", "No sample"),
                })
            }
        } else if let Type::Stream(chunk_type) = &result {
            let chunks = self.evaluated.get("chunks").cloned().unwrap_or_else(|| Value::list(Vec::new()));
            let chunks = evaluate::convert(chunks, &Type::List(chunk_type.clone()), types)?;
            // The last deadline is checked before any job is inserted.
            if let Value::List(chunks) = &chunks
                && !(due + chunks.len().saturating_sub(delivered).saturating_sub(1) as f64 * interval)
                    .is_finite()
            {
                return Err(EvalError::new("R7004", "The sample stream deadline is not finite."));
            }
            Mode::Stream { chunks, index: delivered, interval, keep_open: forced == Some("streaming") }
        } else {
            let result = evaluate::convert(
                self.evaluated.get("result").cloned().unwrap_or(Value::None),
                &self.result,
                types,
            )?;
            Mode::Once(Event::Complete { status: "success", result, error: Value::None })
        };
        Ok(mode)
    }
    fn heap_bytes(recipe: &Rc<Self>, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        if !seen.insert(Rc::as_ptr(recipe) as usize) {
            return 0;
        }
        2 * size_of::<usize>()
            + size_of::<Self>()
            + crate::base::bytes::Count::Most.text(&recipe.member, seen)
            + recipe.result.heap_bytes(seen, crate::base::bytes::Count::Most)
            + recipe.evaluated.heap_bytes(seen)
            + match &recipe.position {
                PagePosition::Cursor(value) => value.heap_bytes(seen),
                _ => 0,
            }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Plan {
    mode: Mode,
    due: Option<f64>,
    began: f64,
    delay: f64,
    progress: bool,
    last_progress: Option<f64>,
    invocation: Option<SampleInvocation>,
    recipe: Rc<Recipe>,
    next_answer: f64,
    delivered: usize,
}

#[derive(Debug, Clone, Copy)]
struct Due {
    time: f64,
    request: u64,
}
impl PartialEq for Due {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Due {}
impl PartialOrd for Due {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Due {
    fn cmp(&self, other: &Self) -> Ordering {
        self.time.total_cmp(&other.time).then(self.request.cmp(&other.request))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Delivery {
    pub request: u64,
    pub time: f64,
    pub event: Event,
}

/// Schedule mutations during a language transaction are journalled. A
/// consumed timed delivery is an external fact, so it is taken before its
/// own Data task and cannot be replayed by a subscriber's rollback.
#[derive(Debug)]
pub(crate) struct Samples {
    pub options: SampleOptions,
    pub pending_options: Option<SampleOptions>,
    pub notices: Vec<SourceNotification>,
    jobs: BTreeMap<u64, Plan>,
    due: BTreeSet<Due>,
    frame_due: Option<BTreeSet<Due>>,
    frame_jobs: BTreeSet<u64>,
    undo: Vec<Undo>,
}

impl Plan {
    pub(crate) fn progresses(&self) -> bool {
        self.progress
    }
}

impl Samples {
    pub(crate) fn new(options: SampleOptions) -> Self {
        Self {
            options,
            pending_options: None,
            notices: Vec::new(),
            jobs: BTreeMap::new(),
            due: BTreeSet::new(),
            frame_due: None,
            frame_jobs: BTreeSet::new(),
            undo: Vec::new(),
        }
    }
    pub(crate) fn checkpoint(&self) -> usize {
        self.undo.len()
    }
    pub(crate) fn commit(&mut self) {
        self.undo.clear();
    }
    fn replace(&mut self, id: u64, plan: Option<Plan>) {
        if let Some(old) = self.jobs.remove(&id)
            && let Some(time) = old.due
        {
            let due = Due { time, request: id };
            self.due.remove(&due);
            if let Some(frame) = &mut self.frame_due {
                frame.remove(&due);
            }
        }
        if let Some(plan) = plan {
            if let Some(time) = plan.due {
                let due = Due { time, request: id };
                self.due.insert(due);
                if self.frame_jobs.contains(&id)
                    && let Some(frame) = &mut self.frame_due
                {
                    frame.insert(due);
                }
            }
            self.jobs.insert(id, plan);
        }
    }
    pub(crate) fn insert(&mut self, id: u64, plan: Plan) {
        self.undo.push(Undo::Job(id, self.jobs.get(&id).cloned()));
        self.replace(id, Some(plan));
    }
    pub(crate) fn cancel(&mut self, id: u64) -> bool {
        if !self.jobs.contains_key(&id) {
            return false;
        }
        self.undo.push(Undo::Job(id, self.jobs.get(&id).cloned()));
        self.replace(id, None);
        true
    }
    pub(crate) fn rollback(&mut self, at: usize) {
        while self.undo.len() > at {
            match self.undo.pop() {
                Some(Undo::Job(id, plan)) => self.replace(id, plan),
                Some(Undo::Notice) => {
                    self.notices.pop();
                }
                Some(Undo::Options(options)) => self.options = options,
                None => break,
            }
        }
    }
    pub(crate) fn reconfigure(
        &mut self,
        options: SampleOptions,
        types: &crate::compile::ProgramTypes,
        time: f64,
    ) -> EvalResult<()> {
        let mut replacements = Vec::new();
        for (request, plan) in &self.jobs {
            let member = &plan.recipe.member;
            if self.options.data.get(member) == options.data.get(member)
                && self.options.statuses.get(member) == options.statuses.get(member)
            {
                continue;
            }
            let mut changed = plan.clone();
            let due = plan.next_answer.max(time);
            changed.mode = plan.recipe.mode(&options, types, due, plan.delivered)?;
            changed.due = (!matches!(changed.mode, Mode::Held)).then_some(due);
            changed.next_answer = due;
            changed.progress = plan.recipe.progress
                && !plan.recipe.is_data
                && !plan.recipe.is_stream
                && changed.due.is_some();
            replacements.push((*request, changed));
        }
        // Validate all typed modes before changing any queue/configuration.
        self.undo.push(Undo::Options(std::mem::replace(&mut self.options, options)));
        for (request, plan) in replacements {
            self.insert(request, plan);
        }
        Ok(())
    }

    pub(crate) fn requested(&mut self, request: SourceRequest) {
        self.undo.push(Undo::Notice);
        self.notices.push(SourceNotification::Requested(request));
    }
    /// A real queue snapshot, like the engine's frame input list. Jobs
    /// created by its Data handlers enter the following frame; no invented
    /// per-frame delivery budget is required to terminate a zero-delay loop.
    pub(crate) fn begin_frame(&mut self) -> bool {
        if self.frame_due.is_some() {
            return false;
        }
        self.frame_jobs = self.jobs.keys().copied().collect();
        self.frame_due = Some(self.due.clone());
        true
    }
    pub(crate) fn end_frame(&mut self) {
        self.frame_due = None;
        self.frame_jobs.clear();
    }
    pub(crate) fn frame_due(&self) -> Option<f64> {
        self.frame_due.as_ref().unwrap_or(&self.due).first().map(|due| due.time)
    }
    pub(crate) fn next_due(&self) -> Option<f64> {
        self.due.first().map(|due| due.time)
    }
    pub(crate) fn progressing(&self) -> bool {
        self.jobs.values().any(|job| job.progress && job.due.is_some())
    }

    pub(crate) fn take(&mut self, time: f64, inclusive: bool) -> Option<Delivery> {
        let due = *self.frame_due.as_ref().unwrap_or(&self.due).first()?;
        if due.time > time || (!inclusive && due.time == time) {
            return None;
        }
        self.due.remove(&due);
        if let Some(frame) = &mut self.frame_due {
            frame.remove(&due);
        }
        let mut plan = self.jobs.remove(&due.request)?;
        // The answer precedes its subscriber transaction and survives rollback.
        if let Some(invocation) = plan.invocation.take() {
            self.notices.push(SourceNotification::Invoked(invocation));
        }
        let event = match std::mem::replace(&mut plan.mode, Mode::Held) {
            Mode::Once(event) => event,
            Mode::Stream { chunks: Value::List(chunks), mut index, interval, keep_open } => {
                if let Some(value) = chunks.get(index) {
                    let value = value.clone();
                    index += 1;
                    plan.delivered = index;
                    if index == chunks.len() {
                        // No option can replay an already consumed chunk.
                        // Retain the cursor/facts, release the exhausted data.
                        let recipe = Rc::make_mut(&mut plan.recipe);
                        recipe.evaluated = recipe
                            .evaluated
                            .iter()
                            .filter(|(name, _)| name.as_ref() != "chunks")
                            .map(|(name, value)| (name.clone(), value.clone()))
                            .collect();
                        plan.mode = if keep_open {
                            Mode::Once(Event::Streaming)
                        } else {
                            Mode::Once(Event::Complete {
                                status: "success",
                                result: Value::None,
                                error: Value::None,
                            })
                        };
                        plan.next_answer = due.time;
                        plan.due = Some(due.time);
                    } else {
                        plan.next_answer = due.time + interval;
                        plan.due = Some(due.time + interval);
                        plan.mode = Mode::Stream { chunks: Value::List(chunks), index, interval, keep_open };
                    }
                    self.replace(due.request, Some(plan));
                    return Some(Delivery {
                        request: due.request,
                        time: due.time,
                        event: Event::Chunk(value),
                    });
                }
                if keep_open {
                    Event::Streaming
                } else {
                    Event::Complete { status: "success", result: Value::None, error: Value::None }
                }
            }
            Mode::Held | Mode::Stream { .. } => return None,
        };
        if matches!(event, Event::Streaming) {
            plan.mode = Mode::Held;
            plan.due = None;
            plan.progress = false;
            self.replace(due.request, Some(plan));
        }
        Some(Delivery { request: due.request, time: due.time, event })
    }

    /// One real frame time, with one update for each declared-progress
    /// action whose ratio changed. It does not synthesize a timer interval.
    pub(crate) fn progress(&mut self, time: f64) -> Vec<Delivery> {
        self.jobs
            .iter_mut()
            .filter_map(|(request, job)| {
                if !job.progress || job.due.is_none() || time < job.began {
                    return None;
                }
                let ratio =
                    if job.delay == 0.0 { 1.0 } else { ((time - job.began) / job.delay).clamp(0.0, 1.0) };
                if job.last_progress == Some(ratio) {
                    return None;
                }
                job.last_progress = Some(ratio);
                Some(Delivery { request: *request, time, event: Event::Progress(ratio) })
            })
            .collect()
    }

    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        fn event(value: &Event, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
            match value {
                Event::Data(Ok(page)) => page.value.heap_bytes(seen),
                Event::Data(Err(error)) | Event::Chunk(error) => error.heap_bytes(seen),
                Event::Complete { result, error, .. } => result.heap_bytes(seen) + error.heap_bytes(seen),
                _ => 0,
            }
        }
        let retained = |plan: &Plan, seen: &mut crate::base::hash::WordSet<usize>| {
            Recipe::heap_bytes(&plan.recipe, seen)
                + plan.invocation.as_ref().map_or(0, |invocation| invocation.heap_bytes(seen))
                + match &plan.mode {
                    Mode::Once(value) => event(value, seen),
                    Mode::Stream { chunks, .. } => chunks.heap_bytes(seen),
                    Mode::Held => 0,
                }
        };
        let mut bytes =
            crate::base::bytes::Count::Most.map(self.jobs.len(), size_of::<u64>(), size_of::<Plan>())
                + crate::base::bytes::Count::Most.set(self.due.len(), size_of::<Due>())
                + self
                    .frame_due
                    .as_ref()
                    .map_or(0, |frame| crate::base::bytes::Count::Most.set(frame.len(), size_of::<Due>()))
                + crate::base::bytes::Count::Most.set(self.frame_jobs.len(), size_of::<u64>())
                + self.undo.capacity() * size_of::<Undo>()
                + self.options.data.heap_bytes(seen)
                + self.options.statuses.heap_bytes(seen)
                + self
                    .pending_options
                    .as_ref()
                    .map_or(0, |options| options.data.heap_bytes(seen) + options.statuses.heap_bytes(seen))
                + self.notices.capacity() * size_of::<SourceNotification>()
                + self.notices.iter().map(|notice| notice.heap_bytes(seen)).sum::<usize>();
        for job in self.jobs.values() {
            bytes += retained(job, seen);
        }
        for undo in &self.undo {
            match undo {
                Undo::Job(_, Some(job)) => bytes += retained(job, seen),
                Undo::Options(options) => {
                    bytes += options.data.heap_bytes(seen) + options.statuses.heap_bytes(seen)
                }
                _ => {}
            }
        }
        bytes
    }
}

fn empty(result: &Type) -> Value {
    match result {
        Type::List(_) => Value::list(Vec::new()),
        Type::Map(_) => Value::record(Record::new()),
        _ => Value::None,
    }
}
fn error(kind: &str, message: &str) -> Value {
    Value::record(
        [
            (Rc::from("kind"), Value::symbol(kind)),
            (Rc::from("message"), Value::text(message)),
            (Rc::from("code"), Value::None),
        ]
        .into_iter()
        .collect(),
    )
}
fn duration(value: Option<&Value>, default: f64) -> EvalResult<f64> {
    match value {
        None => Ok(default),
        Some(Value::Duration(value)) if value.is_finite() && *value >= 0.0 => Ok(*value),
        _ => Err(EvalError::new("R7301", "A sample duration must be finite and non-negative.")),
    }
}

pub(crate) fn prepare(
    cx: &mut Cx<'_>,
    g: &mut G,
    site: Site,
    member: &ContractMember,
    arguments: &Record,
    position: &PagePosition,
) -> EvalResult<Plan> {
    let samples =
        cx.w.requests
            .samples
            .as_ref()
            .ok_or_else(|| EvalError::new("R7011", "Sample execution is not enabled."))?;
    let options = samples.options.clone();
    let program = cx.w.program.clone();
    let sample = program.samples.get(&member.name);
    let mut given = Record::new();
    for parameter in &member.params {
        let value = arguments.get(&parameter.name).cloned().unwrap_or(Value::None);
        given.insert(parameter.name.clone(), evaluate::convert(value, &parameter.ty, &program.types)?);
    }
    let invocation = (member.kind != MemberKind::Data)
        .then(|| SampleInvocation { member: member.name.clone(), arguments: given.clone() });
    let arguments = Value::record(given);
    let mut locals = Locals::new();
    locals.bind(Rc::from("arguments"), arguments);
    let mut evaluated = Record::new();
    // Declaration order is retained; options run once per request, never
    // at package load or once globally for a member.
    for (name, value) in sample.into_iter().flatten() {
        let mut scope = Scope { cx: &mut *cx, g: &mut *g, site, event: None, tokens: Default::default() };
        evaluated.insert(name.clone(), evaluate::value(value, &mut locals, &mut scope)?);
    }
    let delay = duration(evaluated.get("delay"), 0.0)?;
    let began = cx.w.now();
    let due = began + delay;
    if !due.is_finite() {
        return Err(EvalError::new("R7004", "The sample deadline is not finite."));
    }
    let is_data = member.kind == MemberKind::Data;
    let stream = matches!(program.types.unfold(&member.result), Type::Stream(_));
    let recipe = Rc::new(Recipe {
        member: member.name.clone(),
        result: member.result.clone(),
        is_data,
        is_stream: stream,
        progress: member.progress,
        missing: sample.is_none(),
        evaluated,
        position: position.clone(),
    });
    let mode = recipe.mode(&options, &program.types, due, 0)?;
    let due = (!matches!(mode, Mode::Held)).then_some(due);
    Ok(Plan {
        mode,
        due,
        began,
        delay,
        progress: member.progress && !is_data && !stream && due.is_some(),
        last_progress: None,
        invocation,
        recipe,
        next_answer: began + delay,
        delivered: 0,
    })
}

/// One sampled event is one ordinary Data task, including each logical
/// stream chunk. Removal from the timed queue already happened.
pub(crate) fn begin_delivery(cx: &mut Cx<'_>, g: &mut G, delivery: Delivery) {
    super::task::begin(cx, g, super::world::TaskKind::Data, delivery.time);
    match delivery.event {
        Event::Data(result) => super::sources::sample_data(cx, g, delivery.request, result),
        event => super::requests::sample_event(cx, g, delivery.request, event),
    }
}

#[cfg(test)]
impl Samples {
    pub(super) fn oracle_snapshot<'a>(&'a self, o: &super::oracle::Observer<'a>) -> super::OracleValue {
        use super::oracle::*;
        fn options<'a>(s: &'a SampleOptions, o: &super::oracle::Observer<'a>) -> OracleValue {
            record([("data", o.record_value(&s.data)), ("statuses", o.record_value(&s.statuses))])
        }
        fn invocation<'a>(i: &'a SampleInvocation, o: &super::oracle::Observer<'a>) -> OracleValue {
            record([("member", text(&i.member)), ("arguments", o.record_value(&i.arguments))])
        }
        fn event<'a>(e: &'a Event, o: &super::oracle::Observer<'a>) -> OracleValue {
            match e {
                Event::Data(Ok(p)) => record([
                    ("kind", text("data-ok")),
                    ("value", o.value(&p.value)),
                    ("more", boolean(p.more)),
                    ("next", optional(p.next.as_ref(), |p| o.page_position(p))),
                ]),
                Event::Data(Err(v)) => record([("kind", text("data-error")), ("value", o.value(v))]),
                Event::Complete { status, result, error } => record([
                    ("kind", text("complete")),
                    ("status", text(status)),
                    ("result", o.value(result)),
                    ("error", o.value(error)),
                ]),
                Event::Chunk(v) => record([("kind", text("chunk")), ("value", o.value(v))]),
                Event::Streaming => text("streaming"),
                Event::Progress(p) => record([("kind", text("progress")), ("value", real(*p))]),
            }
        }
        fn plan<'a>(p: &'a Plan, o: &super::oracle::Observer<'a>) -> OracleValue {
            let mode = match &p.mode {
                Mode::Once(e) => record([("kind", text("once")), ("event", event(e, o))]),
                Mode::Stream { chunks, index, interval, keep_open } => record([
                    ("kind", text("stream")),
                    ("chunks", o.value(chunks)),
                    ("index", uint(*index as u64)),
                    ("interval", real(*interval)),
                    ("keep_open", boolean(*keep_open)),
                ]),
                Mode::Held => text("held"),
            };
            let r = &p.recipe;
            record([
                ("mode", mode),
                ("due", optional(p.due, real)),
                ("began", real(p.began)),
                ("delay", real(p.delay)),
                ("progress", boolean(p.progress)),
                ("last_progress", optional(p.last_progress, real)),
                ("invocation", optional(p.invocation.as_ref(), |i| invocation(i, o))),
                (
                    "recipe",
                    record([
                        ("member", text(&r.member)),
                        ("result", text(&r.result.to_string())),
                        ("is_data", boolean(r.is_data)),
                        ("is_stream", boolean(r.is_stream)),
                        ("progress", boolean(r.progress)),
                        ("missing", boolean(r.missing)),
                        ("evaluated", o.record_value(&r.evaluated)),
                        ("position", o.page_position(&r.position)),
                    ]),
                ),
                ("next_answer", real(p.next_answer)),
                ("delivered", uint(p.delivered as u64)),
            ])
        }
        let due = |set: &BTreeSet<Due>| {
            sequence(set.iter().map(|d| record([("time", real(d.time)), ("request", uint(d.request))])))
        };
        record([
            ("options", options(&self.options, o)),
            ("pending_options", optional(self.pending_options.as_ref(), |s| options(s, o))),
            (
                "notices",
                sequence(self.notices.iter().map(|n| match n {
                    SourceNotification::Invoked(i) => {
                        record([("kind", text("invoked")), ("invocation", invocation(i, o))])
                    }
                    SourceNotification::Requested(r) => record([
                        ("kind", text("requested")),
                        ("request", o.value(&r.request)),
                        ("arguments", o.record_value(&r.arguments)),
                        ("activation", boolean(r.activation)),
                    ]),
                })),
            ),
            (
                "jobs",
                sequence(self.jobs.iter().map(|(&id, p)| record([("id", uint(id)), ("plan", plan(p, o))]))),
            ),
            ("due", due(&self.due)),
            ("frame_due", optional(self.frame_due.as_ref(), due)),
            ("frame_jobs", sequence(self.frame_jobs.iter().map(|&id| uint(id)))),
            (
                "undo",
                sequence(self.undo.iter().map(|u| match u {
                    Undo::Job(id, p) => record([
                        ("kind", text("job")),
                        ("id", uint(*id)),
                        ("plan", optional(p.as_ref(), |p| plan(p, o))),
                    ]),
                    Undo::Notice => text("notice"),
                    Undo::Options(s) => record([("kind", text("options")), ("value", options(s, o))]),
                })),
            ),
        ])
    }
}
