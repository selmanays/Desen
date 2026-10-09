//! Boundary conversion, `any` casts, conformance and zero values (spec
//! 05 §2.3, §3.8, §12).

use std::rc::Rc;

use super::env::{EvalError, EvalResult};
use super::limits::VALUE_NESTING;
use super::ops::kind_name;
use crate::syntax::node::Node;
use crate::types::lower::{NameContext, lower};
use crate::types::{Type, TypeEnv, Zero};
use crate::value::{Color, Expr, List, Record, Value};

/// Named types may alias each other; a chain longer than this is a loop
/// that the checker reports (D2408), so the conversion gives up.
pub(super) const ALIAS_DEPTH: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Convert: number → angle, `0` → `0ms`, records projected.
    Convert,
    /// Only check that the value already is a value of the type.
    Fits,
}

struct Caster<'a> {
    types: &'a dyn TypeEnv,
    mode: Mode,
}

/// Identity for aggregates, and the same representation for scalar values.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Record(a), Value::Record(b)) => Rc::ptr_eq(a, b),
        (Value::List(a), Value::List(b)) => List::ptr_eq(a, b),
        (Value::Expr(a), Value::Expr(b)) => Expr::ptr_eq(a, b),
        _ => std::mem::discriminant(a) == std::mem::discriminant(b) && a == b,
    }
}

/// The boundary conversion of 05 §3.8 and the `any` cast of 05 §12: a
/// number becomes a px length (already its representation) or degrees; a
/// record is projected onto the type's fields in the type's order, extra
/// fields dropped and missing optional fields `none`; the projection goes
/// through lists, maps, optionals, unions and named types. A value that does
/// not fit is R7006.
///
/// The literal `0` accepted as `0ms` (05 §5.2) arrives as the number 0 and
/// converts to a duration here. Asset types take symbols unchanged: the
/// running package resolves the stem (05 §5.3 item 5).
pub fn convert(value: Value, ty: &Type, types: &dyn TypeEnv) -> EvalResult<Value> {
    let caster = Caster { types, mode: Mode::Convert };
    caster
        .cast(&value, ty, 0)
        .ok_or_else(|| EvalError::new("R7006", format!("A {} value does not fit `{ty}`.", kind_name(&value))))
}

/// Whether `value` already is a value of `ty`, without conversion: the
/// check that persistence decoding (04 §3.3) and spread entries (03 §9)
/// need. Records may carry extra fields and may leave optional fields out
/// (width subtyping, 05 §3.7 item 7); `convert` then projects them. A number
/// fits `length` (the same representation) but not `angle`.
pub fn fits(value: &Value, ty: &Type, types: &dyn TypeEnv) -> bool {
    Caster { types, mode: Mode::Fits }.cast(value, ty, 0).is_some()
}

/// A type's zero value (05 §2.3) as a value.
pub fn zero(zero: &Zero) -> Value {
    match zero {
        Zero::False => Value::Boolean(false),
        Zero::Zero => Value::Number(0.0),
        Zero::Duration => Value::Duration(0.0),
        Zero::Angle => Value::Angle(0.0),
        Zero::Flex => Value::Flex(0.0),
        Zero::Color => Value::Color(Color { r: 0, g: 0, b: 0, a: 0 }),
        Zero::Time => Value::Time(0.0),
        Zero::EmptyText => Value::Text(Rc::from("")),
        Zero::EmptyList => Value::list(Vec::new()),
        Zero::EmptyMap => Value::record(Record::new()),
        Zero::None => Value::None,
        Zero::Symbol(name) => Value::Symbol(name.clone()),
        Zero::Record(fields) => {
            Value::record(fields.iter().map(|(name, field)| (name.clone(), self::zero(field))).collect())
        }
    }
}

