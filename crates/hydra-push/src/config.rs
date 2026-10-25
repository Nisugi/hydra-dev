//! What the relay runs with: one TOML file, `/etc/hydra-push/config.toml`
//! unless named on the command line.
//!
//! ```toml
//! listen = "127.0.0.1:8787"
//! team_id = "ABCDE12345"
//! key_id = "XYZ123ABCD"
//! key_file = "/etc/hydra-push/AuthKey_XYZ123ABCD.p8"
//! topic = "dev.hydrafe"
//! state = "/var/lib/hydra-push"
//! ```

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Where the file is looked for when none is named.
pub const DEFAULT: &str = "/etc/hydra-push/config.toml";

/// The relay's settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where it listens: localhost, nginx in front.
    #[serde(default = "listen")]
    pub listen: SocketAddr,
    /// The Apple team that signs HydraFE.
    pub team_id: String,
    /// The push key's id, as the developer portal names it.
    pub key_id: String,
    /// The push key, the `.p8` file the portal gave.
    pub key_file: PathBuf,
    /// The app's bundle id.
    #[serde(default = "topic")]
    pub topic: String,
    /// Where the desktops' token hashes are kept.
    pub state: PathBuf,
}

fn listen() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], 8787))
}

fn topic() -> String {
    "dev.hydrafe".to_owned()
}

impl Config {
    /// The settings in `text`.
    ///
    /// # Errors
    ///
    /// They do not read.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// The settings in the file at `path`.
    ///
    /// # Errors
    ///
    /// It could not be read, or does not read.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))?;
        Self::parse(&text).map_err(|why| format!("{}: {why}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_read_with_their_defaults() {
        let config = Config::parse(
            "team_id = \"T\"\nkey_id = \"K\"\nkey_file = \"/k.p8\"\nstate = \"/s\"\n",
        );
        assert_eq!(
            config,
            Ok(Config {
                listen: listen(),
                team_id: "T".to_owned(),
                key_id: "K".to_owned(),
                key_file: PathBuf::from("/k.p8"),
                topic: "dev.hydrafe".to_owned(),
                state: PathBuf::from("/s"),
            })
        );
        assert!(Config::parse("team_id = \"T\"\nwhat = 1\n").is_err());
    }
}
