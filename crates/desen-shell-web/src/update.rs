//! The release check's decisions for the page (09 §7.3, §7.4): the same
//! `desen_shell::update` every shell runs, as JSON in and out. The page
//! only fetches, and keeps the bytes in Cache Storage.
//!
//! A request is a JSON object naming its `op`, and the bytes it is about
//! (a registry answer, an archive) beside it; the bindings, a few hundred
//! bytes, travel inside the JSON as base64. Records are the text a shell
//! keeps: `null` when there is none, `{"unreadable": true}` when it could
//! not be read.
//!
//! ```text
//! plan     {registry?, bindings?, given, shipped, current, lastGood} + the page's archive
//!          → {app, candidates: [{source, archive: {kind, hash?}, hash, release}]}
//! runs     {app} + archive                            → {runs}   (`runs_for`)
//! named    {current, lastGood}                        → {current, lastGood}
//! lookup   {registry, bindings}                       → {url, body}
//! answer   {registry, bindings, status} + body        → {release, record} | {nothing: true}
//! archive  {registry, bindings, release}              → {url}
//! check    {registry, bindings, release, status} + archive → {record}
//! keep     {release?} + archive                       → {hash, record}
//! ```
//!
//! A refused step answers `{error}`.

#![forbid(unsafe_code)]

use desen_core::base::base64;
use desen_core::base::json::{self, Json};
use desen_core::base::sha256::to_hex;
use desen_shell::update::{
    self, Archive, Build, LastGood, Lookup, Named, Platform, Release, Source, Stored, check_archive,
    lookup_answer,
};

