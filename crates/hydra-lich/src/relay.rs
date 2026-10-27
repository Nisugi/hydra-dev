//! The Lich relay: the player's own Lich, for one character, with Hydra
//! keeping the game's connection.
//!
//! [`run`] starts Lich in pipe mode, pointed at a port it holds:
//!
//! ```text
//! ruby lich.rbw --pipe --stormfront -g 127.0.0.1:<port>
//! ```
//!
//! Lich reads a key and a version line from its standard input, as a
//! frontend sends them, and writes both to that port before anything else.
//! The key is a new token, and only a connection that says it first is
//! taken: until Lich connects, anything on
//! this machine could reach the port, and what comes through it goes to the
//! game. It is not the game's key, which Hydra has already given. **Lich
//! never holds a credential**, nor does its environment ([`crate::child`]).
//!
//! From then on Lich takes the port as its game:
//!
//! - the game's bytes, as they came, go to it, after a login built from
//!   what the session knows as it connects ([`LichDoor::claim`]);
//! - what it writes back goes to the game ([`LichDoor::send`]). A line with
//!   Lich's `<c>` is one of its scripts'; one without is what
//!   the player typed, passed on after Lich's own hooks;
//! - what the player types that Hydra does not take goes to its standard
//!   input, as a frontend's typing does, and Hydra's own lines that start
//!   with Lich's `;` (`hydra_session::lich`);
//! - what it would show a frontend comes out of its standard output, always
//!   read, so Lich never waits to write it, and is shown
//!   ([`LichDoor::show`]). Lich is asked to mark the lines it forwards from
//!   the game (`--sentinel`), so a window can tell them from its own; a Lich
//!   release without that flag ignores it, as it ignores any flag it does
//!   not know.
//!
//! Closing its standard input stops it.
//!
//! **A Lich that stops reading is let go, never waited on** (as the
//! session's copy is): one whose script's hook never returns reads neither
//! its game nor its standard input. Each write to it is a task of its own
//! (`feed`), so a stop, its exit, and the [`WIRE_CHUNKS`] chunks it has
//! left unread are always seen, and end it.
//!
//! # Hydra is `stormfront`
//!
//! Pipe mode tells Lich its frontend is `unknown`, so a script's text would
//! come out unescaped and the many scripts that ask for `stormfront` would
//! take another branch. Hydra speaks Wrayth's protocol, which Lich calls
//! `stormfront`: Lich is started with `--stormfront`, and, for a Lich release
//! that drops that flag in pipe mode, `STORMFRONT` puts `unknown` back to
//! `stormfront` whenever Lich sets it.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hydra_session::lich::{
    Attached, LichDoor, LineFrom, Sending, TYPED_LINES, Typing, WIRE_CHUNKS, Wire,
};
use hydra_session::{Notice, NoticeKind};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// How long Lich has to connect once started. It takes about 3 to 5 s
/// without its windows; with them, and on a slower machine, it takes
/// longer. Lich allows itself 30 s to reach a game.
pub const CONNECT_DEADLINE: Duration = Duration::from_mins(1);

/// How long a connection to the port has to say the key before it is let
/// go. Lich says it as it connects.
const KEY_DEADLINE: Duration = Duration::from_secs(5);

/// How long what the player types for Lich has waited for Lich to know the
/// character before the player is told it still waits.
///
/// Lich learns whose game it is from the game's `<app char=...>` line, and
/// a script run before then -- a `;` typed as the character logs in --
/// reads the character's settings under no name at all: Lich then keeps an
/// empty set for the session, and saves it over the character's own. So
/// the typing waits until Lich has passed that line on to its frontend,
/// which it does only once it has read it, however long that is: handed
/// sooner, it would do the harm the wait is for. What waits when Lich ends
/// is listed as never given.
pub const NAMED_TOLD: Duration = Duration::from_secs(10);

/// What Lich passes on to its frontend once it knows the character: the
/// game's line naming it.
const NAMED: &[u8] = b"<app ";

