//! Mounted source owners drive actual isolated native engines.
//! Kept frames are native outputs for the engine compositor; this module
//! neither manufactures a host layer nor reuses a mutable child world.

use super::library_instance::{Prepared, SourceEngine};
use super::library_sources::EmbeddedSources;
use crate::diag::Diagnostic;
use crate::engine::scene::ThingId;
use crate::value::{Record, Value};
use desen_frame::{EnvironmentValues, Frame, Insets, Launch, Message, MessageBody, Schedule, Viewport};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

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

struct Instance {
    generation: u64,
    values: Record,
    scope: String,
    engine: Option<SourceEngine>,
    environment: Option<EnvironmentValues>,
    frame: Option<Rc<Frame>>,
    last_diagnostics: Value,
    failed_transition: bool,
    waiting_options: bool,
}

#[derive(Default)]
pub(crate) struct Instances {
    prepared: BTreeMap<(String, String), Result<Rc<Prepared>, Vec<Diagnostic>>>,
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
pub(super) fn crosses_world(value: &Value) -> bool {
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
fn options(values: &Record) -> Result<(), Vec<Diagnostic>> {
    for field in ["parameters", "data", "statuses", "modes", "environment"] {
        if value(values, field).is_some_and(crosses_world) {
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
    pub(crate) fn frames(&self) -> impl Iterator<Item = (ThingId, &Rc<Frame>)> {
        self.live.iter().filter_map(|(thing, instance)| instance.frame.as_ref().map(|frame| (*thing, frame)))
    }

    pub(crate) fn advance(
        &mut self,
        sites: Vec<SourceSite>,
        sources: &EmbeddedSources,
        host: &EnvironmentValues,
        time: f64,
        depth: usize,
        mut seed: impl FnMut() -> Option<u64>,
    ) -> Schedule {
        let mounted: BTreeSet<_> = sites.iter().map(|site| site.thing).collect();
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
                    && options(&site.values).is_ok()
            });
            let previous_diagnostics = if retry {
                self.live.remove(&site.thing).map(|instance| instance.last_diagnostics)
            } else {
                None
            };
            if !self.live.contains_key(&site.thing) {
                let checked_options = options(&site.values);
                let waiting_options = checked_options.is_err();
                let prepared = match checked_options {
                    Err(found) => Err(found),
                    Ok(()) => match value(&site.values, "source") {
                        Some(Value::Text(pin)) => self.prepared.entry((site.scope.clone(), pin.to_string())).or_insert_with(|| {
                            sources.get(&(site.scope.clone(), pin.to_string()))
                                .ok_or_else(|| vec![Diagnostic::new("R7402", "The embedded source's published bytes are missing from its lexical package.")])
                                .and_then(|files| Prepared::read(files.clone()))
                        }).clone(),
                        Some(document @ Value::Record(_)) => Prepared::read_document(document),
                        _ => Err(vec![Diagnostic::new("R7006", "The embedded source must be a Package document or a pinned source text.")]),
                    },
                };
                let engine = prepared.and_then(|prepared| {
                    let seed = seed().ok_or_else(|| {
                        unsupported("The parent has no native runtime RNG for this embedded source.")
                    })?;
                    let launch = Launch {
                        seed,
                        environment: environment.clone(),
                        storage: Vec::new(),
                        deep_link: None,
                        cursors: Vec::new(),
                    };
                    let mut engine = prepared.spawn_with_policy(
                        entry(&site.values),
                        record(&site.values, "parameters"),
                        super::library_instance::Configuration {
                            samples: super::SampleOptions {
                                data: record(&site.values, "data"),
                                statuses: record(&site.values, "statuses"),
                            },
                            system: system_allowed(&site.values),
                        },
                        launch,
                        time,
                        depth,
                    )?;
                    engine.set_modes(record(&site.values, "modes"));
                    Ok(engine)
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
            // Source replacement needs native stable-cell/nav reconciliation.
            // Until it is integrated, freeze and report the transition once;
            // silently resetting or continuing stale code is not hot reload.
            let changed = instance.engine.is_some()
                && (instance.scope != site.scope
                    || ["source", "entry"]
                        .iter()
                        .any(|key| instance.values.get(key) != site.values.get(key)));
            if changed {
                if !instance.failed_transition {
                    let found = diagnostics(
                        &site,
                        unsupported(
                            "Embedded source/entry changes require native stable-state reconciliation.",
                        ),
                    );
                    self.pending
                        .push(Pending { thing: site.thing, value: Notification::Diagnostics(found.clone()) });
                    instance.last_diagnostics = found;
                    instance.failed_transition = true;
                }
                continue;
            }
            let invalid_options = options(&site.values).err();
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
            let found = engine
                .source()
                .diagnostics()
                .iter()
                .cloned()
                .chain(runtime_diagnostics)
                .chain(invalid_options.into_iter().flatten())
                .collect();
            if let Some(frame) = out.frame {
                instance.frame = Some(Rc::new(frame));
            }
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
