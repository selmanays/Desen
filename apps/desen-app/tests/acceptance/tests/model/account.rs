//! Ordinary contract replies for headless editor fixtures. Real account
//! authorization and durable stores are covered by the App integration tests.

use desen_core::base::json::{self, Json};
use desen_core::binding::{Contract, MemberKind};
use desen_core::syntax::document::Package;
use desen_frame::{File, Header, HttpBody, HttpMethod, HttpRequest, ReplyValue, Response, ResponsePart};

pub(crate) fn bindings(package: &Package) -> Vec<u8> {
    let contract = Contract::of(package);
    let actions = contract
        .members()
        .iter()
        .filter(|member| member.kind == MemberKind::Action)
        .map(|member| {
            let (method, path) = match &*member.name {
                "current-user" => ("get", "/current-user".to_string()),
                "projects" => ("get", "/projects".to_string()),
                "create-project" => ("post", "/projects".to_string()),
                "open-project" => ("get", "/projects/{project}".to_string()),
                "save-project" => ("put", "/projects/{project}".to_string()),
                name => ("post", format!("/{name}")),
            };
            let errors = member
                .errors
                .iter()
                .map(|kind| {
                    let status = match &**kind {
                        "invalid-input" => 400,
                        "unauthorized" => 401,
                        "forbidden" => 403,
                        "not-found" => 404,
                        "too-large" => 413,
                        "rate-limited" => 429,
                        "unavailable" => 503,
                        other => panic!("unhandled fixture error kind: {other}"),
                    };
                    (kind.to_string(), Json::Array(vec![Json::Number(f64::from(status))]))
                })
                .collect();
            (
                member.name.to_string(),
                Json::Object(vec![
                    (method.into(), Json::String(path)),
                    ("errors".into(), Json::Object(errors)),
                ]),
            )
        })
        .collect();
    let value = Json::Object(vec![
        ("desen".into(), Json::Number(1.0)),
        ("package".into(), Json::String(contract.package().into())),
        ("api".into(), Json::String("https://fixture.test".into())),
        ("cookies".into(), Json::Bool(true)),
        ("data".into(), Json::Object(Vec::new())),
        ("actions".into(), Json::Object(actions)),
    ]);
    let mut bytes = String::new();
    json::write(&value, &mut bytes);
    let bytes = bytes.into_bytes();
    assert!(desen_core::binding::deploy_check(&bytes, package).is_empty());
    bytes
}

/// The chosen folder travels through the designed create request, then the
/// editor opens the same private snapshot through its ordinary GET request.
#[derive(Default)]
pub(crate) struct Fixture {
    project: Option<Json>,
}

impl Fixture {
    pub(crate) fn responses(&mut self, request: &HttpRequest) -> Vec<Response> {
        let body = match request.url.as_str() {
            "https://fixture.test/current-user" => {
                json::parse(r#"{"id":"fixture","email":"fixture@example.test","name":"Fixture"}"#).unwrap()
            }
            "https://fixture.test/projects" if request.method == HttpMethod::Get => {
                Json::Array(self.project.iter().cloned().collect())
            }
            "https://fixture.test/projects" => {
                let Some(HttpBody::Bytes(bytes)) = &request.body else { panic!("the JSON create request") };
                let value = json::parse_bytes(bytes).unwrap();
                let files = package_files(value.get("files").expect("created project files"));
                let project = Json::Object(vec![
                    ("id".into(), Json::String("project-fixture".into())),
                    ("name".into(), value.get("name").expect("the authored project name").clone()),
                    ("revision".into(), Json::String("r0000000000000001".into())),
                    ("time_ms".into(), Json::Number(1000.0)),
                    ("files".into(), files),
                ]);
                self.project = Some(project.clone());
                project
            }
            "https://fixture.test/projects/project-fixture" if request.method == HttpMethod::Get => {
                self.project.clone().expect("the imported owned project")
            }
            other => panic!("unexpected account fixture request: {other}"),
        };
        [
            ResponsePart::Head {
                status: 200,
                headers: vec![Header { name: "Content-Type".into(), value: "application/json".into() }],
            },
            ResponsePart::Chunk { bytes: body.to_text().into_bytes() },
            ResponsePart::End,
        ]
        .into_iter()
        .map(|part| Response { request: request.id, part })
        .collect()
    }
}

fn package_files(value: &Json) -> Json {
    let (sources, assets) = match (value.get("source"), value.get("assets")) {
        (Some(Json::Object(sources)), Some(Json::Object(assets))) => (sources.as_slice(), assets.as_slice()),
        _ => match value {
            Json::Object(files) => (files.as_slice(), &[][..]),
            _ => panic!("the authored package file map"),
        },
    };
    Json::Object(
        sources
            .iter()
            .chain(assets)
            .filter_map(|(path, value)| {
                let file = match value {
                    Json::Null => return None,
                    Json::String(source) => Json::Object(vec![
                        ("name".into(), Json::String(path.rsplit('/').next().unwrap().into())),
                        ("type".into(), Json::String("text/plain".into())),
                        ("data".into(), Json::String(desen_core::base::base64::encode(source.as_bytes()))),
                    ]),
                    Json::Object(_) => value.clone(),
                    _ => panic!("text or binary package file"),
                };
                Some((path.clone(), file))
            })
            .collect(),
    )
}

pub(crate) fn files(files: Vec<(String, Vec<u8>)>) -> ReplyValue {
    let files = files
        .into_iter()
        .enumerate()
        .map(|(index, (path, bytes))| {
            let file = File {
                reference: index as u64 + 1,
                name: path.rsplit('/').next().unwrap().into(),
                mime_type: String::new(),
                size: bytes.len() as u64,
                bytes: Some(bytes),
            };
            (path, ReplyValue::File(file))
        })
        .collect();
    ReplyValue::Record(vec![("files".into(), ReplyValue::Record(files))])
}