/// How long a player's Lich has to exit once its standard input closes
/// before it is killed: as long as Lich gives its own shutdown -- its
/// scripts' last steps, its settings saved, its database closed -- before
/// it forces itself out. It usually takes a second or two.
pub const STOP_DEADLINE: Duration = Duration::from_mins(1);

/// How many of Lich's last lines of standard error are kept to say why it
/// ended.
const ERRORS_KEPT: usize = 20;

/// How long Lich's last words on standard error are waited for once it has
/// ended. They are read by a task of their own, which Lich's exit can
/// outrun; a process Lich started can hold the pipe open, hence a limit.
const ERRORS_DEADLINE: Duration = Duration::from_secs(1);

/// The version line a frontend sends after the key. Lich passes it on, and
/// the relay reads it and lets it go: the game has had Hydra's.
const VERSION: &str = "/FE:WRAYTH /VERSION:1.0.1.28 /P:WIN_UNKNOWN /XML";

/// Puts Lich's `$frontend` back to `stormfront` whenever pipe mode sets it
/// to `unknown`. A Lich that keeps `--stormfront` in pipe mode never sets
/// it, and this does nothing.
const STORMFRONT: &str =
    r#"trace_var(:$frontend) { |name| $frontend = "stormfront" if name == "unknown" }"#;

/// Runs `lich.rbw` as Ruby would run it, after [`STORMFRONT`]: `$0` names
/// it, as Lich finds its folders by it.
const LOAD: &str = "$0 = ARGV.shift; load $0";

/// The player's Lich, and how to start it.
#[derive(Clone, Debug)]
pub struct Launch {
    /// Ruby: [`crate::find_ruby`].
    pub ruby: PathBuf,
    /// The player's `lich.rbw`. Lich runs in its folder.
    pub lich: PathBuf,
    /// More of Lich's own flags, after Hydra's: a test's `--home`.
    pub args: Vec<OsString>,
    /// Lich's environment beyond Hydra's (less any password,
    /// [`crate::child`]): a test keeps Lich off the network.
    pub env: Vec<(OsString, OsString)>,
    /// How long it has to exit once its standard input closes before it is
    /// killed: [`STOP_DEADLINE`] for a player's Lich.
    pub stop_within: Duration,
}

/// How a relay ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Stopped as asked: its standard input closed, and it exited.
    Stopped,
    /// Lich exited on its own.
    Exited {
        /// How, in words.
        status: String,
        /// Its last lines of standard error.
        errors: Vec<String>,
    },
    /// Lich did not connect within [`CONNECT_DEADLINE`], and was stopped.
    NeverConnected {
        /// Its last lines of standard error.
        errors: Vec<String>,
    },
    /// Lich had [`WIRE_CHUNKS`] of the game's chunks unread, and was stopped.
    FellBehind,
    /// The character's session ended, and Lich was stopped.
    SessionGone,
    /// Another Lich already runs for this character.
    Busy,
    /// Lich could not be started: why.
    Failed(String),
}

impl Ended {
    /// What the player is told, if anything: a session that is gone has
    /// nobody to tell.
    #[must_use]
    pub fn notice(&self) -> Option<Notice> {
        let (kind, first, errors) = match self {
            Self::Stopped => (NoticeKind::Info, "Lich stopped.".to_owned(), &[][..]),
            Self::Exited { status, errors } => (
                NoticeKind::Warn,
                format!("Lich exited ({status})."),
                &errors[..],
            ),
            Self::NeverConnected { errors } => (
                NoticeKind::Error,
                format!(
                    "Lich did not connect within {} seconds, and was stopped.",
                    CONNECT_DEADLINE.as_secs()
                ),
                &errors[..],
            ),
            Self::FellBehind => (
                NoticeKind::Error,
                format!(
                    "Lich fell {WIRE_CHUNKS} chunks behind the game, and was stopped: \
                     a stream with a hole in it would mislead its scripts."
                ),
                &[][..],
            ),
            Self::SessionGone => return None,
            Self::Busy => (
                NoticeKind::Warn,
                "Lich already runs for this character.".to_owned(),
                &[][..],
            ),
            Self::Failed(why) => (
                NoticeKind::Error,
                format!("Lich could not start: {why}"),
                &[][..],
            ),
        };
        let mut lines = vec![first];
        lines.extend(errors.iter().cloned());
        Some(Notice::table(kind, lines))
    }
}

