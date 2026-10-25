//! Verified journal deliveries and bounded job conversation records.

use desen_core::authoring::Session;
use desen_core::base::{json::Json, sha256::sha256};

use super::{Failure, FailureKind, Start, fields_bytes, string_bytes, worker};

#[derive(Debug, Clone)]
pub struct Checkpoint {
    pub sequence: usize,
    pub after: usize,
    pub revision: String,
    pub commands: Json,
    /// Every file of the verified end, by SHA-256. These are not the files
    /// of an accepted but still unverified pending transaction.
    pub files: Json,
}

impl Checkpoint {
    pub(super) fn json(&self) -> Json {
        Json::Object(vec![
            ("sequence".into(), Json::Number(self.sequence as f64)),
            ("after".into(), Json::Number(self.after as f64)),
            ("revision".into(), Json::String(self.revision.clone())),
            ("commands".into(), self.commands.clone()),
            ("files".into(), self.files.clone()),
        ])
    }

    pub(super) fn retained_bytes(&self) -> usize {
        fields_bytes(&[
            ("sequence", self.sequence.to_string().len()),
            ("after", self.after.to_string().len()),
            ("revision", string_bytes(&self.revision)),
            ("commands", self.commands.to_text().len()),
            ("files", self.files.to_text().len()),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct Transcript {
    pub sequence: usize,
    pub kind: &'static str,
    pub text: String,
}

impl Transcript {
    pub(super) fn json(&self) -> Json {
        Json::Object(vec![
            ("sequence".into(), Json::Number(self.sequence as f64)),
            ("kind".into(), Json::String(self.kind.into())),
            ("text".into(), Json::String(self.text.clone())),
        ])
    }
}

pub(super) fn delivery(
    session: &mut Session,
    request: &Start,
    after: usize,
    budget: usize,
) -> Result<Option<Checkpoint>, Failure> {
    let journal = worker::call(session, "changes", Vec::new())?;
    let number = |name| match journal.get(name) {
        Some(Json::Number(n)) if *n >= 0.0 && n.fract() == 0.0 => Ok(*n as usize),
        _ => Err(Failure::new(FailureKind::InvalidProposal)),
    };
    let sequence = number("sequence")?;
    if sequence <= after {
        return Ok(None);
    }
    let base = number("acknowledged")?;
    let change = match session.change_set_files() {
        Ok(change) => change,
        Err(error) if error.get("code") == Some(&Json::String("not-runnable".into())) => return Ok(None),
        Err(_) => return Err(Failure::new(FailureKind::InvalidProposal)),
    };
    let files = Json::Object(
        change
            .files
            .iter()
            .map(|(path, bytes)| (path.clone(), Json::String(crate::storage::hex(&sha256(bytes)))))
            .collect(),
    );
    let mut checkpoint = Checkpoint {
        sequence,
        after: base,
        revision: request.live_revision.clone(),
        commands: Json::Array(Vec::new()),
        files,
    };
    let available = budget
        .checked_sub(checkpoint.retained_bytes())
        .and_then(|left| left.checked_add(2))
        .ok_or_else(|| Failure::new(FailureKind::ResourceLimit))?;
    checkpoint.commands = worker::command_json_inputs_limited(
        change.record.get("commands").ok_or_else(|| Failure::new(FailureKind::InvalidProposal))?,
        available,
    )?;
    if checkpoint.retained_bytes() > budget {
        return Err(Failure::new(FailureKind::ResourceLimit));
    }
    Ok(Some(checkpoint))
}
