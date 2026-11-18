//! Commands, and the handle a frontend holds: send, subscribe, snapshot, quit.

use std::time::Duration;

use hydra_model::GameState;
use hydra_protocol::Frame;
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::event::Event;

/// How long an `rt` or `ct` after a command waits for the game's answer
/// before it looks at the clock regardless: a command Hydra claims, or one
/// Lich keeps, never brings a prompt.
const ANSWERED_WITHIN: Duration = Duration::from_secs(3);

/// What a chain has heard and not yet weighed, let go: a prompt that came
/// while it waited on the clock, or while a behaviour ran, answers nothing
/// it will send.
fn heard_out(events: Option<&mut broadcast::Receiver<Event>>) {
    if let Some(events) = events {
        while events.try_recv().is_ok() {}
    }
}
use crate::lifecycle::{Generation, GenerationCell, State};

/// Who sent a command. A companion character comes with the step that
/// brings it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Typed by the person playing, at a window or through their Lich.
    Player,
    /// Put by one of the player's Lich scripts (`lich`).
    Lich,
    /// Hydra's own travel walking the character (`hydra-travel`).
    Travel,
    /// A trigger of the player's: one of their highlights that sends.
    Trigger,
    /// Hydra's room survey walking the character (`hydra-survey`).
    Survey,
}

impl Origin {
    /// Its word as a sender, in the player log's tag for the commands it
    /// sends (`crate::player_log::command_tag`).
    #[must_use]
    pub const fn sender(self) -> &'static str {
        match self {
            Origin::Player => "player",
            Origin::Lich => "lich",
            Origin::Travel => "travel",
            Origin::Trigger => "trigger",
            Origin::Survey => "survey",
        }
    }
}

/// How a command's round trip ended.
///
/// A round trip owns what the game sends from the moment its line is
/// written until the next prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The prompt closed the round trip; this is the first frame the game
    /// sent for it.
    Confirmed(Box<Frame>),
    /// Nothing came back within the deadline, or only a prompt. It does not
    /// mean the command did not happen.
    Timeout,
    /// The connection dropped first. The session reconnects; the command was
    /// not sent, or its answer was lost with the connection.
    Disconnected,
    /// The session has ended.
    Dead,
    /// Hydra's command line took it (`claimant`): run or answered, and
    /// never sent to the game.
    Claimed,
    /// Handed to the player's Lich (`lich`), which sends what it makes of
    /// it.
    Lich,
    /// Still waiting to be sent when the player stopped everything, and
    /// dropped: never sent.
    Stopped,
    /// Written to the game at once, as typed, its answer not waited for
    /// ([`SessionHandle::send_typed`]).
    Sent,
}

/// Whether a line Lich sent was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
    /// It was.
    Yes,
    /// There was no connection for it, or the session is quitting.
    No,
}

/// How a quit ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Farewell {
    /// The game closed the connection after `quit`.
    Acknowledged,
    /// The game did not close it in time; the session closed it.
    TimedOut,
    /// `quit` could not be sent: the connection was already gone.
    Unsent,
}

/// What the session holds now.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// The game state.
    pub state: GameState,
    /// Where the session is in its life.
    pub lifecycle: State,
    /// Which connection it is on.
    pub generation: Generation,
}

/// One command, on its way to the session.
#[derive(Debug)]
pub(crate) struct Envelope {
    pub(crate) line: String,
    pub(crate) origin: Origin,
    pub(crate) generation: Generation,
    pub(crate) reply: oneshot::Sender<Outcome>,
}

/// Where a quiet question's answer begins to be kept out of the story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Hush {
    /// From the line written: every main-window line until the prompt
    /// that ends the answer.
    Written,
    /// From the first main-window line holding this text.
    From(String),
}

