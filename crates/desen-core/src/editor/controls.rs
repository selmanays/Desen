//! `value-controls` (05 §15.9): a line's finite choices and literal input
//! kinds, from its schema facet or an instance parameter's declared type.

use std::rc::Rc;

use super::{LineRef, facet, tree};
use crate::eval::package_map::{Unfit, written_value};
use crate::eval::{EvalError, EvalResult};
use crate::value::{Record, Value};

/// Reads input metadata without applying a command or changing the
/// document. Completion and document validity belong to `run-command`.
pub fn value_controls(document: &Value, target: &str) -> EvalResult<Value> {
    let written = match written_value(document) {
        Ok(written) => written,
        Err(Unfit::Unprintable) => {
            return Err(EvalError::new("R7005", "The document has a node with no normal form (D6204)."));
        }
        Err(Unfit::Type(place)) => {
            return Err(EvalError::new(
                "R7006",
                format!("The document does not fit `desen::Package`: {place}."),
            ));
        }
    };
    let line = LineRef::from_identity(target)
        .filter(|line| tree::thing(&written.package, &line.thing).is_some())
        .ok_or_else(|| EvalError::new("R7005", format!("`{target}` is not a line of a document thing.")))?;
    let mut choices = Vec::new();
    let mut inputs = Vec::new();
    let context = crate::check::document_context(document, &written.files);
    for candidate in facet::controls(&written.package, &line, &context) {
        match candidate {
            facet::Candidate::Value(value) => {
                if let Some(source) = crate::syntax::format_value(&line.key, &value, true) {
                    let choice = Value::text(&source);
                    if !choices.contains(&choice) {
                        choices.push(choice);
                    }
                }
            }
            facet::Candidate::Input(input) => inputs.push(Value::text(input.kind.name())),
        }
    }
    let fields = [("choices", Value::list(choices)), ("inputs", Value::list(inputs))];
    Ok(Value::record(fields.into_iter().map(|(name, value)| (Rc::from(name), value)).collect::<Record>()))
}
