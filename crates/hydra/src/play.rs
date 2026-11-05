//! `hydra play`: one character in the terminal, on a supervised session.
//!
//! The session holds the connection, the parser and the game state, and
//! reconnects when the connection drops. This shows its events as readable
//! text, sends each typed line as a command, and answers `;status` from the
//! game state without sending it. Ctrl-C quits; a second Ctrl-C drops the
//! connection.

use std::time::{Duration, Instant};

use hydra_protocol::Frame;
use hydra_session::stream_rules::StreamRules;
use hydra_session::{Event, State, SupervisedSession};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::broadcast::error::RecvError;

use crate::account::{self, Login};
use crate::connect::Target;
use crate::connector::LiveConnector;
use crate::render::Renderer;

/// How long a quit waits for the game to close the connection.
const QUIT_DEADLINE: Duration = Duration::from_secs(10);

/// How long Hydra waits, as it stops, for the recording still being
/// written: a stalled disk may hold it a while.
const FILES_SETTLE: Duration = Duration::from_secs(30);

/// The command line installed on `handle` for `login`'s character, its
/// typing given, and its Lich told once the session is ready: the Lichs,
/// to shut down with the session. Terminal play keeps no stream rules:
/// `.history export` sorts nothing again; and no windows: a wake with
/// nothing to wake.
fn commanded(
    handle: &hydra_session::SessionHandle,
    login: &crate::account::Login,
) -> crate::lich_command::Lichs {
    let alone = crate::relay::alone(handle, &login.game_code, &login.character);
    let lichs = crate::lich_command::Lichs::default();
    crate::commands::install(
        handle,
        login,
        alone,
        &lichs,
        StreamRules::default(),
        hydra_board::Wake::default(),
    );
    crate::table::give_typing(handle, &login.game_code, &login.character, &login.account);
    lichs.once_ready(handle, &format!("{}:{}", login.game_code, login.character));
    lichs
}

/// Log in and play until the session ends.
///
/// # Errors
///
/// What [`supervised`] says.
pub async fn run(target: Target) -> Result<(), String> {
    let (login, session) = supervised(target)?;
    let handle = session.handle();
    let lichs = commanded(&handle, &login);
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
    hydra_lookout::save_all();
    hydra_session::chunk_kinds::save_all();
    settle_files().await;
    Ok(())
}

/// The recording settles on a thread of its own: waited for, or the
/// process ends with its tail unwritten.
async fn settle_files() {
    let settled = tokio::task::spawn_blocking(|| hydra_net::behind::settle_all(FILES_SETTLE))
        .await
        .unwrap_or(false);
    if !settled {
        eprintln!("[hydra] the recording was still being written as Hydra stopped");
    }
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
    // The stream rules in the data folder, read once.
    let rules = hydra_session::stream_rules::StreamRules::default();
    if let Some(why) = hydra_board::stream_rules::load(&account::data_dir(), &rules) {
        eprintln!("{why}");
    }
    let session =
        crate::session::supervised_with(&login, password, crate::session::crit_tables(), &rules)?;
    Ok((login, session))
}