/// What a handle asks of the session.
#[derive(Debug)]
pub(crate) enum Inbox {
    /// Send a line.
    Command(Envelope),
    /// Write a line Lich sent, at once, past the queue: Lich keeps its own
    /// pace, as it writes straight to its socket.
    Now {
        line: String,
        origin: Origin,
        /// Its answer is kept out of the story, from where `Hush` says: a
        /// question Hydra asks for itself.
        quiet: Option<Hush>,
        generation: Generation,
        reply: oneshot::Sender<Written>,
    },
    /// Hand back what the session holds.
    Snapshot(oneshot::Sender<Snapshot>),
    /// Hand the recording to disk now, saying where its wire went: `None`
    /// when the session records nothing.
    SaveRecording(oneshot::Sender<Option<std::path::PathBuf>>),
    /// Record to this sink from now, or, with none, stop recording, the
    /// file put on disk. Says where the wire goes or went: `None` when
    /// nothing was recorded and nothing is to be.
    Record {
        /// Boxed: a recorder is large beside every other message.
        sink: Option<Box<hydra_net::SessionSink>>,
        reply: oneshot::Sender<Option<std::path::PathBuf>>,
    },
    /// Hand back what the session holds, and every event from just after.
    Join(oneshot::Sender<(Snapshot, broadcast::Receiver<Event>)>),
    /// Drop every command still waiting to be sent, saying how many.
    Clear(oneshot::Sender<usize>),
    /// Send `quit`, and wait up to `timeout` for the game to close.
    Quit {
        timeout: Duration,
        reply: oneshot::Sender<Farewell>,
    },
    /// Frames that did not come from the game -- a Lich script's dialog,
    /// Hydra's own switch of the quick bar -- folded into the state and
    /// published as the game's are.
    Frames(Vec<hydra_protocol::Frame>),
}

/// How many commands may wait for the session before a send is refused.
pub(crate) const COMMAND_CHANNEL_BOUND: usize = 64;

/// A frontend's handle on a session. Cheap to clone; every clone is the
/// same session.
#[derive(Clone, Debug)]
pub struct SessionHandle {
    commands: mpsc::Sender<Inbox>,
    pub(crate) events: broadcast::Sender<Event>,
    generation: GenerationCell,
    /// Who runs the lines marked as Hydra's, once the binary has said.
    desk: crate::claimant::Slot,
    /// The session's player log, when it keeps one, and what it writes:
    /// what Hydra says is written there too.
    log: std::sync::Arc<std::sync::OnceLock<(crate::PlayerLog, crate::player_log::Capture)>>,
    /// The player's Lich, while one is attached (`lich`).
    pub(crate) lich: crate::lich::Shared,
    /// The character's aliases, once the binary has said where they are.
    aliases: std::sync::Arc<std::sync::OnceLock<crate::alias::Aliases>>,
    /// What stops an alias still waiting to send, and whatever else a typed
    /// line set going ([`Self::stopping`]); replaced each time it stops them.
    alias_waits: std::sync::Arc<std::sync::Mutex<tokio_util::sync::CancellationToken>>,
    /// What takes a typed line the game would otherwise be sent, once the
    /// binary has said ([`Self::set_taker`]).
    taker: std::sync::Arc<Installed<Taker>>,
    /// What the player last copied in the story, with its links, for
    /// `.note clip`: a window or the page puts it here as the copy is made.
    clip: std::sync::Arc<std::sync::Mutex<Option<crate::notes::Clip>>>,
    /// Shared by every clone, to count them ([`Self::holders`]).
    held: std::sync::Arc<()>,
}

/// What takes a typed line, by its text: `true` when it was taken, and the
/// line goes no further.
pub type Taker = std::sync::Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// What the binary installs on a session's handle, once, and lets go when
/// the session ends: what it installs holds the handle (a command, a
/// caster), and would otherwise keep the session, its events and its log,
/// for as long as Hydra runs.
pub(crate) struct Installed<T>(std::sync::Mutex<Holding<T>>);

/// What an [`Installed`] holds.
enum Holding<T> {
    /// Nothing yet.
    Unset,
    /// What the binary installed.
    Set(T),
    /// The session has ended: nothing is installed again.
    Gone,
}

impl<T> Default for Installed<T> {
    fn default() -> Self {
        Self(std::sync::Mutex::new(Holding::Unset))
    }
}

impl<T> std::fmt::Debug for Installed<T> {
    /// By hand: a [`Taker`] is a closure and has no `Debug`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match *self.held() {
            Holding::Unset => "Installed(unset)",
            Holding::Set(_) => "Installed(set)",
            Holding::Gone => "Installed(let go)",
        })
    }
}

impl<T: Clone> Installed<T> {
    /// Install `value`: `false` when one is already, or the session has
    /// ended.
    pub(crate) fn set(&self, value: T) -> bool {
        let mut held = self.held();
        if !matches!(*held, Holding::Unset) {
            return false;
        }
        *held = Holding::Set(value);
        true
    }

    /// What is installed, copied, so nothing is held while it runs; `None`
    /// before it is set and once it is let go.
    pub(crate) fn get(&self) -> Option<T> {
        match &*self.held() {
            Holding::Set(value) => Some(value.clone()),
            Holding::Unset | Holding::Gone => None,
        }
    }

