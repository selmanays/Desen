//! Symbol text is a literal name, never an expression input.

use super::*;

pub(super) fn literal(name: &str) -> Result<Value, Rejection> {
    if !crate::syntax::lexer::is_name(name) {
        return Err(Rejection::new("Enter a literal symbol name."));
    }
    match crate::syntax::parse_expr(name) {
        Ok(value @ Value::Symbol(_)) => Ok(value),
        _ => Err(Rejection::new("Enter a literal symbol name.")),
    }
}

pub(super) fn fresh_name(draft: &ValueDraft) -> String {
    fn collect(value: &Value, names: &mut Vec<Value>) {
        match value {
            Value::Symbol(name) => {
                names.push(Value::Symbol(name.clone()));
            }
            Value::List(items) => items.iter().for_each(|v| collect(v, names)),
            Value::Record(fields) => fields.iter().for_each(|(_, v)| collect(v, names)),
            Value::Expr(node) => crate::syntax::normal::for_each_child(node, &mut |v| collect(v, names)),
            _ => {}
        }
    }
    let mut names = Vec::new();
    collect(&draft.value(), &mut names);
    let line = &draft.state.line;
    if let Some(thing) = super::super::tree::thing(&draft.state.baseline, &line.thing)
        && let Some(member) =
            if line.is_argument() { thing.arguments.get(&line.key) } else { thing.property(&line.key) }
    {
        collect(&member.value, &mut names);
    }
    super::super::names::symbol_name(&names)
}

pub(super) fn choices(draft: &ValueDraft) -> Vec<Choice> {
    let name = fresh_name(draft);
    let kind = super::super::InputKind::Name;
    vec![
        Choice { label: name.clone(), pick: Pick::Name(name) },
        Choice { label: kind.label(), pick: Pick::Input(Input { kind, key: String::new(), range: None }) },
    ]
}
