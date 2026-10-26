//! What the binary and the window share: every character seated, and what
//! the hub shows of the roster, and the way the hub asks the binary for
//! something.
//!
//! The binary owns the session table and the roster: it seats a
//! character as it starts one, unseats one it takes off, and tells the board
//! the roster, the characters it can start, and an account's listing. The
//! hub asks it through [`HubControl`], and the answer is shown for a while.
//!
//! The web page reads the same board: the colours the window wears, and
//! whether the page is wanted and on which port, which the window sets from
//! its own settings, a team started for the web asks for besides, and the
//! page's server follows ([`Sessions::web_wanted`]); the server says where
//! it listens, or why it does not, for the hub.
//!
//! The binary also says here how the windows are opened
//! ([`Sessions::opener`]): the session table asks for them so, with or
//! without the hub, when a team starts with its play windows; and for a
//! terminal of its own on a character shown in one.
//!
//! Hydra's own settings (`window.toml`, [`Own`]) are held here once, for
//! every front end: a change one makes is the one every other sees, and
//! none writes back what it held before. What Hydra has to tell the
//! player with no character to tell it to -- a file that would not write,
//! highlights that cannot be used -- is said here ([`Sessions::tell`]),
//! and every hub shows what it has not shown yet.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hydra_ui::settings::Page;
use hydra_ui::theme::Palette;
use hydra_ui::{HubControl, HubRequest, Listing, RosterCard, TeamCard};
use tokio::sync::watch;

use crate::highlights::Highlights;
use crate::own::Own;

/// The merged streams, shared by every seat's feed and the hub.
pub type Merged = Arc<std::sync::Mutex<hydra_ui::MergedHistory>>;
use crate::seat::{Seat, Wake};

/// How long the hub shows the binary's answer to a request.
const SAID_FOR: Duration = Duration::from_secs(8);

/// How long a terminal's wait for a character it asked to start holds.
const AWAIT_FOR: Duration = Duration::from_mins(5);

/// How many of the things told a hub that has not looked can still find.
const TOLD_KEPT: usize = 32;

/// The board, shared: clones are the same board.
#[derive(Clone)]
pub struct Sessions {
    board: Arc<Mutex<Board>>,
    wake: Wake,
    highlights: Highlights,
    /// The shared streams merged across every character, for the hub's
    /// Chat card: each seat's feed offers what it hears.
    merged: Merged,
    /// The port the web page is wanted on; `None`, not wanted.
    web: watch::Sender<Option<u16>>,
    /// The run is over: the window closes, if it is open, and the binary
    /// stops every character.
    closing: watch::Sender<bool>,
    /// Hydra's own settings, one for every front end.
    own: Arc<Mutex<Own>>,
}

impl Default for Sessions {
    fn default() -> Self {
        Self::new(Wake::default())
    }
}

/// How the windows are asked to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// The hub, in front: shown again if it was closed.
    Hub,
    /// The play windows the characters keep, the hub left hidden: a team
    /// started with its play windows while Hydra rests.
    PlayWindows,
    /// The play window of the seat with this number, in front, the hub
    /// left as it is: a character started or shown again from the tray.
    /// With the windows closed, they open as [`Open::PlayWindows`], this
    /// seat's window among them.
    Seat(u32),
    /// A terminal of its own on the seat with this number, the windows left
    /// as they are: a character shown in a terminal, started.
    Terminal(u32),
}

/// What opens the windows, as the binary says: asked of any thread.
pub type Opener = Arc<dyn Fn(Open) + Send + Sync>;

/// Where the web page's server is, as the hub says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebAt {
    /// Listening: the address a phone opens, its pairing in it.
    Listening(String),
    /// Wanted, and not listening: why.
    Failed(String),
}

#[derive(Default)]
struct Board {
    seats: Vec<Arc<Seat>>,
    offered: Vec<String>,
    roster: Vec<RosterCard>,
    teams: Vec<TeamCard>,
    listing: Option<Listing>,
    said: Option<(String, Instant)>,
    control: Option<HubControl>,
    /// The pages the binary last gave the settings menu, and whose.
    settings: Option<(String, Vec<Page>)>,
    /// The colours the window wears, once it wears some.
    palette: Option<Palette>,
    /// Where the web page's server is; `None` while it is not wanted.
    web_at: Option<WebAt>,
    /// The port the web page's setting wants it on; `None`, switched off.
    web_setting: Option<u16>,
    /// The port a team started for the web wants it on, for the rest of
    /// the run, whatever the setting says.
    web_team: Option<u16>,
    /// What opens the windows, once the binary has said.
    opener: Option<Opener>,
    /// What Hydra told the player, numbered from 1, the last
    /// [`TOLD_KEPT`] of it.
    told: std::collections::VecDeque<(u64, String)>,
    /// The number the next thing told takes, less one.
    told_last: u64,
    /// The characters terminals asked to start or show, each by the name
    /// asked with, and when.
    awaited: Vec<(String, Instant)>,
}

