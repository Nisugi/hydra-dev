//! The session table behind the windows: every character this process runs,
//! started on the host, seated in the windows, and the hub's requests
//! answered.
//!
//! It starts a character -- from the command line, the hub's roster, or the
//! hub's login -- and seats it, shown as its team or its own settings say:
//! its play window, the web page, a terminal, or nothing; keeps the hub's
//! roster cards current; and
//! answers quit, remove, reconnect, forget, star, remember, list an
//! account's characters, and shut down.
//!
//! A login reaching `Ready` puts its character on the roster; a password
//! typed in the hub with its box ticked is kept in the OS keyring then, once
//! the service has proved it, and never before.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hydra_board::{Open, Seat, Sessions};
use hydra_host::{Host, SessionId, Who, stop_all};
use hydra_session::{Event, SessionHandle, State};
use hydra_ui::{Account, HubRequest, Listing, Saved, TeamMode};
use tokio::sync::broadcast::error::RecvError;

use crate::account::{self, Login};
use crate::recording::Recorder;
use crate::{roster, teams};

/// A character on the table, as it was started: what reconnecting it logs
/// in, and the team it came with, which a reconnect keeps.
#[derive(Clone, Debug)]
struct Started {
    login: Login,
    team: Option<Joined>,
}

/// The team a character was started with: its windows go where the team
/// keeps them, and it is shown as the team's mode says.
#[derive(Clone, Debug)]
pub struct Joined {
    /// The team's name.
    pub name: String,
    /// How the team's characters are shown.
    pub mode: TeamMode,
}

/// A character playing as Hydra restarts, to start again in the next
/// process: by the name the roster finds it by, `GAME:Name`, and the team
/// it was started with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    /// The character, as `GAME:Name`.
    pub character: String,
    /// The team it was started with, by name.
    pub team: Option<String>,
}

impl Resume {
    /// As the next process is told it: `GAME:Name`, and `=` and the team
    /// after it when it has one. A character's name has no `=`, so the
    /// first is where the team begins.
    #[must_use]
    pub fn arg(&self) -> String {
        match &self.team {
            Some(team) => format!("{}={team}", self.character),
            None => self.character.clone(),
        }
    }

    /// `arg` read back.
    #[must_use]
    pub fn read(arg: &str) -> Self {
        match arg.split_once('=') {
            Some((character, team)) => Self {
                character: character.to_owned(),
                team: Some(team.to_owned()),
            },
            None => Self {
                character: arg.to_owned(),
                team: None,
            },
        }
    }
}

/// Every character this process runs, and the windows that show them.
pub struct Table {
    host: tokio::sync::Mutex<Host>,
    sessions: Sessions,
    runtime: tokio::runtime::Handle,
    /// The data folder: the roster, the certificate pin.
    dir: PathBuf,
    /// Each character on the table, by session: what reconnecting it logs in.
    started: Mutex<BTreeMap<SessionId, Started>>,
    /// The crit tables every session shares, built as the first character
    /// starts: resting with none playing, Hydra does not hold them.
    crit: OnceLock<Option<Arc<hydra_model::crit::CritTables>>>,
    /// Shutting down: no character starts.
    closing: AtomicBool,
    /// Each character's own Lich, while one runs.
    lichs: crate::lich_command::Lichs,
    /// Restarting, once asked: the characters to start again in the next
    /// process.
    restart: Mutex<Option<Vec<Resume>>>,
}

impl Table {
    /// A table over `sessions`, running on `runtime`, its characters'
    /// sessions too.
    #[must_use]
    pub fn new(sessions: Sessions, runtime: tokio::runtime::Handle) -> Arc<Self> {
        Self::with_host(sessions, runtime, Host::new())
    }

    /// A table over `sessions`, running on `runtime`, its characters'
    /// sessions on `game`, a runtime of their own: their game text is read
    /// on its threads alone, so its patterns keep a copy of their caches for
    /// each of those threads and no others (`hydra_host`).
    #[must_use]
    pub fn with_game_runtime(
        sessions: Sessions,
        runtime: tokio::runtime::Handle,
        game: tokio::runtime::Handle,
    ) -> Arc<Self> {
        Self::with_host(sessions, runtime, Host::on(game))
    }

    fn with_host(sessions: Sessions, runtime: tokio::runtime::Handle, host: Host) -> Arc<Self> {
        let dir = account::data_dir();
        // The stream rules before any character starts: a window reads
        // their file again as it changes.
        if let Some(why) = hydra_board::stream_rules::load(&dir, &sessions.stream_rules()) {
            eprintln!("{why}");
        }
        // The highlights too, so a Hydra without a window has them; and a
        // trigger that moves its line, from an older file or an import, is
        // made a stream rule here, whatever front end is on.
        if let Some(why) = hydra_board::highlights::load(&dir, &sessions.highlights()) {
            eprintln!("{why}");
        }
        // The lookout's trigger, once, so its stream sounds from the first.
        if let Some(said) = hydra_board::lookout::add_trigger(&dir, &sessions.highlights()) {
            eprintln!("[hydra] {said}");
        }
        if let Some(said) = hydra_board::stream_rules::fold_redirects(
            &dir,
            &sessions.highlights(),
            &sessions.stream_rules(),
        ) {
            eprintln!("{said}");
        }
        Arc::new(Self {
            host: tokio::sync::Mutex::new(host),
            sessions,
            runtime,
            dir,
            started: Mutex::default(),
            crit: OnceLock::new(),
            closing: AtomicBool::new(false),
            lichs: crate::lich_command::Lichs::default(),
            restart: Mutex::default(),
        })
    }

