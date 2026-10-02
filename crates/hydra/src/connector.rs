//! The live connector: log in and open the game connection, once per
//! connection the session asks for.
//!
//! Blueprint: Cena's `cena/src/connector.rs`.

use hydra_net::{Credentials, EaccessError, LiveSource, Prefer, Provider};
use hydra_session::{ConnectError, Connector, Retryability};

use crate::account::Login;

/// Logs one character in, each time the session connects.
pub struct LiveConnector {
    login: Login,
    password: String,
    pin: std::path::PathBuf,
    attempts: u32,
    /// Launch keys, for the session log to redact.
    secrets: Vec<String>,
}

impl LiveConnector {
    /// A connector for `login`, with its password and the certificate pin.
    pub const fn new(login: Login, password: String, pin: std::path::PathBuf) -> Self {
        Self {
            login,
            password,
            pin,
            attempts: 0,
            secrets: Vec::new(),
        }
    }
}

impl std::fmt::Debug for LiveConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveConnector")
            .field("character", &self.login.character)
            .field("game_code", &self.login.game_code)
            .field("password", &"<redacted>")
            .field("attempts", &self.attempts)
            .finish_non_exhaustive()
    }
}

impl Connector for LiveConnector {
    type Source = LiveSource;

    async fn connect(&mut self) -> Result<LiveSource, ConnectError> {
        self.attempts += 1;
        let who = format!("[{}]", self.login.character);
        eprintln!("{who} [connect] attempt {}: logging in", self.attempts);
        let credentials = Credentials {
            account: &self.login.account,
            password: &self.password,
            character: &self.login.character,
            game_code: &self.login.game_code,
        };
        // eAccess first; the play.net web login only when eAccess can't be
        // reached.
        let (payload, provider) =
            hydra_net::authenticate_via(credentials, Prefer::Eaccess, &self.pin, |stage| {
                eprintln!("{who} [login] {stage}");
            })
            .await
            .map_err(classify)?;
        if provider == Provider::WebLogin {
            eprintln!("{who} [connect] logged in via the web-login fallback");
        }
        self.secrets.push(payload.key.clone());
        let socket = hydra_net::connect_game(&payload)
            .await
            .map_err(|error| ConnectError::transient("game_connect", error.to_string()))?;
        eprintln!("{who} [connect] connected");
        Ok(socket)
    }

    fn take_secrets(&mut self) -> Vec<String> {
        std::mem::take(&mut self.secrets)
    }
}

/// A refused login is fatal: retrying a wrong password could lock the
/// account. Anything else is a link failing on the way, and is retried.
fn classify(error: EaccessError) -> ConnectError {
    ConnectError {
        stage: error.stage,
        detail: error.detail,
        retryability: if error.fatal {
            Retryability::Fatal
        } else {
            Retryability::Transient
        },
    }
}
