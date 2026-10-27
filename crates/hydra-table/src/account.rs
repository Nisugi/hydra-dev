//! Who to log in as: the character's account and game from the roster, and the
//! account's password.

use std::path::PathBuf;

use serde::Deserialize;

/// Where Hydra keeps its own files: `HYDRA_DATA_DIR`, or `data` beside the
/// working directory.
pub fn data_dir() -> PathBuf {
    std::env::var_os("HYDRA_DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from)
}

/// One character's login details. Holds no secret.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Login {
    /// The character's name.
    pub character: String,
    /// The account the character is on.
    pub account: String,
    /// The game's code at login: `GS3` for Prime, `GST` for Test, `GSF`
    /// for Shattered.
    pub game_code: String,
}

/// The roster's entry for `character` (`Name`, or `GAME:Name`), matched
/// case-insensitively; `None` when it has none.
///
/// # Errors
///
/// The roster could not be read, or the name is a character on two games
/// and the game was not said: why, in words.
pub fn from_roster(character: &str) -> Result<Option<Login>, String> {
    let entry = crate::roster::find(&data_dir(), character).map_err(|why| why.to_string())?;
    Ok(entry.map(|entry| Login {
        character: entry.character,
        account: entry.account,
        game_code: entry.game_code,
    }))
}

/// The keyring service passwords are stored under.
const KEYRING_SERVICE: &str = "hydra";

/// `account`'s password: keyring, then `HYDRA_PASSWORD_<ACCOUNT>`, then a prompt.
///
/// # Errors
///
/// When the prompt cannot read the terminal.
pub fn password(account: &str) -> std::io::Result<String> {
    if let Some(password) = kept(account) {
        return Ok(password);
    }
    rpassword::prompt_password(format!("Password for account {account}: "))
}

/// `account`'s password where Hydra can read it without asking: the OS
/// keyring, then `HYDRA_PASSWORD_<ACCOUNT>`.
#[must_use]
pub fn kept(account: &str) -> Option<String> {
    let usable = |password: &String| !password.is_empty();
    entry(account)
        .and_then(|entry| entry.get_password())
        .ok()
        .filter(usable)
        .or_else(|| std::env::var(env_name(account)).ok().filter(usable))
}

/// Whether `account`'s password is kept where Hydra can read it without
/// asking: what the hub needs to know before it offers to start a character.
#[must_use]
pub fn saved(account: &str) -> bool {
    kept(account).is_some()
}

/// Keep `password` for `account` in the OS keyring: the hub's box, ticked,
/// once the login proved it right.
///
/// # Errors
///
/// The keyring would not keep it, in its own words.
pub fn keep(account: &str, password: &str) -> Result<(), String> {
    entry(account)
        .and_then(|entry| entry.set_password(password))
        .map_err(|e| e.to_string())
}

/// Forget the password the OS keyring keeps for `account`; none kept is
/// already forgotten. One in the account's variable is the player's own,
/// and stays.
///
/// # Errors
///
/// The keyring would not forget it, in its own words.
pub fn forget(account: &str) -> Result<(), String> {
    match entry(account).and_then(|entry| entry.delete_credential()) {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn entry(account: &str) -> keyring::Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, &account.trim().to_lowercase())
}

/// `HYDRA_PASSWORD_` and the account uppercased, anything not a letter or digit
/// as `_` (an account name is not always a legal variable name).
#[must_use]
pub fn env_name(account: &str) -> String {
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