    /// Every character running, for `.to` and `.all`: a closure over the
    /// table, held weakly, so a session's command line does not keep the
    /// table alive.
    fn running(self: &Arc<Self>) -> crate::relay::Characters {
        let table = Arc::downgrade(self);
        Arc::new(move || {
            let table = table.clone();
            Box::pin(async move {
                let Some(table) = table.upgrade() else {
                    return Vec::new();
                };
                let host = table.host.lock().await;
                host.sessions()
                    .filter(|(_, hosted)| hosted.is_running())
                    .map(|(_, hosted)| crate::relay::Running {
                        game: hosted.who.game.clone(),
                        name: hosted.who.character.clone(),
                        handle: hosted.handle.clone(),
                    })
                    .collect()
            })
        })
    }

    /// Start `login` with `password` and seat it; its password kept in the
    /// keyring once proven when `keep`. Started with a `team`, its windows
    /// go where that team keeps them. It is shown as the team's mode says,
    /// or on its own as its settings say (`shown_as`): no play window
    /// kept unless it is shown in one, the web page served for it, or a
    /// terminal opened on it.
    ///
    /// # Errors
    ///
    /// Hydra is shutting down, the account is already playing, or the
    /// session could not be made.
    pub async fn start(
        self: &Arc<Self>,
        login: Login,
        password: String,
        keep: bool,
        team: Option<Joined>,
    ) -> Result<SessionId, String> {
        self.start_seated(login, password, keep, team, true).await
    }

