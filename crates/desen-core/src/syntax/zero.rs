//! Document representations of native zero values (05 §2.3, 08 §2.2).
//! Runtime-only values are represented by the ordinary expression that makes them.

use super::node::Node;
use crate::types::Zero;
use crate::value::{Color, Record, Value};
use std::rc::Rc;

/// A zero value as a document value (05 §2.3); a `time` is the constant
/// call that makes it (08 §2.2 item 3). `none` is never a whole argument.
pub(crate) fn document_zero(zero: &Zero) -> Option<Value> {
    Some(match zero {
        Zero::False => Value::Boolean(false),
        Zero::Zero => Value::Number(0.0),
        Zero::Duration => Value::Duration(0.0),
        Zero::Angle => Value::Angle(0.0),
        Zero::Flex => Value::Flex(0.0),
        Zero::Color => Value::Color(Color { r: 0, g: 0, b: 0, a: 0 }),
        Zero::Time => crate::syntax::node::expr(Node::Call {
            function: Rc::from("time"),
            args: vec![Value::text("1970-01-01T00:00:00Z")],
        }),
        Zero::EmptyText => Value::text(""),
        Zero::EmptyList => Value::list(Vec::new()),
        Zero::EmptyMap => Value::record(Record::new()),
        Zero::None => return None,
        Zero::Symbol(name) => Value::Symbol(name.clone()),
        Zero::Record(fields) => {
            let mut record = Vec::with_capacity(fields.len());
            for (name, field) in fields {
                record.push((name.clone(), document_zero(field).unwrap_or(Value::None)));
            }
            super::normal::record_value(record)
        }
    })
}
