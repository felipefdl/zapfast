//! The MCP server of this fork: lets AI agents on this computer list, read,
//! search and send messages through the accounts linked here.
//!
//! [`Host`] belongs to the window and starts or stops the server to match the
//! settings. The server ([`server`]) answers on a thread of its own, and its
//! tools ([`tools`]) ask each account's worker, which owns the archive and the
//! connection, for everything ([`protocol`]).

use std::sync::{Arc, PoisonError, RwLock};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

use crate::account::Account;
use crate::backend::Command;

pub mod protocol;
mod server;
pub mod tools;

/// Where the server listens unless the settings file says otherwise. IANA
/// assigns it to nobody, and it is below the ports systems hand out.
const DEFAULT_PORT: u16 = 28417;

/// The server's settings.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub port: u16,
    /// The bearer token every request needs; empty until the server is first
    /// turned on.
    pub token: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
            token: String::new(),
        }
    }
}

impl std::fmt::Debug for Config {
    /// Leaves the token out, so no log or assertion can print it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("enabled", &self.enabled)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl Config {
    pub fn address(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    pub fn url(&self) -> String {
        format!("http://{}{}", self.address(), server::PATH)
    }

    /// The configuration an MCP client takes, with `token` in its header.
    pub fn client_json(&self, token: &str) -> String {
        let config = serde_json::json!({
            "mcpServers": {
                "zapfast": {
                    "type": "http",
                    "url": self.url(),
                    "headers": { "Authorization": format!("Bearer {token}") },
                }
            }
        });
        format!("{config:#}")
    }

    /// Replaces the token with 32 new bytes from the system.
    pub fn regenerate_token(&mut self) -> Result<(), getrandom::Error> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes)?;
        self.token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
        Ok(())
    }
}

/// What the MCP page asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum PageAction {
    ShowToken(bool),
    RegenerateToken,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Stopped,
    Running,
    /// Why the server could not start, in the system's words.
    Failed(String),
}

/// A linked account as the server reaches it.
#[derive(Clone)]
struct Entry {
    id: String,
    commands: UnboundedSender<Command>,
}

/// The accounts the server can reach, kept current by the window.
#[derive(Clone, Default)]
struct Registry(Arc<RwLock<Vec<Entry>>>);

impl Registry {
    fn entries(&self) -> Vec<Entry> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn update(&self, accounts: &[Account]) {
        let current = {
            let entries = self.0.read().unwrap_or_else(PoisonError::into_inner);
            entries.len() == accounts.len()
                && entries.iter().zip(accounts).all(|(entry, account)| {
                    entry.id == account.id.as_str()
                        && account
                            .backend
                            .command_sender()
                            .same_channel(&entry.commands)
                })
        };
        if current {
            return;
        }
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = accounts
            .iter()
            .map(|account| Entry {
                id: account.id.as_str().to_owned(),
                commands: account.backend.command_sender().clone(),
            })
            .collect();
    }
}

/// The token the running server compares requests against.
#[derive(Clone, Default)]
struct Token(Arc<RwLock<String>>);

impl Token {
    fn matches(&self, given: &str) -> bool {
        use subtle::ConstantTimeEq as _;
        let token = self.0.read().unwrap_or_else(PoisonError::into_inner);
        !token.is_empty() && bool::from(token.as_bytes().ct_eq(given.as_bytes()))
    }

    fn update(&self, token: &str) {
        if *self.0.read().unwrap_or_else(PoisonError::into_inner) != token {
            token.clone_into(&mut self.0.write().unwrap_or_else(PoisonError::into_inner));
        }
    }
}

/// The window's side of the server.
#[derive(Default)]
pub struct Host {
    accounts: Registry,
    token: Token,
    server: Option<server::Server>,
    /// The port last asked for, so a port in use is not retried every frame.
    wanted: Option<u16>,
    pub status: Status,
    /// Whether the page shows the token in full.
    pub token_shown: bool,
}

impl Host {
    /// Brings the server in line with `config` and `accounts`; cheap when
    /// nothing changed. Returns whether it filled in `config`'s token.
    pub fn sync(&mut self, config: &mut Config, accounts: &[Account]) -> bool {
        let mut created = false;
        if config.enabled && config.token.is_empty() {
            if let Err(error) = config.regenerate_token() {
                self.stop();
                self.status = Status::Failed(error.to_string());
                return false;
            }
            created = true;
        }
        self.accounts.update(accounts);
        self.token.update(&config.token);
        let wanted = config.enabled.then_some(config.port);
        if wanted != self.wanted {
            self.stop();
            self.wanted = wanted;
            if let Some(port) = wanted {
                self.start(port);
            }
        }
        created
    }

    fn start(&mut self, port: u16) {
        match server::Server::start(port, self.token.clone(), self.accounts.clone()) {
            Ok(server) => {
                log::info!("the MCP server is listening on port {}", server.port);
                self.server = Some(server);
                self.status = Status::Running;
            }
            Err(error) => {
                log::warn!("the MCP server could not start on port {port}: {error}");
                self.status = Status::Failed(error.to_string());
            }
        }
    }

    /// Stops the server, closing its connections and its port.
    pub fn stop(&mut self) {
        self.server = None;
        self.wanted = None;
        self.status = Status::Stopped;
    }
}
