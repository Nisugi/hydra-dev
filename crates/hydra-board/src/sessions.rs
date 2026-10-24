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
//! without the hub, when a team starts with its play windows.
//!
//! And where an update of Hydra is ([`Update`]): the binary looks for one
//! and fetches it, the hub and the tray say where it is, and either asks
//! for it to be fetched ([`Sessions::fetch_update`]).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hydra_ui::settings::Page;
use hydra_ui::theme::Palette;
use hydra_ui::{HubControl, HubRequest, Listing, RosterCard, TeamCard};
use tokio::sync::watch;

use crate::highlights::Highlights;

/// The merged streams, shared by every seat's feed and the hub.
pub type Merged = Arc<std::sync::Mutex<hydra_ui::MergedHistory>>;
use crate::seat::{Seat, Wake};

/// How long the hub shows the binary's answer to a request.
const SAID_FOR: Duration = Duration::from_secs(8);

/// The board, shared: clones are the same board.
#[derive(Clone)]
pub struct Sessions {
    board: Arc<Mutex<Board>>,
    wake: Wake,
    highlights: Highlights,
    /// The stream rules every character's session sorts its lines by.
    stream_rules: hydra_session::stream_rules::StreamRules,
    /// The shared streams merged across every character, for the hub's
    /// Chat card: each seat's feed offers what it hears.
    merged: Merged,
    /// The port the web page is wanted on; `None`, not wanted.
    web: watch::Sender<Option<u16>>,
    /// The run is over: the window closes, if it is open, and the binary
    /// stops every character.
    closing: watch::Sender<bool>,
    /// The hub or the tray asked for the update out to be fetched.
    update_asked: Arc<tokio::sync::Notify>,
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

/// A newer release of Hydra, and how far it has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    /// Its version.
    pub version: String,
    /// Its page on the releases site, where its notes are.
    pub page: String,
    /// How far it has come.
    pub fetch: Fetch,
}

/// How far an update has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetch {
    /// Out, not fetched.
    Out,
    /// Being fetched: the bytes so far, and how many there are.
    Fetching(u64, u64),
    /// Fetched, checked and in place: Hydra is this release from its next
    /// start.
    Ready,
    /// Fetching it failed, and why; it may be asked for again.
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
    /// A newer release, once one is found.
    update: Option<Update>,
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
    /// A newer release, once one is found, and how far it has come.
    pub update: Option<Update>,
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
            stream_rules: hydra_session::stream_rules::StreamRules::default(),
            merged: Merged::default(),
            web: watch::Sender::new(None),
            closing: watch::Sender::new(false),
            update_asked: Arc::default(),
        }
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

    /// The stream rules every character's session sorts its lines by: the
    /// same rules, set by whoever reads their file.
    #[must_use]
    pub fn stream_rules(&self) -> hydra_session::stream_rules::StreamRules {
        self.stream_rules.clone()
    }

    /// The streams of Hydra's own, offered beside the game's wherever a
    /// stream is picked: those the stream rules make, and the lookout's.
    #[must_use]
    pub fn own_streams(&self) -> Vec<String> {
        let mut streams = self.stream_rules.current().streams();
        if !streams.iter().any(|stream| stream == hydra_lookout::STREAM) {
            streams.push(hydra_lookout::STREAM.to_owned());
        }
        streams
    }

    /// The window to wake, for a seat's feed.
    #[must_use]
    pub fn wake(&self) -> Wake {
        self.wake.clone()
    }

    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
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
        self.board().palette.clone()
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
    /// The page listened for again on the port it is wanted on, whatever
    /// wants it: the listener may have been lost while the app on a phone
    /// was frozen. Nothing changes when the page is not wanted.
    pub fn listen_again(&self) {
        self.web.send_modify(|_| {});
    }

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

    /// Where an update is now: the binary says as it finds and fetches one.
    pub fn update(&self, update: Option<Update>) {
        self.board().update = update;
        self.wake.hub();
    }

    /// Ask the binary to fetch the update out: the hub's *Update* and the
    /// tray's. Asked before it waits, it fetches as soon as it does.
    pub fn fetch_update(&self) {
        self.update_asked.notify_one();
    }

    /// What the binary waits on for an update to be asked for.
    #[must_use]
    pub fn update_asked(&self) -> Arc<tokio::sync::Notify> {
        Arc::clone(&self.update_asked)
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
            update: board.update.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Listened for again, the server is told so though the port it is
    /// wanted on is the same: a team's wish does not hide it.
    #[test]
    fn a_page_listened_for_again_is_told_on_the_same_port() {
        let sessions = Sessions::default();
        sessions.serve_web(8_040);
        let mut wanted = sessions.web_wanted();
        wanted.borrow_and_update();
        sessions.listen_again();
        assert!(wanted.has_changed().expect("open"), "told again");
        assert_eq!(*wanted.borrow_and_update(), Some(8_040));
    }
}
