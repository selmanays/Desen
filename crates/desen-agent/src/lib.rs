//! The framework's shared agent pipeline (shared agent pipeline decision,
//! items 1, 5 and 6): the guidance an agent reads, the one authoring tool
//! it calls, the MCP lifecycle that serves both, and the context message
//! that starts a work.
//!
//! - `guidance`: the ontology-first policy, the text of each work mode, the
//!   tool's usage, and the published reference read from the SDK's docs
//!   for a host's own system prompt (the MCP lifecycle does not serve it).
//! - `tool`: the `desen_authoring` descriptor, whose description carries
//!   the policy and whose method enum is the methods the host's session
//!   offers, and the agent rule it checks before a request reaches the
//!   session.
//! - `mcp`: the MCP lifecycle without a transport; a host frames messages,
//!   runs tool calls in its own authoring session and its own tools'
//!   calls itself, and may bind the work to the scope it opened with.
//! - `context`: the message of one work: its mode, its exact scope and the
//!   designer's request.
//!
//! Every host uses the same parts with its own session. None of them reads
//! a file, an account or a provider.

#![forbid(unsafe_code)]

pub mod context;
pub mod guidance;
pub mod mcp;
pub mod tool;

#[cfg(test)]
mod tests;
