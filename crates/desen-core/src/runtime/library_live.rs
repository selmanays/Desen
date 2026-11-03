//! Mounted source owners drive actual isolated native engines.
//! Kept frames are native outputs for the engine compositor; this module
//! neither manufactures a host layer nor reuses a mutable child world.

use super::library_instance::{Prepared, SourceEngine};
use super::library_sources::EmbeddedSources;
use crate::diag::Diagnostic;
use crate::engine::scene::ThingId;
use crate::value::{Record, Value};
use desen_frame::{EnvironmentValues, Insets, Launch, Message, MessageBody, Schedule, Viewport};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

type PreparedCache = BTreeMap<(String, String), Result<Rc<Prepared>, Vec<Diagnostic>>>;

#[derive(Clone)]
pub struct SourceSite {
    pub thing: ThingId,
    pub identity: Rc<str>,
    /// Scope of the winning source layer, not the host instance's file.
    pub scope: String,
    pub values: Record,
    /// Present only after this owner's actual content box has settled.
    pub viewport: Option<(f64, f64)>,
}

/// One actual source-engine generation under a never-reused host mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceOwner {
    pub thing: ThingId,
    pub generation: u64,
}

pub(crate) enum Notification {
    Diagnostics(Value),
    Invoked(super::SampleInvocation),
    Requested(super::SourceRequest),
}
pub(crate) struct Pending {
    pub thing: ThingId,
    pub value: Notification,
}

pub(crate) struct SemanticView<'a> {
    pub owner: SourceOwner,
    pub engine: &'a crate::engine::Engine,
}

struct Instance {
    generation: u64,
    values: Record,
    scope: String,
    engine: Option<SourceEngine>,
    environment: Option<EnvironmentValues>,
    frame: Option<crate::paint::FrameSnapshot>,
    last_diagnostics: Value,
    failed_transition: bool,
    waiting_options: bool,
}

#[derive(Default)]
pub(crate) struct Instances {
    window: crate::engine::window_focus::Context,
    frame_ids: Option<crate::paint::FrameIds>,
    frame_contexts: BTreeMap<ThingId, crate::paint::FrameContext>,
    changed_frames: Vec<ThingId>,
    semantic_diffs: Vec<(SourceOwner, desen_frame::SemanticsDiff)>,
    input_sites: BTreeSet<ThingId>,
    prepared: PreparedCache,
    live: BTreeMap<ThingId, Instance>,
    pending: Vec<Pending>,
    next_generation: u64,
    outgoing: Vec<(SourceOwner, desen_frame::Request)>,
    retired: Vec<SourceOwner>,
    revoked: Vec<SourceOwner>,
}

fn diagnostics(site: &SourceSite, mut found: Vec<Diagnostic>) -> Value {
    for diagnostic in &mut found {
        diagnostic.identity =
            diagnostic.identity.take().map(|identity| format!("{}/+{identity}", site.identity));
        for related in &mut diagnostic.related {
            related.identity =
                related.identity.take().map(|identity| format!("{}/+{identity}", site.identity));
        }
    }
    crate::check::diagnostics_value(&found)
}

