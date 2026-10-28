use super::draft::Draft;
use crate::editor::Rejection;
use crate::syntax::normal::text_value;
use crate::value::Value;

#[derive(Debug, Clone)]
enum Part {
    Literal(String),
    Expression(Draft),
}

/// Literal input is not an expression hole. Its empty/adjacent parts are
/// canonical before mapping editable expression children into the AST.
#[derive(Debug, Clone)]
pub(super) struct TextTemplate {
    parts: Vec<Part>,
    pub open: bool,
    pub pending_literal: bool,
    pub constant: bool,
}

impl TextTemplate {
    pub fn new(constant: bool) -> Self {
        Self { parts: Vec::new(), open: true, pending_literal: false, constant }
    }

    pub fn with_literal(&self, literal: &str) -> Result<Self, Rejection> {
        if !self.open || !self.pending_literal {
            return Err(Rejection::new("This template is not waiting for literal text."));
        }
        let mut next = self.clone();
        if !literal.is_empty() {
            if let Some(Part::Literal(previous)) = next.parts.last_mut() {
                previous.push_str(literal);
            } else {
                next.parts.push(Part::Literal(literal.to_string()));
            }
        }
        next.pending_literal = false;
        Ok(next)
    }

    pub fn with_expression(&self, draft: Draft) -> Self {
        let mut next = self.clone();
        next.parts.push(Part::Expression(draft));
        next
    }

    pub fn children(&self) -> Vec<&Draft> {
        self.parts
            .iter()
            .filter_map(|part| match part {
                Part::Expression(draft) => Some(draft),
                _ => None,
            })
            .collect()
    }

    pub fn child_mut(&mut self, index: usize) -> Option<&mut Draft> {
        self.parts
            .iter_mut()
            .filter_map(|part| match part {
                Part::Expression(draft) => Some(draft),
                _ => None,
            })
            .nth(index)
    }

    pub fn context_index(&self, index: usize) -> Option<usize> {
        self.parts
            .iter()
            .enumerate()
            .filter_map(|(at, part)| matches!(part, Part::Expression(_)).then_some(at))
            .nth(index)
    }

    pub fn printable(&self) -> bool {
        self.children()
            .into_iter()
            .all(|draft| crate::syntax::format_interpolation_part(&draft.value(true)).is_some())
    }

    pub fn value(&self, complete: bool) -> Value {
        text_value(
            self.parts
                .iter()
                .map(|part| match part {
                    Part::Literal(text) => Value::text(text),
                    Part::Expression(draft) => draft.value(complete),
                })
                .collect(),
        )
    }
}
