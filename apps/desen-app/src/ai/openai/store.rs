use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};

use super::{Failure, FailureKind, Json, fail, number, object, parse, random_id, text, text_at, unix_time};

#[derive(Clone)]
pub(super) struct Tokens {
    pub access: String,
    pub refresh: String,
    pub identity: String,
    pub scopes: String,
    pub expires: u64,
    pub earliest_refresh: Option<Json>,
}

impl Tokens {
    pub fn direct(&self) -> bool {
        self.scopes.split_ascii_whitespace().any(|scope| scope == "chatgpt.tokens.use.direct")
    }
}

#[derive(Clone)]
pub(super) struct Registration {
    pub id: String,
    pub client: String,
    pub subject: String,
    pub label: String,
    pub nonce: String,
    pub tokens: Option<Tokens>,
    pub version: u64,
    pub cancelled: Arc<AtomicBool>,
}

pub(super) struct State {
    pub registration: Option<Registration>,
    pub issued: Option<String>,
    pub refreshing: bool,
}

pub(super) struct Store {
    root: PathBuf,
    owner: String,
    limit: usize,
    pub host: String,
    pub state: Mutex<State>,
    pub changed: Condvar,
    // Disk updates serialize independently of the metadata lock. No network
    // operation holds either lock, and disconnect can signal cancellation first.
    writer: Mutex<()>,
    _process_lock: File,
}

impl Store {
    pub fn open(root: &Path, owner: &str, limit: usize) -> Result<Self, Failure> {
        crate::storage::directory(root).map_err(|_| fail(FailureKind::Unavailable))?;
        let lock_path = root.join("connection.lock");
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        private_options(&mut options);
        let process_lock = options.open(&lock_path).map_err(|_| fail(FailureKind::Unavailable))?;
        crate::storage::read(&lock_path, 0).map_err(|_| fail(FailureKind::Unavailable))?;
        process_lock.try_lock().map_err(|_| fail(FailureKind::Unavailable))?;
        let host_path = root.join("host.json");
        let host = if host_path.try_exists().map_err(|_| fail(FailureKind::Unavailable))? {
            let value =
                parse(&crate::storage::read(&host_path, limit).map_err(|_| fail(FailureKind::Unavailable))?)?;
            if text_at(&value, "owner")? != owner {
                return Err(fail(FailureKind::Permission));
            }
            let host = text_at(&value, "host")?;
            if !host.starts_with("urn:uuid:") || host.len() != 45 {
                return Err(fail(FailureKind::Unavailable));
            }
            host.to_owned()
        } else {
            let mut bytes = crate::storage::random::<16>().map_err(|_| fail(FailureKind::Unavailable))?;
            bytes[6] = (bytes[6] & 15) | 64;
            bytes[8] = (bytes[8] & 63) | 128;
            let hex = crate::storage::hex(&bytes);
            let host = format!(
                "urn:uuid:{}-{}-{}-{}-{}",
                &hex[..8],
                &hex[8..12],
                &hex[12..16],
                &hex[16..20],
                &hex[20..]
            );
            let value = object(vec![("owner", text(owner)), ("host", text(&host))]);
            if value.to_text().len() > limit {
                return Err(fail(FailureKind::ResourceLimit));
            }
            crate::storage::create_file(&host_path, value.to_text().as_bytes())
                .map_err(|_| fail(FailureKind::Unavailable))?;
            host
        };
        let path = root.join("connection.json");
        let registration = if path.try_exists().map_err(|_| fail(FailureKind::Unavailable))? {
            let value =
                parse(&crate::storage::read(&path, limit).map_err(|_| fail(FailureKind::Unavailable))?)?;
            if text_at(&value, "owner")? != owner {
                return Err(fail(FailureKind::Permission));
            }
            Some(decode(&value)?)
        } else {
            None
        };
        let path = root.join("issued-client.json");
        let issued = if path.try_exists().map_err(|_| fail(FailureKind::Unavailable))? {
            let value =
                parse(&crate::storage::read(&path, limit).map_err(|_| fail(FailureKind::Unavailable))?)?;
            if text_at(&value, "owner")? != owner {
                return Err(fail(FailureKind::Permission));
            }
            let client = text_at(&value, "client")?.to_owned();
            if client == "dynamic_agent_client" || client.len() > 256 {
                return Err(fail(FailureKind::Unavailable));
            }
            if registration.as_ref().is_some_and(|record| record.client != client) {
                return Err(fail(FailureKind::Unavailable));
            }
            Some(client)
        } else {
            registration.as_ref().map(|record| record.client.clone())
        };
        Ok(Self {
            root: root.to_owned(),
            owner: owner.into(),
            limit,
            host,
            state: Mutex::new(State { registration, issued, refreshing: false }),
            changed: Condvar::new(),
            writer: Mutex::new(()),
            _process_lock: process_lock,
        })
    }