    /// Let go of what is installed: the session has ended. Dropped once the
    /// lock is, as what it holds may hold handles of its own.
    pub(crate) fn let_go(&self) {
        let gone = std::mem::replace(&mut *self.held(), Holding::Gone);
        drop(gone);
    }
}

impl<T> Installed<T> {
    fn held(&self) -> std::sync::MutexGuard<'_, Holding<T>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Lets go of what the binary installed on a session's handle when dropped:
/// however the session's task ends -- in order, by a panic, or aborted.
pub(crate) struct LetsGo(pub(crate) SessionHandle);

impl Drop for LetsGo {
    fn drop(&mut self) {
        self.0.let_go();
    }
}

impl SessionHandle {
    pub(crate) fn new(
        commands: mpsc::Sender<Inbox>,
        events: broadcast::Sender<Event>,
        generation: GenerationCell,
    ) -> Self {
        Self {
            commands,
            events,
            generation,
            desk: crate::claimant::Slot::default(),
            log: std::sync::Arc::default(),
            lich: crate::lich::Shared::default(),
            aliases: std::sync::Arc::default(),
            alias_waits: std::sync::Arc::default(),
            clip: std::sync::Arc::default(),
            held: std::sync::Arc::default(),
            taker: std::sync::Arc::default(),
        }
    }

    /// Which connection the session is on now.
    pub(crate) fn generation(&self) -> Generation {
        self.generation.get()
    }

    /// Hand the session `message`: `false` once it has ended.
    pub(crate) async fn inbox(&self, message: Inbox) -> bool {
        self.commands.send(message).await.is_ok()
    }

    /// Fold `frames` into the character's state as if the game had sent
    /// them, and publish them to its windows: what a Lich script shows a
    /// frontend (its dialogs, its quick bar), or Hydra's own switch of the
    /// bar. A dialog they open is marked as a script's, not the game's.
    /// `false` when the session has ended, or is too busy to take them.
    #[must_use]
    pub fn fold_in(&self, frames: Vec<hydra_protocol::Frame>) -> bool {
        frames.is_empty() || self.commands.try_send(Inbox::Frames(frames)).is_ok()
    }

    /// Run the lines marked with the command symbol through `desk`, never
    /// the game, until the session ends. Once per session: `false` if one
    /// is already set, or the session has ended.
    #[must_use]
    pub fn set_desk(&self, desk: crate::claimant::Desk) -> bool {
        self.desk.set(desk)
    }

    /// Expand what is typed through `aliases` ([`crate::alias`]). Once per
    /// session: `false` if they are already set.
    #[must_use]
    pub fn set_aliases(&self, aliases: crate::alias::Aliases) -> bool {
        self.aliases.set(aliases).is_ok()
    }

    /// Whether one of the character's aliases fits `line`: typed, it runs
    /// in place of anything else the line would be.
    #[must_use]
    pub fn alias_fits(&self, line: &str) -> bool {
        self.aliases.get().is_some_and(|aliases| aliases.fits(line))
    }

    /// Offer each typed line that is neither Hydra's nor marked as Lich's to
    /// `taker` before a running Lich or the game has it, until the session
    /// ends. Once per session: `false` if one is already set, or the
    /// session has ended.
    #[must_use]
    pub fn set_taker(&self, taker: Taker) -> bool {
        self.taker.set(taker)
    }

    /// What the player copied in the story just now, with its links: kept
    /// for `.note clip`, in place of what was copied before.
    pub fn set_clip(&self, clip: crate::notes::Clip) {
        *self
            .clip
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(clip);
    }

