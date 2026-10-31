//! A character's caster, running: the typed casts it takes, one at a time
//! in the order typed, each worked out ([`fn@crate::plan`]) when its turn comes
//! and then cast, reading the game's answers as it goes.
//!
//! **A cast**, step by step:
//!
//! 1. Wait out cast roundtime and roundtime.
//! 2. Change to its stance, when it has one, and the character is not in it.
//! 3. Release a different spell already prepared.
//! 4. Send `target <target>`, when it has one, and `prepare N`, waiting for
//!    the spell to be ready: a spell already prepared is released and the
//!    prepare sent again; `wait N` waits and sends again.
//! 5. Wait out cast roundtime again, and send the cast. Its answer:
//!    - the cast's roundtime: done;
//!    - `wait N`, or an incant's preparation time: wait, and send again;
//!    - it cannot be channeled or evoked: cast it plainly;
//!    - nothing to cast at, or not here: release the spell;
//!    - held fast: wait to be free (up to ten seconds), and send once more;
//!    - any other refusal: the game's own words are on the screen.
//! 6. After a cast with a stance: wait out roundtime, and back to guarded.
//! 7. Hide, when the spell is on the hide list and the hide option is on.
//!
//! The commands are written as the player's, past a running Lich. Stopping
//! everything (`.stop`) stops the cast under way between steps and drops
//! the casts still waiting.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_session::{Event, Notice, NoticeKind, Origin, SessionHandle, Taker, settings_store};
use tokio::sync::{broadcast, mpsc};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::answers::{Answer, answer};
use crate::plan::{Cast, Commands, plan};
use crate::request::{Request, request};
use crate::settings::CasterSettings;

/// How long a prepare is answered within.
const PREPARE_FOR: Duration = Duration::from_secs(8);
/// How long a cast is answered within.
const CAST_FOR: Duration = Duration::from_secs(5);
/// How long a stance change is answered within.
const STANCE_FOR: Duration = Duration::from_secs(2);
/// How long a release is answered within.
const RELEASE_FOR: Duration = Duration::from_secs(5);
/// How long a character held fast is waited for.
const HELD_FOR: Duration = Duration::from_secs(10);
/// How many times one step is sent before it is given up.
const TRIES: usize = 4;
/// The longest roundtime waited out, so a clock gone wrong does not hold a
/// cast for ever.
const LONGEST_ROUNDTIME: Duration = Duration::from_secs(30);
/// The stance a cast with a stance goes back to.
const AFTER: &str = "guarded";

/// Start the caster of the character `name` on `instance`, its settings
/// file in the data folder `dir`, casting on `handle`. What to give the
/// session to take typed casts by ([`SessionHandle::set_taker`]).
#[must_use]
pub fn start(handle: &SessionHandle, dir: PathBuf, (instance, name): (String, String)) -> Taker {
    let settings = Arc::new(Settings::new(dir, instance, name));
    let (asked, mut queue) = mpsc::unbounded_channel::<Request>();
    let caster = handle.clone();
    let read = Arc::clone(&settings);
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, async move {
        while let Some(request) = queue.recv().await {
            let stop = caster.stopping();
            let settings = read.get();
            cast(&caster, &settings, request, &stop).await;
            if stop.is_cancelled() {
                // Stopped: the casts still waiting are dropped too.
                while queue.try_recv().is_ok() {}
            }
        }
    }));
    Arc::new(move |line: &str| {
        let settings = settings.get();
        settings.on && request(line, &settings).is_some_and(|request| asked.send(request).is_ok())
    })
}

/// A character's caster settings, read again whenever its settings file
/// changes.
struct Settings {
    dir: PathBuf,
    instance: String,
    name: String,
    read: Mutex<Read>,
}

/// The settings as last read.
#[derive(Default)]
struct Read {
    /// They have been read.
    looked: bool,
    /// When the file was modified, as last read; `None`, not there.
    modified: Option<SystemTime>,
    settings: Arc<CasterSettings>,
}

impl Settings {
    fn new(dir: PathBuf, instance: String, name: String) -> Self {
        Self {
            dir,
            instance,
            name,
            read: Mutex::default(),
        }
    }

    /// The settings now: off when the file says nothing, or does not read.
    fn get(&self) -> Arc<CasterSettings> {
        let modified = settings_store::settings_path(&self.dir, &self.instance, &self.name)
            .and_then(|path| std::fs::metadata(path).ok())
            .and_then(|meta| meta.modified().ok());
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if !read.looked || read.modified != modified {
            let settings = settings_store::load(&self.dir, &self.instance, &self.name)
                .ok()
                .and_then(|file| file.section::<CasterSettings>(CasterSettings::SECTION).ok())
                .unwrap_or_default();
            *read = Read {
                looked: true,
                modified,
                settings: Arc::new(settings),
            };
        }
        Arc::clone(&read.settings)
    }
}

/// Why a cast stopped before its end.
enum Halt {
    /// Stopped by the player.
    Stopped,
    /// The session ended or lost its connection.
    Lost,
    /// Something to tell the player.
    Said(String),
}