    pub fn registration(&self) -> Result<Option<Registration>, Failure> {
        self.state.lock().map(|state| state.registration.clone()).map_err(|_| fail(FailureKind::Unavailable))
    }

    pub fn issued(&self) -> Result<Option<String>, Failure> {
        self.state.lock().map(|state| state.issued.clone()).map_err(|_| fail(FailureKind::Unavailable))
    }

    /// Save the real callback-issued client before exchanging its one-time
    /// code. This record intentionally has no claimed provider subject.
    pub fn issue(&self, client: &str, expected: Option<&str>) -> Result<(), Failure> {
        let _writer = self.writer.lock().map_err(|_| fail(FailureKind::Unavailable))?;
        {
            let mut state = self.state.lock().map_err(|_| fail(FailureKind::Unavailable))?;
            if state.issued.as_deref() != expected {
                return Err(fail(FailureKind::InvalidState));
            }
            state.issued = Some(client.into());
        }
        let value = object(vec![("owner", text(&self.owner)), ("client", text(client))]);
        atomic(&self.root.join("issued-client.json"), value.to_text().as_bytes(), self.limit)
    }

    pub fn install(&self, registration: Registration, expected: Option<u64>) -> Result<(), Failure> {
        if encode(&registration, &self.owner).to_text().len() > self.limit {
            return Err(fail(FailureKind::ResourceLimit));
        }
        {
            let mut state = self.state.lock().map_err(|_| fail(FailureKind::Unavailable))?;
            if state.registration.as_ref().map(|record| record.version) != expected
                || state.issued.as_deref() != Some(registration.client.as_str())
            {
                return Err(fail(FailureKind::InvalidState));
            }
            if let Some(previous) = &state.registration {
                previous.cancelled.store(true, Ordering::Release);
            }
            state.registration = Some(registration);
        }
        self.persist()
    }

    pub fn disable(&self, id: &str) -> Result<Registration, Failure> {
        self.disable_version(id, None)
    }

    pub fn disable_version(&self, id: &str, version: Option<u64>) -> Result<Registration, Failure> {
        let previous = {
            let mut state = self.state.lock().map_err(|_| fail(FailureKind::Unavailable))?;
            let current = state
                .registration
                .as_mut()
                .filter(|current| {
                    current.id == id && version.is_none_or(|version| current.version == version)
                })
                .ok_or_else(|| fail(FailureKind::Missing))?;
            let previous = current.clone();
            current.cancelled.store(true, Ordering::Release);
            current.tokens = None;
            current.version = current.version.checked_add(1).ok_or_else(|| fail(FailureKind::Unavailable))?;
            previous
        };
        self.changed.notify_all();
        self.persist()?;
        Ok(previous)
    }

    pub fn persist(&self) -> Result<(), Failure> {
        let _writer = self.writer.lock().map_err(|_| fail(FailureKind::Unavailable))?;
        let registration = self.registration()?.ok_or_else(|| fail(FailureKind::Missing))?;
        let encoded = encode(&registration, &self.owner).to_text();
        if encoded.len() > self.limit {
            return Err(fail(FailureKind::ResourceLimit));
        }
        let path = self.root.join("connection.json");
        let result = atomic(&path, encoded.as_bytes(), self.limit);
        if result.is_err()
            && let Ok(mut state) = self.state.lock()
            && let Some(current) = &mut state.registration
        {
            current.cancelled.store(true, Ordering::Release);
            current.tokens = None;
        }
        result
    }
}

