//! Overload and contextual container alternatives remain finite choices.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shapes {
    form: ValueForm,
    shapes: Vec<Type>,
    context: Hole,
}

impl Shapes {
    pub(super) fn new(form: ValueForm, context: &Hole, types: &EditorContext<'_>) -> Option<Self> {
        let mut shapes = Vec::new();
        for shape in hole_shapes(context, types) {
            let matches = match form {
                ValueForm::Record => matches!(shape, Type::Record(_) | Type::Map(_)),
                ValueForm::List => matches!(shape, Type::List(_)),
                _ => false,
            };
            if matches && !shapes.contains(&shape) {
                shapes.push(shape);
            }
        }
        // A list of `never` only ever stays empty, and any other list shape
        // can stay empty too: it is no separate choice next to one.
        if shapes.iter().any(|shape| matches!(shape, Type::List(item) if **item != Type::Never)) {
            shapes.retain(|shape| !matches!(shape, Type::List(item) if **item == Type::Never));
        }
        (shapes.len() > 1).then(|| Self { form, shapes, context: context.clone() })
    }

    pub(super) fn choices(&self) -> Vec<Choice> {
        self.shapes
            .iter()
            .map(|shape| {
                let label = shape.to_string();
                Choice { label: label.clone(), pick: Pick::Field(label) }
            })
            .collect()
    }

    pub(super) fn select(&self, name: &str, types: &EditorContext<'_>) -> Result<Part, Rejection> {
        let shape = self
            .shapes
            .iter()
            .find(|shape| shape.to_string() == name)
            .ok_or_else(|| Rejection::new("Choose a compatible container shape."))?;
        form_part(self.form, &Hole { ty: shape.clone(), hints: Vec::new(), ..self.context.clone() }, types)
            .ok_or_else(|| Rejection::new("The container shape is unavailable."))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn complete(
        &self,
        draft: &ValueDraft,
        origin: &Part,
        types: &EditorContext<'_>,
        scope: &EditorScope,
        seen: &mut Search,
        accept: &mut dyn FnMut(Value) -> bool,
    ) -> bool {
        self.shapes.iter().any(|shape| {
            let Ok(part) = self.select(&shape.to_string(), types) else { return false };
            let witness = witness_part(draft, origin, part.clone());
            completions(&witness, &part, types, scope, &mut seen.clone(), accept)
        })
    }
}
