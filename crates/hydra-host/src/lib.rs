//! The table of sessions one Hydra runs: many heads, one body.
//!
//! A session (`hydra-session`) is one character, and knows nothing of any
//! other. This is what knows there are several: it runs each, numbers it,
//! refuses a second character on an account that already has one online,
//! and stops them in order.
//!
//! # Built to sit behind a shared lock
//!
//! [`Host::take`] removes a session from the table at once, and the slow
//! part -- `quit`, then waiting for the game to close -- is [`Hosted::stop`],
//! awaited with the lock released. So nothing waits on another session's
//! goodbye.
//!
//! # A runtime of their own
//!
//! A host made with [`Host::on`] runs its sessions on the runtime it is
//! given, apart from the rest of Hydra: everything a session does -- its
//! connection, the game text read into its state, what it starts for
//! itself -- runs on that runtime's threads alone. A pattern keeps a copy
//! of its caches for every thread that ever runs it, so the fewer the
//! threads that read game text, the fewer the copies.

use std::collections::BTreeMap;
use std::time::Duration;

use hydra_session::{Connector, SessionHandle, SupervisedEnd, SupervisedSession};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// How long a removed session's `quit` waits for the game to close.
pub const QUIT_TIMEOUT: Duration = Duration::from_secs(10);

/// A session's number in the table. Never reused within a run, so a
/// frontend holding a removed session's id cannot reach another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub u32);

/// Who a session is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    /// The account the character lives on. The game allows one character
    /// per account online at a time.
    pub account: String,
    /// The character.
    pub character: String,
    /// The game it is on, by its code (`GS3`).
    pub game: String,
}

/// Why a session was not added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddError {
    /// The account already has a session running. Logging a second
    /// character in would end the first, so the table refuses rather than
    /// let the game knock it off.
    AccountInUse {
        /// The account asked for.
        account: String,
        /// The character already online on it.
        by: String,
    },
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AccountInUse { account, by } => write!(
                f,
                "{by} is already logged in on account {account}; the game allows one \
                 character per account at a time"
            ),
        }
    }
}

impl std::error::Error for AddError {}

/// One session in the table, running.
#[derive(Debug)]
pub struct Hosted {
    /// Who it is.
    pub who: Who,
    /// Commands and events. Clones are cheap and all reach the same session.
    pub handle: SessionHandle,
    cancel: CancellationToken,
    task: JoinHandle<SupervisedEnd>,
}

impl Hosted {
    /// Whether the session is still running. One that stopped on its own --
    /// a refused login, too many drops unattended -- stays in the table
    /// until taken, so a frontend can show it.
    #[must_use]
    pub fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    /// End it in order: `quit`, then cancel, then wait for the task.
    ///
    /// `None` when the task did not end within [`QUIT_TIMEOUT`] after being
    /// cancelled, or had panicked: it is aborted, and there is no ending to
    /// report.
    pub async fn stop(self) -> Option<SupervisedEnd> {
        if self.is_running() {
            let _ = self.handle.quit(QUIT_TIMEOUT).await;
        }
        self.cancel.cancel();
        let abort = self.task.abort_handle();
        match tokio::time::timeout(QUIT_TIMEOUT, self.task).await {
            Ok(Ok(end)) => Some(end),
            Ok(Err(_)) => None,
            Err(_) => {
                abort.abort();
                None
            }
        }
    }
}

/// The sessions one Hydra runs.
#[derive(Debug, Default)]
pub struct Host {
    /// The next id to hand out: only counts up.
    next: u32,
    sessions: BTreeMap<SessionId, Hosted>,
    /// The runtime each session runs on; `None`, the one adding it.
    runtime: Option<Handle>,
}

impl Host {
    /// An empty table, whose sessions run on the runtime adding them.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty table, whose sessions run on `runtime`, apart from the rest.
    #[must_use]
    pub fn on(runtime: Handle) -> Self {
        Self {
            runtime: Some(runtime),
            ..Self::default()
        }
    }

    /// Run `session` for `who`, on the host's runtime or else the current
    /// one, and return its id.
    ///
    /// # Errors
    ///
    /// [`AddError::AccountInUse`] when a running session already holds the
    /// account. Accounts compare without regard to case, as the game's do.
    pub fn add<C>(&mut self, who: Who, session: SupervisedSession<C>) -> Result<SessionId, AddError>
    where
        C: Connector + 'static,
    {
        self.may_add(&who.account)?;
        let id = SessionId(self.next);
        self.next += 1;
        let handle = session.handle();
        let cancel = session.cancel_token();
        let run = hydra_mem::task(hydra_mem::Part::Session, session.run());
        let task = match &self.runtime {
            Some(runtime) => runtime.spawn(run),
            None => tokio::spawn(run),
        };
        self.sessions.insert(
            id,
            Hosted {
                who,
                handle,
                cancel,
                task,
            },
        );
        Ok(id)
    }

    /// Whether a session for `account` may be added now: what [`Self::add`]
    /// checks, asked before anything for the session is opened.
    ///
    /// # Errors
    ///
    /// [`AddError::AccountInUse`] when a running session already holds the
    /// account.
    pub fn may_add(&self, account: &str) -> Result<(), AddError> {
        match self
            .sessions
            .values()
            .find(|s| s.is_running() && s.who.account.eq_ignore_ascii_case(account))
        {
            Some(holder) => Err(AddError::AccountInUse {
                account: account.to_owned(),
                by: holder.who.character.clone(),
            }),
            None => Ok(()),
        }
    }

    /// Every session, in the order they were added.
    pub fn sessions(&self) -> impl Iterator<Item = (SessionId, &Hosted)> {
        self.sessions.iter().map(|(id, hosted)| (*id, hosted))
    }

    /// One session.
    #[must_use]
    pub fn get(&self, id: SessionId) -> Option<&Hosted> {
        self.sessions.get(&id)
    }

    /// Remove a session from the table, to be [`Hosted::stop`]ped by the
    /// caller.
    pub fn take(&mut self, id: SessionId) -> Option<Hosted> {
        self.sessions.remove(&id)
    }

    /// Remove every session, in the order they were added.
    pub fn take_all(&mut self) -> Vec<Hosted> {
        std::mem::take(&mut self.sessions).into_values().collect()
    }
}

/// Stop every session in `hosted` at once, and wait for all of them.
///
/// Concurrently, because each can take up to [`QUIT_TIMEOUT`]. The endings
/// come back in the order given.
pub async fn stop_all(hosted: Vec<Hosted>) -> Vec<Option<SupervisedEnd>> {
    let mut stopping = tokio::task::JoinSet::new();
    for (order, one) in hosted.into_iter().enumerate() {
        stopping.spawn(async move { (order, one.stop().await) });
    }
    let mut ended = Vec::new();
    while let Some(done) = stopping.join_next().await {
        if let Ok(done) = done {
            ended.push(done);
        }
    }
    ended.sort_by_key(|(order, _)| *order);
    ended.into_iter().map(|(_, end)| end).collect()
}
