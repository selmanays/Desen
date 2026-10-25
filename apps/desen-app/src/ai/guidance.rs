//! The App's host part of the shared agent pipeline (shared agent pipeline
//! decision): the policy, the mode texts, the tool and the MCP lifecycle are
//! `desen_agent`'s, read from the pinned SDK. The App adds only what it owns:
//! its note about the private Session and the designer's later Apply, and the
//! methods its worker offers once it has opened that Session itself.

use desen_agent::guidance;
use desen_core::authoring::Methods;

use super::{Failure, FailureKind};

/// What this host adds to the shared guidance and the tool's description.
pub(super) const NOTE: &str = "The App opened this PRIVATE authoring Session with the work's scope before your turn; the tool offers no open. Accepted changes must be applied inside this PRIVATE authoring Session before finishing; the human's Desen App Apply action is separate and happens later.";

/// The methods the worker's session offers: every method but `open`, since
/// the worker opens the session with the work's scope before the model runs.
pub(super) fn methods() -> Result<Methods, Failure> {
    Methods::excluding(&["open"]).map_err(|_| Failure::new(FailureKind::InvalidState))
}

/// The system prompt of a generation: the shared instructions with this
/// host's note, then the published reference of the pinned SDK.
pub(super) fn instructions() -> Result<String, Failure> {
    let reference = guidance::reference().map_err(|_| Failure::new(FailureKind::InvalidState))?;
    Ok(format!("{}\n\n{reference}", guidance::instructions(NOTE)))
}

/// The description of a transport's own authoring tool: the shared policy
/// and usage, this host's note and the transport's `note` on how its input
/// is framed.
pub(super) fn tool_description(note: &str) -> String {
    guidance::description(&format!("{NOTE} {note}"))
}
