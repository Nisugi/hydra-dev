//! What the binary and the window share: every character seated, and what
//! the hub shows of the roster, and the way the hub asks the binary for
//! something.
//!
//! Blueprint: Cena's `cena-gui/src/sessions.rs`, its seats and the hub's
//! board alone. The binary owns the session table and the roster: it seats a
//! character as it starts one, unseats one it takes off, and tells the board
//! the roster, the characters it can start, and an account's listing. The
//! hub asks it through [`HubControl`], and the answer is shown for a while.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hydra_ui::settings::Page;
use hydra_ui::{HubControl, HubRequest, Listing, RosterCard};

use crate::highlights::Highlights;
use crate::seat::{Seat, Wake};

/// How long the hub shows the binary's answer to a request.
const SAID_FOR: Duration = Duration::from_secs(8);

/// The board, shared: clones are the same board.
#[derive(Clone, Default)]
pub struct Sessions {
    board: Arc<Mutex<Board>>,
    wake: Wake,
    highlights: Highlights,
}

#[derive(Default)]
struct Board {
    seats: Vec<Arc<Seat>>,
    offered: Vec<String>,
    roster: Vec<RosterCard>,
    listing: Option<Listing>,
    said: Option<(String, Instant)>,
    control: Option<HubControl>,
    closing: bool,
    /// The pages the binary last gave the settings menu, and whose.
    settings: Option<(String, Vec<Page>)>,
}

/// What the hub draws from, this frame.
pub(crate) struct Glance {
    /// Every character seated, in the order seated.
    pub(crate) seats: Vec<Arc<Seat>>,
    /// The characters the binary can start without a password typed.
    pub(crate) offered: Vec<String>,
    /// Every character on the roster.
    pub(crate) roster: Vec<RosterCard>,
    /// The last account the login service listed.
    pub(crate) listing: Option<Listing>,
    /// The binary's last answer, while it is shown.
    pub(crate) said: Option<String>,
    /// A character's settings pages, as the binary last gave them, and
    /// whose (`GAME:Name`).
    pub(crate) settings: Option<(String, Vec<Page>)>,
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
        }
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

    /// The run is over: the window closes.
    pub fn close(&self) {
        self.board().closing = true;
        self.wake.hub();
    }

    /// Whether the run is over.
    pub(crate) fn closing(&self) -> bool {
        self.board().closing
    }

    /// Ask the binary for `request` on `runtime`; its answer is shown once
    /// it comes. Nothing answers before the binary has said what does.
    pub(crate) fn ask(&self, request: HubRequest, runtime: &tokio::runtime::Handle) {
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
    pub(crate) fn glance(&self, now: Instant) -> Glance {
        let board = self.board();
        Glance {
            seats: board.seats.clone(),
            offered: board.offered.clone(),
            roster: board.roster.clone(),
            listing: board.listing.clone(),
            said: board
                .said
                .as_ref()
                .filter(|(_, at)| now.saturating_duration_since(*at) < SAID_FOR)
                .map(|(said, _)| said.clone()),
            settings: board.settings.clone(),
        }
    }
}