/// Run the player's Lich for the character `door` reaches, until `stop`, or
/// until Lich or the session ends; then tell the player how it ended, and
/// say so.
///
/// Lich is claimed from the moment this is called, not when the future is
/// first polled: what the player types for it from now on waits for it.
/// It is handed the game once it has connected, and only then do the
/// windows turn to its text: while Ruby and Lich start, which can take half
/// a minute, they show the game's own.
pub fn run(
    door: LichDoor,
    launch: Launch,
    stop: CancellationToken,
) -> impl Future<Output = Ended> + Send {
    let attached = door.claim();
    async move {
        let ended = match attached {
            Some(Attached { wire, mut typing }) => {
                if let Some(notice) = shared_symbol(door.symbol(), door.lich_symbol()) {
                    door.say(notice);
                }
                let mut unsent = Vec::new();
                let ended = relay(&door, &launch, wire, &mut typing, &stop, &mut unsent).await;
                // What was typed for it and never given -- left unread by a
                // Lich that hung, or never handed on -- said, not lost.
                unsent.extend(typing.waiting());
                if !unsent.is_empty() && ended != Ended::SessionGone {
                    let mut lines = vec!["Typed for Lich and never given to it:".to_owned()];
                    lines.extend(unsent.into_iter().map(|line| format!("  {line}")));
                    door.say(Notice::table(NoticeKind::Warn, lines));
                }
                ended
            }
            None if door.session_over() => {
                Ended::Failed("the character's session has ended".to_owned())
            }
            None => Ended::Busy,
        };
        if let Some(notice) = ended.notice() {
            door.say(notice);
        }
        ended
    }
}

/// What the player is told when Hydra's command symbol is Lich's: what they
/// type with it is Hydra's, so Lich's commands cannot be reached. The
/// settings menu refuses it; a file written by hand may still say it.
fn shared_symbol(symbol: char, lich: char) -> Option<Notice> {
    (symbol == lich).then(|| {
        Notice::line(
            NoticeKind::Warn,
            format!(
                "Hydra's commands start with {symbol}, as Lich's do, so a line typed with \
                 {symbol} is Hydra's and Lich's commands can't be reached. Give Hydra \
                 another command symbol, such as ., on the settings menu's General page."
            ),
        )
    })
}