    /// What the player last copied in the story, if anything yet.
    #[must_use]
    pub fn clip(&self) -> Option<crate::notes::Clip> {
        self.clip
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Let go of the desk and the taker: the session has ended. Each holds
    /// this handle, so the session would otherwise outlast itself.
    pub(crate) fn let_go(&self) {
        self.desk.let_go();
        self.taker.let_go();
    }

    /// How many handles on this session are held, this one among them.
    /// Once the session has ended, each beyond the caller's keeps its log,
    /// its events and what it holds alive.
    #[must_use]
    pub fn holders(&self) -> usize {
        std::sync::Arc::strong_count(&self.held)
    }

    /// What stops work a typed line set going: cancelled when the player
    /// stops everything ([`Self::clear_queue`]).
    #[must_use]
    pub fn stopping(&self) -> tokio_util::sync::CancellationToken {
        self.alias_waits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .child_token()
    }

    /// The command symbol, once a desk is set.
    #[must_use]
    pub fn symbol(&self) -> Option<char> {
        self.desk.get().as_ref().map(crate::claimant::Desk::symbol)
    }

    /// The commands' first words, for completing what is typed after the
    /// symbol; empty before the command line is installed.
    #[must_use]
    pub fn command_words(&self) -> Vec<String> {
        self.desk
            .get()
            .map(|desk| desk.words().to_vec())
            .unwrap_or_default()
    }

    /// Mark commands with `symbol` from now on: the settings menu changed
    /// it. `false` when no desk is set.
    #[must_use]
    pub fn set_symbol(&self, symbol: char) -> bool {
        self.desk
            .get()
            .map(|desk| desk.set_symbol(symbol))
            .is_some()
    }

    /// What marks a line as the player's Lich's: its desk's, or
    /// [`DEFAULT_LICH_SYMBOL`](crate::claimant::DEFAULT_LICH_SYMBOL) before
    /// one is set.
    #[must_use]
    pub fn lich_symbol(&self) -> char {
        self.desk.get().as_ref().map_or(
            crate::claimant::DEFAULT_LICH_SYMBOL,
            crate::claimant::Desk::lich_symbol,
        )
    }

    /// Mark the player's Lich's lines with `symbol` from now on: the
    /// settings menu changed it. `false` when no desk is set.
    #[must_use]
    pub fn set_lich_symbol(&self, symbol: char) -> bool {
        self.desk
            .get()
            .map(|desk| desk.set_lich_symbol(symbol))
            .is_some()
    }

    /// Show the player's Lich's text in `view` from now on.
    pub fn set_lich_view(&self, view: crate::lich::View) {
        let _ = self.events.send(Event::LichView(view));
    }

    /// Drop every command still waiting to be sent: how many. The one in
    /// flight, already written, waits for its answer as ever. An alias still
    /// waiting to send the rest of its commands sends none of them.
    pub async fn clear_queue(&self) -> usize {
        {
            let mut waits = self
                .alias_waits
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            waits.cancel();
            *waits = tokio_util::sync::CancellationToken::new();
        }
        let (reply, answer) = oneshot::channel();
        if !self.inbox(Inbox::Clear(reply)).await {
            return 0;
        }
        answer.await.unwrap_or(0)
    }

    /// Whether `line` is marked as the player's Lich's.
    fn lichs(&self, line: &str) -> bool {
        line.trim_start().starts_with(self.lich_symbol())
    }

    /// A command for Hydra or for Lich, which goes to neither the game nor
    /// the game's commands' log, logged as `origin` sent it. What is sent
    /// on to the game is logged as it reaches the game, so nothing is
    /// logged twice. Not when the commands' feed is off.
    fn log_typed(&self, line: &str, origin: Origin) {
        if let Some((log, capture)) = self.log.get()
            && capture.wants(&crate::player_log::command_tag(origin))
        {
            log.typed(line, origin);
        }
    }

    /// The session keeps `log`, writing what `capture` wants: what Hydra
    /// says goes there too.
    pub(crate) fn keep_log(&self, log: crate::PlayerLog, capture: &crate::player_log::Capture) {
        let _ = self.log.set((log, capture.clone()));
    }

    /// Say something to the player, and write it in the player log.
    pub fn say(&self, notice: crate::Notice) {
        if let Some((log, _)) = self.log.get()
            && notice.kind != crate::NoticeKind::Debug
        {
            for line in notice.lines() {
                log.notice(line);
            }
        }
        self.say_unlogged(notice);
    }

    /// [`Self::say`], kept out of the player log: the log's own lines shown
    /// back, which would otherwise be written into today's file for the next
    /// search to find again.
    pub fn say_unlogged(&self, notice: crate::Notice) {
        let _ = self.events.send(Event::Notice(notice));
    }

    /// Put the player log on disk as of now, before reading it. `false` when
    /// the session keeps none, or its writer did not answer in time.
    pub async fn flush_player_log(&self) -> bool {
        match self.log.get().map(|(log, _)| log.clone()) {
            Some(log) => log.flush().await,
            None => false,
        }
    }

    /// Send `line` and wait, up to `deadline`, for its round trip to end.
    ///
    /// `quit` (or `exit`) typed as a command quits the session the way
    /// [`Self::quit`] does, so the game closing the connection afterwards is
    /// not taken for a dropped one.
    ///
    /// A line marked with the command symbol is Hydra's (`claimant`): echoed,
    /// run or answered, and never written to the game. Then one marked with
    /// Lich's symbol, `;` unless chosen, is the player's Lich's
    /// ([`crate::lich`]), and never the game's either; the rest goes to the
    /// game, past Lich.
    pub async fn send(&self, line: &str, origin: Origin, deadline: Duration) -> Outcome {
        if self.claim(line, origin).is_some() {
            return Outcome::Claimed;
        }
        if self.lichs(line) {
            let _ = self.events.send(Event::Claimed(line.to_owned()));
            self.log_typed(line, origin);
            return self.hand_to_lich(line);
        }
        self.to_the_game(line, origin, deadline).await
    }

    /// What the player typed at a window: first through the character's
    /// aliases ([`crate::alias`]), each command an alias makes then sent as
    /// typed, and never expanded again. A wait in an alias holds only that
    /// alias: what follows it is sent when it is due, and what is typed
    /// meanwhile goes at once. What an alias cannot send, or has no place
    /// for, is said.
    pub async fn send_typed(&self, line: &str) -> Outcome {
        let Some(aliases) = self.aliases.get() else {
            return self.send_as_typed(line).await;
        };
        let expanded = aliases.expand(line);
        if let Some(problem) = aliases.problem() {
            self.say(crate::Notice::line(crate::NoticeKind::Error, problem).answering());
        }
        match expanded {
            None => self.send_as_typed(line).await,
            Some(Err(why)) => {
                self.say(crate::Notice::line(crate::NoticeKind::Error, why).answering());
                Outcome::Claimed
            }
            Some(Ok(expanded)) => self.run_alias(expanded).await,
        }
    }

    /// Send an alias's commands as typed, in order; from its first wait on,
    /// on a task of its own, which [`Self::clear_queue`] stops.
    async fn run_alias(&self, expanded: crate::alias::Expanded) -> Outcome {
        if let Some(rest) = &expanded.dropped {
            self.say(
                crate::Notice::line(
                    crate::NoticeKind::Info,
                    format!(
                        "The alias {} has more than one command and no \\? for `{rest}`: it was \
                         not sent.",
                        expanded.trigger
                    ),
                )
                .answering(),
            );
        }
        // What an alias makes is sent as typed, and is never expanded again.
        self.run_steps(expanded.steps, false).await
    }

    /// Run a chain: each command sent -- through the aliases when `typed`,
    /// as typed otherwise -- a wait slept, `rt` and `ct` waited out on the
    /// model's clock, a behaviour carried out. Whatever comes before the
    /// first wait goes now and its outcome is answered; the rest runs in a
    /// task of its own, stopped with everything else a typed line set going
    /// ([`Self::stopping`]).
    ///
    /// Boxed: a typed command may be an alias, whose chain runs through
    /// here again.
    #[must_use]
    pub fn run_steps(
        &self,
        steps: Vec<crate::steps::Step>,
        typed: bool,
    ) -> std::pin::Pin<Box<dyn Future<Output = Outcome> + Send + '_>> {
        Box::pin(self.run_steps_now(steps, typed))
    }

