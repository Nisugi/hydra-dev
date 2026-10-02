//! Log one character in and play it from the terminal.
//!
//! `hydra login` shows the raw game stream (step 1: proves the login and the
//! connection). `hydra play` parses it and shows readable text (step 3: the dumb
//! client). Both send each line typed at the terminal as a command, and record
//! everything to `logs/<date>/<char>-<stamp>.bytes`. Ctrl-C sends `quit` and waits
//! for the game to close the connection; a second Ctrl-C drops it.

use hydra_net::{
    ByteSource, Credentials, DEFAULT_GAME_CODE, LaunchPayload, LiveSource, PIN_FILENAME, Prefer,
    Redactions, SessionSink, authenticate_via, connect_game,
};
use hydra_protocol::Parser;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

use crate::account::{self, Login};
use crate::render::Renderer;

/// How the game stream is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The bytes as received, tags and all.
    Raw,
    /// Parsed, as readable text.
    Text,
}

/// Who to log in, from the command line.
pub struct Target {
    character: String,
    account: Option<String>,
    game: Option<String>,
}

impl Target {
    /// Parse `<character> [--account <account>] [--game <code>]`.
    ///
    /// # Errors
    ///
    /// A usage message when the arguments don't fit.
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        let mut character = None;
        let mut account = None;
        let mut game = None;
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--account" => account = it.next().cloned(),
                "--game" => game = it.next().cloned(),
                other if character.is_none() && !other.starts_with("--") => {
                    character = Some(other.to_string());
                }
                other => return Err(format!("unexpected argument: {other}")),
            }
        }
        let character = character.ok_or("which character? hydra login <character>")?;
        Ok(Self {
            character,
            account,
            game,
        })
    }

    /// Fill in what the command line left out from the roster.
    fn resolve(self) -> Result<Login, String> {
        let roster = account::from_roster(&self.character);
        let account = self
            .account
            .or_else(|| roster.as_ref().map(|l| l.account.clone()))
            .ok_or_else(|| {
                format!(
                    "no account for {}: pass --account, or add it to {}",
                    self.character,
                    account::data_dir().join("roster.json").display()
                )
            })?;
        let game_code = self
            .game
            .or_else(|| roster.as_ref().map(|l| l.game_code.clone()))
            .unwrap_or_else(|| DEFAULT_GAME_CODE.to_string());
        Ok(Login {
            character: self.character,
            account,
            game_code,
        })
    }
}

/// Log in, connect, and stream until the game closes the connection.
///
/// # Errors
///
/// A message naming what failed: credentials, the login, the connection or the log.
pub async fn run(target: Target, view: View) -> Result<(), String> {
    let login = target.resolve()?;
    let (payload, mut sink) = authenticate_and_open_log(&login).await?;
    let mut game = connect_game(&payload).await.map_err(|e| e.to_string())?;
    eprintln!("[hydra] connected; type commands, Ctrl-C to quit");
    stream(&mut game, &mut sink, view).await
}

/// The eAccess login, and the session log with every secret registered for
/// redaction before a byte is written to it.
async fn authenticate_and_open_log(login: &Login) -> Result<(LaunchPayload, SessionSink), String> {
    let password = account::password(&login.account).map_err(|e| e.to_string())?;
    let creds = Credentials {
        account: &login.account,
        password: &password,
        character: &login.character,
        game_code: &login.game_code,
    };
    eprintln!(
        "[hydra] logging in {} on {}",
        login.character, login.game_code
    );
    let data = account::data_dir();
    std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
    // eAccess first; the play.net web login only when eAccess can't be reached.
    let (payload, provider) =
        authenticate_via(creds, Prefer::Eaccess, &data.join(PIN_FILENAME), |stage| {
            eprintln!("[login] {stage}");
        })
        .await
        .map_err(|e| e.to_string())?;
    eprintln!("[hydra] logged in via {provider:?}");

    let mut redactions = Redactions::new();
    redactions.account(&login.account);
    let dir = hydra_net::log_dir().join(hydra_net::date_dir());
    let mut sink =
        SessionSink::create(&dir, &login.character, &hydra_net::file_stamp(), redactions)
            .map_err(|e| format!("cannot open the session log in {}: {e}", dir.display()))?;
    sink.redact_key(&payload.key);
    Ok((payload, sink))
}

/// Show and record everything the game sends, and send what is typed, until
/// the game hangs up.
async fn stream(game: &mut LiveSource, sink: &mut SessionSink, view: View) -> Result<(), String> {
    let mut stdout = tokio::io::stdout();
    let mut stdin = tokio::io::BufReader::new(tokio::io::stdin()).lines();
    let mut parser = Parser::new();
    let mut renderer = Renderer::default();
    let mut buf = vec![0u8; 16 * 1024];
    let mut quitting = false;
    let mut typing = true;
    loop {
        tokio::select! {
            read = game.read(&mut buf) => {
                let n = read.map_err(|e| format!("connection lost: {e}"))?;
                if n == 0 {
                    eprintln!("\n[hydra] the game closed the connection");
                    break;
                }
                let bytes = &buf[..n];
                if let Err(e) = sink.wire(true, bytes) {
                    eprintln!("[hydra] session log write failed: {e}");
                }
                match view {
                    View::Raw => {
                        let _ = stdout.write_all(bytes).await;
                    }
                    View::Text => {
                        let text: String =
                            parser.push_bytes(bytes).iter().map(|f| renderer.frame(f)).collect();
                        let _ = stdout.write_all(text.as_bytes()).await;
                    }
                }
                let _ = stdout.flush().await;
            }
            line = stdin.next_line(), if typing => match line {
                Ok(Some(command)) => send(game, sink, command.trim_end()).await?,
                // The terminal closed its input; keep showing the game.
                Ok(None) | Err(_) => typing = false,
            },
            _ = tokio::signal::ctrl_c() => {
                if quitting {
                    eprintln!("\n[hydra] dropping the connection");
                    break;
                }
                quitting = true;
                eprintln!("\n[hydra] sending quit (Ctrl-C again to drop the connection)");
                send(game, sink, "quit").await?;
            }
        }
    }
    let _ = game.shutdown().await;
    Ok(())
}

/// Send one command line, as one write, and record it.
async fn send(game: &mut LiveSource, sink: &mut SessionSink, command: &str) -> Result<(), String> {
    let line = format!("{command}\n");
    if let Err(e) = sink.wire(false, line.as_bytes()) {
        eprintln!("[hydra] session log write failed: {e}");
    }
    game.write_all(line.as_bytes())
        .await
        .map_err(|e| format!("send failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::Target;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn parses_character_and_flags() {
        let t =
            Target::from_args(&args(&["Nisugi", "--account", "acct", "--game", "GS3"])).unwrap();
        assert_eq!(t.character, "Nisugi");
        assert_eq!(t.account.as_deref(), Some("acct"));
        assert_eq!(t.game.as_deref(), Some("GS3"));
    }

    #[test]
    fn refuses_a_missing_character_and_stray_arguments() {
        assert!(Target::from_args(&args(&[])).is_err());
        assert!(Target::from_args(&args(&["A", "B"])).is_err());
    }
}
