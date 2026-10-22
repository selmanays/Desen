use std::collections::BTreeMap;
use std::str::FromStr;

use openidconnect::core::{CoreIdToken, CoreIdTokenVerifier, CoreJsonWebKeySet, CoreJwsSigningAlgorithm};
use openidconnect::{AccessToken, AccessTokenHash, ClientId, IssuerUrl, JsonWebKeySetUrl, Nonce};

use super::network::{self, AUTHORIZE, DISCOVERY, ISSUER, JWKS, Network, Request, TOKEN};
use super::store::{Registration, Tokens};
use super::{Failure, FailureKind, Json, Limits, fail, integer, parse, text_at, unix_time};

pub(super) struct Identity {
    pub subject: String,
    pub label: String,
}

pub(super) fn discovery(network: &dyn Network, limit: usize) -> Result<String, Failure> {
    let value = network::json(network, Request::get(DISCOVERY), limit)?;
    for (name, expected) in [
        ("issuer", ISSUER),
        ("authorization_endpoint", AUTHORIZE),
        ("token_endpoint", TOKEN),
        ("jwks_uri", JWKS),
    ] {
        if text_at(&value, name)? != expected {
            return Err(fail(FailureKind::Permission));
        }
    }
    let revoke = text_at(&value, "revocation_endpoint")?;
    let url = openidconnect::url::Url::parse(revoke).map_err(|_| fail(FailureKind::Permission))?;
    if url.scheme() != "https"
        || url.host_str() != Some("auth.openai.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(fail(FailureKind::Permission));
    }
    Ok(revoke.into())
}

pub(super) fn keys(network: &dyn Network, limit: usize) -> Result<CoreJsonWebKeySet, Failure> {
    let mut response = network.send(Request::get(JWKS))?;
    let bytes = network::bytes(&mut response, limit)?;
    if response.status != 200 {
        return Err(network::provider_error(response.status, response.request_id, None));
    }
    // Reject duplicate JSON fields and excessive nesting before the OIDC
    // library parses the bounded key set and verifies cryptographic signatures.
    parse(&bytes)?;
    let fetch = |_: openidconnect::HttpRequest| -> Result<openidconnect::HttpResponse, std::io::Error> {
        openidconnect::http::Response::builder()
            .status(200)
            .header("content-type", "application/json")
            .body(bytes.clone())
            .map_err(std::io::Error::other)
    };
    CoreJsonWebKeySet::fetch(
        &JsonWebKeySetUrl::new(JWKS.into()).map_err(|_| fail(FailureKind::Unavailable))?,
        &fetch,
    )
    .map_err(|_| fail(FailureKind::Reauthentication))
}

pub(super) fn verify(
    token: &str,
    access: &str,
    client: &str,
    nonce: &str,
    refresh: bool,
    keys: CoreJsonWebKeySet,
) -> Result<Identity, Failure> {
    let token = CoreIdToken::from_str(token).map_err(|_| fail(FailureKind::Reauthentication))?;
    let verifier = CoreIdTokenVerifier::new_public_client(
        ClientId::new(client.into()),
        IssuerUrl::new(ISSUER.into()).map_err(|_| fail(FailureKind::Unavailable))?,
        keys,
    )
    .set_allowed_algs([CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256]);
    let expected = Nonce::new(nonce.into());
    let check_nonce = |actual: Option<&Nonce>| -> Result<(), String> {
        if refresh && actual.is_none() {
            return Ok(());
        }
        openidconnect::NonceVerifier::verify(&expected, actual)
    };
    let claims = token.claims(&verifier, check_nonce).map_err(|_| fail(FailureKind::Reauthentication))?;
    if let Some(actual) = claims.access_token_hash() {
        let expected = AccessTokenHash::from_token(
            &AccessToken::new(access.into()),
            token.signing_alg().map_err(|_| fail(FailureKind::Reauthentication))?,
            token.signing_key(&verifier).map_err(|_| fail(FailureKind::Reauthentication))?,
        )
        .map_err(|_| fail(FailureKind::Reauthentication))?;
        if actual != &expected {
            return Err(fail(FailureKind::Reauthentication));
        }
    }
    let subject = claims.subject().as_str();
    if subject.is_empty() || subject.chars().any(char::is_control) {
        return Err(fail(FailureKind::Reauthentication));
    }
    let label = claims.email().map(|value| value.as_str()).unwrap_or(subject);
    if label.chars().any(char::is_control) {
        return Err(fail(FailureKind::Reauthentication));
    }
    Ok(Identity { subject: subject.into(), label: label.into() })
}