    async fn run_steps_now(&self, steps: Vec<crate::steps::Step>, typed: bool) -> Outcome {
        use crate::steps::Step;
        // A chain that waits on the clock hears the game from its start, so
        // an `rt` after a command can wait for that command's answer.
        let mut events = if steps
            .iter()
            .any(|step| matches!(step, Step::Roundtime | Step::Casttime))
        {
            self.join().await.map(|(_, events)| events)
        } else {
            None
        };
        // Commands written since the chain last waited on the clock.
        let mut sent = 0;
        let mut outcome = Outcome::Claimed;
        let mut steps = steps.into_iter();
        while let Some(step) = steps.next() {
            match step {
                Step::Line(line) => {
                    outcome = self.send_line(&line, typed).await;
                    sent += 1;
                }
                Step::Behaviour { word, rest } => {
                    let stopped = self.stopping();
                    match self.behave(&word, &rest, typed, &stopped).await {
                        Ok(went) if !stopped.is_cancelled() => outcome = went,
                        Ok(_) | Err(None) => return outcome,
                        Err(Some(why)) => {
                            self.chain_stopped(&why);
                            return outcome;
                        }
                    }
                    sent = 0;
                    heard_out(events.as_mut());
                }
                waits @ (Step::Wait(_) | Step::Roundtime | Step::Casttime) => {
                    let rest: Vec<Step> = std::iter::once(waits).chain(steps).collect();
                    let stopped = self
                        .alias_waits
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .child_token();
                    let handle = self.clone();
                    tokio::spawn(async move {
                        for step in rest {
                            if stopped.is_cancelled() {
                                return;
                            }
                            match step {
                                Step::Wait(wait) => {
                                    tokio::select! {
                                        () = stopped.cancelled() => return,
                                        () = tokio::time::sleep(wait) => {}
                                    }
                                }
                                Step::Roundtime | Step::Casttime => {
                                    if let Some(events) = events.as_mut() {
                                        handle.answered(events, sent, &stopped).await;
                                    }
                                    let cast = matches!(step, Step::Casttime);
                                    handle.clock_clear(&stopped, cast).await;
                                    sent = 0;
                                    heard_out(events.as_mut());
                                }
                                Step::Line(line) => {
                                    let _ = handle.send_line(&line, typed).await;
                                    sent += 1;
                                }
                                Step::Behaviour { word, rest } => {
                                    if let Err(why) =
                                        handle.behave(&word, &rest, typed, &stopped).await
                                    {
                                        if let Some(why) = why {
                                            handle.chain_stopped(&why);
                                        }
                                        return;
                                    }
                                    sent = 0;
                                    heard_out(events.as_mut());
                                }
                            }
                        }
                    });
                    break;
                }
            }
        }
        outcome
    }

