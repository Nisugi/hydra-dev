//! The player's own Lich, through the relay: what it may do to the character
//! it runs for, through [`LichDoor`], which `hydra-lich` holds.
//!
//! Hydra keeps the game's connection. Lich, started in pipe mode and pointed
//! at a port the relay holds, takes the relay as its game. Once
//! [attached](LichDoor::attach) it is handed the game's bytes as they came,
//! and what the player types that Hydra does not take; what it writes to
//! that port comes here as lines to send ([`LichDoor::send`]).
//!
//! # The bytes, not the lines
//!
//! Lich parses the stream itself, markup and all, so it is handed exactly
//! what the game sent, as the recorder is: copied where a chunk arrives,
//! before the parser, and read by nothing here.
//!
//! # The player's typing
//!
//! The symbol a line starts with says whose it is: a line starting with
//! Lich's command symbol goes to Lich, one starting with Hydra's goes to
//! Hydra. The rest of what the player types goes to Lich too, for its
//! aliases and hooks.
//!
//! So a line is Hydra's first, by its symbol (`claimant`). Then:
//!
//! - a line with Lich's symbol ([`SessionHandle::lich_symbol`], `;` unless
//!   the player chose another) is Lich's, handed to its standard input, and
//!   never Hydra's or the game's: with no Lich running, the player is told;
//! - what the player typed at a window ([`SessionHandle::send_typed`]) is
//!   Lich's while one runs, and Lich sends what it makes of it;
//! - Hydra's own lines (a relayed `.to`'s) go to the game, past Lich's
//!   hooks, as a Lich script's `put` never meets them.
//!
//! # Kept up, and let go
//!
//! The Lich attached is the session's, not a connection's, so it stays up
//! through a reconnect and sees the new login as more of the stream. Its
//! scripts cannot work with no game connection, so while there is none its
//! lines are not sent, and the relay says so.
//!
//! A Lich that stops reading is let go rather than waited on, or fed a
//! stream with a hole in it: the copy holds [`WIRE_CHUNKS`] chunks, and the
//! first that finds it full ends it ([`Wire::fell_behind`]). Dropping
//! chunks would leave a hole Lich cannot recover from, and blocking would
//! stall the game's own reader, so neither is done.
//!
//! # What it shows
//!
//! What Lich would show a frontend, its standard output, is handed back
//! ([`LichDoor::show`]), parsed by a parser of its own (`text.rs`), and
//! published as [`Event::LichShown`], each frame marked with whose line it
//! was. A window shows it in place of the game's text while Lich runs
//! ([`View::Lich`]: Lich's squelches hold and its scripts' messages show),
//! or the game's own text and Lich's own lines beside it ([`View::Game`]);
//! the player toggles between the two. The
//! session's own parse of the game is everything else, as it was: the model,
//! the panels, the log.
//!
//! # Started late
//!
//! A Lich attached after the login is handed a login first, built from what
//! the session knows as it attaches (`GameState::login`), then the live
//! stream. The session's actor builds it, from its model, between one chunk
//! and the next, so the Lich misses nothing and is told nothing twice.
//!
//! # Claimed while it starts
//!
//! Ruby and Lich take from seconds to half a minute to start. The relay
//! [claims](LichDoor::claim) the character's Lich as it starts one: what
//! the player types for it waits for it from then on, and no second starts
//! beside it. Nothing else changes while it starts: it is handed none of the
//! game, and the windows show the game's own text. Once it has connected,
//! the relay says so ([`Wire::begin`]), and at the actor's next turn, half a
//! second at most, it is handed its login and the game, and the windows
//! turn to its text ([`Event::LichBegun`]).

mod text;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{broadcast, mpsc};

use crate::claimant::{Claimed, DEFAULT_SYMBOL};
use crate::command::Written;
use crate::{Event, Notice, Origin, SessionHandle};
use hydra_protocol::Frame;

use text::LichText;
pub use text::Mark;

/// Which text a window shows of a character whose Lich runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    /// What Lich shows: its squelches hold, its scripts' words show.
    #[default]
    Lich,
    /// The game's own text, and Lich's own lines beside it.
    Game,
}

/// How many chunks of the game's bytes wait for a Lich that has not read
/// them, as many records as Lich's own queue holds.
pub const WIRE_CHUNKS: usize = 4_096;

/// How many typed lines wait for a Lich: those typed while it starts. Past
/// them the player's line is not handed, and the player is told.
pub const TYPED_LINES: usize = 64;

