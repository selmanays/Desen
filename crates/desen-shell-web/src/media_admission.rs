//! Bounded sparse source admission, separate from Core/wire/pixel messages.
#![forbid(unsafe_code)]
use desen_core::base::json::Json;

pub fn inspect(snapshot: &[u8]) -> Vec<u8> {
    let members = match desen_shell::media_admission::inspect_snapshot(snapshot) {
        Ok(admission) => vec![
            ("ok".into(), Json::Bool(true)),
            ("mimeType".into(), Json::String(admission.format.mime_type().into())),
            ("start".into(), Json::Number(admission.start as f64)),
            ("end".into(), Json::Number(admission.end as f64)),
            (
                "prefix".into(),
                Json::Array(admission.prefix.into_iter().map(|b| Json::Number(f64::from(b))).collect()),
            ),
        ],
        Err(error) => {
            vec![("ok".into(), Json::Bool(false)), ("error".into(), Json::String(error.to_string()))]
        }
    };
    Json::Object(members).to_text().into_bytes()
}