    /// Wait for the game to answer the `sent` commands a chain wrote since
    /// it last waited on the clock: a prompt for each, or a roundtime or a
    /// cast roundtime stated at one, whichever comes first; no longer than
    /// `ANSWERED_WITHIN`, or until `stopped`. An `rt` straight after a
    /// command would otherwise look at the clock before the game has said
    /// the command's roundtime, and let the rest of the chain go at once.
    async fn answered(
        &self,
        events: &mut broadcast::Receiver<Event>,
        sent: usize,
        stopped: &tokio_util::sync::CancellationToken,
    ) {
        let by = tokio::time::Instant::now() + ANSWERED_WITHIN;
        let mut prompts = 0;
        while prompts < sent {
            let event = tokio::select! {
                () = stopped.cancelled() => return,
                () = tokio::time::sleep_until(by) => return,
                event = events.recv() => event,
            };
            match event {
                Ok(Event::Prompt(_)) => {
                    prompts += 1;
                    let Some(snapshot) = self.snapshot().await else {
                        return;
                    };
                    let state = &snapshot.state;
                    if state.in_roundtime() == Some(true) || state.in_casttime() == Some(true) {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }

    /// One command of a chain: through the aliases when `typed`, else as
    /// typed.
    async fn send_line(&self, line: &str, typed: bool) -> Outcome {
        if typed {
            self.send_typed(line).await
        } else {
            self.send_as_typed(line).await
        }
    }

    /// A behaviour word of a chain, carried out (`crate::behaviour`); a
    /// word with no behaviour yet is sent as the command it reads as.
    /// `Err`: the chain stops, said why when `Some`, quietly when stopped.
    async fn behave(
        &self,
        word: &str,
        rest: &str,
        typed: bool,
        stopped: &tokio_util::sync::CancellationToken,
    ) -> Result<Outcome, Option<String>> {
        if word == "stance" {
            return crate::behaviour::stance(self, rest, stopped)
                .await
                .map(|()| Outcome::Claimed)
                .map_err(Some);
        }
        let line = if rest.is_empty() {
            word.to_owned()
        } else {
            format!("{word} {rest}")
        };
        if let Some(assault) = crate::behaviour::assault::find(word) {
            return crate::behaviour::assault::run(self, assault, &line, stopped)
                .await
                .map(|()| Outcome::Claimed);
        }
        Ok(self.send_line(&line, typed).await)
    }

    /// Why a chain stopped, said in the story.
    fn chain_stopped(&self, why: &str) {
        self.say(
            crate::Notice::line(crate::NoticeKind::Warn, format!("Not run: {why}")).answering(),
        );
    }

    /// Wait until the model's roundtime -- or, `cast`, its cast roundtime
    /// -- is over, looking every quarter second, no longer than
    /// [`crate::steps::LONGEST_WAIT`]; or until `stopped`.
    pub(crate) async fn clock_clear(
        &self,
        stopped: &tokio_util::sync::CancellationToken,
        cast: bool,
    ) {
        let by = tokio::time::Instant::now() + crate::steps::LONGEST_WAIT;
        while tokio::time::Instant::now() < by {
            let Some(snapshot) = self.snapshot().await else {
                return;
            };
            let running = if cast {
                snapshot.state.in_casttime()
            } else {
                snapshot.state.in_roundtime()
            };
            if running != Some(true) {
                return;
            }
            tokio::select! {
                () = stopped.cancelled() => return,
                () = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
        }
    }

    /// A line as the player typed it, past the aliases. Hydra's, by its
    /// symbol; then Lich's, by Lich's symbol, or, while the player's Lich
    /// runs, any line, for its aliases and hooks, and Lich sends what it
    /// makes of it. The rest is **written to the game at once**, in the order
    /// typed, without waiting for the last line's answer: typed lines go
    /// straight through, and the game paces what it is sent. Waiting for each
    /// answer, a key held on `look` was still being sent seconds after it was
    /// let go. Only Hydra's own lines ([`Self::send`]) wait in the queue.
    ///
    /// A line sent on another character by `.to` or `.all` comes here on
    /// that character: typed there, Lich included, but never through its
    /// aliases, so two characters' aliases cannot pass a line back and
    /// forth without end.
    pub async fn send_as_typed(&self, line: &str) -> Outcome {
        if let Some(claimed) = self.claim(line, Origin::Player) {
            // A word Hydra has no command for, but the aliases have: `.s
            // sword back` runs the alias `s`, as a front end ran a script
            // of that name by its dot.
            if claimed == crate::claimant::Claimed::Unknown
                && let Some(expanded) = self.alias_behind_symbol(line)
            {
                return self.run_alias(expanded).await;
            }
            return Outcome::Claimed;
        }
        if self.lichs(line) {
            let _ = self.events.send(Event::Claimed(line.to_owned()));
            self.log_typed(line, Origin::Player);
            return self.hand_to_lich(line);
        }
        if let Some(taker) = self.taker.get()
            && taker(line)
        {
            return Outcome::Claimed;
        }
        if self.lich_takes_typing() {
            return self.hand_to_lich(line);
        }
        match self.write_now(line, Origin::Player).await {
            Written::Yes => Outcome::Sent,
            Written::No => Outcome::Disconnected,
        }
    }

    /// Write `line` to the game at once, past the queue, as `origin` sent
    /// it: whether it was.
    pub(crate) async fn write_now(&self, line: &str, origin: Origin) -> Written {
        self.write_now_as(line, origin, None).await
    }

    /// [`Self::write_now`], its answer kept out of the story from where
    /// `quiet` says.
    async fn write_now_as(&self, line: &str, origin: Origin, quiet: Option<Hush>) -> Written {
        let (reply, written) = oneshot::channel();
        let now = Inbox::Now {
            line: line.to_owned(),
            origin,
            quiet,
            generation: self.generation(),
            reply,
        };
        if !self.inbox(now).await {
            return Written::No;
        }
        written.await.unwrap_or(Written::No)
    }

    /// Write `line` to the game at once, past the queue, as `origin` sent
    /// it, without Hydra's command line or Lich's seeing it: what a walker
    /// that checks every move by the room it lands in sends. Whether it was
    /// written.
    pub async fn write(&self, line: &str, origin: Origin) -> bool {
        self.write_now(line, origin).await == Written::Yes
    }

    /// [`Self::write`], quietly: the line and the game's answer to it, up to
    /// the prompt that ends it, are kept out of the story
    /// ([`Event::Quiet`]), though the game state reads them and the player
    /// log keeps them. For a question Hydra asks the game for itself.
    pub async fn write_quietly(&self, line: &str, origin: Origin) -> bool {
        self.write_now_as(line, origin, Some(Hush::Written)).await == Written::Yes
    }

    /// [`Self::write`], quietly from the answer's first line: the line is
    /// kept out of the story, and the game's answer from the first
    /// main-window line holding `start` up to the prompt that ends it. What the game says before that line -- a login's news, someone
    /// arriving -- is shown; an answer whose start never comes hides
    /// nothing.
    pub async fn write_quietly_from(&self, line: &str, origin: Origin, start: &str) -> bool {
        let hush = Hush::From(start.to_owned());
        self.write_now_as(line, origin, Some(hush)).await == Written::Yes
    }

    /// What the session holds, and every event from just after it: a late
    /// joiner's state and stream, neither missing nor repeating a frame.
    /// `None` once the session has ended.
    pub async fn join(&self) -> Option<(Snapshot, broadcast::Receiver<Event>)> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(Inbox::Join(reply)).await.ok()?;
        answer.await.ok()
    }

    /// Run `line` on Hydra's command line when its symbol marks it as
    /// Hydra's, as `origin` sent it: echoed first, and answered when nothing
    /// knows it. `None`: it is not Hydra's.
    pub(crate) fn claim(&self, line: &str, origin: Origin) -> Option<crate::claimant::Claimed> {
        let desk = self.desk.get().filter(|desk| desk.marks(line))?;
        // Echoed before it runs: its answer comes after it in the story,
        // and in the player log, where the player typed it.
        let _ = self.events.send(Event::Claimed(line.to_owned()));
        self.log_typed(line, origin);
        let claimed = desk
            .claim(line, origin)
            .unwrap_or(crate::claimant::Claimed::Unknown);
        if claimed == crate::claimant::Claimed::Unknown && self.alias_behind_symbol(line).is_none()
        {
            let symbol = desk.symbol();
            let word = line.trim_start().trim_start_matches(symbol).trim();
            self.say(
                crate::Notice::line(
                    crate::NoticeKind::Error,
                    format!("I do not know {symbol}{word}. {symbol}help lists Hydra's commands."),
                )
                .answering(),
            );
        }
        Some(claimed)
    }

    /// What `line`, Hydra's symbol first, expands to as an alias when its
    /// word is not one of Hydra's commands: `.s sword back` as `s sword
    /// back`. `None` when no alias fits, or the alias cannot be sent, which
    /// the plain line says in its own way.
    fn alias_behind_symbol(&self, line: &str) -> Option<crate::alias::Expanded> {
        let symbol = self.symbol()?;
        let bare = line.trim_start().strip_prefix(symbol)?.trim_start();
        self.aliases.get()?.expand(bare)?.ok()
    }

    /// Queue `line` for the game, and wait up to `deadline` for its round
    /// trip. The deadline covers the wait to be taken in too: a full inbox
    /// does not hold a caller past it.
    async fn to_the_game(&self, line: &str, origin: Origin, deadline: Duration) -> Outcome {
        let (reply, answer) = oneshot::channel();
        let envelope = Envelope {
            line: line.to_owned(),
            origin,
            generation: self.generation.get(),
            reply,
        };
        let round_trip = async {
            if self.commands.send(Inbox::Command(envelope)).await.is_err() {
                return Outcome::Dead;
            }
            answer.await.unwrap_or(Outcome::Dead)
        };
        // Out of time, the waiter is dropped: the queue sees it and moves
        // on, or the line is never taken in at all.
        tokio::time::timeout(deadline, round_trip)
            .await
            .unwrap_or(Outcome::Timeout)
    }

    /// Every event from now on.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Put the recording on disk as of now, handed to its files' threads
    /// and not waited on. Where its wire went; `None` when the session
    /// records nothing or has ended.
    pub async fn save_recording(&self) -> Option<std::path::PathBuf> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(Inbox::SaveRecording(reply)).await.ok()?;
        answer.await.ok().flatten()
    }

    /// Record to `sink` from now, across every connection after, or with
    /// `None` stop recording, what was recorded put on disk. A session
    /// already recording keeps its own file and `sink` is dropped. Where
    /// the wire goes, or went when stopped; `None` when nothing was
    /// recorded and nothing is to be, or the session has ended.
    pub async fn record(&self, sink: Option<hydra_net::SessionSink>) -> Option<std::path::PathBuf> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Inbox::Record {
                sink: sink.map(Box::new),
                reply,
            })
            .await
            .ok()?;
        answer.await.ok().flatten()
    }

    /// What the session holds now; `None` once it has ended.
    pub async fn snapshot(&self) -> Option<Snapshot> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(Inbox::Snapshot(reply)).await.ok()?;
        answer.await.ok()
    }

    /// Send `quit` and wait, up to `timeout`, for the game to close the
    /// connection. The session ends either way, and does not reconnect.
    ///
    /// With the player's Lich reading what is typed, the quit is handed to
    /// it, to stop its scripts and save before it passes the quit on; it has
    /// [`crate::actor::LICH_QUIT`] to, and `timeout` starts once it has.
    pub async fn quit(&self, timeout: Duration) -> Farewell {
        let (reply, answer) = oneshot::channel();
        if self
            .commands
            .send(Inbox::Quit { timeout, reply })
            .await
            .is_err()
        {
            return Farewell::Unsent;
        }
        // A little longer than the session's own wait, Lich's turn included,
        // so its answer wins.
        let waited = timeout + crate::actor::LICH_QUIT + Duration::from_secs(1);
        match tokio::time::timeout(waited, answer).await {
            Ok(Ok(farewell)) => farewell,
            Ok(Err(_)) | Err(_) => Farewell::Unsent,
        }
    }
}