async fn relay(
    door: &LichDoor,
    launch: &Launch,
    mut wire: Wire,
    typing: &mut Typing,
    stop: &CancellationToken,
    unsent: &mut Vec<String>,
) -> Ended {
    let key = match crate::new_token() {
        Ok(key) => key,
        Err(why) => return Ended::Failed(why),
    };
    let listener = match TcpListener::bind(("127.0.0.1", 0)).await {
        Ok(listener) => listener,
        Err(why) => return Ended::Failed(why.to_string()),
    };
    let port = match listener.local_addr() {
        Ok(address) => address.port(),
        Err(why) => return Ended::Failed(why.to_string()),
    };
    let mut child = match spawn(launch, port) {
        Ok(child) => child,
        Err(why) => return Ended::Failed(format!("{}: {why}", launch.ruby.display())),
    };
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Ended::Failed("its standard streams were not piped".to_owned());
    };
    let named = show(stdout, door.clone());
    let mut errors = keep_errors(stderr);
    if let Err(why) = stdin
        .write_all(format!("{key}\n{VERSION}\n").as_bytes())
        .await
    {
        finish((child, launch.stop_within), stdin).await;
        return Ended::Failed(why.to_string());
    }

    let taken = tokio::select! {
        taken = accept_keyed(&listener, &key) => taken,
        () = tokio::time::sleep(CONNECT_DEADLINE) => {
            finish((child, launch.stop_within), stdin).await;
            return Ended::NeverConnected { errors: errors.tail().await };
        }
        status = child.wait() => return exited(status, &mut errors).await,
        () = stop.cancelled() => {
            finish((child, launch.stop_within), stdin).await;
            return Ended::Stopped;
        }
    };
    let (reader, writer) = match taken {
        Ok(taken) => taken,
        Err(why) => {
            finish((child, launch.stop_within), stdin).await;
            return Ended::Failed(why.to_string());
        }
    };
    drop(listener);
    // Connected: handed its login and the game from the session's next turn.
    wire.begin();
    // Every write to Lich is its own task's, so nothing Lich leaves unread
    // holds up this loop: its stop, its exit and its falling behind are
    // always seen. Each ends with `quit`, however this returns.
    let quit = CancellationToken::new();
    let _quit = quit.clone().drop_guard();
    let (game, _) = feed(writer, WIRE_CHUNKS, quit.clone());
    let (typed_in, unwritten) = feed(stdin, TYPED_LINES, quit.clone());
    let mut lines = read_lines(reader);
    let (mut lines_open, mut typing_open) = (true, true);
    let mut waits = Waits::new(named);
    let ended = loop {
        waits.hand_held(&typed_in, door);
        tokio::select! {
            changed = waits.named.changed(), if !waits.knows => {
                waits.knows = changed.is_err() || *waits.named.borrow();
            }
            () = tokio::time::sleep_until(waits.by), if !waits.knows && !waits.told => waits.tell(door),
            chunk = wire.next() => {
                let Some(chunk) = chunk else {
                    let ended = if wire.fell_behind() { Ended::FellBehind } else { Ended::SessionGone };
                    break let_go((child, launch.stop_within), &quit, ended).await;
                };
                // Closed: a Lich that hung up is going, and its exit says why.
                if let Err(TrySendError::Full(_)) = game.try_send(chunk) {
                    break let_go((child, launch.stop_within), &quit, Ended::FellBehind).await;
                }
            }
            line = lines.recv(), if lines_open => match line {
                Some(line) => pass_on(door, &line).await,
                None => lines_open = false,
            },
            typed = typing.next(), if typing_open => match typed {
                Some(line) => waits.typed(&typed_in, door, line),
                None => typing_open = false,
            },
            status = child.wait() => break exited(status, &mut errors).await,
            () = stop.cancelled() => break let_go((child, launch.stop_within), &quit, Ended::Stopped).await,
        }
    };
    quit.cancel();
    let left = unwritten.await.unwrap_or_default();
    unsent.extend(never_given(std::mem::take(&mut waits.held), &left));
    ended
}

/// What was typed for Lich and never given to it, in the order it was
/// typed: what waited for Lich to know the character, then what waited to
/// be written to it.
fn never_given(held: Vec<String>, unwritten: &[Vec<u8>]) -> Vec<String> {
    held.into_iter()
        .chain(unwritten.iter().map(|line| {
            String::from_utf8_lossy(line)
                .trim_end_matches(['\r', '\n'])
                .to_owned()
        }))
        .collect()
}

/// What is typed for Lich waits until Lich knows the character: held, in
/// order, the player told as it begins to wait, and again past
/// [`NAMED_TOLD`].
struct Waits {
    named: watch::Receiver<bool>,
    knows: bool,
    by: tokio::time::Instant,
    /// The player has been told it still waits, past `by`.
    told: bool,
    held: Vec<String>,
}

impl Waits {
    fn new(named: watch::Receiver<bool>) -> Self {
        let knows = *named.borrow();
        Self {
            knows,
            named,
            by: tokio::time::Instant::now() + NAMED_TOLD,
            told: false,
            held: Vec::new(),
        }
    }

