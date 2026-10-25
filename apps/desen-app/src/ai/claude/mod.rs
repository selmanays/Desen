//! Local-owner subscription access through an unmodified Claude Code binary.
//! See the official SDK control protocol in `protocol`; credentials remain in
//! the binary's isolated profile and are never read or returned by this module.

mod process;
mod protocol;
mod quota;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use desen_core::base::json::{self, Json};

use super::accounts::{AuthContext, Disconnection, Login, LoginPhase};
use super::http::{Availability, Connection, Factory, ProviderStatus};
use super::{Failure, FailureKind, Provider, Transport};
use process::{Permit, Process, Stop};

/// Host-selected bounds. The adapter does not choose an implicit usage quota.
#[derive(Debug, Clone, Copy)]
pub struct ProcessLimits {
    pub processes: usize,
    pub login_flows: usize,
    pub connections: usize,
    pub frame_bytes: usize,
    pub output_bytes: usize,
    pub frames: usize,
    pub operation_timeout: Duration,
    pub login_timeout: Duration,
    pub generation_timeout: Duration,
    pub poll_interval: Duration,
}

pub struct Config {
    pub executable: PathBuf,
    pub root: PathBuf,
    /// The actual authenticated Desen account owning this local OS process.
    pub owner: String,
    pub limits: ProcessLimits,
}

pub struct ClaudeCode(Arc<Inner>);

struct Inner {
    config: Config,
    _process_lock: std::fs::File,
    handles: AtomicUsize,
    closed: AtomicBool,
    children: process::Registry,
    login_workers: Arc<AtomicUsize>,
    state: Mutex<State>,
    #[cfg(test)]
    commit_gate: Mutex<Option<Arc<tests::CommitGate>>>,
    processes: Arc<AtomicUsize>,
    profile_processes: Mutex<BTreeMap<PathBuf, Arc<AtomicUsize>>>,
}

#[derive(Default)]
struct State {
    connections: BTreeMap<String, Arc<Record>>,
    flows: BTreeMap<String, Flow>,
}

struct Record {
    id: String,
    revoked: Arc<AtomicBool>,
    initial_catalog: Mutex<Option<Catalog>>,
}
struct Catalog {
    label: String,
    models: Vec<super::http::Model>,
    deadline: Instant,
}
struct Flow {
    context: AuthContext,
    status: Login,
    cancel: Arc<AtomicBool>,
    connection: String,
    cancel_writes: usize,
    deadline: Instant,
    observed: bool,
    busy: bool,
}

