use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use argon2::{
    Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version,
    password_hash::SaltString,
};
use desen_core::base::json::Json;

use crate::{
    Error,
    http::{Reply, Request},
    storage,
};

const MEMORY_KIB: u32 = 19_456;
const ITERATIONS: u32 = 2;
const MAX_SESSIONS: usize = 4096;
const MAX_ACCOUNT_SESSIONS: usize = 16;
const MAX_ATTEMPTS: usize = 4096;
const ATTEMPT_WINDOW_MS: u64 = 60_000;

#[derive(Clone)]
pub(crate) struct Account {
    pub id: String,
    email: String,
    name: String,
    password_hash: String,
    role: Role,
}

#[derive(Clone, Copy)]
enum Role {
    User,
    Superadmin,
}

impl Role {
    fn parse(value: &str) -> Result<Self, Error> {
        match value {
            "user" => Ok(Self::User),
            "superadmin" => Ok(Self::Superadmin),
            _ => Err(Error::Invalid("account role must be user or superadmin".into())),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Superadmin => "superadmin",
        }
    }
}

impl Account {
    pub fn user(&self) -> Json {
        Json::Object(vec![
            ("id".into(), Json::String(self.id.clone())),
            ("email".into(), Json::String(self.email.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("role".into(), Json::String(self.role.name().into())),
        ])
    }

    fn record(&self) -> Json {
        let Json::Object(mut fields) = self.user() else {
            return Json::Null;
        };
        fields.push(("password_hash".into(), Json::String(self.password_hash.clone())));
        Json::Object(fields)
    }
}

struct Session {
    account: Account,
    expires_ms: u64,
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

/// Verified request ownership for background work. This contains a one-way
/// session identifier and revocation signal, never the session cookie itself.
pub(crate) struct Access {
    pub account: Account,
    pub identity: String,
    pub cancelled: Arc<AtomicBool>,
    pub deadline: Instant,
}

struct Attempt {
    started_ms: u64,
    count: u32,
}

pub(crate) struct Auth {
    directory: PathBuf,
    sessions: Mutex<BTreeMap<String, Session>>,
    attempts: Mutex<BTreeMap<String, Attempt>>,
    hashing: AtomicUsize,
    dummy_hash: String,
}

pub(crate) struct SessionPolicy {
    pub lifetime_ms: u64,
    pub cookie_name: &'static str,
}

impl Auth {
    pub fn open(root: &Path) -> Result<Self, Error> {
        let directory = account_directory(root)?;
        let dummy_hash = hash(&storage::hex(&storage::random::<32>()?))?;
        Ok(Self {
            directory,
            sessions: Mutex::new(BTreeMap::new()),
            attempts: Mutex::new(BTreeMap::new()),
            hashing: AtomicUsize::new(0),
            dummy_hash,
        })
    }

    pub fn login(
        &self,
        email: &str,
        password: &str,
        request: &Request,
        time_ms: u64,
        policy: SessionPolicy,
    ) -> Result<(Json, String), Reply> {
        let email = normalize_email(email).map_err(|_| invalid_credentials())?;
        if password.len() > 1024 {
            return Err(invalid_credentials());
        }
        self.limit(&format!("email:{}", storage::digest(email.as_bytes())), 10, time_ms)?;
        if let Some(peer) = request.peer {
            self.limit(&format!("peer:{peer}"), 50, time_ms)?;
        }
        self.hashing
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| (count < 4).then_some(count + 1))
            .map_err(|_| Reply::error(503, "sign in is busy"))?;
        let guard = HashGuard(&self.hashing);
        let account = self.read(&email).map_err(|_| Reply::error(503, "account storage is unavailable"))?;
        let stored = account.as_ref().map_or(self.dummy_hash.as_str(), |account| &account.password_hash);
        let verified = verify(password, stored);
        drop(guard);
        let account = account.filter(|_| verified).ok_or_else(invalid_credentials)?;
        let token = storage::hex(
            &storage::random::<32>().map_err(|_| Reply::error(503, "session randomness is unavailable"))?,
        );
        let key = storage::digest(token.as_bytes());
        let previous = cookie(request, policy.cookie_name)?;
        let mut sessions = self.sessions.lock().map_err(|_| Reply::error(503, "session storage is busy"))?;
        let now = Instant::now();
        sessions.retain(|_, session| session.expires_ms > time_ms && session.deadline > now);
        if let Some(previous) = previous {
            sessions.remove(&storage::digest(previous.as_bytes()));
        }
        if sessions.len() >= MAX_SESSIONS
            || sessions.values().filter(|session| session.account.id == account.id).count()
                >= MAX_ACCOUNT_SESSIONS
        {
            return Err(Reply::error(429, "session limit reached"));
        }
        let user = account.user();
        sessions.insert(
            key,
            Session {
                account,
                expires_ms: time_ms.saturating_add(policy.lifetime_ms),
                deadline: Instant::now() + Duration::from_millis(policy.lifetime_ms),
                cancelled: Arc::new(AtomicBool::new(false)),
            },
        );
        Ok((user, token))
    }

    pub fn account(
        &self,
        request: &Request,
        time_ms: u64,
        cookie_name: &str,
    ) -> Result<Option<Account>, Reply> {
        self.access(request, time_ms, cookie_name).map(|access| access.map(|access| access.account))
    }

    pub fn access(
        &self,
        request: &Request,
        time_ms: u64,
        cookie_name: &str,
    ) -> Result<Option<Access>, Reply> {
        let Some(token) = cookie(request, cookie_name)? else {
            return Ok(None);
        };
        self.access_for_session(&storage::digest(token.as_bytes()), time_ms)
    }

    pub(crate) fn session_key(request: &Request, cookie_name: &str) -> Result<String, Reply> {
        cookie(request, cookie_name)?
            .map(|token| storage::digest(token.as_bytes()))
            .ok_or_else(|| Reply::error(401, "sign in is required"))
    }

    pub(crate) fn account_for_session(&self, key: &str, time_ms: u64) -> Result<Option<Account>, Reply> {
        self.access_for_session(key, time_ms).map(|access| access.map(|access| access.account))
    }

    fn access_for_session(&self, key: &str, time_ms: u64) -> Result<Option<Access>, Reply> {
        let mut sessions = self.sessions.lock().map_err(|_| Reply::error(503, "session storage is busy"))?;
        let Some(session) = sessions.get(key) else {
            return Ok(None);
        };
        if session.expires_ms <= time_ms || Instant::now() >= session.deadline {
            sessions.remove(key);
            return Ok(None);
        }
        // Removing/replacing an operator-owned account record revokes its sessions.
        let current = self
            .read(&session.account.email)
            .map_err(|_| Reply::error(503, "account storage is unavailable"))?;
        if current.as_ref().is_none_or(|account| {
            account.id != session.account.id || account.password_hash != session.account.password_hash
        }) {
            sessions.remove(key);
            return Ok(None);
        }
        Ok(current.map(|account| Access {
            account,
            identity: key.into(),
            cancelled: session.cancelled.clone(),
            deadline: session.deadline,
        }))
    }

    pub fn logout(&self, request: &Request, cookie_name: &str) -> Result<(), Reply> {
        if let Some(token) = cookie(request, cookie_name)? {
            self.sessions
                .lock()
                .map_err(|_| Reply::error(503, "session storage is busy"))?
                .remove(&storage::digest(token.as_bytes()));
        }
        Ok(())
    }

    fn read(&self, email: &str) -> Result<Option<Account>, Error> {
        if let Some(parent) = self.directory.parent() {
            storage::existing_directory(parent)?;
        }
        storage::existing_directory(&self.directory)?;
        let path = self.directory.join(format!("{}.json", storage::digest(email.as_bytes())));
        let bytes = match storage::read(&path, 4096) {
            Ok(bytes) => bytes,
            Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let value = storage::parse(&bytes)?;
        let get = |key| match value.get(key) {
            Some(Json::String(text)) => Ok(text.clone()),
            _ => Err(Error::Invalid("invalid account record".into())),
        };
        let account = Account {
            id: get("id")?,
            email: get("email")?,
            name: get("name")?,
            password_hash: get("password_hash")?,
            role: match value.get("role") {
                None => Role::User,
                Some(Json::String(role)) => Role::parse(role)?,
                _ => return Err(Error::Invalid("invalid account role".into())),
            },
        };
        if !storage::identifier(&account.id) || account.email != email || !valid_hash(&account.password_hash)
        {
            return Err(Error::Invalid("invalid account record".into()));
        }
        Ok(Some(account))
    }

    fn limit(&self, key: &str, maximum: u32, time_ms: u64) -> Result<(), Reply> {
        let mut attempts = self.attempts.lock().map_err(|_| Reply::error(503, "sign in is busy"))?;
        attempts.retain(|_, attempt| time_ms.saturating_sub(attempt.started_ms) < ATTEMPT_WINDOW_MS);
        if !attempts.contains_key(key) && attempts.len() >= MAX_ATTEMPTS {
            return Err(Reply::error(429, "sign in attempt limit reached"));
        }
        let entry = attempts.entry(key.into()).or_insert(Attempt { started_ms: time_ms, count: 0 });
        if entry.count >= maximum {
            return Err(Reply::error(429, "too many sign in attempts"));
        }
        entry.count += 1;
        Ok(())
    }
}

struct HashGuard<'a>(&'a AtomicUsize);
impl Drop for HashGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

pub(crate) fn create_account(root: &Path, email: &str, name: &str, password: &str) -> Result<Account, Error> {
    let directory = account_directory(root)?;
    let email = normalize_email(email)?;
    if name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err(Error::Invalid("account name must be 1 to 256 visible bytes".into()));
    }
    if password.chars().count() < 12 || password.len() > 1024 {
        return Err(Error::Invalid(
            "password must contain at least 12 characters and at most 1024 bytes".into(),
        ));
    }
    let account = Account {
        id: storage::random_identifier()?,
        email,
        name: name.into(),
        password_hash: hash(password)?,
        role: Role::User,
    };
    storage::create_file(
        &directory.join(format!("{}.json", storage::digest(account.email.as_bytes()))),
        account.record().to_text().as_bytes(),
    )?;
    Ok(account)
}

pub(crate) fn existing_account(root: &Path, email: &str) -> Result<Account, Error> {
    let email = normalize_email(email)?;
    Auth::open(root)?.read(&email)?.ok_or_else(|| Error::Invalid("account does not exist".into()))
}

pub(crate) fn assign_role(root: &Path, email: &str, role: &str) -> Result<Account, Error> {
    let role = Role::parse(role)?;
    let email = normalize_email(email)?;
    let auth = Auth::open(root)?;
    // Separate operator processes must read and replace the same account record
    // in one boundary. Readers observe either complete record after the rename.
    let _lock = desen_store::lock_directory(root, "auth")?;
    let mut account = auth.read(&email)?.ok_or_else(|| Error::Invalid("account does not exist".into()))?;
    account.role = role;
    let path = auth.directory.join(format!("{}.json", storage::digest(email.as_bytes())));
    storage::replace_file(&path, account.record().to_text().as_bytes())?;
    Ok(account)
}

fn account_directory(root: &Path) -> Result<PathBuf, Error> {
    let auth = root.join("auth");
    storage::directory(&auth)?;
    let directory = auth.join("accounts");
    storage::directory(&directory)?;
    Ok(directory)
}

fn normalize_email(email: &str) -> Result<String, Error> {
    let email = email.trim().to_ascii_lowercase();
    if email.len() > 254
        || !email.bytes().all(|byte| byte.is_ascii_graphic())
        || !matches!(email.split('@').collect::<Vec<_>>().as_slice(), [local, domain]
            if !local.is_empty() && !domain.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.'))
    {
        return Err(Error::Invalid("email must be a complete ASCII address".into()));
    }
    Ok(email)
}

fn hash(password: &str) -> Result<String, Error> {
    let salt = SaltString::encode_b64(&storage::random::<16>()?)
        .map_err(|_| Error::Invalid("password salt cannot be encoded".into()))?;
    let params = Params::new(MEMORY_KIB, ITERATIONS, 1, Some(32))
        .map_err(|_| Error::Invalid("invalid password hashing parameters".into()))?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| Error::Invalid("password hashing failed".into()))
}

fn valid_hash(stored: &str) -> bool {
    let Ok(hash) = PasswordHash::new(stored) else {
        return false;
    };
    hash.algorithm.as_str() == "argon2id"
        && hash.version == Some(19)
        && hash.params.get_decimal("m") == Some(MEMORY_KIB)
        && hash.params.get_decimal("t") == Some(ITERATIONS)
        && hash.params.get_decimal("p") == Some(1)
        && hash.salt.is_some()
        && hash.hash.is_some_and(|hash| hash.len() == 32)
}

fn verify(password: &str, stored: &str) -> bool {
    if !valid_hash(stored) {
        return false;
    }
    PasswordHash::new(stored)
        .is_ok_and(|hash| Argon2::default().verify_password(password.as_bytes(), &hash).is_ok())
}

fn invalid_credentials() -> Reply {
    Reply::error(401, "email or password is incorrect")
}

fn cookie<'a>(request: &'a Request, name: &str) -> Result<Option<&'a str>, Reply> {
    let Some(header) = request.headers.get("cookie") else {
        return Ok(None);
    };
    let mut found = None;
    for cookie in header.split(';') {
        let (key, value) =
            cookie.trim().split_once('=').ok_or_else(|| Reply::error(400, "invalid cookie header"))?;
        if key == name {
            if found.is_some()
                || value.len() != 64
                || !value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                return Err(Reply::error(400, "invalid or repeated session cookie"));
            }
            found = Some(value);
        }
    }
    Ok(found)
}
