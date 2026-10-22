//! Provider sign-in belongs to the App service, outside designer documents.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

use super::{Failure, FailureKind, Provider};

#[derive(Clone)]
pub struct AuthContext {
    pub account: String,
    pub session: String,
    pub cancelled: Arc<AtomicBool>,
    pub deadline: Instant,
}

impl AuthContext {
    pub fn is_active(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire) && Instant::now() < self.deadline
    }

    pub fn require_active(&self) -> Result<(), Failure> {
        if self.is_active() { Ok(()) } else { Err(Failure::new(FailureKind::Reauthentication)) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginPhase {
    Pending,
    Connected,
    Cancelled,
    Failed,
}

/// Public, bounded status only. Tokens and callback codes never enter it.
#[derive(Debug, Clone)]
pub struct Login {
    pub id: String,
    pub provider: Provider,
    pub phase: LoginPhase,
    pub authorization_url: Option<String>,
    pub user_code: Option<String>,
    pub connection: Option<String>,
    pub failure: Option<Failure>,
}

#[derive(Debug, Clone, Copy)]
pub struct Disconnection {
    pub remote_confirmed: bool,
}