impl ClaudeCode {
    pub fn new(mut config: Config) -> Result<Self, Failure> {
        #[cfg(not(unix))]
        return Err(Failure::new(FailureKind::Unconfigured));
        let limits = config.limits;
        if !crate::storage::identifier(&config.owner)
            || !config.executable.is_absolute()
            || !config.root.is_absolute()
            || [
                limits.processes,
                limits.login_flows,
                limits.connections,
                limits.frame_bytes,
                limits.output_bytes,
                limits.frames,
            ]
            .contains(&0)
            || limits.frame_bytes > limits.output_bytes
            || [
                limits.operation_timeout,
                limits.login_timeout,
                limits.generation_timeout,
                limits.poll_interval,
            ]
            .iter()
            .any(Duration::is_zero)
            || limits.poll_interval > limits.operation_timeout
            || limits.poll_interval > limits.login_timeout
            || limits.poll_interval > limits.generation_timeout
            || [limits.operation_timeout, limits.login_timeout, limits.generation_timeout]
                .iter()
                .any(|duration| Instant::now().checked_add(*duration).is_none())
        {
            return Err(Failure::new(FailureKind::InvalidRequest));
        }
        config.executable = std::fs::canonicalize(&config.executable).map_err(|_| unavailable())?;
        let metadata = std::fs::metadata(&config.executable).map_err(|_| unavailable())?;
        if !metadata.is_file() {
            return Err(unavailable());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = metadata.permissions().mode();
            if mode & 0o111 == 0 || mode & 0o022 != 0 {
                return Err(unavailable());
            }
        }
        config.root = crate::storage::root(&config.root).map_err(|_| unavailable())?;
        let lock_path = config.root.join("connection.lock");
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
            #[cfg(target_os = "macos")]
            options.custom_flags(0x100 | 0x4);
            #[cfg(target_os = "linux")]
            options.custom_flags(0x20000 | 0x800);
        }
        let process_lock = options.open(&lock_path).map_err(|_| unavailable())?;
        crate::storage::read(&lock_path, 0).map_err(|_| unavailable())?;
        process_lock.try_lock().map_err(|_| unavailable())?;
        let owner = config.root.join("owner");
        if owner.try_exists().map_err(|_| unavailable())? {
            if crate::storage::read(&owner, 1024).map_err(|_| unavailable())? != config.owner.as_bytes() {
                return Err(Failure::new(FailureKind::Permission));
            }
        } else {
            crate::storage::create_file(&owner, config.owner.as_bytes()).map_err(|_| unavailable())?;
        }
        for path in
            [config.root.join("profiles"), config.root.join("connections"), config.root.join("revoked")]
        {
            crate::storage::directory(&path).map_err(|_| unavailable())?;
        }
        let mut state = State::default();
        for entry in std::fs::read_dir(config.root.join("connections")).map_err(|_| unavailable())? {
            let entry = entry.map_err(|_| unavailable())?;
            let name = entry.file_name().into_string().map_err(|_| unavailable())?;
            if name.starts_with(".pending-") {
                continue;
            }
            let id = name.strip_suffix(".json").filter(|id| identifier(id)).ok_or_else(unavailable)?;
            if revoked(&config.root, id)? {
                continue;
            }
            if state.connections.len() >= limits.connections {
                return Err(Failure::new(FailureKind::ResourceLimit));
            }
            let bytes = crate::storage::read(&entry.path(), 4096).map_err(|_| unavailable())?;
            let record = json::parse_bytes(&bytes).map_err(|_| unavailable())?;
            let label = string(&record, "label")?;
            if string(&record, "id")? != id || !valid_text(label, 1024) {
                return Err(unavailable());
            }
            let profile = config.root.join("profiles").join(id);
            crate::storage::existing_directory(&profile).map_err(|_| unavailable())?;
            state.connections.insert(
                id.into(),
                Arc::new(Record {
                    id: id.into(),
                    revoked: Arc::new(AtomicBool::new(false)),
                    initial_catalog: Mutex::new(None),
                }),
            );
        }
        Ok(Self(Arc::new(Inner {
            config,
            _process_lock: process_lock,
            handles: AtomicUsize::new(1),
            closed: AtomicBool::new(false),
            children: process::Registry::default(),
            login_workers: Arc::new(AtomicUsize::new(0)),
            state: Mutex::new(state),
            #[cfg(test)]
            commit_gate: Mutex::new(None),
            processes: Arc::new(AtomicUsize::new(0)),
            profile_processes: Mutex::new(BTreeMap::new()),
        })))
    }

    fn owner(&self, account: &str) -> Result<(), Failure> {
        if account == self.0.config.owner { Ok(()) } else { Err(Failure::new(FailureKind::Permission)) }
    }

    fn record(&self, account: &str, id: &str) -> Result<Arc<Record>, Failure> {
        self.owner(account)?;
        let state = self.0.state.lock().map_err(|_| unavailable())?;
        state
            .connections
            .get(id)
            .filter(|record| !record.revoked.load(Ordering::Acquire))
            .cloned()
            .ok_or_else(|| Failure::new(FailureKind::Missing))
    }
}

