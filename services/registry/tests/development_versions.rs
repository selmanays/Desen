#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use desen_registry::Registry;
use desen_store::Files;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "desen-development-versions-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn library(parameter: bool) -> Files {
    Files::from([
        (
            "package.dsn".into(),
            b"desen 1\n\npackage example/development\n  version: \"3.0.1\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "templates/card.dsn".into(),
            if parameter {
                b"thing card\n  structure.template: true\n  structure.parameters: { $label: text }\n".to_vec()
            } else {
                b"thing card\n  structure.template: true\n".to_vec()
            },
        ),
    ])
}

#[test]
fn a_new_publication_starts_in_development_even_with_a_legacy_authored_version() {
    let temp = Temp::new();
    let registry = Registry::open(&temp.0).unwrap();
    assert_eq!(registry.publish(&library(false)).unwrap().version, "0.1.0");
}

#[test]
fn automatic_breaking_changes_stay_in_development() {
    let temp = Temp::new();
    let registry = Registry::open(&temp.0).unwrap();
    registry.publish(&library(false)).unwrap();
    assert_eq!(registry.publish(&library(true)).unwrap().version, "0.2.0");
    assert_eq!(registry.publish(&library(false)).unwrap().version, "0.3.0");
}

#[test]
fn returning_to_a_stage_keeps_old_publications_and_compares_its_own_interface() {
    use desen_registry::PublicationStage;

    let temp = Temp::new();
    let development = Registry::open(&temp.0).unwrap();
    let first_development = development.publish(&library(false)).unwrap();
    let stable = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let first_stable = stable.publish(&library(false)).unwrap();
    assert_eq!(first_stable.version, "1.0.0");
    assert_eq!(development.publish(&library(true)).unwrap().version, "0.2.0");
    assert_eq!(stable.publish(&library(true)).unwrap().version, "2.0.0");
    assert_eq!(development.get("example/development", Some("0.1.0")).unwrap(), first_development);
    assert_eq!(development.get("example/development", Some("1.0.0")).unwrap(), first_stable);
}

#[test]
fn a_legacy_stable_head_does_not_select_stable_publication_implicitly() {
    use desen_registry::PublicationStage;

    let temp = Temp::new();
    let stable = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let old = stable.publish(&library(false)).unwrap();
    let development = Registry::open(&temp.0).unwrap();
    assert_eq!(development.publish(&library(false)).unwrap().version, "0.1.0");
    assert_eq!(development.get("example/development", Some("1.0.0")).unwrap(), old);
}