/// Say `text` on `handle`.
fn say(handle: &SessionHandle, kind: NoticeKind, text: impl Into<String>) {
    handle.say(Notice::line(kind, text).answering());
}

/// Cast `request` on `handle` by `settings`, until done or `stop`.
async fn cast(
    handle: &SessionHandle,
    settings: &CasterSettings,
    request: Request,
    stop: &CancellationToken,
) {
    let Some((snapshot, events)) = handle.join().await else {
        return;
    };
    let mut game = Game::new(handle, events, snapshot.state, stop);
    let planned = match plan(&request, settings, &game.state) {
        Ok(planned) => planned,
        Err(why) => {
            say(handle, NoticeKind::Error, why);
            return;
        }
    };
    if let Err(Halt::Said(why)) = game.cast(&planned).await {
        say(handle, NoticeKind::Error, why);
    }
}

/// One cast's view of the game: the state, kept by the events, and the
/// lines the game finishes.
struct Game<'a> {
    handle: &'a SessionHandle,
    events: broadcast::Receiver<Event>,
    state: GameState,
    /// The open chunk's lines already read.
    heard: usize,
    stop: &'a CancellationToken,
}

impl<'a> Game<'a> {
    fn new(
        handle: &'a SessionHandle,
        events: broadcast::Receiver<Event>,
        state: GameState,
        stop: &'a CancellationToken,
    ) -> Self {
        let chunk = state.open_chunk();
        let heard = chunk.dropped() + chunk.lines().len();
        Self {
            handle,
            events,
            state,
            heard,
            stop,
        }
    }

    /// Cast `cast`: however it ends, a stance taken for it is left for
    /// guarded again, unless the player stopped everything or the
    /// connection is gone, when nothing more is sent.
    async fn cast(&mut self, cast: &Cast) -> Result<(), Halt> {
        let mut stanced = false;
        let done = self.cast_through(cast, &mut stanced).await;
        if stanced && !matches!(done, Ok(()) | Err(Halt::Lost)) && !self.stop.is_cancelled() {
            // Said already, or the game's own words say why: the stance
            // not changing back is not worth a second notice.
            let _ = self.stance(AFTER).await;
        }
        done
    }

    /// Cast `cast`, `stanced` set once its stance is taken.
    async fn cast_through(&mut self, cast: &Cast, stanced: &mut bool) -> Result<(), Halt> {
        self.out_of_roundtime().await?;
        if let Some(stance) = &cast.stance {
            *stanced = true;
            self.stance(stance).await?;
        }
        if let Some(prepared) = self.state.prepared.clone()
            && !prepared.eq_ignore_ascii_case("none")
            && !prepared.eq_ignore_ascii_case(&cast.name)
        {
            self.release().await?;
        }
        let commands = &cast.commands;
        if let Some(target) = &commands.target {
            self.send(target).await?;
        }
        if let Some(prepare) = &commands.prepare {
            self.prepare(prepare, &cast.name).await?;
        }
        self.out_of_roundtime().await?;
        self.cast_line(commands).await?;
        if cast.stance.is_some() {
            self.out_of_roundtime().await?;
            self.stance(AFTER).await?;
        }
        if cast.hide {
            self.send("hide").await?;
        }
        Ok(())
    }

    /// Prepare the spell named `name` by `line`, until it is ready.
    async fn prepare(&mut self, line: &str, name: &str) -> Result<(), Halt> {
        for _ in 0..TRIES {
            self.send(line).await?;
            let answered = self
                .answer(PREPARE_FOR, |answer| {
                    matches!(
                        answer,
                        Answer::Ready
                            | Answer::AlreadyPrepared
                            | Answer::Wait(_)
                            | Answer::Failed(_)
                    )
                })
                .await?;
            match answered {
                Some(Answer::Ready) => return Ok(()),
                Some(Answer::AlreadyPrepared) => self.release().await?,
                Some(Answer::Wait(seconds)) => self.idle(seconds_of(seconds)).await?,
                // The game's own words say why.
                Some(_) => return Err(Halt::Stopped),
                None => return Err(Halt::Said(format!("No answer to `{line}`."))),
            }
        }
        Err(Halt::Said(format!("{name} could not be prepared.")))
    }

    /// Send the cast, and act on its answer.
    async fn cast_line(&mut self, commands: &Commands) -> Result<(), Halt> {
        let mut line = commands.cast.clone();
        if !commands.waits {
            return self.send(&line).await;
        }
        let (mut plain, mut held) = (commands.plain.clone(), false);
        for _ in 0..TRIES {
            self.send(&line).await?;
            let answered = self
                .answer(CAST_FOR, |answer| {
                    !matches!(
                        answer,
                        Answer::Ready
                            | Answer::AlreadyPrepared
                            | Answer::Freed
                            | Answer::Released
                            | Answer::Stance
                    )
                })
                .await?;
            match answered {
                Some(Answer::Wait(seconds)) => self.idle(seconds_of(seconds)).await?,
                Some(Answer::Preparing(seconds)) => {
                    self.idle(seconds_of(seconds) + Duration::from_millis(500))
                        .await?;
                }
                Some(Answer::NoSuchVerb) => match plain.take() {
                    Some(again) => line = again,
                    None => return Ok(()),
                },
                Some(Answer::NoTarget | Answer::NotHere) => return self.release().await,
                Some(Answer::Held) if !held => {
                    held = true;
                    self.answer(HELD_FOR, |answer| *answer == Answer::Freed)
                        .await?;
                }
                Some(_) => return Ok(()),
                None => return Err(Halt::Said(format!("No answer to `{line}`."))),
            }
        }
        Ok(())
    }