fn atomic(path: &Path, bytes: &[u8], limit: usize) -> Result<(), Failure> {
    if bytes.len() > limit {
        return Err(fail(FailureKind::ResourceLimit));
    }
    if !path.try_exists().map_err(|_| fail(FailureKind::Unavailable))? {
        return crate::storage::create_file(path, bytes).map_err(|_| fail(FailureKind::Unavailable));
    }
    crate::storage::read(path, limit).map_err(|_| fail(FailureKind::Unavailable))?;
    let parent = path.parent().ok_or_else(|| fail(FailureKind::Unavailable))?;
    crate::storage::existing_directory(parent).map_err(|_| fail(FailureKind::Unavailable))?;
    let temporary = parent.join(format!(".pending-{}", random_id()?));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    private_options(&mut options);
    let result = (|| {
        let mut file = options.open(&temporary).map_err(|_| fail(FailureKind::Unavailable))?;
        file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|_| fail(FailureKind::Unavailable))?;
        fs::rename(&temporary, path).map_err(|_| fail(FailureKind::Unavailable))?;
        File::open(parent).and_then(|file| file.sync_all()).map_err(|_| fail(FailureKind::Unavailable))
    })();
    let _ = fs::remove_file(temporary);
    result
}

fn private_options(options: &mut OpenOptions) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
        #[cfg(target_os = "macos")]
        options.custom_flags(0x100 | 0x4);
        #[cfg(target_os = "linux")]
        options.custom_flags(0x20000 | 0x800);
    }
}

fn encode(record: &Registration, owner: &str) -> Json {
    object(vec![
        ("owner", text(owner)),
        ("id", text(&record.id)),
        ("client", text(&record.client)),
        ("subject", text(&record.subject)),
        ("label", text(&record.label)),
        ("nonce", text(&record.nonce)),
        ("version", number(record.version)),
        (
            "tokens",
            record.tokens.as_ref().map_or(Json::Null, |tokens| {
                object(vec![
                    ("access", text(&tokens.access)),
                    ("refresh", text(&tokens.refresh)),
                    ("identity", text(&tokens.identity)),
                    ("scopes", text(&tokens.scopes)),
                    ("expires", number(tokens.expires)),
                    ("earliest_refresh", tokens.earliest_refresh.clone().unwrap_or(Json::Null)),
                ])
            }),
        ),
    ])
}

pub(super) fn decode(value: &Json) -> Result<Registration, Failure> {
    let id = text_at(value, "id")?.to_owned();
    if !super::valid_id(&id) {
        return Err(fail(FailureKind::Unavailable));
    }
    let tokens = match value.get("tokens") {
        Some(Json::Null) => None,
        Some(tokens) => Some(Tokens {
            access: text_at(tokens, "access")?.into(),
            refresh: stored_text(tokens, "refresh")?.into(),
            identity: text_at(tokens, "identity")?.into(),
            scopes: stored_text(tokens, "scopes")?.into(),
            expires: super::integer(tokens, "expires")?,
            earliest_refresh: tokens.get("earliest_refresh").cloned(),
        }),
        _ => return Err(fail(FailureKind::Unavailable)),
    };
    let client = text_at(value, "client")?.to_owned();
    if client == "dynamic_agent_client" {
        return Err(fail(FailureKind::Unavailable));
    }
    let _ = unix_time()?;
    Ok(Registration {
        id,
        client,
        subject: text_at(value, "subject")?.into(),
        label: text_at(value, "label")?.into(),
        nonce: text_at(value, "nonce")?.into(),
        version: super::integer(value, "version")?,
        cancelled: Arc::new(AtomicBool::new(tokens.is_none())),
        tokens,
    })
}

fn stored_text<'a>(value: &'a Json, key: &str) -> Result<&'a str, Failure> {
    match value.get(key) {
        Some(Json::String(value)) => Ok(value),
        _ => Err(fail(FailureKind::Unavailable)),
    }
}