impl Factory for ClaudeCode {
    fn quotas(&self, context: &AuthContext) -> Result<Vec<super::quota::Account>, Failure> {
        quota::collect(self, context)
    }

    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        self.owner(account)?;
        Ok(vec![ProviderStatus { provider: Provider::Claude, availability: Availability::Ready }])
    }

    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        self.owner(account)?;
        let records =
            self.0.state.lock().map_err(|_| unavailable())?.connections.values().cloned().collect::<Vec<_>>();
        records
            .into_iter()
            .map(|record| {
                let catalog = record.initial_catalog.lock().map_err(|_| unavailable())?.take();
                if let Some(catalog) = catalog.filter(|catalog| Instant::now() < catalog.deadline) {
                    if record.revoked.load(Ordering::Acquire) {
                        return Err(Failure::new(FailureKind::Missing));
                    }
                    return Ok(Connection {
                        id: record.id.clone(),
                        label: catalog.label,
                        provider: Provider::Claude,
                        models: catalog.models,
                        revoked: Some(record.revoked.clone()),
                    });
                }
                let stop = connection_stop(&self.0, &record);
                let profile = self.0.config.root.join("profiles").join(&record.id);
                let label = authentication(&self.0, &profile, stop.clone())?;
                let (_, models) = protocol::Conversation::initialize(&self.0, &profile, stop, None)?;
                if record.revoked.load(Ordering::Acquire) {
                    return Err(Failure::new(FailureKind::Missing));
                }
                Ok(Connection {
                    id: record.id.clone(),
                    label,
                    provider: Provider::Claude,
                    models,
                    revoked: Some(record.revoked.clone()),
                })
            })
            .collect()
    }

    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        let record = self.record(account, connection)?;
        Ok(Box::new(protocol::ClaudeTransport::new(self.0.clone(), record)))
    }

    fn begin_login(&self, context: AuthContext, provider: Provider) -> Result<Login, Failure> {
        self.owner(&context.account)?;
        context.require_active()?;
        if provider != Provider::Claude {
            return Err(Failure::new(FailureKind::Unconfigured));
        }
        // Reserve process and future connection capacity before publishing a
        // pending flow. No network/process operation runs under the state lock.
        let permit = Permit::acquire(&self.0.processes, self.0.config.limits.processes)?;
        let worker_permit = Permit::acquire(&self.0.login_workers, self.0.config.limits.login_flows)?;
        let deadline = context.deadline.min(Instant::now() + self.0.config.limits.login_timeout);
        let id = new_id()?;
        let connection = new_id()?;
        let cancel = Arc::new(AtomicBool::new(false));
        let status = Login {
            id: id.clone(),
            provider,
            phase: LoginPhase::Pending,
            authorization_url: None,
            user_code: None,
            connection: None,
            failure: None,
        };
        {
            let mut state = self.0.state.lock().map_err(|_| unavailable())?;
            state.flows.retain(|_, flow| {
                flow.busy
                    || flow.cancel_writes != 0
                    || flow.status.phase == LoginPhase::Pending
                    || !(flow.observed || !flow.context.is_active() || Instant::now() >= flow.deadline)
            });
            let pending =
                state.flows.values().filter(|flow| flow.status.phase == LoginPhase::Pending).count();
            if state.flows.len() >= self.0.config.limits.login_flows
                || state.connections.len() + pending >= self.0.config.limits.connections
            {
                return Err(Failure::new(FailureKind::ResourceLimit));
            }
            context.require_active()?;
            state.flows.insert(
                id.clone(),
                Flow {
                    context: context.clone(),
                    status: status.clone(),
                    cancel: cancel.clone(),
                    connection: connection.clone(),
                    cancel_writes: 0,
                    deadline,
                    observed: false,
                    busy: true,
                },
            );
        }
        let inner = self.0.clone();
        let flow_id = id.clone();
        let spawned = std::thread::Builder::new().name("claude-login".into()).spawn(move || {
            let _worker_permit = worker_permit;
            let stop = Stop {
                flags: vec![context.cancelled.clone()],
                deadline,
                auth_deadline: Some(context.deadline),
                cancelled: Some(cancel.clone()),
                lease: None,
            };
            let result = (|| {
                let profile = process::prepare_profile(&inner.config.root, &connection)?;
                let mut child = Process::spawn_reserved(
                    &inner,
                    &profile,
                    &["auth".into(), "login".into(), "--claudeai".into()],
                    stop.clone(),
                    false,
                    permit,
                )?;
                if !child.wait()?.success() {
                    return Err(Failure::new(FailureKind::Reauthentication));
                }
                drop(child);
                let label = authentication(&inner, &profile, stop.clone())?;
                // Read the actual SDK catalog before claiming a usable
                // connection. Missing protocol/catalog support is an error.
                let catalog_deadline =
                    stop.deadline.min(Instant::now() + inner.config.limits.operation_timeout);
                let (_, models) = protocol::Conversation::initialize(&inner, &profile, stop, None)?;
                Ok(Catalog { label, models, deadline: catalog_deadline })
            })();
            // Durability never holds the metadata mutex. Cancellation and
            // status remain available while the filesystem flushes this record.
            let can_stage = inner.state.lock().ok().is_some_and(|state| {
                state.flows.get(&flow_id).is_some_and(|flow| login_active(&inner, flow))
            });
            let result = if can_stage {
                result.and_then(|catalog| {
                    stage_record(&inner, &connection, &catalog.label)?;
                    Ok(catalog)
                })
            } else {
                Err(Failure::new(FailureKind::Reauthentication))
            };
            let mut connected = false;
            if let Ok(mut state) = inner.state.lock() {
                let active = state.flows.get(&flow_id).is_some_and(|flow| login_active(&inner, flow));
                if active && let Ok(catalog) = result {
                    state.connections.insert(
                        connection.clone(),
                        Arc::new(Record {
                            id: connection.clone(),
                            revoked: Arc::new(AtomicBool::new(false)),
                            initial_catalog: Mutex::new(Some(catalog)),
                        }),
                    );
                    if let Some(flow) = state.flows.get_mut(&flow_id) {
                        flow.status.phase = LoginPhase::Connected;
                        flow.status.connection = Some(connection.clone());
                    }
                    connected = true;
                } else if let Some(flow) = state.flows.get_mut(&flow_id)
                    && flow.status.phase == LoginPhase::Pending
                {
                    flow.status.phase = if active { LoginPhase::Failed } else { LoginPhase::Cancelled };
                    flow.status.failure = active.then(|| result.err().unwrap_or_else(unavailable));
                }
            }
            if !connected {
                // A durable tombstone wins over an interrupted rollback on
                // restart. Only this flow's random connection file is removed.
                let _ = revoke(&inner.config.root, &connection);
                let _ = unlink_connection(&inner.config.root, &connection);
                cleanup_profile(&inner, &connection);
            }
            let clear = if let Ok(mut state) = inner.state.lock() {
                if let Some(flow) = state.flows.get_mut(&flow_id) {
                    flow.busy = false;
                    !connected && flow.cancel_writes == 0
                } else {
                    false
                }
            } else {
                false
            };
            if clear {
                clear_revocation(&inner.config.root, &connection);
            }
        });
        if spawned.is_err() {
            if let Ok(mut state) = self.0.state.lock() {
                state.flows.remove(&id);
            }
            return Err(unavailable());
        }
        Ok(status)
    }

    fn login_status(&self, context: &AuthContext, id: &str) -> Result<Login, Failure> {
        self.owner(&context.account)?;
        context.require_active()?;
        let (status, expired) = {
            let mut state = self.0.state.lock().map_err(|_| unavailable())?;
            let flow = state
                .flows
                .get_mut(id)
                .filter(|flow| flow.context.session == context.session)
                .ok_or_else(|| Failure::new(FailureKind::Missing))?;
            let expired = (!flow.context.is_active() || Instant::now() >= flow.deadline)
                && flow.status.phase == LoginPhase::Pending;
            if expired {
                flow.cancel.store(true, Ordering::Release);
                flow.status.phase = LoginPhase::Cancelled;
            }
            if flow.status.phase != LoginPhase::Pending {
                flow.observed = true;
            }
            (flow.status.clone(), expired)
        };
        if expired {
            self.cancel_login(context, id)?;
        }
        Ok(status)
    }

    fn cancel_login(&self, context: &AuthContext, id: &str) -> Result<(), Failure> {
        self.owner(&context.account)?;
        context.require_active()?;
        let connection = {
            let mut state = self.0.state.lock().map_err(|_| unavailable())?;
            let flow = state
                .flows
                .get_mut(id)
                .filter(|flow| flow.context.session == context.session)
                .ok_or_else(|| Failure::new(FailureKind::Missing))?;
            if flow.status.phase == LoginPhase::Connected {
                return Err(Failure::new(FailureKind::InvalidState));
            }
            flow.cancel.store(true, Ordering::Release);
            if flow.status.phase == LoginPhase::Pending {
                flow.status.phase = LoginPhase::Cancelled;
            }
            flow.cancel_writes += 1;
            flow.connection.clone()
        };
        let result = revoke(&self.0.config.root, &connection);
        let clear = if let Ok(mut state) = self.0.state.lock() {
            if let Some(flow) = state.flows.get_mut(id) {
                flow.cancel_writes = flow.cancel_writes.saturating_sub(1);
                !flow.busy && flow.cancel_writes == 0
            } else {
                false
            }
        } else {
            false
        };
        if clear {
            clear_revocation(&self.0.config.root, &connection);
        }
        result
    }

    fn disconnect(&self, account: &str, connection: &str) -> Result<Disconnection, Failure> {
        self.owner(account)?;
        let record = {
            let mut state = self.0.state.lock().map_err(|_| unavailable())?;
            let record = state
                .connections
                .get(connection)
                .cloned()
                .ok_or_else(|| Failure::new(FailureKind::Missing))?;
            record.revoked.store(true, Ordering::Release);
            state.connections.remove(connection);
            for flow in
                state.flows.values_mut().filter(|flow| flow.status.connection.as_deref() == Some(connection))
            {
                flow.status.phase = LoginPhase::Cancelled;
                flow.status.connection = None;
                flow.cancel.store(true, Ordering::Release);
            }
            record
        };
        // Local access stops before any disk/provider operation. Tombstones
        // remain authoritative if the durable unlink cannot complete.
        let durable = revoke(&self.0.config.root, &record.id)
            .and_then(|()| unlink_connection(&self.0.config.root, &record.id));
        cleanup_profile(&self.0, &record.id);
        durable?;
        clear_revocation(&self.0.config.root, &record.id);
        // A local CLI exit cannot prove that the provider revoked every grant.
        Ok(Disconnection { remote_confirmed: false })
    }
}