/// Who began a line Lich sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineFrom {
    /// One of Lich's scripts put it, marked `<c>`: [`Origin::Lich`].
    Lich,
    /// The player typed it, and Lich passed it on after its own hooks:
    /// [`Origin::Player`], and the player is there.
    Player,
}

/// What came of a line Lich sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    /// Written to the game.
    Sent,
    /// One of Hydra's own commands, and run.
    Ran,
    /// Marked as Hydra's, and nothing knows it: not the game's either.
    Unknown,
    /// Not sent: there is no connection, or the session has ended.
    Lost,
}

/// A Lich attached to a character: what it is handed.
#[derive(Debug)]
pub struct Attached {
    /// The game's bytes, as they came.
    pub wire: Wire,
    /// What the player types that Hydra does not take, and Hydra's own
    /// lines with Lich's symbol.
    pub typing: Typing,
}

/// The game's bytes, copied for a Lich as they arrive. Dropped, the Lich
/// is gone, and the windows are told.
#[derive(Debug)]
pub struct Wire {
    bytes: mpsc::Receiver<Vec<u8>>,
    behind: Arc<AtomicBool>,
    /// The Lich has connected, and is to be handed the game.
    begun: Arc<AtomicBool>,
    events: broadcast::Sender<Event>,
}

impl Drop for Wire {
    fn drop(&mut self) {
        let _ = self.events.send(Event::LichEnded);
    }
}

/// The lines for a Lich's standard input, one at a time.
#[derive(Debug)]
pub struct Typing(mpsc::Receiver<String>);

/// The session's end of an [`Attached`].
#[derive(Debug)]
struct Tap {
    bytes: mpsc::Sender<Vec<u8>>,
    typing: mpsc::Sender<String>,
    behind: Arc<AtomicBool>,
    begun: Arc<AtomicBool>,
}

impl Tap {
    /// Whether a Lich is still attached.
    fn is_open(&self) -> bool {
        !self.bytes.is_closed()
    }

    /// Whether its Lich has connected, to be handed the game.
    fn begun(&self) -> bool {
        self.begun.load(Ordering::Relaxed)
    }

    /// Copy `chunk`. False when the copy ends here: the Lich stopped taking
    /// it, or has [`WIRE_CHUNKS`] unread.
    fn copy(&self, chunk: &[u8]) -> bool {
        match self.bytes.try_send(chunk.to_vec()) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.behind.store(true, Ordering::Relaxed);
                false
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }
}

/// The player's Lich as the session holds it: the one attached, and one
/// claimed, starting or waiting to be handed its login.
#[derive(Debug, Default)]
pub(crate) struct Slot {
    tap: Option<Tap>,
    pending: Option<Tap>,
    /// What the Lich attached shows, read as it comes: under a lock of its
    /// own, as reading it runs the parser, which the actor need not wait
    /// on at every chunk of the game's.
    text: Arc<Mutex<LichText>>,
    /// The session has ended: nothing attaches again.
    over: bool,
}

/// The slot, shared by a session's handles and each connection's actor.
pub(crate) type Shared = Arc<Mutex<Slot>>;

/// Closes the slot when dropped: however the session's task ends -- in
/// order, by a panic, or aborted -- its Lich is let go.
pub(crate) struct Closes(pub(crate) Shared);

impl Drop for Closes {
    fn drop(&mut self) {
        lock(&self.0).close();
    }
}

