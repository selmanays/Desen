//! Headless runtime tests on small packages and on the playground.

mod basics;
mod playground;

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
    pub host: NoHost,
    pub time: f64,
}

impl Harness {
    pub fn launch(package: &Package) -> Harness {
        Harness::launch_with(package, Vec::new())
    }

    pub fn launch_with(package: &Package, storage: Vec<([u8; 32], Vec<u8>)>) -> Harness {
        let mut rt = Runtime::new(package).unwrap();
        let mut host = NoHost;
        let mut options = LaunchOptions::headless(7, 1_000.0);
        options.storage = storage;
        rt.launch(&mut host, options);
        Harness { rt, host, time: 1_000.0 }
    }

    pub fn find(&self, identity: &str) -> ThingRef {
        self.rt.find(identity).unwrap_or_else(|| {
            let known: Vec<String> = self.rt.things().iter().map(|t| t.identity.to_string()).collect();
            panic!("no thing {identity}; mounted: {known:#?}")
        })
    }

    pub fn state(&mut self, thing: ThingRef, name: &str) -> Value {
        self.rt.state(&mut self.host, thing, name).unwrap_or_else(|| panic!("no ${name}"))
    }

    pub fn leaf(&mut self, thing: ThingRef, path: &str) -> Value {
        self.rt.leaf(&mut self.host, thing, path)
    }

    pub fn click(&mut self, thing: ThingRef) -> (DispatchOutcome, TaskResult) {
        self.fire(thing, "interaction.pointer.click", Payload::none())
    }

    pub fn fire(&mut self, thing: ThingRef, path: &str, payload: Payload) -> (DispatchOutcome, TaskResult) {
        self.time += 16.0;
        let event = Event::ontology(path).unwrap();
        self.rt.dispatch_event(
            &mut self.host,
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

pub(crate) fn texts(items: &[&str]) -> Value {
    Value::list(items.iter().map(|t| Value::text(t)).collect())
}
