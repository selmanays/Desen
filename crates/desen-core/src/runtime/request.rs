//! The running package's shared adapter and transport request identity space.

#[derive(Default)]
pub(crate) struct Requests {
    pub adapter: Option<crate::binding::Adapter>,
    next: u64,
    pub files: std::collections::BTreeMap<u64, crate::value::FileRef>,
}

impl Requests {
    pub fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
}

pub(crate) fn http(id: u64, request: crate::binding::HttpRequest) -> desen_frame::HttpRequest {
    use crate::binding::Method;
    use desen_frame::{CredentialHeader, Header, HttpBody, HttpMethod, HttpRequest};
    HttpRequest {
        id,
        method: match request.method {
            Method::Get => HttpMethod::Get,
            Method::Post => HttpMethod::Post,
            Method::Put => HttpMethod::Put,
            Method::Patch => HttpMethod::Patch,
            Method::Delete => HttpMethod::Delete,
        },
        url: request.url,
        headers: request.headers.into_iter().map(|(name, value)| Header { name, value }).collect(),
        body: request.body.map(HttpBody::Bytes),
        credentials: request
            .credentials
            .into_iter()
            .map(|h| CredentialHeader { slot: h.slot, header: h.header, format: h.format })
            .collect(),
        cookies: request.cookies,
        stream: None,
        timeout: request.timeout,
    }
}
