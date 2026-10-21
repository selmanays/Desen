//! A project's publish targets: deployment data kept with the account's
//! project record, outside its design source. Each target is an output
//! the designer publishes for; the registry gives a publication's release
//! only to the platforms its targets reach.

use desen_core::base::json::Json;

use crate::http::Reply;

/// The outputs, in the order the App shows them: the web, a standalone
/// macOS app, a macOS package for an installed Desen runner, and a native
/// iOS app.
pub const TARGETS: [&str; 4] = ["web", "macos_app", "macos_package", "ios"];

/// The platform each output's app build runs on (`desen_registry::PLATFORMS`).
const PLATFORM: [&str; 4] = ["web", "macos", "macos", "ios"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Targets([bool; 4]);

impl Targets {
    /// What a project publishes for until its designer chooses: the web,
    /// the one output a publication had before targets.
    pub const UNCHOSEN: Targets = Targets([true, false, false, false]);

    /// The targets a project record keeps; the unchosen ones when it keeps
    /// none.
    pub fn of_record(record: &Json) -> Result<Targets, ()> {
        match record.get("targets") {
            None => Ok(Targets::UNCHOSEN),
            Some(value) => Targets::from_json(value).map_err(|_| ()),
        }
    }

    /// Exactly one boolean for each target.
    pub fn from_json(value: &Json) -> Result<Targets, Reply> {
        let invalid =
            || Reply::error(422, "targets need exactly web, macos_app, macos_package and ios as booleans");
        let Json::Object(members) = value else { return Err(invalid()) };
        if members.len() != TARGETS.len() {
            return Err(invalid());
        }
        let mut chosen = [false; 4];
        for (at, name) in TARGETS.iter().enumerate() {
            match members
                .iter()
                .filter(|(member, _)| member == name)
                .map(|(_, value)| value)
                .collect::<Vec<_>>()[..]
            {
                [Json::Bool(value)] => chosen[at] = *value,
                _ => return Err(invalid()),
            }
        }
        Ok(Targets(chosen))
    }

    pub fn to_json(self) -> Json {
        Json::Object(TARGETS.iter().zip(self.0).map(|(name, on)| ((*name).into(), Json::Bool(on))).collect())
    }

    /// The registry platforms the chosen outputs run on, each once.
    pub fn platforms(self) -> Vec<String> {
        let mut platforms: Vec<String> = Vec::new();
        for (platform, on) in PLATFORM.iter().zip(self.0) {
            if on && !platforms.iter().any(|known| known == platform) {
                platforms.push((*platform).into());
            }
        }
        platforms
    }
}

#[cfg(test)]
mod tests {
    use desen_core::base::json;

    use super::*;

    #[test]
    fn targets_are_four_booleans_and_reach_their_platforms() {
        let all = json::parse(r#"{"web":true,"macos_app":true,"macos_package":true,"ios":true}"#).unwrap();
        let targets = Targets::from_json(&all).unwrap();
        assert_eq!(targets.platforms(), ["web", "macos", "ios"]);
        assert_eq!(Targets::from_json(&targets.to_json()).ok(), Some(targets));
        let package =
            json::parse(r#"{"web":false,"macos_app":false,"macos_package":true,"ios":false}"#).unwrap();
        assert_eq!(Targets::from_json(&package).unwrap().platforms(), ["macos"]);
        for invalid in [
            r#"{"web":true}"#,
            r#"{"web":true,"macos_app":true,"macos_package":true,"ios":"yes"}"#,
            r#"{"web":true,"macos_app":true,"macos_package":true,"ios":true,"android":true}"#,
            r#"{"web":true,"web":false,"macos_package":true,"ios":true}"#,
            "[]",
        ] {
            assert!(Targets::from_json(&json::parse(invalid).unwrap()).is_err(), "{invalid}");
        }
        assert_eq!(Targets::of_record(&json::parse(r#"{"name":"a"}"#).unwrap()), Ok(Targets::UNCHOSEN));
        assert_eq!(Targets::UNCHOSEN.platforms(), ["web"]);
    }
}
