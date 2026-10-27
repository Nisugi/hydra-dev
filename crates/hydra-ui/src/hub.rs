//! What a hub asks of whoever runs the sessions: start a character, quit
//! one, log a stopped one back in, start a team, shut Hydra down; and, from
//! the window's Not launched, New login and Teams tabs, log one in by what
//! was typed, list an account's characters, and keep the roster, the teams
//! and the kept passwords.
//!
//! One answerer, the binary, which alone knows the roster and the keyring.
//! Here, without a toolkit, so a later web hub names the same requests.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// A request from a hub, for whoever runs the sessions.
///
/// A session is named by its number in the host table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubRequest {
    /// Start this character: one the hub offered as available.
    Add(String),
    /// Start this character with no play window, as a start from the phone
    /// does: nobody is at the computer. A card opens a window later.
    AddHeadless(String),
    /// Quit this session and take it off the table.
    Remove(u32),
    /// Log this stopped session's character back in.
    Reconnect(u32),
    /// Shut Hydra down in order, as Ctrl-C does.
    Shutdown,
    /// Log a character in by what the player typed: the window's hub asks
    /// it, and so does the web page's login form, answered only for a page
    /// on the device Hydra runs on, so a password crosses only a connection
    /// from that device.
    Login(Login),
    /// Take this character off the roster, named as the roster names it.
    Forget(String),
    /// Forget the password kept for this account.
    ForgetPassword(String),
    /// Star this roster character as a favourite, or unstar it.
    Favourite(String, bool),
    /// Call this roster character, named as the roster names it, by this
    /// nickname where it is tagged; empty, by its name.
    Nickname(String, String),
    /// List the characters an account has on one game. The binary answers
    /// with a line and gives the window the [`Listing`]. Asked as
    /// [`HubRequest::Login`] is, a password with it.
    Characters(Account),
    /// Put this character on the roster without playing it.
    Remember(Saved),
    /// A character's settings pages, named as the roster names it
    /// (`GAME:Name`): the binary gives them to the window, and says nothing.
    Settings(String),
    /// Change one setting on a character's page; the binary says what it
    /// did and gives the window the pages as they are now.
    Change(crate::settings::Change),
    /// Keep this team: a new one, or the one named `was`, perhaps renamed.
    SaveTeam {
        /// The name of the team it replaces, when it is an edit.
        was: Option<String>,
        /// The team as it is to be kept.
        team: TeamCard,
    },
    /// Forget the team of this name.
    ForgetTeam(String),
    /// Start the team of this name: each of its characters not already
    /// playing, with its kept password, its windows where the team keeps
    /// them.
    LaunchTeam(String),
    /// Shut Hydra down in order and start it again, the hub open: so an
    /// update fetched runs. With `again`, the characters playing start
    /// again with it, each with its team.
    Restart {
        /// The characters playing start again.
        again: bool,
    },
}

/// An account logged in to list its characters: the Not launched tab's login,
/// typed without a character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// The account.
    pub account: String,
    /// Its password.
    pub password: Password,
    /// The game's code: `GS3` is Prime.
    pub game: String,
    /// Keep the password in the OS keyring once the service has proved it.
    pub remember: bool,
}

/// A character to put on the roster, as an account's listing named it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// The character, as the service spells it.
    pub character: String,
    /// The account it is on.
    pub account: String,
    /// The game's code.
    pub game: String,
    /// Starred as it is put on.
    pub favourite: bool,
}

/// The characters an account has on one game, as the login service listed
/// them, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// The account.
    pub account: String,
    /// The game's code.
    pub game: String,
    /// The characters, by name.
    pub characters: Vec<String>,
}

/// A login typed whole, in the window's launcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    /// The account.
    pub account: String,
    /// Its password.
    pub password: Password,
    /// The game's code: `GS3` is Prime.
    pub game: String,
    /// The character, by name.
    pub character: String,
    /// Keep the password in the OS keyring once the login is proven.
    pub remember: bool,
}

/// A password, which says it is hidden when printed: a request is logged by
/// its `Debug`, and a password must never be.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    /// `password`, to be kept hidden.
    #[must_use]
    pub fn new(password: String) -> Self {
        Self(password)
    }

    /// The password itself, for the login that needs it and nothing else.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(hidden)")
    }
}

/// One character on the roster, as the window's launcher shows it: never a
/// password, only whether one is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RosterCard {
    /// The character, as the player spells it.
    pub character: String,
    /// The account it is on.
    pub account: String,
    /// The game's code it logs in to.
    pub game: String,
    /// Whether its account's password is kept where Hydra can read it
    /// without asking: the keyring, or the account's variable.
    pub kept: bool,
    /// Whether the player starred it.
    pub favourite: bool,
    /// What its tag says where it is tagged, when the player gave it one.
    pub nickname: Option<String>,
}

/// A team: roster characters started together, each of its windows kept
/// where it was put for this team, apart from where the character's own
/// go. One character per account, since an account plays one at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamCard {
    /// Its name, as the player spells it.
    pub name: String,
    /// Its characters, each as the roster names it: `GAME:Name`.
    pub members: Vec<String>,
    /// How its characters are shown as it starts.
    pub mode: TeamMode,
}

/// How a team's characters are shown as it starts; and, as its settings
/// say, a character started on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamMode {
    /// Their play windows open; with Hydra resting, those alone, the hub
    /// left hidden.
    #[default]
    Gui,
    /// No play window: each character's card opens one.
    Headless,
    /// No play window on this computer: the web page is served for them.
    Web,
    /// No play window: a terminal opens on each, in a console window of
    /// its own.
    Tui,
}

impl TeamMode {
    /// Every mode, in the order offered.
    pub const ALL: [Self; 4] = [Self::Gui, Self::Headless, Self::Web, Self::Tui];

    /// As a player reads it.
    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            Self::Gui => "play windows",
            Self::Headless => "headless",
            Self::Web => "web page",
            Self::Tui => "terminal",
        }
    }

    /// What it does, in words for the player: a choice's hover text.
    #[must_use]
    pub fn help(self) -> &'static str {
        match self {
            Self::Gui => {
                "Their play windows open; with Hydra resting, those alone, the hub left hidden"
            }
            Self::Headless => "No play window: each card opens one",
            Self::Web => "No play window on this computer: the web page is served for them",
            Self::Tui => "No play window: a terminal opens on each, in a console window of its own",
        }
    }
}

/// What answers a hub's requests: the owner of the session table. It returns
/// one line for the hub that asked. A closure, not a trait: there is one
/// answerer.
pub type HubControl =
    Arc<dyn Fn(HubRequest) -> Pin<Box<dyn Future<Output = String> + Send>> + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;

    /// A login printed -- as a request is, when logged -- never shows its
    /// password.
    #[test]
    fn a_password_never_prints() {
        let login = HubRequest::Login(Login {
            account: "ashryn01".to_owned(),
            password: Password::new("hunter2".to_owned()),
            game: "GS3".to_owned(),
            character: "Ashryn".to_owned(),
            remember: true,
        });
        let printed = format!("{login:?} {login:#?}");
        assert!(!printed.contains("hunter2"), "{printed}");
        assert!(printed.contains("Password(hidden)"));
        let HubRequest::Login(login) = login else {
            unreachable!()
        };
        assert_eq!(login.password.expose(), "hunter2");
    }
}
