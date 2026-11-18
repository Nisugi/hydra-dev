//! A character's session made for its login, not yet running: its data
//! folder's store, its session log while sessions are recorded, its player
//! log while one is kept, and the crit tables for its combat lines.

use crate::account::{self, Login};
use crate::connector::LiveConnector;
use hydra_net::{PIN_FILENAME, Redactions, SessionSink};
use hydra_session::PlayerLog;
use hydra_session::SupervisedSession;
use hydra_session::player_log::feed::LogSettings;
use hydra_session::player_log::{Capture, archive, retention, writer};
use std::sync::Arc;

/// A session log for `login`, opened now in today's folder of the logs,
/// its account's name kept out of it: at login, or when its Record switch
/// is turned on while it plays.
///
/// # Errors
///
/// The session log could not be made.
pub fn recording(login: &Login) -> Result<SessionSink, String> {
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
    Ok(sink)
}

/// A supervised session for `login` with `password`, not yet running: its
/// session log open while sessions are recorded (`hydra_board::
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
    rules: &hydra_session::stream_rules::StreamRules,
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
    // Each switch the character's own, from its Logs page.
    let roster_name = format!("{}:{}", login.game_code, login.character);
    let settings = crate::pages::log_settings(&data, &roster_name);
    if settings
        .record_sessions
        .unwrap_or_else(hydra_board::records_by_default)
    {
        session = session.with_sink(recording(login)?);
    }
    if let Some(crit) = crit {
        session = session.with_crit_tables(crit);
    }
    session = session.with_stream_rules(rules.clone());
    session = session.with_shots(shots(), &login.character);
    if settings.kept.unwrap_or(true) {
        session = session.with_player_log(
            player_log(
                &format!("{}:{}", login.game_code, login.character),
                &settings,
            ),
            // Every feed a player reads: what is shown is the log
            // window's choice alone.
            Capture::default(),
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
    // The log is written on a thread of its own, never on the threads the
    // characters play on: a stalled disk holds the log, not the game.
    // Counted until it ends, so Hydra waits for it before it exits.
    let writer = writer::PlayerWriter::new(&root, character);
    let live = hydra_net::behind::Live::new();
    let spawned = std::thread::Builder::new()
        .name("hydra-player-log".to_owned())
        .spawn(move || {
            let _live = live;
            match tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
            {
                Ok(runtime) => runtime.block_on(writer.run(sink)),
                Err(why) => eprintln!("[hydra] the player log has no thread to run on: {why}"),
            }
        });
    if let Err(why) = spawned {
        eprintln!("[hydra] {character}: the player log has no thread: {why}");
    }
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

/// The shots from hiding every character here shares.
fn shots() -> hydra_session::shots::Shots {
    static SHOTS: std::sync::OnceLock<hydra_session::shots::Shots> = std::sync::OnceLock::new();
    SHOTS.get_or_init(Default::default).clone()
}

/// The crit tables, for the combat-line parser: ~2,400 patterns, built once
/// and shared; `None`, said, when they cannot be.
#[must_use]
pub fn crit_tables() -> Option<Arc<hydra_model::crit::CritTables>> {
    match hydra_model::crit::CritTables::load() {
        Ok(tables) => Some(Arc::new(tables)),
        Err(e) => {
            eprintln!("[hydra] crit tables DISABLED -- {e}");
            None
        }
    }
}