    /// Past [`NAMED_TOLD`] and Lich still not knowing the character: the
    /// player told what still waits, once.
    fn tell(&mut self, door: &LichDoor) {
        self.told = true;
        if self.held.is_empty() {
            return;
        }
        door.say(Notice::line(
            NoticeKind::Warn,
            format!(
                "Lich has not said it knows the character yet: {} line(s) wait, and go as soon as it does.",
                self.held.len()
            ),
        ));
    }

    /// `line` typed: handed now if Lich knows the character, else held.
    fn typed(&mut self, typed_in: &mpsc::Sender<Vec<u8>>, door: &LichDoor, line: String) {
        if self.knows {
            hand_typed(typed_in, door, &line);
            return;
        }
        if self.held.is_empty() {
            door.say(Notice::line(
                NoticeKind::Info,
                "Lich is still logging in; what you typed follows once it knows the character.",
            ));
        }
        self.held.push(line);
    }

    /// What was held, handed once Lich knows the character.
    fn hand_held(&mut self, typed_in: &mpsc::Sender<Vec<u8>>, door: &LichDoor) {
        if self.knows {
            for line in self.held.drain(..) {
                hand_typed(typed_in, door, &line);
            }
        }
    }
}

/// Hand `line`, typed for Lich, to its standard input through `typed_in`;
/// the player told when Lich has stopped reading what is typed for it.
fn hand_typed(typed_in: &mpsc::Sender<Vec<u8>>, door: &LichDoor, line: &str) {
    if let Err(TrySendError::Full(_)) = typed_in.try_send(
        format!(
            "{line}
"
        )
        .into_bytes(),
    ) {
        door.say(Notice::line(
            NoticeKind::Warn,
            format!(
                "Lich is not reading what is typed for it ({TYPED_LINES} lines wait): not handed: {line}"
            ),
        ));
    }
}

/// Writes each chunk sent to `out`, in order, from a task of its own, until
/// the sender goes or `quit`: a write Lich never reads ends with `quit`
/// rather than holding anything up. `waiting` chunks wait for it; past them
/// the sender's `try_send` is refused, and Lich has stopped reading.
///
/// The task ends with the chunks it never wrote whole: the one a write was
/// stopped in, if any, and those still waiting.
fn feed<W>(
    mut out: W,
    waiting: usize,
    quit: CancellationToken,
) -> (mpsc::Sender<Vec<u8>>, JoinHandle<Vec<Vec<u8>>>)
where
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (chunks, mut unwritten) = mpsc::channel::<Vec<u8>>(waiting);
    let task = tokio::spawn(hydra_mem::task(hydra_mem::Part::Lich, async move {
        let mut left = Vec::new();
        loop {
            let chunk = tokio::select! {
                chunk = unwritten.recv() => chunk,
                () = quit.cancelled() => None,
            };
            let Some(chunk) = chunk else { break };
            let written = tokio::select! {
                written = out.write_all(&chunk) => written.is_ok(),
                () = quit.cancelled() => false,
            };
            if !written {
                left.push(chunk);
                break;
            }
        }
        unwritten.close();
        while let Ok(chunk) = unwritten.try_recv() {
            left.push(chunk);
        }
        left
    }));
    (chunks, task)
}

/// Stop a Lich the relay had connected: its feeds end, which closes its
/// standard input, and it is killed if it has not exited within
/// [`STOP_DEADLINE`]. Says `ended`.
async fn let_go(
    (child, within): (Child, Duration),
    quit: &CancellationToken,
    ended: Ended,
) -> Ended {
    quit.cancel();
    reap(child, within).await;
    ended
}

