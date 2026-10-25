//! Compose host-selected provider adapters without granting cross-account access.

use std::sync::Arc;

use super::accounts::{AuthContext, Disconnection, Login};
use super::http::{Availability, Connection, Factory, ProviderStatus};
use super::{Failure, FailureKind, Provider, Transport};

pub struct Providers {
    chatgpt: Option<Arc<dyn Factory>>,
    claude: Option<Arc<dyn Factory>>,
}

impl Providers {
    pub fn new(chatgpt: Option<Arc<dyn Factory>>, claude: Option<Arc<dyn Factory>>) -> Self {
        Self { chatgpt, claude }
    }

    fn provider(&self, provider: Provider) -> Result<&dyn Factory, Failure> {
        let adapter = match provider {
            Provider::ChatGpt => &self.chatgpt,
            Provider::Claude => &self.claude,
        };
        adapter.as_deref().ok_or_else(|| Failure::new(FailureKind::Unconfigured))
    }

    fn route(&self, id: &str) -> Result<&dyn Factory, Failure> {
        if id.strip_prefix("chatgpt-").is_some_and(identifier) {
            self.provider(Provider::ChatGpt)
        } else if id.strip_prefix("claude-").is_some_and(identifier) {
            self.provider(Provider::Claude)
        } else {
            Err(Failure::new(FailureKind::Missing))
        }
    }
}

fn identifier(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

impl Factory for Providers {
    fn quotas(&self, context: &AuthContext) -> Result<Vec<super::quota::Account>, Failure> {
        context.require_active()?;
        // Independent providers share the authenticated request, not an I/O
        // lock or a serial timeout. Neither query starts a model generation.
        let result = std::thread::scope(|threads| {
            let pending: Vec<_> = [Provider::ChatGpt, Provider::Claude]
                .into_iter()
                .map(|provider| (provider, threads.spawn(move || self.provider(provider)?.quotas(context))))
                .collect();
            let mut accounts = Vec::new();
            for (provider, pending) in pending {
                match pending.join().unwrap_or_else(|_| Err(Failure::new(FailureKind::Unavailable))) {
                    Ok(rows) if rows.iter().all(|row| row.provider == provider) => accounts.extend(rows),
                    Ok(_) => accounts.push(super::quota::unavailable(
                        provider,
                        Failure::new(FailureKind::MalformedResponse),
                    )),
                    Err(failure) => accounts.push(super::quota::unavailable(provider, failure)),
                }
            }
            accounts
        });
        context.require_active()?;
        Ok(result)
    }

    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        let mut result = Vec::new();
        for provider in [Provider::ChatGpt, Provider::Claude] {
            match self.provider(provider) {
                Ok(adapter) => result.extend(adapter.providers(account)?),
                Err(_) => result.push(ProviderStatus { provider, availability: Availability::Unconfigured }),
            }
        }
        Ok(result)
    }

    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        std::thread::scope(|threads| {
            let pending: Vec<_> = [(Provider::ChatGpt, &self.chatgpt), (Provider::Claude, &self.claude)]
                .into_iter()
                .filter_map(|(provider, adapter)| {
                    adapter
                        .as_ref()
                        .map(|adapter| (provider, threads.spawn(move || adapter.connections(account))))
                })
                .collect();
            let mut result = Vec::new();
            let mut failure = None;
            let mut available = pending.is_empty();
            for (provider, pending) in pending {
                let rows = pending.join().unwrap_or_else(|_| Err(Failure::new(FailureKind::Unavailable)));
                match rows {
                    Ok(rows)
                        if rows.iter().all(|row| row.provider == provider)
                            && super::http::connections_json(rows.clone(), usize::MAX).is_ok() =>
                    {
                        available = true;
                        result.extend(rows);
                    }
                    Ok(_) => {
                        failure.get_or_insert_with(|| Failure::new(FailureKind::MalformedResponse));
                    }
                    Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
            if available {
                Ok(result)
            } else {
                Err(failure.unwrap_or_else(|| Failure::new(FailureKind::Unavailable)))
            }
        })
    }

    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        self.route(connection)?.transport(account, connection)
    }

    fn begin_login(&self, context: AuthContext, provider: Provider) -> Result<Login, Failure> {
        context.require_active()?;
        self.provider(provider)?.begin_login(context, provider)
    }

    fn login_status(&self, context: &AuthContext, id: &str) -> Result<Login, Failure> {
        context.require_active()?;
        self.route(id)?.login_status(context, id)
    }

    fn cancel_login(&self, context: &AuthContext, id: &str) -> Result<(), Failure> {
        context.require_active()?;
        self.route(id)?.cancel_login(context, id)
    }

    fn disconnect(&self, account: &str, connection: &str) -> Result<Disconnection, Failure> {
        self.route(connection)?.disconnect(account, connection)
    }

    fn callback_path(&self) -> Option<String> {
        self.chatgpt.as_ref().and_then(|adapter| adapter.callback_path())
    }

    fn complete_login(&self, query: &str) -> Result<(), Failure> {
        self.provider(Provider::ChatGpt)?.complete_login(query)
    }
}
