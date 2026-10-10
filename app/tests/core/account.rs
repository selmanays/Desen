//! Ordinary contract replies for headless editor fixtures. Real account
//! authorization and durable stores are covered by the App integration tests.

use crate::base::json::{self, Json};
use crate::binding::{Contract, MemberKind};
use crate::syntax::document::Package;
use desen_frame::{File, Header, HttpMethod, HttpRequest, ReplyValue, Response, ResponsePart};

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
    assert!(crate::binding::deploy_check(&bytes, package).is_empty());
    bytes
}

pub(crate) fn responses(request: &HttpRequest) -> Vec<Response> {
    let body = match request.url.as_str() {
        "https://fixture.test/current-user" => {
            r#"{"id":"fixture","email":"fixture@example.test","name":"Fixture"}"#
        }
        "https://fixture.test/projects" if request.method == HttpMethod::Get => "[]",
        "https://fixture.test/projects" => {
            r#"{"id":"project-fixture","name":"Document fixture","revision":"r0000000000000001","time_ms":1000}"#
        }
        other => panic!("unexpected account fixture request: {other}"),
    };
    [
        ResponsePart::Head {
            status: 200,
            headers: vec![Header { name: "Content-Type".into(), value: "application/json".into() }],
        },
        ResponsePart::Chunk { bytes: body.as_bytes().to_vec() },
        ResponsePart::End,
    ]
    .into_iter()
    .map(|part| Response { request: request.id, part })
    .collect()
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