fn spawn(launch: &Launch, port: u16) -> std::io::Result<Child> {
    // Whole: Lich runs in its own folder, where a path relative to here
    // would be looked for again from there.
    let lich = std::path::absolute(&launch.lich).unwrap_or_else(|_| launch.lich.clone());
    let mut command = crate::child::command(&launch.ruby);
    command
        .arg("-e")
        .arg(STORMFRONT)
        .arg("-e")
        .arg(LOAD)
        .arg(&lich)
        .args(["--pipe", "--stormfront", "--sentinel", "-g"])
        .arg(format!("127.0.0.1:{port}"))
        .args(&launch.args)
        .envs(launch.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(folder) = lich.parent().filter(|f| !f.as_os_str().is_empty()) {
        command.current_dir(folder);
    }
    command.spawn()
}

/// Takes the first connection to `listener` that says `key` on its first
/// line, and reads its second, the version line, and lets it go. Any other
/// is dropped.
async fn accept_keyed(
    listener: &TcpListener,
    key: &str,
) -> std::io::Result<(BufReader<OwnedReadHalf>, OwnedWriteHalf)> {
    loop {
        let (stream, _) = listener.accept().await?;
        // Each chunk of the game goes to Lich as it came, not held back for
        // the next (Nagle's algorithm, which waits on Lich's acknowledgement).
        stream.set_nodelay(true)?;
        let (read, write) = stream.into_split();
        let mut reader = BufReader::new(read);
        if let Ok(Ok(true)) = tokio::time::timeout(KEY_DEADLINE, said_key(&mut reader, key)).await {
            return Ok((reader, write));
        }
    }
}

async fn said_key(reader: &mut BufReader<OwnedReadHalf>, key: &str) -> std::io::Result<bool> {
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    if line.trim_end() != key {
        return Ok(false);
    }
    line.clear();
    reader.read_line(&mut line).await?;
    Ok(true)
}

/// Each line Lich writes to its game, without its line ending.
fn read_lines(mut reader: BufReader<OwnedReadHalf>) -> mpsc::Receiver<String> {
    let (lines, receiver) = mpsc::channel(64);
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Lich, async move {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf);
                    if lines
                        .send(line.trim_end_matches(['\r', '\n']).to_owned())
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }
    }));
    receiver
}

/// Send a line Lich wrote to its game, and tell the player when it did not
/// go.
async fn pass_on(door: &LichDoor, line: &str) {
    let (line, from) = line
        .strip_prefix("<c>")
        .map_or((line, LineFrom::Player), |line| (line, LineFrom::Lich));
    let why = match door.send(line, from).await {
        Sending::Sent | Sending::Ran => return,
        Sending::Unknown => "Hydra has no such command",
        Sending::Lost => "not connected to the game",
    };
    door.say(Notice::line(
        NoticeKind::Warn,
        format!("Lich's line was not sent ({why}): {line}"),
    ));
}

/// Shows what Lich writes to its standard output, as it writes it, until
/// it ends: read always, so Lich never waits to write it.
fn show(mut stdout: ChildStdout, door: LichDoor) -> watch::Receiver<bool> {
    let (named, knows) = watch::channel(false);
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Lich, async move {
        let mut buf = vec![0; 8 * 1024];
        let mut seen = Named::default();
        while let Ok(n @ 1..) = stdout.read(&mut buf).await {
            if !*named.borrow() && seen.read(&buf[..n]) {
                let _ = named.send(true);
            }
            door.show(&buf[..n]);
        }
    }));
    knows
}

/// Whether Lich's output has said [`NAMED`] yet, read chunk by chunk: the
/// end of each kept, so the words split across two reads are found.
#[derive(Debug, Default)]
struct Named {
    tail: Vec<u8>,
}

impl Named {
    /// `chunk`, the next of Lich's output: whether [`NAMED`] has come.
    fn read(&mut self, chunk: &[u8]) -> bool {
        self.tail.extend_from_slice(chunk);
        if self.tail.windows(NAMED.len()).any(|words| words == NAMED) {
            return true;
        }
        let keep = self.tail.len().saturating_sub(NAMED.len() - 1);
        self.tail.drain(..keep);
        false
    }
}

