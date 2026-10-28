//! Frozen original-BASE JSON serialization oracle; test-only.
use crate::base::json::Json;
use crate::base::number::format_number;
pub(super) fn pretty(value: &Json) -> String {
    let mut text = String::new();
    write_pretty(value, &mut text);
    text
}
pub fn write(value: &Json, out: &mut String) {
    enum Step<'a> {
        Value(&'a Json),
        Text(&'static str),
        Name(&'a str),
    }
    let mut stack = vec![Step::Value(value)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Text(text) => out.push_str(text),
            Step::Name(name) => {
                write_string(name, out);
                out.push(':');
            }
            Step::Value(Json::Null) => out.push_str("null"),
            Step::Value(Json::Bool(true)) => out.push_str("true"),
            Step::Value(Json::Bool(false)) => out.push_str("false"),
            Step::Value(Json::Number(number)) => {
                if number.is_finite() {
                    out.push_str(&format_number(*number));
                } else {
                    out.push_str("null");
                }
            }
            Step::Value(Json::String(text)) => write_string(text, out),
            Step::Value(Json::Array(items)) => {
                out.push('[');
                stack.push(Step::Text("]"));
                for (index, item) in items.iter().enumerate().rev() {
                    stack.push(Step::Value(item));
                    if index > 0 {
                        stack.push(Step::Text(","));
                    }
                }
            }
            Step::Value(Json::Object(members)) => {
                out.push('{');
                stack.push(Step::Text("}"));
                for (index, (name, item)) in members.iter().enumerate().rev() {
                    stack.push(Step::Value(item));
                    stack.push(Step::Name(name));
                    if index > 0 {
                        stack.push(Step::Text(","));
                    }
                }
            }
        }
    }
}

/// A JSON string with the escapes of ECMAScript `JSON.stringify`.
pub fn write_string(text: &str, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if u32::from(ch) < 0x20 => {
                let code = u32::from(ch) as usize;
                out.push_str("\\u00");
                out.push(char::from(HEX[code >> 4]));
                out.push(char::from(HEX[code & 0xf]));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

pub fn write_pretty(value: &Json, out: &mut String) {
    enum Step<'a> {
        Value(&'a Json, usize),
        Text(&'static str),
        Name(&'a str),
        /// A line end and the indent of a level.
        Line(usize),
    }
    let mut stack = vec![Step::Value(value, 0)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Text(text) => out.push_str(text),
            Step::Name(name) => {
                write_string(name, out);
                out.push_str(": ");
            }
            Step::Line(depth) => {
                out.push('\n');
                for _ in 0..depth {
                    out.push_str("  ");
                }
            }
            Step::Value(Json::Array(items), depth) if !items.is_empty() => {
                out.push('[');
                stack.push(Step::Text("]"));
                stack.push(Step::Line(depth));
                for (index, item) in items.iter().enumerate().rev() {
                    if index + 1 < items.len() {
                        stack.push(Step::Text(","));
                    }
                    stack.push(Step::Value(item, depth + 1));
                    stack.push(Step::Line(depth + 1));
                }
            }
            Step::Value(Json::Object(members), depth) if !members.is_empty() => {
                out.push('{');
                stack.push(Step::Text("}"));
                stack.push(Step::Line(depth));
                for (index, (name, item)) in members.iter().enumerate().rev() {
                    if index + 1 < members.len() {
                        stack.push(Step::Text(","));
                    }
                    stack.push(Step::Value(item, depth + 1));
                    stack.push(Step::Name(name));
                    stack.push(Step::Line(depth + 1));
                }
            }
            // Scalars and empty containers are the same as compact text.
            Step::Value(scalar, _) => write(scalar, out),
        }
    }
    out.push('\n');
}
