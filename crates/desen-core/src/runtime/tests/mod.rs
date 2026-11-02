//! Headless runtime tests on independent language fixtures.

mod basics;
mod canvas;
mod history;
mod id_index;
mod leaves;
mod library_asset_identity;
mod lists;
mod lookup;
mod ordering;
mod package;
mod requests;
mod rules;
mod scope_lookup;

use super::*;
use crate::compile::tests::package_of;

/// A package from a manifest line and thing files.
pub(crate) fn package(entry: &str, files: &[(&str, &str)]) -> Package {
    let manifest =
        format!("desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: {entry}\n");
    let mut all: Vec<(&str, &str)> = vec![("package.dsn", manifest.as_str())];
    all.extend_from_slice(files);
    package_of(&all)
}

/// A launched runtime without layout.
pub(crate) struct Harness {
    pub rt: Runtime,
    pub host: Box<dyn Host>,
    pub time: f64,
    /// What the launch task produced.
    pub launched: TaskResult,
}

impl Harness {
    pub fn launch(package: &Package) -> Harness {
        Harness::launch_with(package, Vec::new())
    }

    pub fn launch_with(package: &Package, storage: Vec<([u8; 32], Vec<u8>)>) -> Harness {
        let mut rt = Runtime::new(package).unwrap();
        let mut host: Box<dyn Host> = Box::new(NoHost);
        let mut options = LaunchOptions::headless(7, 1_000.0);
        options.storage = storage;
        let launched = rt.launch(&mut *host, options);
        Harness { rt, host, time: 1_000.0, launched }
    }

    pub fn find(&self, identity: &str) -> ThingRef {
        self.rt.find(identity).unwrap_or_else(|| {
            let known: Vec<String> = self.rt.things().iter().map(|t| t.identity.to_string()).collect();
            panic!("no thing {identity}; mounted: {known:#?}")
        })
    }

    pub fn state(&mut self, thing: ThingRef, name: &str) -> Value {
        self.rt.state(&mut *self.host, thing, name).unwrap_or_else(|| panic!("no ${name}"))
    }

    pub fn source_fields(&mut self, thing: ThingRef, name: &str) -> Value {
        let Value::Source(source) = self.state(thing, name) else {
            panic!("no source capability ${name}");
        };
        self.rt
            .source_fields(&mut *self.host, &source)
            .unwrap_or_else(|error| panic!("cannot inspect source ${name}: {error:?}"))
    }

    pub fn leaf(&mut self, thing: ThingRef, path: &str) -> Value {
        let leaf = Leaf::of(path).unwrap_or_else(|| panic!("no leaf {path}"));
        self.rt.leaf(&mut *self.host, thing, leaf)
    }

    pub fn click(&mut self, thing: ThingRef) -> (DispatchOutcome, TaskResult) {
        self.fire(thing, "interaction.pointer.click", Payload::none())
    }

    pub fn fire(&mut self, thing: ThingRef, path: &str, payload: Payload) -> (DispatchOutcome, TaskResult) {
        self.time += 16.0;
        let event = Event::ontology(path).unwrap();
        self.rt.dispatch_event(
            &mut *self.host,
            TaskKind::Input { activation: true },
            self.time,
            thing,
            &event,
            &payload,
        )
    }

    pub fn diagnostics(&mut self) -> Vec<String> {
        self.rt
            .take_diagnostics()
            .into_iter()
            .map(|d| format!("{} {}: {}", d.code, d.identity.unwrap_or_default(), d.message))
            .collect()
    }
}

/// A layout stand-in: every thing's border box and content box are the same
/// rectangle, and space conversions shift by its origin.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoxHost {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn number_field(value: &Value, name: &str) -> f64 {
    match value {
        Value::Record(r) => match r.get(name) {
            Some(Value::Number(n)) => *n,
            _ => 0.0,
        },
        _ => 0.0,
    }
}

pub(crate) fn record(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(k, v)| (Rc::from(*k), v.clone())).collect())
}

impl Host for BoxHost {
    fn readout_call(
        &mut self,
        _thing: ThingRef,
        path: &str,
        args: &[Value],
        _parents: &crate::runtime::Parents<'_>,
    ) -> Option<EvalResult<Value>> {
        match path {
            "geometry.space.bounds" | "geometry.space.content" => Some(Ok(record(&[
                ("x", Value::Number(self.x)),
                ("y", Value::Number(self.y)),
                ("width", Value::Number(self.width)),
                ("height", Value::Number(self.height)),
            ]))),
            "geometry.space.convert" => {
                let point = args.first()?;
                let (from, to) = (args.get(1)?, args.get(2)?);
                let shift = match (from, to) {
                    (Value::Symbol(a), Value::Symbol(b)) if a == b => 0.0,
                    (Value::Symbol(a), _) if &**a == "viewport" => -1.0,
                    (_, Value::Symbol(b)) if &**b == "viewport" => 1.0,
                    _ => 0.0,
                };
                Some(Ok(record(&[
                    ("x", Value::Number(number_field(point, "x") + shift * self.x)),
                    ("y", Value::Number(number_field(point, "y") + shift * self.y)),
                ])))
            }
            _ => None,
        }
    }
}

pub(crate) fn texts(items: &[&str]) -> Value {
    Value::list(items.iter().map(|t| Value::text(t)).collect())
}

mod library_sharing;

mod sources;

mod optimistic;

mod optimistic_order;

mod review_p1;

mod source_identity;

mod samples_timeline;

mod credential_causality;

mod oracle_eager_declarations;
mod oracle_runtime_owners;
mod oracle_timer_owners;

mod lazy_bind_alias;