fn object(members: Vec<(&str, Json)>) -> Json {
    Json::Object(members.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

fn text_or_null(text: Option<String>) -> Json {
    text.map_or(Json::Null, Json::String)
}

fn text(value: &Json, key: &str) -> Result<String, String> {
    match value.get(key) {
        Some(Json::String(text)) => Ok(text.clone()),
        _ => Err(format!("no text {key}")),
    }
}

/// An HTTP status: a whole number from 100 to 599, never a rounded one.
fn status(value: &Json) -> Result<u16, String> {
    match value.get("status") {
        Some(Json::Number(n)) if n.fract() == 0.0 && (100.0..=599.0).contains(n) => Ok(*n as u16),
        Some(other) => Err(format!("{} is no HTTP status", other.to_text())),
        None => Err("no status".into()),
    }
}

fn release(value: &Json) -> Result<Release, String> {
    let release = value.get("release").ok_or("no release")?;
    Release::from_json(release.to_text().as_bytes()).ok_or_else(|| "the release is not whole".into())
}

fn release_json(release: &Release) -> Json {
    json::parse(&release.to_json()).unwrap_or(Json::Null)
}

fn build(value: &Json) -> Result<Build, String> {
    let bindings = base64::decode(&text(value, "bindings")?).ok_or("the bindings are not base64")?;
    Build::new(&text(value, "registry")?, bindings, Platform::Web)
}

fn stored(value: Option<&Json>) -> Stored {
    match value {
        None | Some(Json::Null) => Stored::Missing,
        Some(Json::String(text)) => Stored::Bytes(text.clone().into_bytes()),
        Some(_) => Stored::Unreadable,
    }
}

fn source(source: Source) -> &'static str {
    match source {
        Source::Given => "given",
        Source::Current => "current",
        Source::LastGood => "lastGood",
        Source::Bundled => "bundled",
    }
}

fn archive(archive: Archive) -> Json {
    let kind = |kind: &str| ("kind", Json::String(kind.into()));
    match archive {
        Archive::Given => object(vec![kind("given")]),
        Archive::Bundled => object(vec![kind("bundled")]),
        Archive::Kept(hash) => object(vec![kind("kept"), ("hash", Json::String(hash))]),
        Archive::EarlierLastGood => object(vec![kind("earlier")]),
    }
}

fn answer(value: &Json, bytes: &[u8]) -> Result<Json, String> {
    match text(value, "op")?.as_str() {
        "plan" => {
            let build = match value.get("registry") {
                None | Some(Json::Null) => None,
                Some(_) => Some(build(value)?),
            };
            let flag = |key: &str| matches!(value.get(key), Some(Json::Bool(true)));
            let bindings = match value.get("bindings") {
                Some(Json::String(text)) => Some(base64::decode(text).ok_or("the bindings are not base64")?),
                _ => None,
            };
            let app = update::app_package(bindings.as_deref(), flag("shipped").then_some(bytes));
            let candidates = update::candidates(
                flag("given"),
                flag("shipped"),
                build.as_ref(),
                app.as_deref(),
                &stored(value.get("current")),
                &stored(value.get("lastGood")),
            )
            .into_iter()
            .map(|c| {
                object(vec![
                    ("source", Json::String(source(c.source).into())),
                    ("archive", archive(c.archive)),
                    ("hash", text_or_null(c.hash.map(|d| to_hex(&d)))),
                    ("release", c.release.as_ref().map_or(Json::Null, release_json)),
                ])
            })
            .collect();
            Ok(object(vec![("app", text_or_null(app)), ("candidates", Json::Array(candidates))]))
        }
        "runs" => {
            let app = match value.get("app") {
                Some(Json::String(app)) => Some(app.as_str()),
                _ => None,
            };
            Ok(object(vec![("runs", Json::Bool(update::runs_for(app, bytes)))]))
        }
        "named" => {
            let named = Named::of(&stored(value.get("current")), &stored(value.get("lastGood")));
            Ok(object(vec![
                ("current", text_or_null(named.current)),
                ("lastGood", text_or_null(named.last_good)),
            ]))
        }
        "lookup" => {
            let request = build(value)?.lookup();
            let body = String::from_utf8(request.body).map_err(|_| "the lookup is not text")?;
            Ok(object(vec![("url", Json::String(request.url)), ("body", Json::String(body))]))
        }
        "answer" => match lookup_answer(&build(value)?, status(value)?, bytes)? {
            Lookup::Released(release) => Ok(object(vec![
                ("release", release_json(&release)),
                ("record", Json::String(release.to_json())),
            ])),
            Lookup::Nothing => Ok(object(vec![("nothing", Json::Bool(true))])),
        },
        "archive" => Ok(object(vec![("url", Json::String(build(value)?.archive(&release(value)?).url))])),
        "check" => {
            let (build, status, release) = (build(value)?, status(value)?, release(value)?);
            check_archive(&build, &release, status, bytes)?;
            Ok(object(vec![("record", Json::String(release.to_json()))]))
        }
        "keep" => {
            let release = match value.get("release") {
                None | Some(Json::Null) => None,
                Some(_) => Some(release(value)?),
            };
            let record = LastGood::of(bytes, release.as_ref());
            Ok(object(vec![
                ("hash", Json::String(record.hash.clone())),
                ("record", Json::String(record.to_json())),
            ]))
        }
        other => Err(format!("no op {other:?}")),
    }
}

/// The answer to one request about `bytes`.
pub fn call(request: &[u8], bytes: &[u8]) -> Vec<u8> {
    json::parse_bytes(request)
        .map_err(|e| e.to_string())
        .and_then(|value| answer(&value, bytes))
        .unwrap_or_else(|error| object(vec![("error", Json::String(error))]))
        .to_text()
        .into_bytes()
}

#[cfg(test)]
mod tests {
    use desen_core::base::sha256::sha256;

    use super::*;

    const BINDINGS: &[u8] = br#"{"desen":1,"package":"acme/notes","api":"https://api.example"}"#;

    fn ask(members: Vec<(&str, Json)>, bytes: &[u8]) -> Json {
        json::parse_bytes(&call(object(members).to_text().as_bytes(), bytes)).unwrap()
    }

    fn op(name: &str) -> (&'static str, Json) {
        ("op", Json::String(name.into()))
    }

    fn with_build(mut members: Vec<(&'static str, Json)>) -> Vec<(&'static str, Json)> {
        members.push(("registry", Json::String("https://registry.example/".into())));
        members.push(("bindings", Json::String(base64::encode(BINDINGS))));
        members
    }

    fn sources(plan: &Json) -> Vec<String> {
        let Some(Json::Array(candidates)) = plan.get("candidates") else { panic!("{plan:?}") };
        candidates.iter().map(|c| text(c, "source").unwrap()).collect()
    }

    #[test]
    fn the_page_gets_the_shared_plan_and_requests() {
        let lookup = ask(with_build(vec![op("lookup")]), b"");
        assert_eq!(lookup.get("url"), Some(&Json::String("https://registry.example/v1/releases".into())));
        let body = json::parse(&text(&lookup, "body").unwrap()).unwrap();
        assert_eq!(body.get("archive"), Some(&Json::Bool(false)));
        // Without any record: the page's copy, then the earlier layout's
        // last-good, which the page kept as its old cache entry.
        let plan = ask(with_build(vec![op("plan"), ("shipped", Json::Bool(true))]), b"");
        assert_eq!(sources(&plan), ["bundled", "lastGood"]);
        let Some(Json::Array(candidates)) = plan.get("candidates") else { panic!() };
        assert_eq!(
            candidates[1].get("archive").and_then(|a| a.get("kind")),
            Some(&Json::String("earlier".into()))
        );
        // A broken record runs nothing; one that cannot be read neither.
        let broken = ask(
            with_build(vec![
                op("plan"),
                ("shipped", Json::Bool(true)),
                ("lastGood", Json::String("{".into())),
            ]),
            b"",
        );
        assert_eq!(sources(&broken), ["bundled"]);
        let unreadable = object(vec![("unreadable", Json::Bool(true))]);
        assert_eq!(
            sources(&ask(vec![op("plan"), ("shipped", Json::Bool(true)), ("lastGood", unreadable)], b"")),
            ["bundled"]
        );

        let kept = ask(vec![op("keep")], b"bytes");
        let hash = to_hex(&sha256(b"bytes"));
        assert_eq!(kept.get("hash"), Some(&Json::String(hash.clone())));
        let record = text(&kept, "record").unwrap();
        let named = ask(vec![op("named"), ("current", Json::Null), ("lastGood", Json::String(record))], b"");
        assert_eq!(
            (named.get("lastGood"), named.get("current")),
            (Some(&Json::String(hash)), Some(&Json::Null))
        );
        assert!(ask(vec![op("nope")], b"").get("error").is_some());
    }

    #[test]
    fn a_status_is_a_whole_http_status() {
        let release = Release {
            identity: "acme/notes".into(),
            version: "1.0.0".into(),
            engine: "1.0".into(),
            hash: to_hex(&sha256(b"archive")),
            build_engine: String::new(),
            bindings_hash: String::new(),
        };
        let answer = |status: Json| ask(with_build(vec![op("answer"), ("status", status)]), b"{}");
        let check = |status: Json| {
            ask(
                with_build(vec![op("check"), ("status", status), ("release", release_json(&release))]),
                b"archive",
            )
        };
        // 404 is a whole status: the registry has nothing for this build.
        assert_eq!(answer(Json::Number(404.0)).get("nothing"), Some(&Json::Bool(true)));
        for status in [200.9, 404.5, -200.0, 65736.0, 1e300, 99.0, 600.0] {
            let refused = |answer: Json| text(&answer, "error").unwrap();
            assert!(refused(answer(Json::Number(status))).contains("no HTTP status"), "answer {status}");
            assert!(refused(check(Json::Number(status))).contains("no HTTP status"), "check {status}");
        }
        assert!(text(&answer(Json::String("200".into())), "error").unwrap().contains("no HTTP status"));
        assert_eq!(text(&check(Json::Null), "error").unwrap(), "null is no HTTP status");
    }
}
