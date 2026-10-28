//! The player's own Lich, started as a child of Hydra.
//!
//! **It is never handed a password.** It runs code Hydra did not write: any
//! script can read its environment (`ENV[...]` in Ruby). A password given
//! through the environment, `HYDRA_PASSWORD_<ACCOUNT>` (the binary's
//! `account::env_name`), lives in Hydra's own environment, which a child
//! inherits unless told otherwise; [`command`] removes every variable of that
//! family before anything else is set. The rest of the environment (`PATH`,
//! Ruby's and the system's own variables) is inherited as before.
//!
//! **On Windows it has no console window.** Ruby is a console program, and
//! one started by Hydra with no console of its own -- resting in the
//! background, or started fresh -- would be given a window of its own,
//! empty, since Lich talks to Hydra through pipes and sockets.

use std::ffi::OsStr;

/// What every password variable's name starts with: `HYDRA_PASSWORD_` and
/// the account (the binary's `account::env_name`).
pub const PASSWORD_PREFIX: &str = "HYDRA_PASSWORD_";

/// A command for `program` whose environment is Hydra's without a password
/// in it: every variable named [`PASSWORD_PREFIX`] and more, matched without
/// regard to case, as Windows matches a variable's name. On Windows it
/// opens no console window.
#[must_use]
pub fn command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program);
    for (name, _) in std::env::vars_os() {
        if is_password(&name) {
            command.env_remove(name);
        }
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Whether the variable `name` holds a password.
fn is_password(name: &OsStr) -> bool {
    name.to_str().is_some_and(|name| {
        name.get(..PASSWORD_PREFIX.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(PASSWORD_PREFIX))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A variable set in the process that runs this test again; never in the
    /// one `cargo test` started, which has none.
    const PROBE: &str = "HYDRA_PASSWORD_PROBE";
    /// Not a password: inherited, to show the child has Hydra's environment.
    const KEPT: &str = "HYDRA_PROBE_KEPT";

    #[test]
    fn a_password_variable_is_known_by_its_name() {
        assert!(is_password(OsStr::new("HYDRA_PASSWORD_NISUGI")));
        assert!(is_password(OsStr::new("hydra_password_nisugi")));
        assert!(!is_password(OsStr::new("HYDRA_MAP")));
        assert!(!is_password(OsStr::new("PATH")));
    }

    /// A child started through [`command`] has Hydra's environment, less its
    /// password. Rust 2024 makes setting a variable in this process unsafe,
    /// so this test runs itself again in a process that has one, and that
    /// process starts the system's own lister of the environment, which
    /// every machine has, and reads what it sees.
    #[tokio::test]
    async fn a_child_is_never_handed_a_password() {
        if std::env::var_os(PROBE).is_none() {
            let me = std::env::current_exe().unwrap();
            let ran = std::process::Command::new(me)
                .args([
                    "--exact",
                    "child::tests::a_child_is_never_handed_a_password",
                    "--nocapture",
                ])
                .env(PROBE, "hunter2")
                .env(KEPT, "yes")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&ran.stdout);
            let why = String::from_utf8_lossy(&ran.stderr);
            assert!(ran.status.success(), "{said}{why}");
            assert!(said.contains("1 passed"), "the inner run ran: {said}");
            return;
        }
        let mut lister = if cfg!(windows) {
            command("cmd")
        } else {
            command("env")
        };
        if cfg!(windows) {
            lister.args(["/c", "set"]);
        }
        let seen = lister.output().await.unwrap();
        assert!(seen.status.success(), "the environment was listed");
        let printed = String::from_utf8_lossy(&seen.stdout);
        let names: Vec<&str> = printed
            .lines()
            .filter_map(|line| line.split_once('=').map(|(name, _)| name))
            .collect();
        assert!(names.contains(&KEPT), "the rest is inherited: {names:?}");
        assert!(
            !names.iter().any(|name| is_password(OsStr::new(name))),
            "{names:?}"
        );
    }
}