fn connection_stop(inner: &Inner, record: &Record) -> Stop {
    Stop {
        flags: vec![record.revoked.clone()],
        deadline: Instant::now() + inner.config.limits.operation_timeout,
        auth_deadline: None,
        cancelled: None,
        lease: None,
    }
}

fn authentication(inner: &Inner, profile: &std::path::Path, stop: Stop) -> Result<String, Failure> {
    let mut process =
        Process::spawn(inner, profile, &["auth".into(), "status".into(), "--json".into()], stop, true)?;
    let bytes = process.collect()?;
    if !process.wait()?.success() {
        return Err(Failure::new(FailureKind::Reauthentication));
    }
    let value = json::parse_bytes(&bytes).map_err(|_| unavailable())?;
    if value.get("loggedIn") != Some(&Json::Bool(true)) || value.get("authMethod") != Some(&text("claude.ai"))
    {
        return Err(Failure::new(FailureKind::Reauthentication));
    }
    subscription_route(&value)?;
    let label = string(&value, "email")?;
    if !valid_text(label, 1024) {
        return Err(unavailable());
    }
    Ok(label.into())
}

fn subscription_route(value: &Json) -> Result<(), Failure> {
    // Console-managed keys may also be labelled authMethod "claude.ai".
    // Independent provider/key-source fields must agree with this route.
    if value.get("apiProvider") != Some(&text("firstParty"))
        || value.get("apiKeySource").is_some_and(|source| source != &Json::Null && source != &text("none"))
        || value
            .get("tokenSource")
            .is_some_and(|source| source != &Json::Null && source != &text("claude.ai"))
    {
        return Err(Failure::new(FailureKind::Permission));
    }
    Ok(())
}