    /// [`Table::start`], its play window kept only when `windowed`: a
    /// character started for the web page has none until its card opens one.
    async fn start_seated(
        self: &Arc<Self>,
        login: Login,
        password: String,
        keep: bool,
        team: Option<Joined>,
        windowed: bool,
    ) -> Result<SessionId, String> {
        let character = login.character.clone();
        if self.closing.load(Ordering::SeqCst) {
            return Err(format!("{character} not started: Hydra is shutting down."));
        }
        // A character that ended earlier leaves the table before it starts
        // again, so the table never holds a dead one beside the live one.
        for id in self.ended(&login).await {
            self.take_off(id).await;
        }
        // Held from the check to the add: an account already in use is
        // refused before its log is opened or its Lich started, and no other
        // start can take the account between the two.
        let mut host = self.host.lock().await;
        // Checked again with the lock held: a shutdown that took every
        // session meanwhile would otherwise be followed by this one.
        if self.closing.load(Ordering::SeqCst) {
            return Err(format!("{character} not started: Hydra is shutting down."));
        }
        host.may_add(&login.account)
            .map_err(|e| format!("{character} not started: {e}"))?;
        let crit = self
            .crit
            .get_or_init(|| hydra_mem::part(hydra_mem::Part::Combat, crate::session::crit_tables))
            .clone();
        let session = hydra_mem::part(hydra_mem::Part::Session, || {
            crate::session::supervised_with(
                &login,
                password.clone(),
                crit,
                &self.sessions.stream_rules(),
            )
        })?;
        let handle = session.handle();
        crate::commands::install(
            &handle,
            &login,
            self.running(),
            &self.lichs,
            self.sessions.stream_rules(),
            self.sessions.wake(),
        );
        give_typing(&handle, &login.game_code, &character, &login.account);
        let log = session.player_log();
        // Before it runs, so the window misses none of its events.
        let events = handle.subscribe();
        // Its Lich, kept on, once the game has let it in; the window
        // listens already, so it hears which text to show.
        self.lichs
            .once_ready(&handle, &format!("{}:{}", login.game_code, character));
        let who = Who {
            account: login.account.clone(),
            character: character.clone(),
            game: login.game_code.clone(),
        };
        // Run on this task's runtime, the table's.
        let id = host
            .add(who, session)
            .map_err(|e| format!("{character} not started: {e}"))?;
        drop(host);
        let seat = Seat::start(
            (id.0, &character, &login.game_code),
            &handle,
            events,
            &self.runtime,
            (
                self.sessions.wake(),
                self.sessions.highlights(),
                self.sessions.merged(),
            ),
        );
        if let Some(log) = log {
            seat.keep_log(log);
        }
        // Its Lich's own lines sorted by the same rules as the game's.
        seat.story()
            .sort_lich_by(Some(self.sessions.stream_rules()));
        // Before it is seated, so its windows open where the team keeps
        // them.
        if let Some(team) = &team {
            seat.in_team(team.name.clone());
        }
        // Looked at before it is seated, which a terminal waiting for it
        // sees at once. Started with no window, it is shown nowhere.
        let placed = if windowed {
            placed(&self.sessions, &self.dir, &login, team.as_ref())
        } else {
            (TeamMode::Headless, false)
        };
        seat_as(&self.sessions, seat, placed, || {
            hydra_board::web_page_port(&self.dir)
        });
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                id,
                Started {
                    login: login.clone(),
                    team,
                },
            );
        let table = Arc::clone(self);
        self.runtime.spawn(async move {
            table
                .proven(&handle, &login, keep.then_some(password))
                .await;
        });
        Ok(id)
    }

    /// Once `handle`'s login is `Ready`, so known right: `login` on the
    /// roster, and `password` kept in the keyring when given.
    async fn proven(&self, handle: &SessionHandle, login: &Login, password: Option<String>) {
        if !until_ready(handle).await {
            return;
        }
        if let Err(e) = roster::record(&self.dir, roster::Entry::of(login)) {
            eprintln!("[{}] could not be put on the roster ({e})", login.character);
        }
        if let Some(password) = password {
            match account::keep(&login.account, &password) {
                Ok(()) => eprintln!("[login] kept in the OS keyring for {}", login.account),
                Err(e) => eprintln!("[login] the OS keyring would not keep it ({e})"),
            }
        }
        self.offer().await;
    }

    /// The sessions for `login`'s character that stopped on their own and
    /// are still on the table.
    async fn ended(&self, login: &Login) -> Vec<SessionId> {
        self.host
            .lock()
            .await
            .sessions()
            .filter(|(_, hosted)| {
                !hosted.is_running()
                    && hosted.who.game.eq_ignore_ascii_case(&login.game_code)
                    && hosted.who.character.eq_ignore_ascii_case(&login.character)
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// The hub asked for something; say what came of it.
    pub async fn answer(self: &Arc<Self>, request: HubRequest) -> String {
        let said = match request {
            HubRequest::Add(name) => self.add(&name, true).await,
            HubRequest::AddHeadless(name) => self.add(&name, false).await,
            HubRequest::Login(login) => {
                let typed = Login {
                    character: login.character.trim().to_owned(),
                    account: login.account.trim().to_owned(),
                    game_code: login.game.trim().to_uppercase(),
                };
                let name = typed.character.clone();
                match self
                    .start(
                        typed,
                        login.password.expose().to_owned(),
                        login.remember,
                        None,
                    )
                    .await
                {
                    Ok(_) => format!("Logging {name} in."),
                    Err(e) => e,
                }
            }
            HubRequest::Remove(id) => match self.take_off(SessionId(id)).await {
                Some(started) => format!("{} has quit.", started.login.character),
                None => "That character is no longer on the table.".to_owned(),
            },
            HubRequest::Reconnect(id) => self.reconnect(SessionId(id)).await,
            HubRequest::Forget(name) => forget(&self.dir, &name),
            HubRequest::ForgetPassword(account) => forget_password(&account),
            HubRequest::Favourite(name, star) => favourite(&self.dir, &name, star),
            HubRequest::Nickname(name, nickname) => nickname_set(&self.dir, &name, &nickname),
            HubRequest::Remember(saved) => remember(&self.dir, &saved),
            HubRequest::Characters(account) => self.characters(account).await,
            HubRequest::Settings(character) => {
                return self.settings(&character);
            }
            HubRequest::Change(change) => {
                let mut done = crate::pages::apply(&self.dir, &change);
                if let Some(symbols) = done.symbols.take() {
                    self.new_symbols(&change.character, symbols).await;
                }
                if change.page == crate::pages::LOG && change.key == crate::pages::RECORD_SESSIONS {
                    let now = self.record_now(&change.character).await;
                    done.said = format!("{} {now}", done.said);
                }
                let failed = self.settings(&change.character);
                return if failed.is_empty() { done.said } else { failed };
            }
            HubRequest::SaveTeam { was, team } => {
                teams::keep(&self.dir, was.as_deref(), &team).unwrap_or_else(|why| why)
            }
            HubRequest::ForgetTeam(name) => {
                teams::forget(&self.dir, &name).unwrap_or_else(|e| e.to_string())
            }
            HubRequest::LaunchTeam(name) => self.launch_team(&name).await,
            HubRequest::Shutdown => {
                eprintln!("[hydra] shut down from the hub");
                self.closing.store(true, Ordering::SeqCst);
                self.sessions.close();
                return "Hydra is shutting down: every character is quitting.".to_owned();
            }
            HubRequest::Restart { again } => {
                let resume = if again {
                    self.to_resume().await
                } else {
                    Vec::new()
                };
                eprintln!(
                    "[hydra] restarting from the hub, {} character(s) to start again",
                    resume.len()
                );
                *self.restart.lock().unwrap_or_else(PoisonError::into_inner) = Some(resume);
                self.closing.store(true, Ordering::SeqCst);
                self.sessions.close();
                return "Hydra is restarting: every character is quitting.".to_owned();
            }
        };
        self.offer().await;
        said
    }

    /// Give the window `character`'s (`GAME:Name`) pages as they are now.
    /// Says nothing when they are given: the menu shows them.
    fn settings(&self, character: &str) -> String {
        match crate::pages::pages(&self.dir, character) {
            Ok(pages) => {
                self.sessions.settings(character.to_owned(), pages);
                String::new()
            }
            Err(why) => why,
        }
    }

    /// `character` (`GAME:Name`), when it is running, marks Hydra's commands
    /// and its Lich's with `symbols` from now: the menu says a change takes
    /// effect at once.
    async fn new_symbols(&self, character: &str, (symbol, lich): (char, char)) {
        let Some((game, name)) = character.split_once(':') else {
            return;
        };
        for (_, hosted) in self.host.lock().await.sessions() {
            if hosted.who.game.eq_ignore_ascii_case(game)
                && hosted.who.character.eq_ignore_ascii_case(name)
            {
                let _ = hosted.handle.set_symbol(symbol);
                let _ = hosted.handle.set_lich_symbol(lich);
            }
        }
    }

    /// Start the roster character `name` means, with its kept password,
    /// shown as its settings say: shown in its play window, that window
    /// opens, the hub left hidden if the windows were closed. One already
    /// playing is shown again instead. Without `windowed` (a start from the
    /// phone, where nobody is at the computer) it is started shown nowhere,
    /// and one already playing is left as it is; its card opens a window
    /// all the same.
    async fn add(self: &Arc<Self>, name: &str, windowed: bool) -> String {
        let entry = match roster::find(&self.dir, name) {
            Ok(Some(entry)) => entry,
            Ok(None) => return format!("{name} is not on the roster."),
            Err(e) => return e.to_string(),
        };
        let login = Login {
            character: entry.character,
            account: entry.account,
            game_code: entry.game_code,
        };
        let shown = shown_as(&self.sessions, &self.dir, &login, None);
        if let Some(seat) = self.seated(&login.game_code, &login.character) {
            if !windowed {
                return format!("{} is playing.", login.character);
            }
            let (shown, here) = placed(&self.sessions, &self.dir, &login, None);
            self.show(&seat, shown, here);
            return format!("Showing {}.", login.character);
        }
        let Some(password) = account::kept(&login.account) else {
            return format!(
                "No password is kept for {}; type it on its card.",
                login.account
            );
        };
        let character = login.character.clone();
        match self
            .start_seated(login, password, false, None, windowed)
            .await
        {
            Ok(id) => {
                if windowed && shown == TeamMode::Gui {
                    self.sessions.open_windows(Open::Seat(id.0));
                }
                format!("Starting {character}.")
            }
            Err(e) => e,
        }
    }

    /// `character` (`GAME:Name`) recorded, or not, as its Record switch now
    /// says, at once while it plays: a session log opened on the running
    /// session, or its own put on disk and stopped. What became of it.
    async fn record_now(&self, character: &str) -> String {
        let Some((game, name)) = character.split_once(':') else {
            return String::new();
        };
        let wanted = crate::pages::log_settings(&self.dir, character)
            .record_sessions
            .unwrap_or_else(hydra_board::records_by_default);
        let playing = {
            let host = self.host.lock().await;
            host.sessions()
                .find(|(_, hosted)| {
                    hosted.is_running()
                        && hosted.who.game.eq_ignore_ascii_case(game)
                        && hosted.who.character.eq_ignore_ascii_case(name)
                })
                .map(|(id, hosted)| (id, hosted.handle.clone()))
        };
        let Some((id, handle)) = playing else {
            return "From its next login.".to_owned();
        };
        if !wanted {
            return match handle.record(None).await {
                Some(path) => format!("Recording stopped: {} saved.", path.display()),
                None => "Nothing was being recorded.".to_owned(),
            };
        }
        if let Some(path) = handle.save_recording().await {
            return format!("Already recording: {}.", path.display());
        }
        let login = self
            .started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .map(|started| started.login.clone());
        let Some(login) = login else {
            return "From its next login.".to_owned();
        };
        let sink = match crate::session::recording(&login) {
            Ok(sink) => sink,
            Err(why) => return format!("Not recording: {why}."),
        };
        match handle.record(Some(sink)).await {
            Some(path) => format!("Recording from now: {}.", path.display()),
            None => "Not recording: the session has ended.".to_owned(),
        }
    }

    /// The seat of `character` on `game`, while it plays.
    fn seated(&self, game: &str, character: &str) -> Option<Arc<Seat>> {
        self.sessions
            .glance(std::time::Instant::now())
            .seats
            .into_iter()
            .find(|seat| {
                seat.lifecycle() != State::Closed
                    && seat.game.eq_ignore_ascii_case(game)
                    && seat.name.eq_ignore_ascii_case(character)
            })
    }

    /// Show `seat` as `shown` says: shown in a terminal, one opened on it,
    /// unless a terminal asked for it (`asked_here`) and shows it itself;
    /// else its play window, in front, opened again if the player had
    /// closed it, the windows opened if they were closed.
    fn show(&self, seat: &Seat, shown: TeamMode, asked_here: bool) {
        if shown == TeamMode::Tui {
            if !asked_here {
                self.sessions.open_windows(Open::Terminal(seat.id));
            }
        } else {
            seat.keep_window(true);
            self.sessions.open_windows(Open::Seat(seat.id));
        }
    }

    /// Start the team `name`: each of its characters not already playing,
    /// with its kept password, seated with the team so its windows go where
    /// the team keeps them. A character already playing plays on, its
    /// windows where they are. As the team's mode says: its play windows
    /// opened, those of the members already playing shown again, the hub
    /// left hidden if Hydra rests; none, headless; none, and the web page
    /// served for them; or none, and a terminal opened on each, those
    /// already playing too.
    async fn launch_team(self: &Arc<Self>, name: &str) -> String {
        let team = match teams::find(&self.dir, name) {
            Ok(Some(team)) => team,
            Ok(None) => return format!("No team is called {name}."),
            Err(e) => return e.to_string(),
        };
        let (mut starting, mut playing, mut not) = (Vec::new(), Vec::new(), Vec::new());
        for member in &team.members {
            let entry = match roster::find(&self.dir, member) {
                Ok(Some(entry)) => entry,
                Ok(None) => {
                    not.push(format!("{member} is not on the roster"));
                    continue;
                }
                Err(e) => {
                    not.push(e.to_string());
                    continue;
                }
            };
            if let Some(seat) = self.seated(&entry.game_code, &entry.character) {
                if matches!(team.mode, TeamMode::Gui | TeamMode::Tui) {
                    self.show(&seat, team.mode, false);
                }
                playing.push(entry.character);
                continue;
            }
            let Some(password) = account::kept(&entry.account) else {
                not.push(format!("no password is kept for {}", entry.account));
                continue;
            };
            let login = Login {
                character: entry.character,
                account: entry.account,
                game_code: entry.game_code,
            };
            let character = login.character.clone();
            let joined = Joined {
                name: team.name.clone(),
                mode: team.mode,
            };
            match self.start(login, password, false, Some(joined)).await {
                Ok(_) => starting.push(character),
                Err(e) => not.push(e),
            }
        }
        let mut said = Vec::new();
        if !starting.is_empty() {
            said.push(format!(
                "Starting {} ({}): {}.",
                team.name,
                team.mode.said(),
                starting.join(", ")
            ));
            match team.mode {
                // Opened with Hydra resting, its play windows alone; with
                // the windows open, each opens as it is seated.
                TeamMode::Gui => self.sessions.open_windows(Open::PlayWindows),
                // Served, and each terminal opened, as each was seated.
                TeamMode::Web => said.push("The web page is served for them.".to_owned()),
                TeamMode::Tui => said.push("A terminal opens on each.".to_owned()),
                TeamMode::Headless => {}
            }
        }
        if !playing.is_empty() {
            said.push(format!("Playing already: {}.", playing.join(", ")));
        }
        if !not.is_empty() {
            said.push(format!("Not started: {}.", not.join("; ")));
        }
        said.join(" ")
    }

    /// Start a character whose connection has ended, again.
    async fn reconnect(self: &Arc<Self>, id: SessionId) -> String {
        let running = self
            .host
            .lock()
            .await
            .get(id)
            .map(hydra_host::Hosted::is_running);
        match running {
            None => "That character is no longer on the table.".to_owned(),
            Some(true) => "That character is still connected.".to_owned(),
            Some(false) => {
                let Some(Started { login, team }) = self.take_off(id).await else {
                    return "That character is no longer on the table.".to_owned();
                };
                let Some(password) = account::kept(&login.account) else {
                    return format!(
                        "No password is kept for {}; log {} in from the Not launched tab.",
                        login.account, login.character
                    );
                };
                let character = login.character.clone();
                // Still with its team, its windows where the team keeps them.
                match self.start(login, password, false, team).await {
                    Ok(_) => format!("Reconnecting {character}."),
                    Err(e) => e,
                }
            }
        }
    }

    /// Take `id` off the table and stop it: how it was started, if it was
    /// there.
    async fn take_off(&self, id: SessionId) -> Option<Started> {
        let hosted = self.host.lock().await.take(id)?;
        self.sessions.detach(id.0);
        let character = hosted.who.character.clone();
        let game = hosted.who.game.clone();
        // The session quits first, through its Lich when one runs, so Lich
        // stops its scripts and saves before the game closes; then its Lich
        // is let go.
        match hosted.stop().await.map(|end| end.stopped_because) {
            Some(because) => eprintln!("[{character}] stopped: {because:?}"),
            None => eprintln!("[{character}] stopped"),
        }
        self.lichs.close(&format!("{game}:{character}")).await;
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)
    }

    /// Ask the login service which characters `account` has on its game,
    /// and hand the hub the list. Its password goes to the OS keyring only
    /// when the player ticked the box, and only now the service has proved
    /// it.
    async fn characters(&self, account: Account) -> String {
        let (name, game) = (account.account.trim(), account.game.trim());
        let credentials = hydra_net::Credentials {
            account: name,
            password: account.password.expose(),
            character: "",
            game_code: game,
        };
        let pin = self.dir.join(hydra_net::PIN_FILENAME);
        let listed = hydra_net::list_characters(credentials, &pin, |line| {
            eprintln!("[login] {line}");
        })
        .await;
        let characters = match listed {
            Ok(characters) => characters,
            Err(e) => return format!("{name}'s characters could not be listed: {e}"),
        };
        let kept = if account.remember {
            match account::keep(name, account.password.expose()) {
                Ok(()) => " Its password is kept.".to_owned(),
                Err(e) => format!(" The OS keyring would not keep its password ({e})."),
            }
        } else {
            String::new()
        };
        let said = match characters.len() {
            1 => format!("{name} has one character on {game}.{kept}"),
            n => format!("{name} has {n} characters on {game}.{kept}"),
        };
        self.sessions.characters(Listing {
            account: name.to_owned(),
            game: game.to_owned(),
            characters,
        });
        said
    }

    /// Each character running now, as its game and name.
    async fn playing(&self) -> Vec<(String, String)> {
        self.host
            .lock()
            .await
            .sessions()
            .filter(|(_, hosted)| hosted.is_running())
            .map(|(_, hosted)| (hosted.who.game.clone(), hosted.who.character.clone()))
            .collect()
    }

    /// Tell the hub which characters it can start, its roster cards, and
    /// the teams.
    pub async fn offer(&self) {
        let running = self.playing().await;
        let roster = roster::all(&self.dir).unwrap_or_else(|why| {
            eprintln!("[hydra] the roster could not be read: {why}");
            Vec::new()
        });
        self.sessions
            .offer(roster::available(&roster, &running, account::saved));
        self.sessions.roster(
            roster
                .iter()
                .map(|entry| entry.card(account::saved(&entry.account)))
                .collect(),
        );
        self.sessions
            .teams(teams::all(&self.dir).unwrap_or_else(|why| {
                eprintln!("[hydra] the teams could not be read: {why}");
                Vec::new()
            }));
    }

    /// The characters playing now, each with the team it was started with.
    async fn to_resume(&self) -> Vec<Resume> {
        let running: Vec<SessionId> = self
            .host
            .lock()
            .await
            .sessions()
            .filter(|(_, hosted)| hosted.is_running())
            .map(|(id, _)| id)
            .collect();
        let started = self.started.lock().unwrap_or_else(PoisonError::into_inner);
        running
            .iter()
            .filter_map(|id| started.get(id))
            .map(|started| Resume {
                character: format!("{}:{}", started.login.game_code, started.login.character),
                team: started.team.as_ref().map(|team| team.name.clone()),
            })
            .collect()
    }

    /// The characters to start again in the next process, when Hydra was
    /// asked to restart; `None` when it was not. Taken once every character
    /// has quit.
    #[must_use]
    pub fn restarting(&self) -> Option<Vec<Resume>> {
        self.restart
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Start again each character a restart named, with its kept password
    /// and the team it was started with, as the team is kept now. One with
    /// no password kept, or no longer on the roster, is said and left: the
    /// hub offers it.
    pub async fn resume(self: &Arc<Self>, again: Vec<Resume>) {
        for resume in again {
            let entry = match roster::find(&self.dir, &resume.character) {
                Ok(Some(entry)) => entry,
                Ok(None) => {
                    eprintln!(
                        "[hydra] {} is no longer on the roster: not started again",
                        resume.character
                    );
                    continue;
                }
                Err(why) => {
                    eprintln!("[hydra] {} not started again: {why}", resume.character);
                    continue;
                }
            };
            let Some(password) = account::kept(&entry.account) else {
                eprintln!(
                    "[hydra] no password is kept for {}: {} not started again",
                    entry.account, entry.character
                );
                continue;
            };
            let joined = resume
                .team
                .and_then(|name| match teams::find(&self.dir, &name) {
                    Ok(Some(team)) => Some(Joined {
                        name: team.name,
                        mode: team.mode,
                    }),
                    _ => None,
                });
            let login = Login {
                character: entry.character,
                account: entry.account,
                game_code: entry.game_code,
            };
            let character = login.character.clone();
            if let Err(why) = self.start(login, password, false, joined).await {
                eprintln!("[hydra] {character} not started again: {why}");
            }
        }
    }

    /// Quit every character, in order.
    pub async fn stop_everything(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let all = {
            let mut host = self.host.lock().await;
            let ids: Vec<SessionId> = host.sessions().map(|(id, _)| id).collect();
            for id in ids {
                self.sessions.detach(id.0);
            }
            host.take_all()
        };
        for end in stop_all(all).await {
            match end {
                Some(end) => eprintln!("[hydra] session ended: {:?}", end.stopped_because),
                None => eprintln!("[hydra] a session did not end cleanly"),
            }
        }
        self.lichs.shutdown().await;
        // What the recorders handed the ledger as their sessions ended.
        crate::ledger::flush().await;
    }
}

/// How `login`'s character is shown as it starts: as `team`'s mode says
/// when it starts with one; else as its own settings in `dir` say, when
/// they choose; else in the terminal on `sessions` that asked for it, if
/// one did; else as Hydra's hub is set: the windows, or a terminal.
fn shown_as(
    sessions: &Sessions,
    dir: &std::path::Path,
    login: &Login,
    team: Option<&Joined>,
) -> TeamMode {
    if let Some(team) = team {
        return team.mode;
    }
    let name = format!("{}:{}", login.game_code, login.character);
    if let Some(own) = crate::pages::shown_in_own(dir, &name) {
        return own;
    }
    let in_terminal = sessions.awaited_in_terminal(&login.game_code, &login.character)
        || sessions.own().hub_in_terminal();
    if in_terminal {
        TeamMode::Tui
    } else {
        TeamMode::Gui
    }
}

/// How `login`'s character is shown as it starts or is shown again, as
/// [`shown_as`] says, and whether in the terminal that asked for it:
/// shown in a terminal, asked for by one, and neither its own *Shown in*
/// nor Hydra's own settings want it in a terminal of its own. Shown
/// anywhere else, the terminal that asked is let go of it, and stays where
/// it is.
fn placed(
    sessions: &Sessions,
    dir: &std::path::Path,
    login: &Login,
    team: Option<&Joined>,
) -> (TeamMode, bool) {
    let shown = shown_as(sessions, dir, login, team);
    let (game, character) = (&login.game_code, &login.character);
    let asked = sessions.awaited_in_terminal(game, character);
    let here = asked
        && team.is_none()
        && shown == TeamMode::Tui
        && !crate::pages::own_terminal(dir, &format!("{game}:{character}"))
        && !sessions.own().own_terminals();
    if asked && !here {
        sessions.found_in_terminal(game, character);
    }
    (shown, here)
}

/// Seat `seat`, a character starting, on `sessions`, shown as `shown` says:
/// its play window kept for the windows only when shown in one; for the
/// web page, the page served on the port `port` gives; in a terminal, one
/// opened on it, unless a terminal asked for it (`asked_here`) and shows it
/// itself.
fn seat_as(
    sessions: &Sessions,
    seat: Arc<Seat>,
    (shown, asked_here): (TeamMode, bool),
    port: impl FnOnce() -> u16,
) {
    // Before it is seated, so its play window opens as it is, or not at all.
    if shown != TeamMode::Gui {
        seat.keep_window(false);
    }
    let id = seat.id;
    sessions.attach(seat);
    match shown {
        TeamMode::Web => sessions.serve_web(port()),
        TeamMode::Tui if !asked_here => sessions.open_windows(Open::Terminal(id)),
        TeamMode::Tui | TeamMode::Gui | TeamMode::Headless => {}
    }
}

/// Resolves `true` once `handle`'s session is `Ready`; `false` if it ended
/// first.
pub(crate) async fn until_ready(handle: &SessionHandle) -> bool {
    let mut events = handle.subscribe();
    if handle
        .snapshot()
        .await
        .is_some_and(|snapshot| snapshot.lifecycle == State::Ready)
    {
        return true;
    }
    loop {
        match events.recv().await {
            Ok(Event::StateChanged(State::Ready)) => return true,
            Ok(Event::StateChanged(State::Closed)) | Err(RecvError::Closed) => return false,
            Ok(_) | Err(RecvError::Lagged(_)) => {}
        }
    }
}

/// Take the character `name` means off the roster.
fn forget(dir: &std::path::Path, name: &str) -> String {
    match roster::forget(dir, name) {
        Ok(Some(entry)) => format!("{} is off the roster.", entry.character),
        Ok(None) => format!("{name} is not on the roster."),
        Err(e) => format!("The roster could not be changed: {e}"),
    }
}

/// Forget the password the OS keyring keeps for `account`.
fn forget_password(account: &str) -> String {
    match account::forget(account) {
        // The keyring's is gone; the account's variable is the player's own,
        // and still answers.
        Ok(()) if account::saved(account) => format!(
            "The OS keyring keeps no password for {account}; {} still holds one.",
            account::env_name(account)
        ),
        Ok(()) => format!("The password kept for {account} is forgotten."),
        Err(e) => format!("The OS keyring would not forget it: {e}"),
    }
}

/// Star the character `name` means, or unstar it.
fn favourite(dir: &std::path::Path, name: &str, star: bool) -> String {
    match roster::favourite(dir, name, star) {
        Ok(Some(entry)) if star => format!("{} is a favourite.", entry.character),
        Ok(Some(entry)) => format!("{} is no longer a favourite.", entry.character),
        Ok(None) => format!("{name} is not on the roster."),
        Err(e) => format!("The roster could not be changed: {e}"),
    }
}

/// Call the character `name` means `nickname` where it is tagged; empty,
/// by its name.
fn nickname_set(dir: &std::path::Path, name: &str, nickname: &str) -> String {
    let nickname = nickname.trim();
    match roster::nickname(
        dir,
        name,
        (!nickname.is_empty()).then(|| nickname.to_owned()),
    ) {
        Ok(Some(entry)) if nickname.is_empty() => format!("{} goes by its name.", entry.character),
        Ok(Some(entry)) => format!("{} goes by {nickname}.", entry.character),
        Ok(None) => format!("{name} is not on the roster."),
        Err(e) => format!("The roster could not be changed: {e}"),
    }
}

/// Put `saved` on the roster without playing it: a character an account's
/// listing named, so its account and game are the service's.
fn remember(dir: &std::path::Path, saved: &Saved) -> String {
    let entry = roster::Entry {
        character: saved.character.trim().to_owned(),
        account: saved.account.trim().to_owned(),
        game_code: saved.game.trim().to_owned(),
        favourite: saved.favourite,
        nickname: None,
    };
    let character = entry.character.clone();
    match roster::record(dir, entry) {
        Ok(()) => format!("{character} is on the roster."),
        Err(e) => format!("The roster could not be changed: {e}"),
    }
}

/// What is typed on the character `name` on the game `game_code` expands
/// through its aliases (`hydra_session::alias`), and a spell typed is cast
/// by its caster (`hydra_cast`), each from the data folder.
pub fn give_typing(
    handle: &hydra_session::SessionHandle,
    game_code: &str,
    name: &str,
    account: &str,
) {
    let dir = crate::account::data_dir();
    // Each recorder as the character's General page has it: one switched
    // off is not started.
    let recording = crate::pages::recording(&dir, &format!("{game_code}:{name}"));
    let records = |recorder| recording.records(recorder);
    let enhancives = crate::pages::enhancive_settings(&dir, &format!("{game_code}:{name}"));
    crate::sync::start(handle, dir.clone());
    crate::alias_clash::start(handle, dir.clone());
    if let Some(aliases) =
        hydra_session::alias::Aliases::for_character(dir.clone(), game_code, name)
    {
        let _ = handle.set_aliases(aliases);
    }
    if let Some(instance) = hydra_net::instance(game_code) {
        let caster = hydra_cast::start(handle, dir, (instance.to_owned(), name.to_owned()));
        let taker = crate::deposit_rule::start(handle, caster);
        let _ = handle.set_taker(crate::quit_rule::start(handle, taker));
        if let Some((ledger, writer)) = crate::ledger::open() {
            if records(Recorder::Experience) {
                hydra_exp::start(
                    handle,
                    ledger,
                    writer.clone(),
                    &hydra_ledger::Who::new(instance, name),
                );
            }
            if records(Recorder::Rewards) {
                hydra_rewards::start(
                    handle,
                    writer.clone(),
                    &hydra_ledger::Who::new(instance, name),
                );
            }
            if records(Recorder::Silver) {
                hydra_silver::start(
                    handle,
                    writer.clone(),
                    &hydra_ledger::Who::new(instance, name),
                );
            }
            if records(Recorder::Enhancives) {
                hydra_enhancives::start(
                    handle,
                    ledger,
                    writer,
                    &hydra_ledger::Who::new(instance, name),
                    enhancives,
                );
            }
            let town_of: hydra_loot::TownOf = std::sync::Arc::new(|room: &str| {
                let number = room.trim().parse::<i64>().ok()?;
                let loaded = hydra_travel::shared_map().as_ref().ok()?;
                loaded
                    .map
                    .ids_for_uid(hydra_travel::Uid(number))
                    .iter()
                    .filter_map(|id| loaded.map.room(*id))
                    .find_map(|room| room.location.clone())
            });
            if records(Recorder::Loot) {
                hydra_loot::start(
                    handle,
                    ledger,
                    hydra_ledger::Who::new(instance, name),
                    Some(account.to_owned()).filter(|account| !account.is_empty()),
                    Some(town_of),
                );
            }
        }
        if records(Recorder::Combat) {
            crate::cstats_command::start_recording(handle, hydra_ledger::Who::new(instance, name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-table-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A character to start again is told the next process as one argument
    /// and read back as it was, its team's name whole, spaces and `=` in
    /// it included.
    #[test]
    fn a_character_to_start_again_is_read_back_as_told() {
        for resume in [
            Resume {
                character: "GS3:Nisugi".to_owned(),
                team: None,
            },
            Resume {
                character: "GS3:Nisugi".to_owned(),
                team: Some("Hunt at night = fun".to_owned()),
            },
        ] {
            assert_eq!(Resume::read(&resume.arg()), resume);
        }
    }

    fn saved(favourite: bool) -> Saved {
        Saved {
            character: " Newt ".to_owned(),
            account: "newacct".to_owned(),
            game: "GSF".to_owned(),
            favourite,
        }
    }

    /// A character is shown as its own choice says unless its team's says
    /// otherwise; and seated, the choice is made: no play window kept but
    /// for one shown in it, the page served for one shown on the web, and a
    /// terminal opened on one shown in a terminal.
    #[test]
    fn a_character_is_shown_as_its_team_or_its_own_choice_says() {
        let dir = scratch("shown");
        let login = Login {
            character: "Ashryn".to_owned(),
            account: "ashacct".to_owned(),
            game_code: "GS3".to_owned(),
        };
        let sessions = Sessions::default();
        assert_eq!(shown_as(&sessions, &dir, &login, None), TeamMode::Gui);
        sessions.await_in_terminal("GS3:Ashryn");
        assert_eq!(
            shown_as(&sessions, &dir, &login, None),
            TeamMode::Tui,
            "in the terminal that asked"
        );
        sessions.found_in_terminal("GS3", "Ashryn");
        let done = crate::pages::apply(
            &dir,
            &hydra_ui::settings::Change {
                character: "GS3:Ashryn".to_owned(),
                page: crate::pages::GENERAL.to_owned(),
                key: "shown_in".to_owned(),
                to: Some("tui".to_owned()),
            },
        );
        assert_eq!(
            shown_as(&sessions, &dir, &login, None),
            TeamMode::Tui,
            "{}",
            done.said
        );
        let team = Joined {
            name: "Hunt".to_owned(),
            mode: TeamMode::Web,
        };
        assert_eq!(
            shown_as(&sessions, &dir, &login, Some(&team)),
            TeamMode::Web
        );

        let sessions = Sessions::default();
        let opened = Arc::new(Mutex::new(Vec::new()));
        let opens = Arc::clone(&opened);
        sessions.opener(Arc::new(move |open| opens.lock().unwrap().push(open)));
        let wanted = sessions.web_wanted();
        for (id, shown) in [
            (1, TeamMode::Gui),
            (2, TeamMode::Headless),
            (3, TeamMode::Web),
            (4, TeamMode::Tui),
        ] {
            let (seat, _typed) = Seat::idle(id, "Ashryn");
            seat_as(&sessions, Arc::clone(&seat), (shown, false), || 8_040);
            assert_eq!(seat.window_kept(), shown == TeamMode::Gui, "{shown:?}");
            assert_eq!(
                *wanted.borrow(),
                (id >= 3).then_some(8_040),
                "served from the web's on: {shown:?}"
            );
        }
        assert_eq!(sessions.seats().len(), 4, "every one seated");
        assert_eq!(*opened.lock().unwrap(), [Open::Terminal(4)]);
        // Asked for by a terminal, it is shown there: no other opened.
        let (seat, _typed) = Seat::idle(5, "Nisugi");
        seat_as(&sessions, seat, (TeamMode::Tui, true), || 8_040);
        assert_eq!(*opened.lock().unwrap(), [Open::Terminal(4)], "none more");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A character asked for by a terminal opens in that terminal; with
    /// Hydra's own setting, or its own *Shown in*, it opens in a terminal of
    /// its own, and the terminal that asked is let go of it.
    #[test]
    fn a_terminals_character_opens_there_or_in_its_own() {
        let dir = scratch("placed");
        let sessions = Sessions::default();
        sessions.load_own(&dir);
        let login = Login {
            character: "Ashryn".to_owned(),
            account: "ashacct".to_owned(),
            game_code: "GS3".to_owned(),
        };
        assert_eq!(
            placed(&sessions, &dir, &login, None),
            (TeamMode::Gui, false)
        );
        sessions.await_in_terminal("GS3:Ashryn");
        assert_eq!(
            placed(&sessions, &dir, &login, None),
            (TeamMode::Tui, true),
            "in the terminal that asked"
        );
        assert!(
            sessions.awaited_in_terminal("GS3", "Ashryn"),
            "still awaited"
        );
        let set = sessions.own().change("own_terminals", Some("on"));
        assert!(set.is_ok(), "{set:?}");
        assert_eq!(
            placed(&sessions, &dir, &login, None),
            (TeamMode::Tui, false)
        );
        assert!(!sessions.awaited_in_terminal("GS3", "Ashryn"), "let go");
        let _ = sessions.own().change("own_terminals", Some("off"));
        crate::pages::apply(
            &dir,
            &hydra_ui::settings::Change {
                character: "GS3:Ashryn".to_owned(),
                page: crate::pages::GENERAL.to_owned(),
                key: "shown_in".to_owned(),
                to: Some("own_tui".to_owned()),
            },
        );
        sessions.await_in_terminal("GS3:Ashryn");
        assert_eq!(
            placed(&sessions, &dir, &login, None),
            (TeamMode::Tui, false),
            "its own terminal, whoever starts it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A listed character added is on the roster with its account and game,
    /// starred when added by its star; a later login keeps the star; and
    /// each answer names the character, not the roster's key.
    #[test]
    fn a_listed_character_is_remembered_starred_and_forgotten() {
        let dir = scratch("remember");
        assert_eq!(remember(&dir, &saved(true)), "Newt is on the roster.");
        let entry = roster::find(&dir, "GSF:Newt").ok().flatten();
        assert_eq!(
            entry.as_ref().map(|e| (e.account.as_str(), e.favourite)),
            Some(("newacct", true))
        );
        assert_eq!(remember(&dir, &saved(false)), "Newt is on the roster.");
        assert_eq!(
            roster::find(&dir, "GSF:Newt")
                .ok()
                .flatten()
                .map(|e| e.favourite),
            Some(true),
            "adding again does not unstar it"
        );
        assert_eq!(
            favourite(&dir, "GSF:Newt", false),
            "Newt is no longer a favourite."
        );
        assert_eq!(favourite(&dir, "GSF:Newt", true), "Newt is a favourite.");
        assert_eq!(forget(&dir, "GSF:Newt"), "Newt is off the roster.");
        assert_eq!(forget(&dir, "GSF:Newt"), "GSF:Newt is not on the roster.");
        assert_eq!(
            favourite(&dir, "GSF:Newt", true),
            "GSF:Newt is not on the roster."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
