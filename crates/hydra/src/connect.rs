//! `hydra login`: log one character in and show the raw game stream.
//!
//! The login and the connection, shown bare: the bytes as received,
//! tags and all, each typed line sent as a command, everything recorded to
//! `logs/<date>/<char>-<stamp>.bytes`. Ctrl-C sends `quit` and waits for the
//! game to close the connection; a second Ctrl-C drops it. `hydra play`
//! (`play.rs`) is the readable client.

use hydra_net::{
    ByteSource, Credentials, DEFAULT_GAME_CODE, LaunchPayload, LiveSource, PIN_FILENAME, Prefer,
    Redactions, SessionSink, authenticate_via, connect_game,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

use crate::account::{self, Login};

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
        let (named_game, character) = game_and_name(&character);
        let game = match (game, named_game) {
            (Some(flag), Some(named)) if !flag.eq_ignore_ascii_case(&named) => {
                return Err(format!(
                    "{named}:{character} names game {named}, and --game says {flag}"
                ));
            }
            (game, named) => game.or(named),
        };
        Ok(Self {
            character,
            account,
            game,
        })
    }

    /// Parse `<character>... [--account <account>] [--game <code>]`: one
    /// target per character, the flags only with one; none for none.
    ///
    /// # Errors
    ///
    /// A usage message when the arguments don't fit.
    pub fn many(args: &[String]) -> Result<Vec<Self>, String> {
        let flagged = args.iter().any(|arg| arg.starts_with("--"));
        let names: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();
        if args.is_empty() {
            return Ok(Vec::new());
        }
        if flagged || names.len() < 2 {
            return Self::from_args(args).map(|target| vec![target]);
        }
        Ok(names
            .into_iter()
            .map(|character| {
                let (game, character) = game_and_name(character);
                Self {
                    character,
                    account: None,
                    game,
                }
            })
            .collect())
    }

    /// The name the roster is asked for: with its game when one was said,
    /// since one name may be a character on two games.
    fn roster_name(&self) -> String {
        match &self.game {
            Some(game) => format!("{game}:{}", self.character),
            None => self.character.clone(),
        }
    }

    /// Fill in what the command line left out from the roster.
    pub(crate) fn resolve(self) -> Result<Login, String> {
        self.resolve_with(account::from_roster)
    }

    /// [`Self::resolve`], asking `roster` -- only when the command line left
    /// something out: with the account and the game both given, a roster
    /// that cannot be read stops nothing.
    fn resolve_with(
        self,
        roster: impl FnOnce(&str) -> Result<Option<Login>, String>,
    ) -> Result<Login, String> {
        if let (Some(account), Some(game_code)) = (&self.account, &self.game) {
            return Ok(Login {
                account: account.clone(),
                game_code: game_code.clone(),
                character: self.character,
            });
        }
        let roster = roster(&self.roster_name())?;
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
pub async fn run(target: Target) -> Result<(), String> {
    let login = target.resolve()?;
    let (payload, mut sink) = authenticate_and_open_log(&login).await?;
    let mut game = connect_game(&payload).await.map_err(|e| e.to_string())?;
    eprintln!("[hydra] connected; type commands, Ctrl-C to quit");
    stream(&mut game, &mut sink).await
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
    redactions.account_of(&login.account, &login.character);
    let dir = hydra_net::log_dir().join(hydra_net::date_dir());
    let mut sink = SessionSink::create(
        &dir,
        &format!("{}_{}", login.game_code, login.character),
        &hydra_net::file_stamp(),
        redactions,
    )
    .map_err(|e| format!("cannot open the session log in {}: {e}", dir.display()))?;
    sink.redact_key(&payload.key);
    Ok((payload, sink))
}

/// Show and record everything the game sends, and send what is typed, until
/// the game hangs up.
async fn stream(game: &mut LiveSource, sink: &mut SessionSink) -> Result<(), String> {
    let mut stdout = tokio::io::stdout();
    let mut stdin = tokio::io::BufReader::new(tokio::io::stdin()).lines();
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
                let _ = stdout.write_all(bytes).await;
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

/// A character as typed, `GS3:Nisugi` or `Nisugi`: the game named before
/// it, if one was, and the name.
fn game_and_name(typed: &str) -> (Option<String>, String) {
    match typed.split_once(':') {
        Some((game, name)) if !game.is_empty() && !name.is_empty() => {
            (Some(game.to_owned()), name.to_owned())
        }
        _ => (None, typed.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::Target;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn several_characters_are_several_targets_and_flags_take_one() {
        let many = Target::many(&args(&["Nisugi", "Dicate", "Sugiin"])).unwrap();
        let names: Vec<&str> = many.iter().map(|t| t.character.as_str()).collect();
        assert_eq!(names, ["Nisugi", "Dicate", "Sugiin"]);
        assert!(many.iter().all(|t| t.account.is_none() && t.game.is_none()));
        let one = Target::many(&args(&["Nisugi", "--account", "acct"])).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].account.as_deref(), Some("acct"));
        assert!(Target::many(&args(&["Nisugi", "Dicate", "--game", "GS3"])).is_err());
    }

    #[test]
    fn parses_character_and_flags() {
        let t =
            Target::from_args(&args(&["Nisugi", "--account", "acct", "--game", "GS3"])).unwrap();
        assert_eq!(t.character, "Nisugi");
        assert_eq!(t.account.as_deref(), Some("acct"));
        assert_eq!(t.game.as_deref(), Some("GS3"));
    }

    /// With the account and the game given, the roster is not asked: one
    /// that cannot be read does not stop the login.
    #[test]
    fn a_full_command_line_needs_no_roster() {
        let full =
            Target::from_args(&args(&["Nisugi", "--account", "acct", "--game", "GS3"])).unwrap();
        let login = full
            .resolve_with(|_| Err("roster.json is not readable".to_owned()))
            .unwrap();
        assert_eq!(
            (login.account.as_str(), login.game_code.as_str()),
            ("acct", "GS3")
        );
        let partial = Target::from_args(&args(&["Nisugi", "--account", "acct"])).unwrap();
        assert!(
            partial
                .resolve_with(|_| Err("roster.json is not readable".to_owned()))
                .is_err(),
            "the game still to find: the roster's error is said"
        );
    }

    /// The roster is asked with the game when one was said, either way.
    #[test]
    fn the_roster_is_asked_with_the_game() {
        let named = Target::from_args(&args(&["GSF:Nisugi"])).unwrap();
        assert_eq!(named.roster_name(), "GSF:Nisugi");
        let flagged = Target::from_args(&args(&["Nisugi", "--game", "GSF"])).unwrap();
        assert_eq!(flagged.roster_name(), "GSF:Nisugi");
        let bare = Target::from_args(&args(&["Nisugi"])).unwrap();
        assert_eq!(bare.roster_name(), "Nisugi");
    }

    /// A character may be named as the roster names it, with its game:
    /// `GS3:Nisugi` is Nisugi on GS3, not a character called that.
    #[test]
    fn a_game_before_the_name_is_the_game() {
        let t = Target::from_args(&args(&["GS3:Nisugi"])).unwrap();
        assert_eq!(
            (t.character.as_str(), t.game.as_deref()),
            ("Nisugi", Some("GS3"))
        );
        let t = Target::from_args(&args(&["gs3:Nisugi", "--game", "GS3"])).unwrap();
        assert_eq!(t.game.as_deref(), Some("GS3"));
        assert!(Target::from_args(&args(&["GS3:Nisugi", "--game", "GSX"])).is_err());
        let many = Target::many(&args(&["GS3:Nisugi", "GSX:Sugiin"])).unwrap();
        assert_eq!(
            many.iter()
                .map(|t| (t.character.as_str(), t.game.as_deref()))
                .collect::<Vec<_>>(),
            [("Nisugi", Some("GS3")), ("Sugiin", Some("GSX"))]
        );
    }

    #[test]
    fn refuses_a_missing_character_and_stray_arguments() {
        assert!(Target::from_args(&args(&[])).is_err());
        assert!(Target::from_args(&args(&["A", "B"])).is_err());
    }
}