fn new_id() -> Result<String, Failure> {
    Ok(format!("claude-{}", crate::storage::random_identifier().map_err(|_| unavailable())?))
}
fn identifier(value: &str) -> bool {
    value.strip_prefix("claude-").is_some_and(|id| {
        id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    })
}
fn valid_text(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
}
fn unavailable() -> Failure {
    Failure::new(FailureKind::Unavailable)
}
fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}
fn text(value: &str) -> Json {
    Json::String(value.into())
}
fn string<'a>(value: &'a Json, key: &str) -> Result<&'a str, Failure> {
    match value.get(key) {
        Some(Json::String(value)) => Ok(value),
        _ => Err(unavailable()),
    }
}

fn cleanup_profile(inner: &Inner, id: &str) {
    let profile = inner.config.root.join("profiles").join(id);
    let deadline = Instant::now() + inner.config.limits.operation_timeout;
    loop {
        let active = inner.profile_processes.lock().map_or(true, |profiles| {
            profiles.get(&profile).is_some_and(|count| count.load(Ordering::Acquire) != 0)
        });
        if !active {
            break;
        }
        // Never race a still-exiting CLI writing into its private profile.
        // A timed-out cleanup leaves the grant locally inaccessible; it does
        // not claim confirmed provider revocation.
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(inner.config.limits.poll_interval);
    }
    let stop = Stop { flags: vec![], deadline, auth_deadline: None, cancelled: None, lease: None };
    if !inner.closed.load(Ordering::Acquire)
        && let Ok(mut process) =
            Process::spawn(inner, &profile, &["auth".into(), "logout".into()], stop, false)
    {
        let _ = process.wait();
    }
    // Only this adapter-created, unshared profile is removed. Its credential
    // files are never opened or parsed by Desen. Revoked workers cannot reuse it.
    let _ = std::fs::remove_dir_all(&profile);
    if let Ok(mut profiles) = inner.profile_processes.lock()
        && profiles.get(&profile).is_some_and(|count| count.load(Ordering::Acquire) == 0)
    {
        profiles.remove(&profile);
    }
}

