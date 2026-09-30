//! General file-map conversion through the package archive codec (05 §15.9).

use super::{Args, domain, kind_error};
use crate::base::archive::{Archive, Entry};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::package_map::files_value;
use crate::syntax::document::Content;
use crate::value::{FileRef, Value};

pub(super) fn call(a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "archive-files" => {
            a.arity(2, 2)?;
            let files = a.map(0)?;
            let name = a.text(1)?;
            let entries = files
                .iter()
                .map(|(path, value)| {
                    let bytes = match value {
                        Value::Text(text) => text.as_bytes(),
                        Value::File(file) => {
                            file.bytes().ok_or_else(|| domain("file bytes are unavailable"))?
                        }
                        other => return Err(kind_error(a.name, "text or file content", other)),
                    };
                    Ok(Entry { path: path.to_string(), bytes: bytes.to_vec() })
                })
                .collect::<EvalResult<Vec<_>>>()?;
            let archive = Archive::from_entries(entries).map_err(|error| domain(error.to_string()))?;
            Ok(Value::File(FileRef::new(name, "", archive.to_bytes())))
        }
        "unarchive-files" => {
            a.arity(1, 1)?;
            let Value::File(file) = a.value(0)? else {
                return Err(kind_error(a.name, "a file", a.value(0)?));
            };
            let Some(bytes) = file.bytes() else { return Ok(Value::None) };
            let Ok(archive) = Archive::read(bytes) else { return Ok(Value::None) };
            let contents = archive
                .into_entries()
                .into_iter()
                .map(|entry| {
                    let content = Content::from_bytes(&entry.path, entry.bytes);
                    (entry.path, content)
                })
                .collect::<Vec<_>>();
            Ok(files_value(&contents))
        }
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}