/// Lich's last lines of standard error, and the task reading them.
struct Errors {
    kept: Arc<Mutex<VecDeque<String>>>,
    /// Ends when Lich's standard error does; `None` once waited for.
    reading: Option<JoinHandle<()>>,
}

impl Errors {
    /// The lines kept, once Lich has ended: its last are waited for, no
    /// longer than [`ERRORS_DEADLINE`], so what it died saying is among them.
    async fn tail(&mut self) -> Vec<String> {
        if let Some(reading) = self.reading.take() {
            let _ = tokio::time::timeout(ERRORS_DEADLINE, reading).await;
        }
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }
}

/// Keeps Lich's last [`ERRORS_KEPT`] lines of standard error.
fn keep_errors(stderr: ChildStderr) -> Errors {
    let kept = Arc::new(Mutex::new(VecDeque::new()));
    let keeping = Arc::clone(&kept);
    let reading = tokio::spawn(hydra_mem::task(hydra_mem::Part::Lich, async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let mut kept = keeping.lock().unwrap_or_else(PoisonError::into_inner);
            if kept.len() == ERRORS_KEPT {
                kept.pop_front();
            }
            kept.push_back(line);
        }
    }));
    Errors {
        kept,
        reading: Some(reading),
    }
}

async fn exited(status: std::io::Result<ExitStatus>, errors: &mut Errors) -> Ended {
    let status = match status {
        Ok(status) => status.to_string(),
        Err(why) => why.to_string(),
    };
    Ended::Exited {
        status,
        errors: errors.tail().await,
    }
}

/// Stop Lich: close its standard input, and kill it if it has not exited
/// within [`STOP_DEADLINE`].
async fn finish((child, within): (Child, Duration), stdin: ChildStdin) {
    drop(stdin);
    reap(child, within).await;
}

/// How long a Lich killed is waited for after, and no longer. On Windows a
/// killed Ruby that had stopped reading was seen to take more than ten
/// seconds to be reported gone, and a stop that waits on it for ever is
/// the wedge [`feed`] exists to prevent.
const KILLED_DEADLINE: Duration = Duration::from_secs(20);

/// Wait `within` ([`STOP_DEADLINE`] for a player's Lich) for Lich to exit,
/// its standard input closed, and kill it if it has not; then wait
/// [`KILLED_DEADLINE`] for the kill to be reported, and no longer.
async fn reap(mut child: Child, within: Duration) {
    if tokio::time::timeout(within, child.wait()).await.is_err() {
        let _ = child.start_kill();
        let _ = tokio::time::timeout(KILLED_DEADLINE, child.wait()).await;
    }
}

#[cfg(test)]
mod tests {
    use super::{Named, accept_keyed, feed, never_given, shared_symbol};
    use tokio::io::AsyncWriteExt;
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::mpsc::error::TrySendError;
    use tokio_util::sync::CancellationToken;

    /// What is typed before Lich knows the character waits past the ten
    /// seconds, the player told so, and goes only once Lich knows it.
    #[tokio::test(start_paused = true)]
    async fn typed_lines_wait_until_lich_knows_however_long() {
        let (source, _game) = hydra_net::AnsweringSource::new(b"");
        let session = hydra_session::Session::new(source);
        let door = session.handle().lich_door();
        let (named, knows) = tokio::sync::watch::channel(false);
        let (typed_in, mut handed) = tokio::sync::mpsc::channel(8);
        let mut waits = super::Waits::new(knows);
        waits.typed(&typed_in, &door, ";eherbs".to_owned());
        tokio::time::advance(super::NAMED_TOLD).await;
        waits.tell(&door);
        waits.hand_held(&typed_in, &door);
        assert!(handed.try_recv().is_err(), "past ten seconds, still held");
        let _ = named.send(true);
        waits.knows = *waits.named.borrow();
        waits.hand_held(&typed_in, &door);
        assert_eq!(
            handed.try_recv().ok(),
            Some(
                b";eherbs
"
                .to_vec()
            )
        );
    }