impl Caster<'_> {
    /// `Some(converted)` when `value` fits `ty`. In `Fits` mode the result
    /// is the value itself.
    fn cast(&self, value: &Value, ty: &Type, depth: usize) -> Option<Value> {
        if depth > VALUE_NESTING + ALIAS_DEPTH {
            return None;
        }
        let same = || Some(value.clone());
        let keep = |ok: bool| ok.then(|| value.clone());
        let fits_only = self.mode == Mode::Fits;
        match ty {
            Type::Any => same(),
            Type::Never => None,
            Type::None => value.is_none().then(|| value.clone()),
            Type::Optional(inner) => {
                if value.is_none() {
                    same()
                } else {
                    self.cast(value, inner, depth + 1)
                }
            }
            Type::Boolean => keep(matches!(value, Value::Boolean(_))),
            Type::Number => keep(matches!(value, Value::Number(_))),
            Type::Length => keep(matches!(value, Value::Number(_) | Value::Length { .. })),
            Type::Angle => match value {
                Value::Angle(_) => same(),
                Value::Number(x) if !fits_only => Some(Value::Angle(*x)),
                _ => None,
            },
            Type::Duration => match value {
                Value::Duration(_) => same(),
                Value::Number(x) if *x == 0.0 && !fits_only => Some(Value::Duration(0.0)),
                _ => None,
            },
            Type::Flex => keep(matches!(value, Value::Flex(_))),
            Type::Color => keep(matches!(value, Value::Color(_))),
            Type::Time => keep(matches!(value, Value::Time(_))),
            Type::Text => keep(matches!(value, Value::Text(_))),
            Type::Symbol => keep(matches!(value, Value::Symbol(_))),
            Type::Symbols(members) => match value {
                Value::Symbol(name) if members.contains(name) => same(),
                _ => None,
            },
            // A one-segment path is stored as a bare name (05 §5.4).
            Type::Path => keep(matches!(value, Value::Path(_) | Value::Symbol(_))),
            Type::Thing => keep(matches!(value, Value::Thing(_))),
            Type::Expr => keep(matches!(value, Value::Expr(_))),
            Type::Image | Type::Vector | Type::Font => keep(matches!(value, Value::Symbol(_))),
            Type::File => keep(matches!(value, Value::File(_))),
            // A source or handle value is the record of its fields (05 §3.5);
            // only the canvas makes them (08 §9.1 item 3).
            Type::Source(inner) => self.cast(value, &source_record(inner), depth + 1),
            Type::Handle(inner) => match value {
                Value::Handle(handle) => {
                    keep(crate::types::equivalent(handle.result_type(), inner, self.types))
                }
                _ => self.cast(value, &handle_record(inner), depth + 1),
            },
            // No runtime values of these kinds reach the evaluator.
            Type::Action | Type::Stream(_) => None,
            Type::List(element) => match value {
                Value::List(items) => self.each_item(value, items, element, depth),
                _ => None,
            },
            Type::Map(element) => match value {
                Value::Record(map) => {
                    let mut out = Record::new();
                    let mut unchanged = true;
                    for (key, item) in map.iter() {
                        let converted = self.cast(item, element, depth + 1)?;
                        if !fits_only {
                            unchanged &= same_value(item, &converted);
                            out.insert(key.clone(), converted);
                        }
                    }
                    if fits_only || unchanged { same() } else { Some(Value::record(out)) }
                }
                _ => None,
            },
            Type::Record(fields) => match value {
                Value::Record(record) => {
                    let mut out = Record::new();
                    let mut unchanged = record.len() == fields.len();
                    let mut original = record.iter();
                    for field in fields.iter() {
                        let converted = match record.get(&field.name) {
                            Some(item) => self.cast(item, &field.ty, depth + 1)?,
                            None if field.ty.is_optional() => Value::None,
                            None => return None,
                        };
                        if !fits_only {
                            unchanged &= original.next().is_some_and(|(name, item)| {
                                *name == field.name && same_value(item, &converted)
                            });
                            out.insert(field.name.clone(), converted);
                        }
                    }
                    if fits_only || unchanged { same() } else { Some(Value::record(out)) }
                }
                _ => None,
            },
            Type::Named(name) => {
                let definition = &self.types.named(name)?.definition;
                self.cast(value, definition, depth + 1)
            }
            // Members are kind-disjoint (05 §3.2); only a symbol can fit two
            // of them, a symbol member and an asset type, and the member wins.
            Type::Union(members) => {
                let symbolic = |member: &&Type| matches!(member, Type::Symbols(_) | Type::Symbol);
                let (first, rest): (Vec<&Type>, Vec<&Type>) = members.iter().partition(symbolic);
                first.into_iter().chain(rest).find_map(|member| self.cast(value, member, depth + 1))
            }
        }
    }

    fn each_item(&self, value: &Value, items: &[Value], element: &Type, depth: usize) -> Option<Value> {
        let mut out = Vec::with_capacity(if self.mode == Mode::Fits { 0 } else { items.len() });
        let mut unchanged = true;
        for item in items {
            let converted = self.cast(item, element, depth + 1)?;
            if self.mode == Mode::Convert {
                unchanged &= same_value(item, &converted);
                out.push(converted);
            }
        }
        if self.mode == Mode::Fits || unchanged { Some(value.clone()) } else { Some(Value::list(out)) }
    }
}