fn unsupported(message: &str) -> Vec<Diagnostic> {
    vec![Diagnostic::new("R7403", message)]
}
fn value<'a>(values: &'a Record, key: &str) -> Option<&'a Value> {
    values.get(key).filter(|value| !value.is_none())
}
fn record(values: &Record, key: &str) -> Record {
    match value(values, key) {
        Some(Value::Record(record)) => (**record).clone(),
        _ => Record::new(),
    }
}
fn entry(values: &Record) -> Option<&str> {
    match value(values, "entry") {
        Some(Value::Text(entry)) => Some(entry),
        _ => None,
    }
}
#[cfg(test)]
thread_local! {
    static SOURCE_OPTIONS_VALIDATION_WORK: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// Actual options entries and recursive world-boundary visits on this thread.
#[cfg(test)]
pub fn take_source_options_validation_work() -> (usize, usize) {
    SOURCE_OPTIONS_VALIDATION_WORK.with(|work| work.replace((0, 0)))
}

pub(super) fn crosses_world(value: &Value) -> bool {
    #[cfg(test)]
    SOURCE_OPTIONS_VALIDATION_WORK.with(|work| {
        let (options, visits) = work.get();
        work.set((options, visits + 1));
    });
    match value {
        Value::Thing(_) | Value::Handle(_) | Value::Source(_) => true,
        Value::List(values) => values.iter().any(crosses_world),
        Value::Record(values) => values.iter().any(|(_, value)| crosses_world(value)),
        Value::Expr(node) => {
            let mut found = false;
            crate::syntax::normal::for_each_child(node, &mut |value| found |= crosses_world(value));
            found
        }
        _ => false,
    }
}
fn options(values: &Record, previous: Option<&Record>) -> Result<(), Vec<Diagnostic>> {
    #[cfg(test)]
    SOURCE_OPTIONS_VALIDATION_WORK.with(|work| {
        let (options, visits) = work.get();
        work.set((options + 1, visits));
    });
    for field in ["parameters", "data", "statuses", "modes", "environment"] {
        if value(values, field).is_some_and(|candidate| {
            // Only accepted values can stand in for this validation. Rejected
            // runtime references are never retained by an Instance below.
            let unchanged = previous.and_then(|values| value(values, field)) == Some(candidate);
            !unchanged && crosses_world(candidate)
        }) {
            return Err(vec![Diagnostic::new(
                "R7006",
                format!("Embedded {field} cannot contain host runtime references."),
            )]);
        }
    }
    Ok(())
}

fn system_allowed(values: &Record) -> bool {
    matches!(value(values, "system"), Some(Value::Symbol(policy)) if &**policy == "allow")
}

impl Instances {
    pub(crate) fn begin_frame(&mut self, time: f64) {
        for instance in self.live.values_mut() {
            if let Some(engine) = instance.engine.as_mut() {
                engine.begin_frame(time);
            }
        }
    }

    pub(crate) fn end_frame(&mut self) {
        for instance in self.live.values_mut() {
            if let Some(engine) = instance.engine.as_mut() {
                engine.end_frame();
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn oracle_materialize_declarations(&mut self) {
        for instance in self.live.values_mut() {
            if let Some(engine) = instance.engine.as_mut() {
                engine.engine_mut().oracle_materialize_declarations();
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn oracle_evict_caches(&mut self) {
        for instance in self.live.values_mut() {
            if let Some(engine) = instance.engine.as_mut() {
                engine.engine_mut().oracle_evict_caches();
            }
        }
    }

    pub(crate) fn semantic_views(&self) -> Vec<SemanticView<'_>> {
        self.live
            .iter()
            .filter_map(|(thing, instance)| {
                instance.engine.as_ref().map(|engine| SemanticView {
                    owner: SourceOwner { thing: *thing, generation: instance.generation },
                    engine: engine.engine(),
                })
            })
            .collect()
    }
    pub(crate) fn take_semantics(&mut self) -> Vec<(SourceOwner, desen_frame::SemanticsDiff)> {
        std::mem::take(&mut self.semantic_diffs)
    }
    #[cfg(test)]
    pub(crate) fn native_source_semantics_heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        self.semantic_diffs.capacity() * std::mem::size_of::<(SourceOwner, desen_frame::SemanticsDiff)>()
            + self
                .semantic_diffs
                .iter()
                .map(|(_, diff)| crate::engine::embedded_semantics::diff_heap_bytes(diff))
                .sum::<usize>()
            + self
                .live
                .values()
                .filter_map(|instance| instance.engine.as_ref())
                .map(|engine| engine.engine().native_source_semantics_heap_bytes(count))
                .sum::<usize>()
    }

    pub(crate) fn set_frame_context(&mut self, thing: ThingId, context: crate::paint::FrameContext) {
        self.frame_contexts.insert(thing, context);
    }
    pub(crate) fn take_changed_frames(&mut self) -> Vec<ThingId> {
        std::mem::take(&mut self.changed_frames)
    }

    pub(crate) fn set_frame_ids(&mut self, ids: crate::paint::FrameIds) {
        self.frame_ids = Some(ids);
    }
    pub(crate) fn input_engine(&self, owner: SourceOwner) -> Option<&crate::engine::Engine> {
        self.live
            .get(&owner.thing)
            .filter(|instance| instance.generation == owner.generation && !instance.failed_transition)
            .and_then(|instance| instance.engine.as_ref())
            .map(SourceEngine::engine)
    }

    pub(crate) fn source_rect(
        &self,
        owner: SourceOwner,
        rest: &[SourceOwner],
        rect: desen_frame::Rect,
    ) -> Option<desen_frame::Rect> {
        let instance = self
            .live
            .get(&owner.thing)
            .filter(|instance| instance.generation == owner.generation && !instance.failed_transition)?;
        instance.engine.as_ref()?.engine().source_rect(rest, rect)
    }

    pub(crate) fn receives_target(&self, owner: SourceOwner, rest: &[SourceOwner], target: ThingId) -> bool {
        self.live
            .get(&owner.thing)
            .filter(|instance| instance.generation == owner.generation && !instance.failed_transition)
            .and_then(|instance| instance.engine.as_ref())
            .is_some_and(|engine| engine.engine().source_receives_target(rest, target))
    }
    pub(crate) fn escape_active(&self, owner: SourceOwner) -> bool {
        self.live
            .get(&owner.thing)
            .filter(|instance| instance.generation == owner.generation && !instance.failed_transition)
            .and_then(|instance| instance.engine.as_ref())
            .is_some_and(|engine| engine.engine().source_escape_active())
    }

    pub(crate) fn set_window_context(
        &mut self,
        window: crate::engine::window_focus::Context,
        eligible: impl Iterator<Item = ThingId>,
    ) {
        self.window = window;
        self.input_sites = eligible.collect();
    }
    pub(crate) fn project_assistive_path(
        &mut self,
        owner: SourceOwner,
        rest: &[SourceOwner],
        time: f64,
        out: &mut desen_frame::TickOutput,
    ) {
        let Some(instance) = self.live.get_mut(&owner.thing).filter(|i| i.generation == owner.generation)
        else {
            return;
        };
        let Some(engine) = instance.engine.as_mut() else {
            return;
        };
        let mut child = desen_frame::TickOutput::default();
        engine.engine_mut().project_assistive_path(rest, time, &mut child);
        self.outgoing.extend(child.requests.into_iter().map(|request| (owner, request)));
        out.schedule.vsync |= child.schedule.vsync;
    }

    pub(crate) fn project_window_path(
        &mut self,
        owner: SourceOwner,
        rest: &[SourceOwner],
        cause: crate::engine::window_focus::Cause,
        out: &mut desen_frame::TickOutput,
    ) {
        let Some(instance) =
            self.live.get_mut(&owner.thing).filter(|instance| instance.generation == owner.generation)
        else {
            return;
        };
        let Some(engine) = instance.engine.as_mut() else { return };
        let mut child = desen_frame::TickOutput::default();
        engine.engine_mut().project_window_path(rest, cause, &mut child);
        self.outgoing.extend(child.requests.into_iter().map(|request| (owner, request)));
        out.schedule.vsync |= child.schedule.vsync;
    }
    pub(crate) fn commit_window_path(
        &mut self,
        owner: SourceOwner,
        rest: &[SourceOwner],
        time: f64,
        out: &mut desen_frame::TickOutput,
    ) {
        let Some(instance) =
            self.live.get_mut(&owner.thing).filter(|instance| instance.generation == owner.generation)
        else {
            return;
        };
        let Some(engine) = instance.engine.as_mut() else { return };
        let mut child = desen_frame::TickOutput::default();
        engine.engine_mut().commit_window_path(rest, time, &mut child);
        self.outgoing.extend(child.requests.into_iter().map(|request| (owner, request)));
        out.schedule.vsync |= child.schedule.vsync;
    }

    /// The actual mounted generation, for allocator/capacity ownership tests.
    #[cfg(test)]
    pub(crate) fn input_engine_mut(&mut self, owner: SourceOwner) -> Option<&mut crate::engine::Engine> {
        self.live
            .get_mut(&owner.thing)
            .filter(|instance| instance.generation == owner.generation)
            .and_then(|instance| instance.engine.as_mut())
            .map(SourceEngine::engine_mut)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
    pub(crate) fn environment(&mut self, host: &EnvironmentValues, time: f64) {
        for instance in self.live.values_mut() {
            let (Some(engine), Some(previous)) = (instance.engine.as_mut(), instance.environment.as_ref())
            else {
                continue;
            };
            let mut environment = host.clone();
            // Until the next host layout, the source still uses its actual
            // previously settled viewport and accepted local overrides.
            environment.viewport = previous.viewport;
            if let Some(given) = value(&instance.values, "environment") {
                crate::engine::apply_update(&mut environment, &super::globals::environment_update(given));
            }
            if !system_allowed(&instance.values) {
                environment.clipboard_formats = Some(Vec::new());
            }
            if &environment != previous {
                engine.send(Message {
                    t: time,
                    body: MessageBody::Environment(super::globals::full_environment_update(&environment)),
                });
                instance.environment = Some(environment);
            }
        }
    }
    pub(crate) fn owner(&self, thing: ThingId) -> Option<SourceOwner> {
        self.live
            .get(&thing)
            .filter(|instance| instance.engine.is_some() && !instance.failed_transition)
            .map(|instance| SourceOwner { thing, generation: instance.generation })
    }
    pub(crate) fn has_owner(&self, owner: SourceOwner) -> bool {
        self.owner(owner.thing) == Some(owner)
    }
    pub(crate) fn pointer_active(&self, owner: SourceOwner, pointer: u64) -> bool {
        self.live
            .get(&owner.thing)
            .filter(|instance| instance.generation == owner.generation)
            .and_then(|instance| instance.engine.as_ref())
            .is_some_and(|engine| engine.pointer_active(pointer))
    }
    pub(crate) fn input(
        &mut self,
        owner: SourceOwner,
        input: desen_frame::Input,
        time: f64,
        boundary: &mut dyn crate::engine::input_boundary::InputBoundary,
    ) -> Option<desen_frame::TickOutput> {
        let instance =
            self.live.get_mut(&owner.thing).filter(|instance| instance.generation == owner.generation)?;
        let engine = instance.engine.as_mut()?;
        let mut out = engine.input(input, time, boundary);
        self.outgoing.extend(std::mem::take(&mut out.requests).into_iter().map(|request| (owner, request)));
        Some(out)
    }

    pub(crate) fn take_requests(&mut self) -> Vec<(SourceOwner, desen_frame::Request)> {
        std::mem::take(&mut self.outgoing)
    }
    pub(crate) fn take_retired(&mut self) -> Vec<SourceOwner> {
        std::mem::take(&mut self.retired)
    }
    pub(crate) fn take_revoked(&mut self) -> Vec<SourceOwner> {
        std::mem::take(&mut self.revoked)
    }
    pub(crate) fn send_data(
        &mut self,
        route: super::forwarded_system::ForwardRoute,
        part: desen_frame::DataPart,
        time: f64,
    ) -> bool {
        let Some(instance) = self
            .live
            .get_mut(&route.owner.thing)
            .filter(|instance| instance.generation == route.owner.generation)
        else {
            return false;
        };
        let Some(engine) = instance.engine.as_mut() else { return false };
        engine.send(Message {
            t: time,
            body: MessageBody::Data(desen_frame::DataReply { request: route.request, part }),
        });
        true
    }

    pub(crate) fn take_pending(&mut self) -> Vec<Pending> {
        std::mem::take(&mut self.pending)
    }

    /// The actual child frame, without inventing a host coordinate/resource
    /// namespace. The compositor consumes this native boundary separately.
    pub(crate) fn frame_things(&self) -> impl Iterator<Item = ThingId> + '_ {
        self.live.keys().copied()
    }
    pub(crate) fn frames(&self) -> impl Iterator<Item = (ThingId, &crate::paint::FrameSnapshot)> {
        self.live.iter().filter_map(|(thing, instance)| instance.frame.as_ref().map(|frame| (*thing, frame)))
    }

    /// Rebuild only native payloads after an ancestor's physical context changed.
    /// Existing source worlds, clocks, tasks and transports are not advanced again.
    pub(crate) fn recontextualize(
        &mut self,
        context: crate::paint::FrameContext,
    ) -> Vec<(ThingId, crate::paint::CaptureError)> {
        let mut errors = Vec::new();
        for (thing, instance) in &mut self.live {
            let Some(local) = self.frame_contexts.get(thing) else { continue };
            let Some(engine) = &mut instance.engine else { continue };
            match engine.engine_mut().recontextualize_frame(context.then(*local)) {
                Ok(Some(frame)) => {
                    instance.frame = Some(frame);
                }
                Ok(None) => {}
                Err(error) => errors.push((*thing, error)),
            }
        }
        errors
    }

    fn prepare(
        cache: &mut PreparedCache,
        site: &SourceSite,
        sources: &EmbeddedSources,
    ) -> Result<Rc<Prepared>, Vec<Diagnostic>> {
        match value(&site.values, "source") {
            Some(Value::Text(pin)) => cache
                .entry((site.scope.clone(), pin.to_string()))
                .or_insert_with(|| {
                    sources
                        .get(&(site.scope.clone(), pin.to_string()))
                        .ok_or_else(|| {
                            vec![Diagnostic::new(
                                "R7402",
                                "The embedded source's published bytes are missing from its lexical package.",
                            )]
                        })
                        .and_then(|files| Prepared::read(files.clone()))
                })
                .clone(),
            Some(document @ Value::Record(_)) => Prepared::read_document(document),
            _ => Err(vec![Diagnostic::new(
                "R7006",
                "The embedded source must be a Package document or a pinned source text.",
            )]),
        }
    }

    fn spawn(
        prepared: &Rc<Prepared>,
        site: &SourceSite,
        launch: Launch,
        time: f64,
        depth: usize,
        reload: Option<super::ReloadState>,
        ids: &crate::paint::FrameIds,
    ) -> Result<SourceEngine, Vec<Diagnostic>> {
        let start = super::library_instance::Start {
            configuration: super::library_instance::Configuration {
                samples: super::SampleOptions {
                    data: record(&site.values, "data"),
                    statuses: record(&site.values, "statuses"),
                },
                system: system_allowed(&site.values),
            },
            modes: record(&site.values, "modes"),
            reload,
        };
        let mut engine = prepared.spawn_configured(
            entry(&site.values),
            record(&site.values, "parameters"),
            start,
            launch,
            time,
            depth,
        )?;
        if !engine.engine_mut().share_frame_ids(ids) {
            return Err(vec![Diagnostic::new(
                "R7011",
                "A source must join its actual frame window before its first paint.",
            )]);
        }
        Ok(engine)
    }

    pub(crate) fn advance(
        &mut self,
        sites: Vec<SourceSite>,
        sources: &EmbeddedSources,
        host: (&EnvironmentValues, crate::paint::FrameContext),
        time: f64,
        depth: usize,
        mut seed: impl FnMut() -> Option<u64>,
    ) -> Schedule {
        let (host, frame_context) = host;
        let mounted: BTreeSet<_> = sites.iter().map(|site| site.thing).collect();
        self.frame_contexts.retain(|thing, _| mounted.contains(thing));
        let retired = &mut self.retired;
        self.live.retain(|thing, instance| {
            if mounted.contains(thing) {
                return true;
            }
            retired.push(SourceOwner { thing: *thing, generation: instance.generation });
            false
        });
        let mut schedule = Schedule::default();
        for site in sites {
            let Some((width, height)) = site.viewport else { continue };
            let mut environment = host.clone();
            environment.viewport = Viewport {
                width,
                height,
                safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
            };
            if let Some(given) = value(&site.values, "environment") {
                crate::engine::apply_update(&mut environment, &super::globals::environment_update(given));
            }
            if !system_allowed(&site.values) {
                environment.clipboard_formats = Some(Vec::new());
            }
            let mut created = false;
            // A failed preflight owns no child world. Retry changed valid
            // inputs (or a newly valid rejected option set) at this mount.
            // Existing native worlds never enter this replacement branch.
            let retry = self.live.get(&site.thing).is_some_and(|instance| {
                instance.engine.is_none()
                    && (instance.waiting_options
                        || instance.scope != site.scope
                        || instance.values != site.values)
                    && options(&site.values, Some(&instance.values)).is_ok()
            });
            let previous_diagnostics = if retry {
                self.live.remove(&site.thing).map(|instance| instance.last_diagnostics)
            } else {
                None
            };
            if !self.live.contains_key(&site.thing) {
                let checked_options = options(&site.values, None);
                let waiting_options = checked_options.is_err();
                let engine = checked_options
                    .and_then(|()| Self::prepare(&mut self.prepared, &site, sources))
                    .and_then(|prepared| {
                        let seed = seed().ok_or_else(|| {
                            unsupported("The parent has no native runtime RNG for this embedded source.")
                        })?;
                        Self::spawn(
                            &prepared,
                            &site,
                            Launch {
                                seed,
                                environment: environment.clone(),
                                storage: Vec::new(),
                                deep_link: None,
                                cursors: Vec::new(),
                            },
                            time,
                            depth,
                            None,
                            self.frame_ids.get_or_insert_with(Default::default),
                        )
                    });
                let (engine, found) = match engine {
                    Ok(engine) => (Some(engine), Vec::new()),
                    Err(found) => (None, found),
                };
                let notify = !found.is_empty();
                let found = diagnostics(&site, found);
                if notify {
                    self.pending
                        .push(Pending { thing: site.thing, value: Notification::Diagnostics(found.clone()) });
                }
                // Rejected cross-world references are observed and reported,
                // never retained as an extra host Handle owner in a cache.
                let values = if waiting_options {
                    site.values
                        .iter()
                        .filter(|(_, value)| !crosses_world(value))
                        .map(|(name, value)| (name.clone(), value.clone()))
                        .collect()
                } else {
                    site.values.clone()
                };
                self.next_generation += 1;
                self.live.insert(
                    site.thing,
                    Instance {
                        generation: self.next_generation,
                        values,
                        scope: site.scope.clone(),
                        engine,
                        environment: Some(environment.clone()),
                        frame: None,
                        last_diagnostics: previous_diagnostics.unwrap_or(found),
                        failed_transition: false,
                        waiting_options,
                    },
                );
                created = true;
            }
            let Some(instance) = self.live.get_mut(&site.thing) else { continue };
            let changed = instance.engine.is_some()
                && (instance.scope != site.scope
                    || ["source", "entry"]
                        .iter()
                        .any(|key| instance.values.get(key) != site.values.get(key)));
            if changed {
                let next = options(&site.values, Some(&instance.values))
                    .and_then(|()| Self::prepare(&mut self.prepared, &site, sources))
                    .and_then(|prepared| {
                        instance
                            .engine
                            .as_ref()
                            .ok_or_else(|| unsupported("The source has no native engine."))
                            .and_then(|engine| engine.engine().source_reload_state())
                            .map(|reload| (prepared, reload))
                    })
                    .and_then(|(prepared, reload)| {
                        let seed = seed().ok_or_else(|| {
                            unsupported("The parent has no native runtime RNG for source reload.")
                        })?;
                        Self::spawn(
                            &prepared,
                            &site,
                            Launch {
                                seed,
                                environment: environment.clone(),
                                storage: Vec::new(),
                                deep_link: None,
                                cursors: Vec::new(),
                            },
                            time,
                            depth,
                            Some(reload),
                            self.frame_ids.get_or_insert_with(Default::default),
                        )
                    });
                match next {
                    Ok(engine) => {
                        self.retired.push(SourceOwner { thing: site.thing, generation: instance.generation });
                        self.next_generation += 1;
                        instance.generation = self.next_generation;
                        instance.engine = Some(engine);
                        instance.frame = None;
                        self.changed_frames.push(site.thing);
                        instance.scope = site.scope.clone();
                        instance.values = site.values.clone();
                        instance.environment = Some(environment.clone());
                        instance.failed_transition = false;
                        instance.waiting_options = false;
                        created = true;
                    }
                    Err(found) => {
                        let found = diagnostics(&site, found);
                        if !instance.failed_transition || instance.last_diagnostics != found {
                            instance.last_diagnostics = found.clone();
                            self.pending
                                .push(Pending { thing: site.thing, value: Notification::Diagnostics(found) });
                        }
                        instance.failed_transition = true;
                        continue;
                    }
                }
            }
            let invalid_options = options(&site.values, Some(&instance.values)).err();
            instance.failed_transition = false;
            let Some(engine) = instance.engine.as_mut() else { continue };
            if invalid_options.is_none() {
                if !created && instance.values.get("system") != site.values.get("system") {
                    let allow = system_allowed(&site.values);
                    engine.set_system(allow);
                    if !allow {
                        self.revoked.push(SourceOwner { thing: site.thing, generation: instance.generation });
                    }
                }
                if !created
                    && ["data", "statuses"].iter().any(|key| instance.values.get(key) != site.values.get(key))
                {
                    engine.set_samples(record(&site.values, "data"), record(&site.values, "statuses"));
                }
                if !created
                    && ["parameters", "modes"]
                        .iter()
                        .any(|key| instance.values.get(key) != site.values.get(key))
                {
                    engine.set_options(record(&site.values, "parameters"), record(&site.values, "modes"));
                }
                instance.values = site.values.clone();
            }
            // Invalid new options leave a mounted world's configuration and
            // state alone; its real clock/tasks/frame still advance.
            if invalid_options.is_none() && !created && instance.environment.as_ref() != Some(&environment) {
                engine.send(Message {
                    t: time,
                    body: MessageBody::Environment(super::globals::full_environment_update(&environment)),
                });
                instance.environment = Some(environment);
            }
            let owner = SourceOwner { thing: site.thing, generation: instance.generation };
            engine.engine_mut().set_window_context(
                &self.window,
                owner,
                self.input_sites.contains(&owner.thing),
            );
            if let Some(context) = self.frame_contexts.get(&site.thing) {
                engine.engine_mut().set_frame_context(frame_context.then(*context));
            }
            let (out, mut runtime_diagnostics) = engine.tick(time);
            let owner = SourceOwner { thing: site.thing, generation: instance.generation };
            self.outgoing.extend(out.requests.into_iter().map(|request| (owner, request)));
            for notice in engine.take_notifications() {
                let arguments = match &notice {
                    super::SourceNotification::Invoked(invocation) => &invocation.arguments,
                    super::SourceNotification::Requested(request) => &request.arguments,
                };
                if crosses_world(&Value::record(arguments.clone())) {
                    runtime_diagnostics.push(Diagnostic::new(
                        "R7006",
                        "Embedded notification arguments cannot pass runtime references into the host.",
                    ));
                } else {
                    let value = match notice {
                        super::SourceNotification::Invoked(invocation) => Notification::Invoked(invocation),
                        super::SourceNotification::Requested(request) => Notification::Requested(request),
                    };
                    self.pending.push(Pending { thing: site.thing, value });
                }
            }
            if let Some(diff) = out.semantics {
                self.semantic_diffs.push((owner, diff));
            }
            if let Some(frame) = out.frame {
                match engine.engine_mut().capture_frame(frame) {
                    Ok(frame) => {
                        instance.frame = Some(frame);
                        self.changed_frames.push(site.thing);
                    }
                    Err(error) => runtime_diagnostics.push(Diagnostic::new(
                        "R7011",
                        format!("The native source frame is invalid: {error:?}"),
                    )),
                }
            }
            let found = engine
                .source()
                .diagnostics()
                .iter()
                .cloned()
                .chain(runtime_diagnostics)
                .chain(invalid_options.into_iter().flatten())
                .collect();
            schedule.vsync |= out.schedule.vsync;
            if let Some(due) = out.schedule.due {
                schedule.due = Some(schedule.due.map_or(due, |other| other.min(due)));
            }
            let found = diagnostics(&site, found);
            if instance.last_diagnostics != found {
                instance.last_diagnostics = found.clone();
                self.pending.push(Pending { thing: site.thing, value: Notification::Diagnostics(found) });
            }
        }
        // Readout updates are tasks at the next host frame's beginning.
        schedule.vsync |= !self.pending.is_empty();
        schedule
    }
}

#[cfg(test)]
impl Instances {
    pub(crate) fn native_frame_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        let mut bytes = self.frame_ids.as_ref().map_or(0, |ids| ids.retained_heap_bytes(count, seen))
            + count.map(
                self.frame_contexts.len(),
                std::mem::size_of::<ThingId>(),
                std::mem::size_of::<crate::paint::FrameContext>(),
            )
            + self.changed_frames.capacity() * std::mem::size_of::<ThingId>();
        for instance in self.live.values() {
            if let Some(frame) = &instance.frame {
                bytes += frame.retained_heap_bytes(count, seen);
            }
            if let Some(engine) = &instance.engine {
                bytes += engine.engine().native_frame_heap_bytes(count, seen);
            }
        }
        bytes
    }
}
