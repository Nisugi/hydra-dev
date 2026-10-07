//! `hydra play`: one character in the terminal, on a supervised session.
//!
//! The session holds the connection, the parser and the game state, and
//! reconnects when the connection drops. This shows its events as readable
//! text, sends each typed line as a command, and answers `;status` from the
//! game state without sending it. Ctrl-C quits; a second Ctrl-C drops the
//! connection.

use hydra_session::PlayerLog;
use hydra_session::player_log::feed::LogSettings;
use hydra_session::player_log::{Capture, archive, retention, writer};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_net::{PIN_FILENAME, Redactions, SessionSink};
use hydra_protocol::Frame;
use hydra_session::{Event, State, SupervisedSession};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::broadcast::error::RecvError;

use crate::account::{self, Login};
use crate::connect::Target;
use crate::connector::LiveConnector;
use crate::render::Renderer;

/// How long a quit waits for the game to close the connection.
const QUIT_DEADLINE: Duration = Duration::from_secs(10);

/// Log in and play until the session ends.
///
/// # Errors
///
/// What [`supervised`] says.
pub async fn run(target: Target) -> Result<(), String> {
    let (login, session) = supervised(target)?;
    let handle = session.handle();
    let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
    let lichs = crate::lich_command::Lichs::default();
    crate::commands::install(&handle, &login, alone, &lichs);
    crate::table::give_aliases(&handle, &login.game_code, &login.character);
    lichs.at_start(&handle, &format!("{}:{}", login.game_code, login.character));
    let cancel = session.cancel_token();
    let mut events = handle.subscribe();
    let mut running = tokio::spawn(session.run());

    // Typed lines go to the session in order, one round trip at a time.
    let (typed, mut lines) = tokio::sync::mpsc::unbounded_channel::<String>();
    let sender = tokio::spawn({
        let handle = handle.clone();
        async move {
            while let Some(line) = lines.recv().await {
                let _ = handle.send_typed(&line).await;
            }
        }
    });

    let mut stdout = tokio::io::stdout();
    let mut stdin = tokio::io::BufReader::new(tokio::io::stdin()).lines();
    let mut renderer = Renderer::default();
    let mut last_prompt = Instant::now();
    let mut typing = true;
    let mut quitting = false;
    let end = loop {
        tokio::select! {
            end = &mut running => break end,
            event = events.recv() => match event {
                Ok(Event::Frame(frame)) => {
                    if matches!(*frame, Frame::Prompt { .. }) {
                        last_prompt = Instant::now();
                    }
                    let text = renderer.frame(&frame);
                    let _ = stdout.write_all(text.as_bytes()).await;
                    let _ = stdout.flush().await;
                }
                Ok(Event::StateChanged(State::Reconnecting)) => {
                    eprintln!("\n[hydra] the connection dropped; reconnecting");
                }
                Ok(Event::ConnectFailed { attempt, delay, detail }) => {
                    eprintln!(
                        "[hydra] {detail}; try {} in {:.1}s",
                        attempt + 1,
                        delay.as_secs_f64()
                    );
                }
                Ok(Event::Notice(notice)) => {
                    let text = format!("
{}
", notice.lines().join("
"));
                    let _ = stdout.write_all(text.as_bytes()).await;
                    let _ = stdout.flush().await;
                }
                Err(RecvError::Lagged(missed)) => {
                    eprintln!("\n[hydra] the terminal fell behind; {missed} events not shown");
                }
                Ok(_) | Err(RecvError::Closed) => {}
            },
            line = stdin.next_line(), if typing => match line {
                Ok(Some(line)) if line.trim() == ";status" => {
                    let elapsed = u32::try_from(last_prompt.elapsed().as_secs()).unwrap_or(u32::MAX);
                    let status = match handle.snapshot().await {
                        Some(snapshot) => crate::status::line(&snapshot.state, elapsed),
                        None => "[status] the session has ended".to_owned(),
                    };
                    let _ = stdout.write_all(format!("\n{status}\n").as_bytes()).await;
                    let _ = stdout.flush().await;
                }
                Ok(Some(line)) => {
                    let _ = typed.send(line.trim_end().to_owned());
                }
                // The terminal closed its input; keep showing the game.
                Ok(None) | Err(_) => typing = false,
            },
            _ = tokio::signal::ctrl_c() => {
                if quitting {
                    eprintln!("\n[hydra] dropping the connection");
                    cancel.cancel();
                } else {
                    quitting = true;
                    eprintln!("\n[hydra] sending quit (Ctrl-C again to drop the connection)");
                    let handle = handle.clone();
                    tokio::spawn(async move { handle.quit(QUIT_DEADLINE).await });
                }
            }
        }
    };
    sender.abort();
    // Its Lich asked to stop and waited for, not killed as the process ends.
    lichs.shutdown().await;
    match end {
        Ok(end) => eprintln!("\n[hydra] session ended: {:?}", end.stopped_because),
        Err(e) => eprintln!("\n[hydra] the session task failed: {e}"),
    }
    Ok(())
}

/// The character's login and a supervised session for it, not yet running:
/// its password read, its session log open, the crit tables loaded.
///
/// # Errors
///
/// A message naming what failed before the session could start: the
/// arguments, the password, the data folder or the session log.
pub fn supervised(target: Target) -> Result<(Login, SupervisedSession<LiveConnector>), String> {
    let login = target.resolve()?;
    let password = account::password(&login.account).map_err(|e| e.to_string())?;
    let session = supervised_with(&login, password, crit_tables())?;
    Ok((login, session))
}

/// A supervised session for `login` with `password`, not yet running: its
/// session log open while sessions are recorded (`hydra_gui::
/// records_sessions`: on in a development build, the hub's Record switch,
/// or `HYDRA_RECORD`), and `crit` for the combat-line parser.
///
/// # Errors
///
/// The data folder or the session log could not be made.
pub fn supervised_with(
    login: &Login,
    password: String,
    crit: Option<Arc<hydra_model::crit::CritTables>>,
) -> Result<SupervisedSession<LiveConnector>, String> {
    let data = account::data_dir();
    std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;

    let mut session = SupervisedSession::new(LiveConnector::new(
        login.clone(),
        password,
        data.join(PIN_FILENAME),
    ))
    // The character's facts and the learned menu dictionary, kept across
    // restarts.
    .with_store(data.clone());
    if hydra_gui::records_sessions(&data) {
        let mut redactions = Redactions::new();
        redactions.account_of(&login.account, &login.character);
        let dir = hydra_net::log_dir().join(hydra_net::date_dir());
        let sink = SessionSink::create(
            &dir,
            &format!("{}_{}", login.game_code, login.character),
            &hydra_net::file_stamp(),
            redactions,
        )
        .map_err(|e| format!("cannot open the session log in {}: {e}", dir.display()))?;
        eprintln!(
            "[hydra] recording {} on {} in {}",
            login.character,
            login.game_code,
            dir.display()
        );
        session = session.with_sink(sink);
    }
    if let Some(crit) = crit {
        session = session.with_crit_tables(crit);
    }
    if hydra_gui::keeps_player_log(&data) {
        let roster_name = format!("{}:{}", login.game_code, login.character);
        let settings = crate::pages::log_settings(&data, &roster_name);
        session = session.with_player_log(
            player_log(
                &format!("{}:{}", login.game_code, login.character),
                &settings,
            ),
            Capture::default().with(&settings),
        );
    }
    Ok(session)
}

/// `character`'s (`GAME:Name`) player log, its writer running on this
/// runtime, under the log folder's `player`; its closed days archived and
/// its oldest removed first, as its `settings` say, off the runtime's
/// workers. Must be called on the runtime.
fn player_log(character: &str, settings: &LogSettings) -> PlayerLog {
    let root = hydra_net::log_dir();
    // Before the writer opens anything: a log kept before games were told
    // apart goes to its game's folder first.
    let adopted = writer::adopt_unscoped(&root, character);
    let (log, sink) = PlayerLog::new();
    // Said in the player's own log as well as here.
    let said = match adopted {
        Ok(writer::Adopted::LeftForPrime(old)) => Some(format!(
            "Logs kept under this name before games were told apart are in {}, \
             and are taken to be Prime's.",
            old.display()
        )),
        Err(e) => Some(format!(
            "The player log kept under this name alone could not be moved to its \
             game's folder: {e}. It is tried again next time."
        )),
        Ok(_) => None,
    };
    if let Some(said) = said {
        eprintln!("[hydra] {character}: {said}");
        log.notice(&said);
    }
    tokio::spawn(writer::PlayerWriter::new(&root, character).run(sink));
    let character = character.to_owned();
    let (choice, keep_days) = (
        settings.archive.unwrap_or_default(),
        settings.keep_days.unwrap_or(0),
    );
    let told = log.clone();
    tokio::task::spawn_blocking(move || {
        // Said in the player's own log, where its window shows it, as well
        // as here: one bad file must not go unnoticed for good.
        let say = |text: String| {
            eprintln!("[hydra] {character}: {text}");
            told.notice(&text);
        };
        if keep_days > 0 {
            match retention::prune(&root, &character, keep_days, &hydra_net::date_dir()) {
                Ok(pruned) => {
                    for why in pruned.skipped {
                        say(format!("An old player log was not removed: {why}"));
                    }
                }
                Err(e) => say(format!("The oldest player logs were not removed: {e}")),
            }
        }
        let now = hydra_net::eastern::now();
        match archive::sweep(&root, &character, choice, now) {
            Ok(swept) => {
                for why in swept.failed {
                    say(format!("Part of the player log was not archived: {why}"));
                }
            }
            Err(e) => say(format!("The player log was not archived: {e}")),
        }
    });
    log
}

/// The crit tables, for the combat-line parser: ~2,400 patterns, built once
/// and shared; `None`, said, when they cannot be.
pub fn crit_tables() -> Option<Arc<hydra_model::crit::CritTables>> {
    match hydra_model::crit::CritTables::load() {
        Ok(tables) => Some(Arc::new(tables)),
        Err(e) => {
            eprintln!("[hydra] crit tables DISABLED -- {e}");
            None
        }
    }
}