/// What the hub draws from, this frame: the web page's hub too.
pub struct Glance {
    /// Every character seated, in the order seated.
    pub seats: Vec<Arc<Seat>>,
    /// The characters the binary can start without a password typed.
    pub offered: Vec<String>,
    /// Every character on the roster.
    pub roster: Vec<RosterCard>,
    /// Every team kept.
    pub teams: Vec<TeamCard>,
    /// The last account the login service listed.
    pub listing: Option<Listing>,
    /// The binary's last answer, while it is shown.
    pub said: Option<String>,
    /// A character's settings pages, as the binary last gave them, and
    /// whose (`GAME:Name`).
    pub settings: Option<(String, Vec<Page>)>,
    /// Where the web page's server is, while it is wanted.
    pub web_at: Option<WebAt>,
}

impl std::fmt::Debug for Sessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sessions").finish_non_exhaustive()
    }
}

impl Sessions {
    /// A board waking the window through `wake`.
    #[must_use]
    pub fn new(wake: Wake) -> Self {
        Self {
            board: Arc::default(),
            wake,
            highlights: Highlights::default(),
            merged: Merged::default(),
            web: watch::Sender::new(None),
            closing: watch::Sender::new(false),
            own: Arc::default(),
        }
    }

    /// Hydra's own settings read from the data folder `data`, unless they
    /// already were: what every front end shares from now.
    pub fn load_own(&self, data: &Path) {
        let mut own = self.own();
        if own.data().is_none() {
            *own = Own::load(data);
        }
    }

    /// Hydra's own settings, held while they are read or changed.
    pub fn own(&self) -> MutexGuard<'_, Own> {
        self.own.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tell the player `said`, with no character to tell it to: every hub
    /// shows it once.
    pub fn tell(&self, said: String) {
        {
            let mut board = self.board();
            board.told_last += 1;
            let number = board.told_last;
            board.told.push_back((number, said));
            while board.told.len() > TOLD_KEPT {
                board.told.pop_front();
            }
        }
        self.wake.hub();
    }

    /// What was told after the one numbered `seen` (0 for none), and the
    /// number of the last told, for the next ask.
    #[must_use]
    pub fn told_since(&self, seen: u64) -> (u64, Vec<String>) {
        let board = self.board();
        let told = board
            .told
            .iter()
            .filter(|(number, _)| *number > seen)
            .map(|(_, said)| said.clone())
            .collect();
        (board.told_last, told)
    }

    /// The merged streams every character's feed offers its lines to.
    #[must_use]
    pub fn merged(&self) -> Merged {
        Arc::clone(&self.merged)
    }

    /// The highlights every character's feed looks through.
    #[must_use]
    pub fn highlights(&self) -> Highlights {
        self.highlights.clone()
    }

    /// The window to wake, for a seat's feed.
    #[must_use]
    pub fn wake(&self) -> Wake {
        self.wake.clone()
    }

    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A terminal asked to start or show the character `name` -- `GAME:Name`,
    /// or its name -- and shows it itself once it is seated: nothing else is
    /// opened for it, unless its own *Shown in* says so.
    pub fn await_in_terminal(&self, name: &str) {
        let mut board = self.board();
        let now = Instant::now();
        board
            .awaited
            .retain(|(_, at)| now.saturating_duration_since(*at) < AWAIT_FOR);
        board.awaited.push((name.to_owned(), now));
    }

    /// Whether a terminal waits for `character` on `game`, as asked lately.
    #[must_use]
    pub fn awaited_in_terminal(&self, game: &str, character: &str) -> bool {
        let now = Instant::now();
        self.board().awaited.iter().any(|(name, at)| {
            now.saturating_duration_since(*at) < AWAIT_FOR && names(name, game, character)
        })
    }

