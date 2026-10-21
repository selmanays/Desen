//! Development shell bridge for the real App's Store requests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use desen_frame::{DataPart, DataReply, File, ReplyValue, Request, StoreOperation};
use desen_store::{Files, Revision, Store};

pub struct Bridge {
    path: PathBuf,
    store: Option<Store>,
    token: String,
    pub writes: usize,
}

impl Bridge {
    pub fn new(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            std::fs::create_dir_all(path).map_err(|error| error.to_string())?;
        }
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        Ok(Self { path, store: None, token: format!("authoring-store-{}", std::process::id()), writes: 0 })
    }

    pub fn open(&mut self, request: u64) -> Result<DataReply, String> {
        self.store = Store::open_if_present(&self.path).map_err(|error| error.to_string())?;
        let value = match &self.store {
            Some(store) => self.read(store, None)?,
            None => {
                let archive = desen_core::base::archive::archive_folder(&self.path.join("desen.package"))
                    .map_err(|error| error.to_string())?;
                let files =
                    archive.into_entries().into_iter().map(|entry| (entry.path, entry.bytes)).collect();
                ReplyValue::Record(vec![("files".into(), file_values(files))])
            }
        };
        Ok(DataReply { request, part: DataPart::End { value } })
    }

    pub fn handle(&mut self, request: &Request) -> Result<DataReply, String> {
        let Request::Store { id, operation, store, prefix, revision, label, files } = request else {
            return Err("expected a Store request".into());
        };
        if *operation == StoreOperation::Open {
            return self.open(*id);
        }
        let snapshot = || files.iter().map(|file| (file.path.clone(), file.bytes.clone())).collect::<Files>();
        let value = if *operation == StoreOperation::Create {
            let prefix = prefix.as_deref().ok_or("Store create has no content prefix")?;
            let store =
                Store::create(&self.path, prefix, &snapshot(), now()?).map_err(|error| error.to_string())?;
            let value = self.receipt(&store, store.receipt());
            self.store = Some(store);
            self.writes += 1;
            value
        } else {
            if store.as_deref() != Some(&self.token) {
                return Err("unknown Store capability".into());
            }
            if *operation == StoreOperation::Write {
                let store = self.store.as_mut().ok_or("no opened Store")?;
                let revision = store
                    .write(
                        revision.as_deref().ok_or("Store write has no base revision")?,
                        &snapshot(),
                        label.as_deref(),
                        now()?,
                    )
                    .map_err(|error| error.to_string())?;
                self.writes += 1;
                let store = self.store.as_ref().ok_or("no opened Store")?;
                self.receipt(store, &revision)
            } else {
                let store = self.store.as_ref().ok_or("no opened Store")?;
                match operation {
                    StoreOperation::Read => self.read(store, revision.as_deref())?,
                    StoreOperation::History => ReplyValue::List(
                        store
                            .history_limited(4096, 16 * 1024 * 1024)
                            .map_err(|error| error.to_string())?
                            .iter()
                            .map(|revision| self.receipt(store, revision))
                            .collect(),
                    ),
                    StoreOperation::Export => {
                        return Err("authoring needs an explicit export destination".into());
                    }
                    _ => return Err("unsupported Store request".into()),
                }
            }
        };
        Ok(DataReply { request: *id, part: DataPart::End { value } })
    }

    fn receipt(&self, store: &Store, revision: &Revision) -> ReplyValue {
        ReplyValue::Record(vec![
            ("store".into(), ReplyValue::Text(self.token.clone())),
            ("location".into(), ReplyValue::Text(store.root().display().to_string())),
            ("prefix".into(), ReplyValue::Text(revision.prefix.clone())),
            ("revision".into(), ReplyValue::Text(revision.id.clone())),
            ("time".into(), ReplyValue::Number(revision.time_ms as f64)),
            (
                "label".into(),
                revision.label.as_ref().map_or(ReplyValue::None, |label| ReplyValue::Text(label.clone())),
            ),
        ])
    }

    fn read(&self, store: &Store, revision: Option<&str>) -> Result<ReplyValue, String> {
        let receipt = match revision {
            Some(id) => store
                .history_limited(4096, 16 * 1024 * 1024)
                .map_err(|error| error.to_string())?
                .into_iter()
                .find(|revision| revision.id == id)
                .ok_or("revision was not found")?,
            None => store.receipt().clone(),
        };
        let files = store.read(Some(&receipt.id)).map_err(|error| error.to_string())?;
        let ReplyValue::Record(mut fields) = self.receipt(store, &receipt) else {
            return Err("Store receipt must be a record".into());
        };
        fields.push(("files".into(), file_values(files)));
        Ok(ReplyValue::Record(fields))
    }
}

fn file_values(files: Files) -> ReplyValue {
    static NEXT_FILE: AtomicU64 = AtomicU64::new(1);
    ReplyValue::Record(
        files
            .into_iter()
            .map(|(path, bytes)| {
                let file = File {
                    reference: NEXT_FILE.fetch_add(1, Ordering::Relaxed),
                    name: path.rsplit('/').next().unwrap_or(&path).into(),
                    mime_type: "application/octet-stream".into(),
                    size: bytes.len() as u64,
                    bytes: Some(bytes),
                };
                (path, ReplyValue::File(file))
            })
            .collect(),
    )
}

fn now() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| u64::try_from(time.as_millis()).ok())
        .ok_or_else(|| "system clock is out of range".into())
}
