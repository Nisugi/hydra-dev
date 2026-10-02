//! Who to log in as: the character's account and game from the roster, and the
//! account's password.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

/// Where Hydra keeps its own files: `HYDRA_DATA_DIR`, or `data` beside the
/// working directory.
pub fn data_dir() -> PathBuf {
    std::env::var_os("HYDRA_DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from)
}

/// One character's login details. Holds no secret.
#[derive(Clone, Debug, Deserialize)]
pub struct Login {
    pub character: String,
    pub account: String,
    pub game_code: String,
}

/// `data/roster.json`, the same shape Cena wrote.
#[derive(Deserialize)]
struct Roster {
    characters: BTreeMap<String, Login>,
}

/// The roster's entry for `character`, matched case-insensitively.
pub fn from_roster(character: &str) -> Option<Login> {
    let text = std::fs::read_to_string(data_dir().join("roster.json")).ok()?;
    let roster: Roster = serde_json::from_str(&text).ok()?;
    roster
        .characters
        .into_values()
        .find(|l| l.character.eq_ignore_ascii_case(character))
}

/// The keyring service passwords are stored under.
const KEYRING_SERVICE: &str = "hydra";

/// `account`'s password: keyring, then `HYDRA_PASSWORD_<ACCOUNT>`, then a prompt.
///
/// # Errors
///
/// When the prompt cannot read the terminal.
pub fn password(account: &str) -> std::io::Result<String> {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, &account.trim().to_lowercase())
        && let Ok(password) = entry.get_password()
    {
        return Ok(password);
    }
    if let Ok(password) = std::env::var(env_name(account)) {
        return Ok(password);
    }
    rpassword::prompt_password(format!("Password for account {account}: "))
}

/// `HYDRA_PASSWORD_` and the account uppercased, anything not a letter or digit
/// as `_` (an account name is not always a legal variable name).
fn env_name(account: &str) -> String {
    let tail: String = account
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("HYDRA_PASSWORD_{tail}")
}

#[cfg(test)]
mod tests {
    use super::env_name;

    #[test]
    fn env_name_is_uppercased_with_underscores() {
        assert_eq!(env_name(" my.acct-1 "), "HYDRA_PASSWORD_MY_ACCT_1");
    }
}
