//! The one authoring tool an agent calls, `desen_authoring`: its
//! descriptor, and the agent rule it checks before a request reaches the
//! session.
//!
//! The method enum is the core protocol's methods without those the host
//! leaves out; the command `op` enum is the general editor's command kinds.
//! Both come from core, so the schema cannot drift from what the session
//! runs. Core stays the authority on what a request means: an unknown
//! method or op reaches the session, which refuses it in its own words.
//!
//! The tool adds what an agent owes and the session does not ask: what it
//! makes or renames, it names. Every command of a kind whose missing name
//! is the engine's name (`add`, `create` and `rename`; core's
//! `NAMED_KINDS`, 08 §8.3) needs a non-empty `name`. The general editor
//! keeps the name optional for a person, and review's `unnamed-add`
//! finding over the same kinds stays the acceptance backstop for any path
//! that leaves an engine name.
//!
//! The descriptor's description is the guidance's policy, the usage and the
//! host's note, so a client that does not forward the MCP instructions
//! still reads the rules with the tool.

use std::collections::BTreeSet;

use desen_core::authoring::{API_VERSION, METHODS, NAMED_KINDS};
use desen_core::base::json::Json;
use desen_core::editor::CommandKind;

use crate::guidance;

/// The tool's name.
pub const NAME: &str = "desen_authoring";

/// The tool as one host offers it.
#[derive(Debug, Clone)]
pub struct Tool {
    methods: Vec<&'static str>,
    excluded: Vec<String>,
    description: String,
}

/// A tool input the agent rule refuses; the session never sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidInput {
    pub message: String,
}

impl InvalidInput {
    /// The error code of the tool's own response.
    pub const CODE: &'static str = "invalid-tool-input";

    fn new(message: impl Into<String>) -> Self {
        InvalidInput { message: message.into() }
    }

    /// `{ok:false,error:{code,message,diagnostics:[]}}`: the error shape of
    /// an authoring response, without a session's ID or revision.
    pub fn response(&self) -> Json {
        object(vec![
            ("ok", Json::Bool(false)),
            (
                "error",
                object(vec![
                    ("code", text(Self::CODE)),
                    ("message", text(&self.message)),
                    ("diagnostics", Json::Array(Vec::new())),
                ]),
            ),
        ])
    }
}

impl Tool {
    /// The tool offering every core method but those in `exclude`, whose
    /// description ends with the host's `note`.
    pub fn new(exclude: &[&str], note: &str) -> Self {
        Tool {
            methods: METHODS.iter().copied().filter(|method| !exclude.contains(method)).collect(),
            excluded: exclude.iter().map(|method| method.to_string()).collect(),
            description: guidance::description(note),
        }
    }

    /// The methods the tool offers, in the protocol's order.
    pub fn methods(&self) -> &[&'static str] {
        &self.methods
    }

    /// The descriptor `tools/list` gives.
    pub fn descriptor(&self) -> Json {
        object(vec![
            ("name", text(NAME)),
            ("title", text("Desen document authoring")),
            ("description", text(&self.description)),
            ("inputSchema", self.schema()),
        ])
    }

    /// The input schema: `{request}`, one authoring request. Its commands
    /// name their kind, and an `add`, `create` or `rename` its name.
    pub fn schema(&self) -> Json {
        let strings = |items: &[&str]| Json::Array(items.iter().map(|item| text(item)).collect());
        let ops: Vec<&str> = CommandKind::ALL.iter().map(|kind| kind.label()).collect();
        let named: Vec<&str> = NAMED_KINDS.iter().map(|kind| kind.label()).collect();
        let named = object(vec![
            (
                "if",
                object(vec![
                    ("properties", object(vec![("op", object(vec![("enum", strings(&named))]))])),
                    ("required", strings(&["op"])),
                ]),
            ),
            ("then", object(vec![("required", strings(&["name"]))])),
        ]);
        let command = object(vec![
            ("type", text("object")),
            (
                "properties",
                object(vec![
                    ("op", object(vec![("type", text("string")), ("enum", strings(&ops))])),
                    ("name", object(vec![("type", text("string")), ("minLength", Json::Number(1.0))])),
                ]),
            ),
            ("required", strings(&["op"])),
            ("allOf", Json::Array(vec![named])),
            ("additionalProperties", Json::Bool(true)),
        ]);
        let request = object(vec![
            ("type", text("object")),
            (
                "properties",
                object(vec![
                    ("api", object(vec![("const", Json::Number(f64::from(API_VERSION)))])),
                    ("method", object(vec![("type", text("string")), ("enum", strings(&self.methods))])),
                    ("commands", object(vec![("type", text("array")), ("items", command)])),
                ]),
            ),
            ("required", strings(&["api", "method"])),
            ("additionalProperties", Json::Bool(true)),
        ]);
        object(vec![
            ("type", text("object")),
            ("properties", object(vec![("request", request)])),
            ("required", strings(&["request"])),
            ("additionalProperties", Json::Bool(false)),
        ])
    }

    /// The authoring request of the tool's `arguments`, when the agent rule
    /// admits it: an object with only `request`, a request object with
    /// distinct members, no method the host leaves out, and commands that
    /// are objects with distinct members and a text `op`, every `add`,
    /// `create` and `rename` with a non-empty text `name`.
    pub fn validate<'a>(&self, arguments: &'a Json) -> Result<&'a Json, InvalidInput> {
        members(arguments, Some(&["request"]), "The tool arguments")?;
        let request = arguments.get("request").ok_or_else(|| InvalidInput::new("`request` is required."))?;
        members(request, None, "The request")?;
        if let Some(Json::String(method)) = request.get("method")
            && self.excluded.iter().any(|excluded| excluded == method)
        {
            return Err(InvalidInput::new(format!("This host does not offer the method `{method}`.")));
        }
        let Some(Json::Array(commands)) = request.get("commands") else { return Ok(request) };
        for (index, command) in commands.iter().enumerate() {
            let number = index + 1;
            members(command, None, &format!("Command {number}"))?;
            let Some(Json::String(op)) = command.get("op") else {
                return Err(InvalidInput::new(format!("Command {number} needs a text `op`.")));
            };
            let named = matches!(command.get("name"), Some(Json::String(name)) if !name.is_empty());
            if NAMED_KINDS.iter().any(|kind| kind.label() == op) && !named {
                return Err(InvalidInput::new(format!(
                    "Command {number} (`{op}`) needs a non-empty text `name`: a meaningful English name, things in kebab-case and types capitalized."
                )));
            }
        }
        Ok(request)
    }
}

/// Refuses a value that is not an object, or whose members repeat or are
/// not in `allowed`.
fn members(value: &Json, allowed: Option<&[&str]>, what: &str) -> Result<(), InvalidInput> {
    let Json::Object(members) = value else {
        return Err(InvalidInput::new(format!("{what} must be a JSON object.")));
    };
    let mut seen = BTreeSet::new();
    for (name, _) in members {
        if !seen.insert(name) || allowed.is_some_and(|allowed| !allowed.contains(&name.as_str())) {
            return Err(InvalidInput::new(format!(
                "{what}: `{name}` is repeated or is not a supported field."
            )));
        }
    }
    Ok(())
}

pub(crate) fn text(value: &str) -> Json {
    Json::String(value.into())
}

pub(crate) fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}
