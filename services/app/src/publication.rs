use std::path::{Path, PathBuf};

use desen_core::base::json::Json;
use desen_registry::{Publication, Registry};
use desen_store::Files;

use crate::{
    Error, encode_files,
    http::{MAX_RESPONSE_BYTES, Reply},
    storage,
};

pub(crate) struct Publisher {
    registry: Registry,
    registry_url: String,
    owners: PathBuf,
}

impl Publisher {
    pub fn new(root: &Path, registry: Registry, registry_url: &str) -> Result<Self, Error> {
        let owners = root.join("publication-owners");
        storage::directory(&owners)?;
        Ok(Self { registry, registry_url: registry_url.into(), owners })
    }

    pub fn publish(&self, account: &str, files: &Files) -> Result<Json, Reply> {
        let mut receipt = Json::Null;
        let mut ownership_refused = false;
        self.registry
            .publish_if(files, |publication| {
                receipt = self.receipt(publication)?;
                storage::existing_directory(&self.owners).map_err(as_registry)?;
                let path =
                    self.owners.join(format!("{}.json", storage::digest(publication.identity.as_bytes())));
                match owner(&path, &publication.identity).map_err(as_registry)? {
                    Some(owner) if owner == account => Ok(()),
                    Some(_) => {
                        ownership_refused = true;
                        Err(desen_registry::Error::Invalid(
                            "publication identity belongs to another account".into(),
                        ))
                    }
                    None => {
                        // An operator's existing public package cannot be claimed by a login.
                        if self.registry.contains(&publication.identity)? {
                            ownership_refused = true;
                            return Err(desen_registry::Error::Invalid(
                                "publication identity is already reserved".into(),
                            ));
                        }
                        let value = Json::Object(vec![
                            ("identity".into(), Json::String(publication.identity.clone())),
                            ("account".into(), Json::String(account.into())),
                        ]);
                        match storage::create_file(&path, value.to_text().as_bytes()) {
                            Ok(()) => Ok(()),
                            Err(Error::Conflict) => {
                                if owner(&path, &publication.identity).map_err(as_registry)?.as_deref()
                                    == Some(account)
                                {
                                    Ok(())
                                } else {
                                    ownership_refused = true;
                                    Err(desen_registry::Error::Invalid(
                                        "publication identity belongs to another account".into(),
                                    ))
                                }
                            }
                            Err(error) => Err(as_registry(error)),
                        }
                    }
                }
            })
            .map_err(|error| {
                if ownership_refused {
                    return Reply::error(409, "publication identity is reserved by another owner");
                }
                match error {
                    desen_registry::Error::Invalid(message) => Reply::error(422, &message),
                    desen_registry::Error::Storage(desen_store::Error::Conflict { .. }) => {
                        Reply::error(409, "publication changed; save and try again")
                    }
                    _ => Reply::error(503, "publication storage is unavailable"),
                }
            })?;
        Ok(receipt)
    }

    /// Offline operator provisioning may adopt an existing public identity.
    /// Exclusive creation preserves every earlier account ownership decision.
    pub fn assign_owner(&self, account: &str, identity: &str) -> Result<Json, Error> {
        self.registry.get(identity, None).map_err(|error| Error::Invalid(error.to_string()))?;
        storage::existing_directory(&self.owners)?;
        let path = self.owners.join(format!("{}.json", storage::digest(identity.as_bytes())));
        let value = Json::Object(vec![
            ("identity".into(), Json::String(identity.into())),
            ("account".into(), Json::String(account.into())),
        ]);
        match owner(&path, identity)? {
            Some(owner) if owner == account => return Ok(value),
            Some(_) => {
                return Err(Error::Invalid("publication identity already belongs to another account".into()));
            }
            None => {}
        }
        match storage::create_file(&path, value.to_text().as_bytes()) {
            Ok(()) => Ok(value),
            Err(Error::Conflict) if owner(&path, identity)?.as_deref() == Some(account) => Ok(value),
            Err(Error::Conflict) => {
                Err(Error::Invalid("publication identity already belongs to another account".into()))
            }
            Err(error) => Err(error),
        }
    }

    fn receipt(&self, publication: &Publication) -> Result<Json, desen_registry::Error> {
        let files = desen_registry::archive_files(&publication.archive)?;
        let Json::Object(mut fields) = publication.metadata() else {
            return Err(desen_registry::Error::Corrupt("publication metadata is not an object".into()));
        };
        fields.push(("registry".into(), Json::String(self.registry_url.clone())));
        fields.push(("files".into(), encode_files(&files)));
        let receipt = Json::Object(fields);
        if receipt.to_text().len() > MAX_RESPONSE_BYTES {
            return Err(desen_registry::Error::Invalid(
                "publication receipt exceeds the response size limit".into(),
            ));
        }
        Ok(receipt)
    }
}

fn owner(path: &Path, identity: &str) -> Result<Option<String>, Error> {
    let bytes = match storage::read(path, 4096) {
        Ok(bytes) => bytes,
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let value = storage::parse(&bytes)?;
    match (value.get("identity"), value.get("account")) {
        (Some(Json::String(stored)), Some(Json::String(account)))
            if stored == identity && storage::identifier(account) =>
        {
            Ok(Some(account.clone()))
        }
        _ => Err(Error::Invalid("invalid publication ownership record".into())),
    }
}

fn as_registry(error: Error) -> desen_registry::Error {
    match error {
        Error::Io(error) => desen_registry::Error::Io(error),
        _ => desen_registry::Error::Corrupt("publication ownership storage is unavailable".into()),
    }
}