/// The slot, held.
pub(crate) fn lock(slot: &Shared) -> MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Slot {
    /// Claim the character's Lich, to be handed its login at the actor's
    /// turn after it connects. False, and `tap` unused, while another is
    /// attached: one per character.
    fn attach(&mut self, tap: Tap) -> bool {
        if self.over || self.attached() {
            return false;
        }
        self.pending = Some(tap);
        *self.text.lock().unwrap_or_else(PoisonError::into_inner) = LichText::default();
        true
    }

    /// Whether one has connected and waits to be handed its login.
    pub(crate) fn waits(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|tap| tap.is_open() && tap.begun())
    }

    /// Hand the Lich attached since the actor's last turn `login`, and copy
    /// the game's bytes to it from now on. False with none waiting.
    pub(crate) fn begin(&mut self, login: &[u8]) -> bool {
        let Some(tap) = self.pending.take() else {
            return false;
        };
        if !login.is_empty() {
            tap.copy(login);
        }
        self.tap = Some(tap);
        true
    }

    /// Whether a Lich is attached, or waits to be handed its login.
    pub(crate) fn attached(&self) -> bool {
        self.tap.iter().chain(&self.pending).any(Tap::is_open)
    }

    /// Whether a Lich has connected and takes what the player types: the
    /// one attached, or one claimed that has begun. While Ruby and Lich
    /// start, a plain line goes to the game as it would with no Lich; only
    /// a line with Lich's symbol waits for it.
    pub(crate) fn takes_typing(&self) -> bool {
        self.tap.iter().any(Tap::is_open)
            || self.pending.iter().any(|tap| tap.is_open() && tap.begun())
    }

    /// Copy a chunk of the game's bytes to the Lich attached. One that
    /// stopped, or fell behind, is let go here.
    pub(crate) fn wire(&mut self, chunk: &[u8]) {
        if let Some(tap) = &self.tap
            && !tap.copy(chunk)
        {
            self.tap = None;
        }
    }

    /// The session has ended: whatever is attached is let go, and its copy
    /// ends. Nothing attaches after.
    pub(crate) fn close(&mut self) {
        self.tap = None;
        self.pending = None;
        self.over = true;
    }

    /// Hand a typed line to the Lich attached: `None` with none attached,
    /// and `Some(false)` when it has too many waiting.
    pub(crate) fn hand(&self, line: &str) -> Option<bool> {
        self.tap
            .iter()
            .chain(&self.pending)
            .find(|tap| tap.is_open())
            .map(|tap| tap.typing.try_send(line.to_owned()).is_ok())
    }
}

impl Wire {
    /// The next chunk, as the game sent it. `None` once the copy has ended:
    /// the session is gone, or the Lich [fell behind](Self::fell_behind).
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        self.bytes.recv().await
    }

    /// Whether the copy ended because the Lich had [`WIRE_CHUNKS`] unread.
    #[must_use]
    pub fn fell_behind(&self) -> bool {
        self.behind.load(Ordering::Relaxed)
    }

    /// The Lich [claimed](LichDoor::claim) has connected: at the actor's
    /// next turn it is handed its login and the game from then, and the
    /// windows turn to its text.
    pub fn begin(&self) {
        self.begun.store(true, Ordering::Relaxed);
    }
}

impl Typing {
    /// The next line the player typed for Lich. `None` once the session is
    /// gone.
    pub async fn next(&mut self) -> Option<String> {
        self.0.recv().await
    }

    /// Every line typed for Lich and not yet taken, taken now: what a Lich
    /// that ended was never given.
    pub fn waiting(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.0.try_recv().ok()).collect()
    }
}

/// The only way the player's Lich acts on a session.
#[derive(Clone, Debug)]
pub struct LichDoor {
    handle: SessionHandle,
}

impl SessionHandle {
    /// The door the player's Lich acts on this session through.
    #[must_use]
    pub fn lich_door(&self) -> LichDoor {
        LichDoor {
            handle: self.clone(),
        }
    }

    /// Whether the player's Lich is attached to this session.
    #[must_use]
    pub fn lich_running(&self) -> bool {
        lock(&self.lich).attached()
    }

    /// Whether the player's Lich has connected and takes what the player
    /// types: false while it starts, when a plain line is the game's.
    #[must_use]
    pub fn lich_takes_typing(&self) -> bool {
        lock(&self.lich).takes_typing()
    }

    /// Hand `line` to the player's Lich, as if typed for it: whether one
    /// runs and took it.
    #[must_use]
    pub fn to_lich(&self, line: &str) -> bool {
        lock(&self.lich).hand(line) == Some(true)
    }

    /// Hand `line` to the player's Lich, telling the player when it could
    /// not be: [`crate::Outcome::Lich`] when it was.
    pub(crate) fn hand_to_lich(&self, line: &str) -> crate::Outcome {
        let handed = lock(&self.lich).hand(line);
        let why = match handed {
            Some(true) => return crate::Outcome::Lich,
            Some(false) => format!(
                "Lich is not reading what is typed for it ({TYPED_LINES} lines wait): \
                 not handed: {line}"
            ),
            None => format!("Lich is not running for this character: not sent: {line}"),
        };
        self.say(Notice::line(crate::NoticeKind::Warn, why).answering());
        crate::Outcome::Claimed
    }
}

impl LichDoor {
    /// Attach a Lich from here on: [claimed](Self::claim), and
    /// [begun](Wire::begin) at once.
    #[must_use]
    pub fn attach(&self) -> Option<Attached> {
        let attached = self.claim()?;
        attached.wire.begin();
        Some(attached)
    }