    /// The terminal waiting for `character` on `game` has it: no longer
    /// waited for.
    pub fn found_in_terminal(&self, game: &str, character: &str) {
        self.board()
            .awaited
            .retain(|(name, _)| !names(name, game, character));
    }

    /// Every character seated, in the order seated.
    #[must_use]
    pub fn seats(&self) -> Vec<Arc<Seat>> {
        self.board().seats.clone()
    }

    /// Seat a character the binary started: its play window opens.
    pub fn attach(&self, seat: Arc<Seat>) {
        self.board().seats.push(seat);
        self.wake.hub();
    }

    /// Unseat session `id`, taken off the table: its window closes.
    pub fn detach(&self, id: u32) {
        self.board().seats.retain(|seat| seat.id != id);
        self.wake.hub();
    }

    /// The characters the binary can start, by the names it finds them by.
    pub fn offer(&self, offered: Vec<String>) {
        self.board().offered = offered;
        self.wake.hub();
    }

    /// Every character on the roster.
    pub fn roster(&self, roster: Vec<RosterCard>) {
        self.board().roster = roster;
        self.wake.hub();
    }

    /// Every team kept.
    pub fn teams(&self, teams: Vec<TeamCard>) {
        self.board().teams = teams;
        self.wake.hub();
    }

    /// The characters an account has on a game, as the service listed them.
    pub fn characters(&self, listing: Listing) {
        self.board().listing = Some(listing);
        self.wake.hub();
    }

    /// `character`'s (`GAME:Name`) settings pages, for the settings menu.
    pub fn settings(&self, character: String, pages: Vec<Page>) {
        self.board().settings = Some((character, pages));
        self.wake.hub();
    }

    /// What answers the hub's requests.
    pub fn control(&self, control: HubControl) {
        self.board().control = Some(control);
    }

    /// What answers the hub's requests, once the binary has said: for the
    /// web page's hub, which asks the same.
    #[must_use]
    pub fn answerer(&self) -> Option<HubControl> {
        self.board().control.clone()
    }

    /// The window wears `palette`: the web page wears it too.
    pub fn wore(&self, palette: Palette) {
        self.board().palette = Some(palette);
    }

    /// The colours the window wears, once it wears some.
    #[must_use]
    pub fn palette(&self) -> Option<Palette> {
        self.board().palette
    }

    /// The web page's setting wants it on `port`, or not (`None`). A team
    /// started for the web keeps it served all the same.
    pub fn want_web(&self, port: Option<u16>) {
        let wanted = {
            let mut board = self.board();
            board.web_setting = port;
            board.web_setting.or(board.web_team)
        };
        self.serve_on(wanted);
    }

    /// A team started for the web wants the page served on `port`, if its
    /// setting does not already serve it, for the rest of the run.
    pub fn serve_web(&self, port: u16) {
        let wanted = {
            let mut board = self.board();
            board.web_team = Some(port);
            board.web_setting.or(board.web_team)
        };
        self.serve_on(wanted);
    }

    /// The port a team started for the web wants the page on for the rest
    /// of the run, if one did: carried over when Hydra starts fresh.
    #[must_use]
    pub fn web_team(&self) -> Option<u16> {
        self.board().web_team
    }

    /// The page's server follows `port`.
    fn serve_on(&self, port: Option<u16>) {
        self.web.send_if_modified(|wanted| {
            let changed = *wanted != port;
            *wanted = port;
            changed
        });
    }

    /// What opens the windows: the binary's, which knows its main thread.
    pub fn opener(&self, opener: Opener) {
        self.board().opener = Some(opener);
    }

    /// Open the windows as `open` says, once the binary has said how.
    pub fn open_windows(&self, open: Open) {
        let opener = self.board().opener.clone();
        if let Some(opener) = opener {
            opener(open);
        }
    }

    /// The port the web page is wanted on, as it changes: what its server
    /// follows.
    #[must_use]
    pub fn web_wanted(&self) -> watch::Receiver<Option<u16>> {
        self.web.subscribe()
    }

    /// Where the web page's server is now; `None`, it is not wanted.
    pub fn web_at(&self, at: Option<WebAt>) {
        self.board().web_at = at;
        self.wake.hub();
    }

    /// The run is over: the window closes, if it is open.
    pub fn close(&self) {
        self.closing.send_replace(true);
        self.wake.hub();
    }

    /// Whether the run is over.
    #[must_use]
    pub fn closing(&self) -> bool {
        *self.closing.borrow()
    }

