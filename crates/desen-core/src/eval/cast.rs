//! Boundary conversion, `any` casts, conformance and zero values (spec
//! 05 §2.3, §3.8, §12).

use std::rc::Rc;

use super::env::{EvalError, EvalResult};
use super::limits::VALUE_NESTING;
use super::ops::kind_name;
use crate::syntax::node::Node;
use crate::types::lower::{NameContext, lower};
use crate::types::{Type, TypeEnv, Zero};
use crate::value::{AssetKind, Color, Expr, List, Record, Value};

#[cfg(test)]
thread_local! {
    pub(crate) static COLLECTION_OUTPUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static RECORD_OUTPUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static UNION_PARTITIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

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
/// converts to a duration here. The owning runtime resolves asset symbols
/// through its lexical package; already-bound assets retain their owner.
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
            Type::Any if !fits_only && value.has_pending_assets() && self.types.has_asset_context() => {
                match value {
                    Value::Asset(asset) if !asset.is_bound() => {
                        self.types.bind_asset(asset).map(Value::Asset)
                    }
                    Value::List(items) => self.each_item(value, items, &Type::Any, depth),
                    Value::Record(_) => self.cast(value, &Type::map(Type::Any), depth + 1),
                    _ => same(),
                }
            }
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
            Type::Image | Type::Vector | Type::Font => {
                let kind = match ty {
                    Type::Image => AssetKind::Image,
                    Type::Vector => AssetKind::Vector,
                    _ => AssetKind::Font,
                };
                match value {
                    Value::Asset(asset) if asset.kind() == kind => {
                        if asset.is_bound() || fits_only {
                            same()
                        } else {
                            self.types.bind_asset(asset).map(Value::Asset)
                        }
                    }
                    Value::Symbol(name) if self.types.has_asset_context() => self
                        .types
                        .asset(kind, name)
                        .map(|asset| if fits_only { value.clone() } else { Value::Asset(asset) }),
                    // Static/constant environments have no runtime package.
                    Value::Symbol(_) => same(),
                    _ => None,
                }
            }
            Type::File => keep(matches!(value, Value::File(_))),
            // A source is a live capability, never a forged field record.
            Type::Source(inner) => match value {
                Value::Source(source) => keep(crate::types::assignable(
                    &Type::Source(Box::new(source.result_type().clone())),
                    &Type::Source(inner.clone()),
                    self.types,
                )),
                _ => None,
            },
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
                    let mut out: Option<Record> = None;
                    for (i, (key, item)) in map.iter().enumerate() {
                        let converted = self.cast(item, element, depth + 1)?;
                        if !fits_only {
                            if out.is_none() && !same_value(item, &converted) {
                                #[cfg(test)]
                                COLLECTION_OUTPUTS.with(|n| n.set(n.get() + 1));
                                out = Some(map.entries()[..i].iter().cloned().collect());
                            }
                            if let Some(out) = &mut out {
                                out.insert(key.clone(), converted);
                            }
                        }
                    }
                    out.map_or_else(same, |out| Some(Value::record(out)))
                }
                _ => None,
            },
            Type::Record(fields) => match value {
                Value::Record(record) => {
                    let mut out = (!fits_only && record.len() != fields.len()).then(Record::new);
                    let mut original = record.iter();
                    for (i, field) in fields.iter().enumerate() {
                        let converted = match record.get(&field.name) {
                            Some(item) => self.cast(item, &field.ty, depth + 1)?,
                            None if field.ty.is_optional_in(self.types) => Value::None,
                            None => return None,
                        };
                        if !fits_only {
                            if out.is_none()
                                && !original.next().is_some_and(|(name, item)| {
                                    *name == field.name && same_value(item, &converted)
                                })
                            {
                                #[cfg(test)]
                                if i > 0 {
                                    RECORD_OUTPUTS.with(|n| n.set(n.get() + 1));
                                }
                                out = Some(record.entries()[..i].iter().cloned().collect());
                            }
                            if let Some(out) = &mut out {
                                #[cfg(test)]
                                if out.is_empty() {
                                    RECORD_OUTPUTS.with(|n| n.set(n.get() + 1));
                                }
                                out.insert(field.name.clone(), converted);
                            }
                        }
                    }
                    out.map_or_else(same, |out| Some(Value::record(out)))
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
                members
                    .iter()
                    .filter(symbolic)
                    .chain(members.iter().filter(|member| !symbolic(member)))
                    .find_map(|member| self.cast(value, member, depth + 1))
            }
        }
    }

    fn each_item(&self, value: &Value, items: &[Value], element: &Type, depth: usize) -> Option<Value> {
        let mut out: Option<Vec<Value>> = None;
        for (i, item) in items.iter().enumerate() {
            let converted = self.cast(item, element, depth + 1)?;
            if self.mode == Mode::Convert {
                if out.is_none() && !same_value(item, &converted) {
                    #[cfg(test)]
                    COLLECTION_OUTPUTS.with(|n| n.set(n.get() + 1));
                    let mut prefix = Vec::with_capacity(items.len());
                    prefix.extend_from_slice(&items[..i]);
                    out = Some(prefix);
                }
                if let Some(out) = &mut out {
                    out.push(converted);
                }
            }
        }
        Some(out.map_or_else(|| value.clone(), Value::list))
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

/// A proof that every value already in `subject` passes this runtime type
/// test. A gradual any-to-T assignment is not such a proof. Keep the bare
/// generic cases with `type_test` so coverage cannot assume unsupported
/// runtime source/handle tests succeed.
pub(crate) fn type_test_covers(subject: &Type, pattern: &Value, types: &dyn TypeEnv) -> bool {
    if let Some(Node::TBuiltin { name, args }) = pattern.as_node()
        && args.is_empty()
    {
        match &**name {
            "list" => {
                return subject
                    .receiver_in(types)
                    .is_some_and(|v| !v.nullable && matches!(v.base, Type::List(_)));
            }
            "map" => {
                return subject
                    .receiver_in(types)
                    .is_some_and(|v| !v.nullable && matches!(v.base, Type::Map(_) | Type::Record(_)));
            }
            "handle" | "source" | "stream" => return false,
            _ => {}
        }
    }
    lower(pattern, NameContext::Package)
        .is_ok_and(|target| crate::types::guaranteed_assignable(subject, &target, types))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::engine::EngineTypes;

    #[test]
    fn unchanged_records_validate_without_discarded_projections() {
        let types = EngineTypes::new();
        let caster = Caster { types: &types, mode: Mode::Convert };
        let ty = Type::record([
            (Rc::from("first"), Type::Angle),
            (Rc::from("second"), Type::optional(Type::Text)),
        ]);
        let record = Value::record(
            [(Rc::from("first"), Value::Angle(1.0)), (Rc::from("second"), Value::None)].into_iter().collect(),
        );
        RECORD_OUTPUTS.with(|n| n.set(0));
        for _ in 0..64 {
            assert!(same_value(&record, &convert(record.clone(), &ty, &types).unwrap()));
            assert!(fits(&record, &ty, &types));
        }
        let outputs = RECORD_OUTPUTS.with(std::cell::Cell::get);
        let changed = Value::record(
            [(Rc::from("first"), Value::Number(1.0)), (Rc::from("extra"), Value::Boolean(true))]
                .into_iter()
                .collect(),
        );
        let converted = convert(changed.clone(), &ty, &types).unwrap();
        assert_eq!(converted, record);
        let Value::Record(fields) = converted else { panic!("record") };
        assert_eq!(
            fields.entries().iter().map(|(key, _)| key.as_ref()).collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert!(!fits(&changed, &ty, &types));
        let reordered = Value::record(
            [(Rc::from("second"), Value::None), (Rc::from("first"), Value::Angle(1.0))].into_iter().collect(),
        );
        assert!(fits(&reordered, &ty, &types));
        let converted = convert(reordered, &ty, &types).unwrap();
        let Value::Record(fields) = converted else { panic!("record") };
        assert_eq!(
            fields.entries().iter().map(|(key, _)| key.as_ref()).collect::<Vec<_>>(),
            ["first", "second"]
        );
        let prefix = Value::record([(Rc::from("x"), Value::Number(1.0))].into_iter().collect());
        let late = Value::record(
            [
                (Rc::from("first"), prefix.clone()),
                (Rc::from("second"), Value::Number(2.0)),
                (Rc::from("third"), Value::text("tail")),
            ]
            .into_iter()
            .collect(),
        );
        let late_ty = Type::record([
            (Rc::from("first"), Type::Map(Box::new(Type::Any))),
            (Rc::from("second"), Type::Angle),
            (Rc::from("third"), Type::Text),
        ]);
        let converted = convert(late, &late_ty, &types).unwrap();
        let Value::Record(fields) = converted else { panic!("record") };
        assert!(same_value(fields.get("first").unwrap(), &prefix));
        assert_eq!(fields.get("second"), Some(&Value::Angle(2.0)));
        assert_eq!(fields.get("third"), Some(&Value::text("tail")));
        assert_eq!(
            fields.entries().iter().map(|(key, _)| key.as_ref()).collect::<Vec<_>>(),
            ["first", "second", "third"]
        );
        let empty = Type::record([]);
        assert_eq!(convert(record.clone(), &empty, &types).unwrap(), Value::record(Record::new()));
        let missing = Value::record([(Rc::from("first"), Value::Angle(1.0))].into_iter().collect());
        assert_eq!(convert(missing, &ty, &types).unwrap(), record);
        let invalid = Value::record([(Rc::from("first"), Value::Boolean(true))].into_iter().collect());
        assert_eq!(convert(invalid, &ty, &types).unwrap_err().code, "R7006");
        let limit = VALUE_NESTING + ALIAS_DEPTH;
        let optional = Type::record([(Rc::from("x"), Type::optional(Type::Any))]);
        assert_eq!(
            caster.cast(&Value::record(Record::new()), &optional, limit),
            Some(Value::record([(Rc::from("x"), Value::None)].into_iter().collect()))
        );
        assert!(
            caster
                .cast(&Value::record([(Rc::from("x"), Value::None)].into_iter().collect()), &optional, limit)
                .is_none()
        );
        assert!(caster.cast(&record, &empty, limit).is_some());
        assert!(caster.cast(&record, &empty, limit + 1).is_none());
        assert_eq!(outputs, 0, "unchanged typed records need no output allocation");
    }

    #[test]
    fn unions_keep_member_order_without_partition_vectors() {
        let types = EngineTypes::new();
        let ty = Type::Union(vec![Type::Angle, Type::Text, Type::Symbol].into());
        UNION_PARTITIONS.with(|n| n.set(0));
        for _ in 0..64 {
            assert_eq!(convert(Value::Number(1.0), &ty, &types).unwrap(), Value::Angle(1.0));
            assert_eq!(convert(Value::text("x"), &ty, &types).unwrap(), Value::text("x"));
            assert_eq!(convert(Value::symbol("x"), &ty, &types).unwrap(), Value::symbol("x"));
            assert!(!fits(&Value::Number(1.0), &ty, &types));
            assert_eq!(convert(Value::Boolean(true), &ty, &types).unwrap_err().code, "R7006");
        }
        let reverse = Type::Union(vec![Type::Number, Type::Angle].into());
        assert_eq!(convert(Value::Number(1.0), &reverse, &types).unwrap(), Value::Number(1.0));
        let caster = Caster { types: &types, mode: Mode::Convert };
        assert!(caster.cast(&Value::symbol("x"), &ty, VALUE_NESTING + ALIAS_DEPTH).is_none());
        assert_eq!(
            UNION_PARTITIONS.with(std::cell::Cell::get),
            0,
            "union dispatch needs no temporary partition"
        );
    }

    #[test]
    fn unchanged_collections_validate_without_building_discarded_outputs() {
        let types = EngineTypes::new();
        let caster = Caster { types: &types, mode: Mode::Convert };
        let map = Value::record(
            [(Rc::from("first"), Value::Angle(1.0)), (Rc::from("second"), Value::Angle(2.0))]
                .into_iter()
                .collect(),
        );
        let list = Value::list(vec![map.clone(), map.clone()]);
        COLLECTION_OUTPUTS.with(|n| n.set(0));
        for ty in [Type::Map(Box::new(Type::Any)), Type::Map(Box::new(Type::Angle))] {
            assert!(same_value(&map, &convert(map.clone(), &ty, &types).unwrap()));
            assert!(fits(&map, &ty, &types));
            let ty = Type::List(Box::new(ty));
            assert!(same_value(&list, &convert(list.clone(), &ty, &types).unwrap()));
            assert!(fits(&list, &ty, &types));
        }
        let outputs = COLLECTION_OUTPUTS.with(std::cell::Cell::get);
        let changed = Value::list(vec![Value::Angle(1.0), Value::Number(2.0), Value::Angle(3.0)]);
        let angles = Type::List(Box::new(Type::Angle));
        assert_eq!(
            convert(changed, &angles, &types).unwrap(),
            Value::list(vec![Value::Angle(1.0), Value::Angle(2.0), Value::Angle(3.0)])
        );
        let changed = Value::record(
            [(Rc::from("first"), Value::Angle(1.0)), (Rc::from("second"), Value::Number(2.0))]
                .into_iter()
                .collect(),
        );
        let converted = convert(changed, &Type::Map(Box::new(Type::Angle)), &types).unwrap();
        assert_eq!(converted, map);
        let Value::Record(converted) = converted else { panic!("map") };
        assert_eq!(
            converted.entries().iter().map(|(key, _)| key.as_ref()).collect::<Vec<_>>(),
            ["first", "second"]
        );
        let invalid = Value::list(vec![Value::Angle(1.0), Value::Number(2.0), Value::None]);
        assert_eq!(convert(invalid, &angles, &types).unwrap_err().code, "R7006");
        let limit = VALUE_NESTING + ALIAS_DEPTH;
        for (empty, nonempty, ty) in [
            (Value::list(vec![]), Value::list(vec![Value::None]), Type::List(Box::new(Type::Any))),
            (Value::record(Record::new()), map, Type::Map(Box::new(Type::Any))),
        ] {
            assert!(same_value(&empty, &caster.cast(&empty, &ty, limit).unwrap()));
            assert!(caster.cast(&nonempty, &ty, limit).is_none());
            assert!(caster.cast(&empty, &ty, limit + 1).is_none());
        }
        assert_eq!(outputs, 0, "unchanged map and list conversions need no output collection");
    }
}