    /// Claim the character's Lich as it starts: what is typed for it from
    /// here on waits for it, and none other attaches. Once it has connected
    /// ([`Wire::begin`]), before the next chunk of the game's bytes it is
    /// handed a login built from what the session knows then: nothing,
    /// before the game has named the character, when the login itself is
    /// still to come. Then that chunk and those after it. `None` while
    /// another is attached: one per character. It stays attached until what
    /// this returns is dropped.
    #[must_use]
    pub fn claim(&self) -> Option<Attached> {
        let (bytes, wire) = mpsc::channel(WIRE_CHUNKS);
        let (typing, typed) = mpsc::channel(TYPED_LINES);
        let behind = Arc::new(AtomicBool::new(false));
        let begun = Arc::new(AtomicBool::new(false));
        let events = self.handle.events.clone();
        let tap = Tap {
            bytes,
            typing,
            behind: Arc::clone(&behind),
            begun: Arc::clone(&begun),
        };
        lock(&self.handle.lich).attach(tap).then_some(Attached {
            wire: Wire {
                bytes: wire,
                behind,
                begun,
                events,
            },
            typing: Typing(typed),
        })
    }

    /// Show what Lich wrote to its standard output: each frame, marked with
    /// whose line it was, to the windows.
    pub fn show(&self, chunk: &[u8]) {
        let text = Arc::clone(&lock(&self.handle.lich).text);
        let frames = text
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read(chunk);
        // A script's own dialogs and timers are for the frontend, as the
        // game's are: its quick bar, its windows, its countdowns. The
        // game's, passed on, are already in.
        let dialogs: Vec<Frame> = frames
            .iter()
            .filter(|(frame, mark)| *mark == Mark::Lich && for_the_frontend(frame))
            .map(|(frame, _)| frame.clone())
            .collect();
        for (frame, mark) in frames {
            let _ = self.handle.events.send(Event::LichShown {
                frame: Box::new(frame),
                mark,
            });
        }
        // A session too busy to take them misses them; a script sends its
        // bar again as it changes.
        let _ = self.handle.fold_in(dialogs);
    }

    /// Whether the session has ended, so no Lich attaches to it.
    #[must_use]
    pub fn session_over(&self) -> bool {
        lock(&self.handle.lich).over
    }

    /// What marks a line as Hydra's.
    #[must_use]
    pub fn symbol(&self) -> char {
        self.handle.symbol().unwrap_or(DEFAULT_SYMBOL)
    }

    /// What marks a line as Lich's.
    #[must_use]
    pub fn lich_symbol(&self) -> char {
        self.handle.lich_symbol()
    }

    /// Send `line`, which Lich wrote to its game: Hydra's own command when it
    /// starts with the command symbol; otherwise to the game at once, with
    /// no queue, as Lich writes straight to its socket.
    ///
    /// **Hydra's command line hears every line Lich writes as
    /// [`Origin::Lich`]**, even one Lich says the player typed: what the
    /// player types with Hydra's symbol is Hydra's before Lich is handed
    /// anything, so a Hydra command coming back from Lich was made by Lich
    /// (an alias, a hook, or a script writing without `<c>`), and the
    /// commands only the player may give refuse it.
    pub async fn send(&self, line: &str, from: LineFrom) -> Sending {
        match self.handle.claim(line, Origin::Lich) {
            Some(Claimed::Unknown) => return Sending::Unknown,
            Some(Claimed::Done) => return Sending::Ran,
            None => {}
        }
        let origin = match from {
            LineFrom::Lich => Origin::Lich,
            LineFrom::Player => Origin::Player,
        };
        match self.handle.write_now(line, origin).await {
            Written::Yes => Sending::Sent,
            Written::No => Sending::Lost,
        }
    }

    /// Tell the player something.
    pub fn say(&self, notice: Notice) {
        self.handle.say(notice);
    }
}

/// Whether `frame` is one a script sends its frontend for the state: a
/// dialog's, for its own windows and quick bar, or a timer.
fn for_the_frontend(frame: &Frame) -> bool {
    match frame {
        Frame::Timer { .. }
        | Frame::DialogOpen { .. }
        | Frame::DialogPanelOpen { .. }
        | Frame::ClearDialogData { .. }
        | Frame::CloseDialog { .. }
        | Frame::DialogWidgets(_)
        | Frame::QuickbarSwitch { .. } => true,
        Frame::Label { dialog, .. } => dialog.is_some(),
        Frame::ProgressBar(bar) => bar.dialog.is_some(),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