    /// Change to `stance`, unless already in it.
    async fn stance(&mut self, stance: &str) -> Result<(), Halt> {
        for _ in 0..TRIES {
            let now = self.state.character.stance.as_deref().unwrap_or_default();
            if now
                .split_whitespace()
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case(stance))
                || self.state.status.dead()
            {
                return Ok(());
            }
            self.send(&format!("stance {stance}")).await?;
            if self
                .answer(STANCE_FOR, |answer| *answer == Answer::Stance)
                .await?
                .is_some()
            {
                return Ok(());
            }
        }
        Err(Halt::Said(format!(
            "The stance did not change to {stance}."
        )))
    }

    /// Release the prepared spell.
    async fn release(&mut self) -> Result<(), Halt> {
        self.send("release").await?;
        self.answer(RELEASE_FOR, |answer| *answer == Answer::Released)
            .await?;
        Ok(())
    }

    /// Write `line` to the game as the player's.
    async fn send(&mut self, line: &str) -> Result<(), Halt> {
        if self.stop.is_cancelled() {
            return Err(Halt::Stopped);
        }
        if self.handle.write(line, Origin::Player).await {
            Ok(())
        } else {
            Err(Halt::Lost)
        }
    }

    /// Until cast roundtime and roundtime are over.
    async fn out_of_roundtime(&mut self) -> Result<(), Halt> {
        let until = Instant::now() + LONGEST_ROUNDTIME;
        loop {
            let left = self.state.until_out_of_roundtime().unwrap_or_default();
            if left.is_zero() || Instant::now() >= until {
                return Ok(());
            }
            // To the tick, and looked at again on whatever comes before it:
            // a new roundtime moves the end.
            let tick = Instant::now() + left.max(hydra_session::ask::TICK_SLACK);
            self.next(tick.min(until)).await?;
        }
    }

    /// The first answer within `within` that `wanted` takes; `None` when
    /// none came.
    async fn answer(
        &mut self,
        within: Duration,
        wanted: impl Fn(&Answer) -> bool,
    ) -> Result<Option<Answer>, Halt> {
        let until = Instant::now() + within;
        loop {
            match self.next(until).await? {
                None => return Ok(None),
                Some(lines) => {
                    if let Some(found) = lines
                        .iter()
                        .filter_map(|line| answer(line))
                        .find(|found| wanted(found))
                    {
                        return Ok(Some(found));
                    }
                }
            }
        }
    }

    /// Wait `wait`, keeping the state.
    async fn idle(&mut self, wait: Duration) -> Result<(), Halt> {
        let until = Instant::now() + wait;
        while self.next(until).await?.is_some() {}
        Ok(())
    }

    /// The lines the game finished at its next event, until `until`: `None`
    /// once it has passed.
    async fn next(&mut self, until: Instant) -> Result<Option<Vec<String>>, Halt> {
        tokio::select! {
            () = self.stop.cancelled() => Err(Halt::Stopped),
            () = tokio::time::sleep_until(until) => Ok(None),
            event = self.events.recv() => match event {
                Ok(Event::Frame(frame)) => Ok(Some(self.fold(&frame))),
                Ok(Event::StateChanged(hydra_session::State::Closed)) | Err(broadcast::error::RecvError::Closed) => {
                    Err(Halt::Lost)
                }
                Ok(_) => Ok(Some(Vec::new())),
                // Behind: the state again, and the lines from there on.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let Some((snapshot, events)) = self.handle.join().await else {
                        return Err(Halt::Lost);
                    };
                    *self = Game::new(self.handle, events, snapshot.state, self.stop);
                    Ok(Some(Vec::new()))
                }
            },
        }
    }

    /// Take `frame` into the state; the lines it finished.
    fn fold(&mut self, frame: &Frame) -> Vec<String> {
        self.state.apply(frame);
        match frame {
            Frame::Prompt { .. } => {
                self.heard = 0;
                Vec::new()
            }
            Frame::Text(_) => {
                let chunk = self.state.open_chunk();
                let lines = chunk.lines();
                let total = chunk.dropped() + lines.len();
                let fresh = total.saturating_sub(self.heard).min(lines.len());
                self.heard = total;
                lines[lines.len() - fresh..]
                    .iter()
                    .map(hydra_model::state::lines::ChunkLine::text)
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

/// `seconds` as a wait.
fn seconds_of(seconds: u32) -> Duration {
    Duration::from_secs(u64::from(seconds))
}