    /// Whether the run is over, as it changes: what the binary waits on
    /// while no window is open.
    #[must_use]
    pub fn closes(&self) -> watch::Receiver<bool> {
        self.closing.subscribe()
    }

    /// Ask the binary for `request` on `runtime`; its answer is shown once
    /// it comes, in the hub and on the web page. Nothing answers before the
    /// binary has said what does. The tray asks as the hub does.
    pub fn ask(&self, request: HubRequest, runtime: &tokio::runtime::Handle) {
        let Some(control) = self.board().control.clone() else {
            return;
        };
        let sessions = self.clone();
        runtime.spawn(async move {
            let said = control(request).await;
            // An answer of nothing is shown as nothing: the pages a menu
            // asked for are their own answer.
            if !said.is_empty() {
                sessions.board().said = Some((said, Instant::now()));
            }
            sessions.wake.hub();
        });
    }

    /// What the hub draws from now.
    #[must_use]
    pub fn glance(&self, now: Instant) -> Glance {
        let board = self.board();
        Glance {
            seats: board.seats.clone(),
            offered: board.offered.clone(),
            roster: board.roster.clone(),
            teams: board.teams.clone(),
            listing: board.listing.clone(),
            said: board
                .said
                .as_ref()
                .filter(|(_, at)| now.saturating_duration_since(*at) < SAID_FOR)
                .map(|(said, _)| said.clone()),
            settings: board.settings.clone(),
            web_at: board.web_at.clone(),
        }
    }
}

/// Whether `name`, as a character was asked for, names `character` on
/// `game`: `GAME:Name` or the name alone, whatever its case.
fn names(name: &str, game: &str, character: &str) -> bool {
    match name.split_once(':') {
        Some((asked_game, asked)) => {
            asked_game.eq_ignore_ascii_case(game) && asked.eq_ignore_ascii_case(character)
        }
        None => name.eq_ignore_ascii_case(character),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A character a terminal asked for is waited for by its roster name or
    /// its name alone, on its game only, until the terminal has it.
    #[test]
    fn a_terminal_waits_for_the_character_it_asked_for() {
        let sessions = Sessions::default();
        assert!(!sessions.awaited_in_terminal("GS3", "Ashryn"));
        sessions.await_in_terminal("gs3:ashryn");
        assert!(sessions.awaited_in_terminal("GS3", "Ashryn"));
        assert!(
            !sessions.awaited_in_terminal("GSX", "Ashryn"),
            "another game's"
        );
        sessions.await_in_terminal("Nisugi");
        assert!(
            sessions.awaited_in_terminal("GSF", "Nisugi"),
            "by name alone"
        );
        sessions.found_in_terminal("GS3", "Ashryn");
        assert!(!sessions.awaited_in_terminal("GS3", "Ashryn"));
        assert!(sessions.awaited_in_terminal("GSF", "Nisugi"));
    }

    /// The page is served by its setting, or for a team started for the
    /// web, whose wish outlives the setting switched off.
    #[test]
    fn a_web_team_keeps_the_page_served_whatever_the_setting() {
        let sessions = Sessions::default();
        let wanted = sessions.web_wanted();
        sessions.want_web(None);
        assert_eq!(*wanted.borrow(), None);
        sessions.serve_web(8_040);
        assert_eq!(*wanted.borrow(), Some(8_040));
        // The setting's own port, while it is on.
        sessions.want_web(Some(9_000));
        assert_eq!(*wanted.borrow(), Some(9_000));
        sessions.want_web(None);
        assert_eq!(*wanted.borrow(), Some(8_040), "the team's still");
        assert_eq!(sessions.web_team(), Some(8_040));
    }

    /// Each hub is shown what was told since it last looked, once.
    #[test]
    fn what_is_told_is_shown_once_to_each_that_looks() {
        let sessions = Sessions::default();
        assert_eq!(sessions.told_since(0), (0, Vec::new()));
        sessions.tell("one".to_owned());
        sessions.tell("two".to_owned());
        let (seen, told) = sessions.told_since(0);
        assert_eq!(
            (seen, told.as_slice()),
            (2, &["one".to_owned(), "two".to_owned()][..])
        );
        assert_eq!(sessions.told_since(seen), (2, Vec::new()), "once");
        sessions.tell("three".to_owned());
        assert_eq!(sessions.told_since(seen).1, ["three"]);
        assert_eq!(sessions.told_since(0).1.len(), 3, "another hub sees it all");
    }
}