impl Clone for ClaudeCode {
    fn clone(&self) -> Self {
        self.0.handles.fetch_add(1, Ordering::AcqRel);
        Self(self.0.clone())
    }
}

impl Drop for ClaudeCode {
    fn drop(&mut self) {
        if self.0.handles.fetch_sub(1, Ordering::AcqRel) != 1 {
            return;
        }
        self.0.closed.store(true, Ordering::Release);
        if let Ok(mut state) = self.0.state.lock() {
            for flow in state.flows.values_mut() {
                if flow.status.phase == LoginPhase::Pending {
                    flow.cancel.store(true, Ordering::Release);
                    flow.status.phase = LoginPhase::Cancelled;
                }
            }
            for record in state.connections.values() {
                record.revoked.store(true, Ordering::Release);
            }
        }
        self.0.children.shutdown();
        let deadline = Instant::now() + self.0.config.limits.operation_timeout;
        while self.0.login_workers.load(Ordering::Acquire) != 0 && Instant::now() < deadline {
            // A login in the spawn/registration boundary also observes closed;
            // repeated shutdown covers that boundary before this owner exits.
            self.0.children.shutdown();
            std::thread::sleep(self.0.config.limits.poll_interval);
        }
    }
}

fn login_active(inner: &Inner, flow: &Flow) -> bool {
    !inner.closed.load(Ordering::Acquire)
        && flow.status.phase == LoginPhase::Pending
        && Instant::now() < flow.deadline
        && flow.context.is_active()
        && !flow.cancel.load(Ordering::Acquire)
}

fn connection_path(root: &std::path::Path, id: &str) -> PathBuf {
    root.join("connections").join(format!("{id}.json"))
}
fn revoked(root: &std::path::Path, id: &str) -> Result<bool, Failure> {
    let path = root.join("revoked").join(id);
    if !path.try_exists().map_err(|_| unavailable())? {
        return Ok(false);
    }
    crate::storage::read(&path, 0).map_err(|_| unavailable())?;
    Ok(true)
}
fn revoke(root: &std::path::Path, id: &str) -> Result<(), Failure> {
    if revoked(root, id)? {
        return Ok(());
    }
    match crate::storage::create_file(&root.join("revoked").join(id), b"") {
        Ok(()) => Ok(()),
        Err(_) if revoked(root, id)? => Ok(()),
        Err(_) => Err(unavailable()),
    }
}
fn unlink_durable(path: &std::path::Path) -> Result<(), Failure> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(unavailable()),
    }
    let parent = path.parent().ok_or_else(unavailable)?;
    std::fs::File::open(parent).and_then(|parent| parent.sync_all()).map_err(|_| unavailable())
}
fn unlink_connection(root: &std::path::Path, id: &str) -> Result<(), Failure> {
    unlink_durable(&connection_path(root, id))
}
fn clear_revocation(root: &std::path::Path, id: &str) {
    // Remove the marker only after the connection's absence is durable and no
    // in-flight enrollment can create it again (the caller owns that guard).
    if unlink_connection(root, id).is_ok() {
        let _ = unlink_durable(&root.join("revoked").join(id));
    }
}

fn stage_record(inner: &Inner, id: &str, label: &str) -> Result<(), Failure> {
    let record = object(vec![("id", text(id)), ("label", text(label))]);
    crate::storage::create_file(&connection_path(&inner.config.root, id), record.to_text().as_bytes())
        .map_err(|_| unavailable())?;
    #[cfg(test)]
    {
        let gate = inner.commit_gate.lock().map_err(|_| unavailable())?.clone();
        if let Some(gate) = gate {
            gate.after_persist();
        }
    }
    Ok(())
}