fn error_record() -> Type {
    Type::record([
        (Rc::from("kind"), Type::Symbol),
        (Rc::from("message"), Type::Text),
        (Rc::from("code"), Type::optional(Type::Number)),
    ])
}

/// The fields of `source<R>` (05 §3.5): `value` is R for a list, map or
/// optional R, else `R?`.
pub fn source_record(result: &Type) -> Type {
    let value = match result {
        Type::List(_) | Type::Map(_) | Type::Optional(_) => result.clone(),
        other => Type::optional(other.clone()),
    };
    Type::record([
        (Rc::from("value"), value),
        (Rc::from("status"), Type::symbols(["empty", "loading", "ready", "error"])),
        (Rc::from("error"), Type::optional(error_record())),
        (Rc::from("more"), Type::Boolean),
        (Rc::from("reloading"), Type::Boolean),
        (Rc::from("paging"), Type::Boolean),
    ])
}

/// The fields of `handle<T>` (05 §3.5).
fn handle_record(result: &Type) -> Type {
    let (result, last) = match result {
        Type::Stream(chunk) => (Type::None, Type::optional((**chunk).clone())),
        other => (Type::optional(other.clone()), Type::None),
    };
    Type::record([
        (Rc::from("id"), Type::Text),
        (Rc::from("status"), Type::symbols(["pending", "streaming", "success", "error", "cancelled"])),
        (Rc::from("progress"), Type::optional(Type::Number)),
        (Rc::from("result"), result),
        (Rc::from("last"), last),
        (Rc::from("error"), Type::optional(error_record())),
    ])
}

/// A type test pattern (05 §10 item 2): the value matches when the `any`
/// cast to the tested type succeeds. The generic built-ins written bare in
/// a pattern (`list`, `map`, `handle`, `source`, `stream`) match every
/// element type.
pub fn type_test(value: &Value, ty: &Value, types: &dyn TypeEnv) -> EvalResult<bool> {
    if let Some(Node::TBuiltin { name, args }) = ty.as_node()
        && args.is_empty()
    {
        match &**name {
            "list" => return Ok(matches!(value, Value::List(_))),
            "map" => return Ok(matches!(value, Value::Record(_))),
            "handle" | "source" | "stream" => return Ok(false),
            _ => {}
        }
    }
    let ty = lower(ty, NameContext::Package)
        .map_err(|error| EvalError::new("D2405", format!("The pattern's type cannot be read: {error:?}.")))?;
    Ok(Caster { types, mode: Mode::Convert }.cast(value, &ty, 0).is_some())
}