pub(super) struct TokenContext<'a> {
    pub client: &'a str,
    pub nonce: &'a str,
    pub previous: Option<&'a Registration>,
    pub refreshing: bool,
}

pub(super) fn read_tokens(
    network: &dyn Network,
    limits: Limits,
    value: &Json,
    context: TokenContext<'_>,
) -> Result<(Tokens, Identity), Failure> {
    let TokenContext { client, nonce, previous, refreshing } = context;
    if !text_at(value, "token_type")?.eq_ignore_ascii_case("bearer") {
        return Err(fail(FailureKind::Permission));
    }
    let access = text_at(value, "access_token")?.to_owned();
    let expires = unix_time()?
        .checked_add(integer(value, "expires_in")?)
        .ok_or_else(|| fail(FailureKind::ResourceLimit))?;
    let old_tokens = previous.and_then(|previous| previous.tokens.as_ref());
    let refresh = match value.get("refresh_token") {
        Some(Json::String(token)) if !token.is_empty() => token.clone(),
        None if !refreshing => String::new(),
        _ => return Err(fail(FailureKind::Reauthentication)),
    };
    let scopes = match value.get("scope") {
        Some(Json::String(scope)) => scope.clone(),
        None if refreshing => {
            old_tokens.map(|tokens| tokens.scopes.clone()).ok_or_else(|| fail(FailureKind::Permission))?
        }
        _ => return Err(fail(FailureKind::Permission)),
    };
    let identity = match value.get("id_token") {
        Some(Json::String(identity)) => identity.clone(),
        None if refreshing => old_tokens
            .map(|tokens| tokens.identity.clone())
            .ok_or_else(|| fail(FailureKind::Reauthentication))?,
        _ => return Err(fail(FailureKind::Reauthentication)),
    };
    let verified = if refreshing && value.get("id_token").is_none() {
        let previous = previous.ok_or_else(|| fail(FailureKind::Reauthentication))?;
        Identity { subject: previous.subject.clone(), label: previous.label.clone() }
    } else {
        verify(&identity, &access, client, nonce, refreshing, keys(network, limits.body_bytes)?)?
    };
    if previous.is_some_and(|previous| previous.subject != verified.subject || previous.client != client) {
        return Err(fail(FailureKind::Permission));
    }
    Ok((
        Tokens {
            access,
            refresh,
            identity,
            scopes,
            expires,
            earliest_refresh: value.get("earliest_refresh_at").cloned(),
        },
        verified,
    ))
}

pub(super) fn query(query: &str, limit: usize) -> Result<BTreeMap<String, String>, Failure> {
    if query.len() > limit || query.is_empty() {
        return Err(fail(FailureKind::InvalidRequest));
    }
    let bytes = query.as_bytes();
    for (i, byte) in bytes.iter().enumerate() {
        if *byte == b'%'
            && (i + 2 >= bytes.len()
                || !bytes[i + 1].is_ascii_hexdigit()
                || !bytes[i + 2].is_ascii_hexdigit())
        {
            return Err(fail(FailureKind::InvalidRequest));
        }
    }
    let mut out = BTreeMap::new();
    for (name, value) in openidconnect::url::form_urlencoded::parse(bytes) {
        if !["state", "code", "client_id", "scope", "error", "error_description", "iss"]
            .contains(&name.as_ref())
            || value.contains('\u{fffd}')
            || value.chars().any(char::is_control)
            || out.insert(name.into_owned(), value.into_owned()).is_some()
        {
            return Err(fail(FailureKind::InvalidRequest));
        }
    }
    if out.get("state").is_none_or(String::is_empty)
        || out.get("iss").is_some_and(|issuer| issuer != ISSUER)
        || out.contains_key("code") == out.contains_key("error")
    {
        return Err(fail(FailureKind::InvalidRequest));
    }
    Ok(out)
}