    /// What waited for Lich to know the character is said as never given,
    /// before what waited to be written, as it was typed.
    #[test]
    fn lines_held_for_lich_are_said_as_never_given() {
        let said = never_given(
            vec![";eherbs".to_owned(), ";go2 bank".to_owned()],
            &[b";later\n".to_vec()],
        );
        assert_eq!(said, [";eherbs", ";go2 bank", ";later"]);
    }

    /// Lich's naming line is found whole, and split across two reads.
    #[test]
    fn the_naming_line_is_found_split_or_whole() {
        let mut whole = Named::default();
        assert!(!whole.read(b"<prompt time=\"1\">&gt;</prompt>\n"));
        assert!(whole.read(b"<app char=\"Nisugi\" game=\"Prime\"/>"));
        let mut split = Named::default();
        assert!(!split.read(b"Welcome.\n<a"));
        assert!(split.read(b"pp char=\"Nisugi\"/>"));
    }

    /// A reader that never reads: the feed's queue fills, so the relay sees
    /// it, and the write it is stuck in ends with `quit`.
    #[tokio::test]
    async fn a_feed_nobody_reads_is_refused_and_let_go() {
        let (out, _unread) = tokio::io::duplex(64);
        let quit = CancellationToken::new();
        let (chunks, _) = feed(out, 4, quit.clone());
        let mut sent = 0;
        let refused = loop {
            match chunks.try_send(vec![0; 64]) {
                Ok(()) => sent += 1,
                Err(why) => break why,
            }
            tokio::task::yield_now().await;
            assert!(sent < 100, "the queue never filled");
        };
        assert!(matches!(refused, TrySendError::Full(_)));
        quit.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), chunks.closed())
            .await
            .expect("the stuck write ended with quit");
    }

    /// What a reader never read is given back once the feed is let go: the
    /// chunk its write was stopped in, and those that waited behind it.
    #[tokio::test]
    async fn a_feed_gives_back_what_it_never_wrote() {
        let (out, _unread) = tokio::io::duplex(64);
        let quit = CancellationToken::new();
        let (chunks, unwritten) = feed(out, 4, quit.clone());
        for n in 0..4u8 {
            chunks.try_send(vec![n; 64]).unwrap();
            tokio::task::yield_now().await;
        }
        quit.cancel();
        let left = unwritten.await.unwrap();
        assert_eq!(
            left.iter().map(|chunk| chunk[0]).collect::<Vec<_>>(),
            [1, 2, 3],
            "the first fit the pipe; the rest were never written"
        );
    }

    /// Hydra's default, `.`, leaves Lich's `;` alone; a player who gives
    /// Hydra `;` is told Lich's commands are out of reach.
    #[test]
    fn only_a_shared_symbol_is_warned_of() {
        assert!(shared_symbol(hydra_session::claimant::DEFAULT_SYMBOL, ';').is_none());
        assert!(shared_symbol(';', ';').is_some());
    }

    /// Something on this machine that reaches the port first, without the
    /// key, is let go, and Lich, with it, is taken.
    #[tokio::test]
    async fn only_a_connection_that_says_the_key_is_taken() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let clients = tokio::spawn(async move {
            let mut stranger = TcpStream::connect(address).await.unwrap();
            stranger.write_all(b"guess\nlook\n").await.unwrap();
            let mut lich = TcpStream::connect(address).await.unwrap();
            lich.write_all(b"the-key\n/FE:WRAYTH\n<c>look\n")
                .await
                .unwrap();
            (stranger, lich)
        });
        let (mut reader, _writer) = accept_keyed(&listener, "the-key").await.unwrap();
        let mut first = String::new();
        tokio::io::AsyncBufReadExt::read_line(&mut reader, &mut first)
            .await
            .unwrap();
        assert_eq!(
            first, "<c>look\n",
            "the key and version are read, and nothing after"
        );
        drop(clients.await.unwrap());
    }
}
