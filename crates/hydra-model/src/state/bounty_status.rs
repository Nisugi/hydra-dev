//! The bounty a character is on, and what the guild will do next.
//!
//! [`bounty`](super::bounty) answers *"what does this sentence say"*. This is
//! the consumer above it: anything needing memory across lines lives above
//! the classifiers. It holds the current task and the guild's own answers.
//!
//! # What the task description does not say
//!
//! `bounty` reads the task description. A character hunting bounties needs
//! three more facts, and they arrive as ordinary guild speech rather than in
//! the task itself:
//!
//! | Line | What it means |
//! |---|---|
//! | `You have already been assigned a task, <name>.` | asking again is refused |
//! | `Come back in about N minutes if you want another task.` | the guild is on a timer |
//! | `I have removed you from your current assignment` | the task is gone |
//! | `You have N expedited task reassignment vouchers remaining` | how many skips are left |
//! | `All done with that assignment?  Good job, ...` | the task was turned in; its reward follows |
//!
//! The wait is **minutes, as the guild states them**, not an absolute time.
//! The line says "about", so converting it to a deadline here would invent a
//! precision the game does not offer; a caller that wants one has the game
//! clock and can say how stale the reading is.
//!
//! # What this does NOT do
//!
//! **It sends nothing.** No `ask about bounties`, no travel, no looting --
//! that is a behavior's. This is the reading half.

use super::bounty::{Task, TaskKind};

/// Why the guild will not give a task right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `You have already been assigned a task, <name>.`
    AlreadyAssigned,
    /// `Come back in about N minutes if you want another task.`
    ///
    /// Minutes as stated. The guild says "about", so this is not a deadline.
    Wait {
        /// The `N` from the message, parsed as an integer.
        minutes: u32,
    },
    /// `I don't have any tasks for you right now`.
    NoneAvailable,
}

/// The bounty a character is on.
///
/// Every field distinguishes "not told" from a stated absence: a character
/// who has never run `bounty` is not a
/// character with no bounty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BountyStatus {
    /// The current task, as the guild last described it.
    ///
    /// `Some(task)` with [`TaskKind::None`] is the game having said *"You are
    /// not currently assigned a task"*; `None` is nobody having asked.
    task: Option<Task>,
    /// The guild's last refusal, if its last word was one.
    pub refusal: Option<Refusal>,
    /// `You have N expedited task reassignment vouchers remaining`.
    pub vouchers: Option<u32>,
    /// Tasks the guild has taken as done since login: counted up at each
    /// `All done with that assignment?` line. A reader that watches it rise
    /// knows the next experience to arrive is the task's reward.
    pub finished: u32,
    /// The bounty stream's lines since the game last cleared it, as it
    /// said them: what a Lich that starts late is handed, since it reads
    /// the task from the game's own words.
    said: Vec<String>,
}

impl BountyStatus {
    /// Read one line of guild or task output.
    ///
    /// Returns whether anything changed, which is the shape
    /// `consume_standing` uses so a re-read that finds everything identical
    /// does not mark the character dirty.
    pub fn read_line(&mut self, line: &str) -> bool {
        let text = line.trim();
        if let Some(task) = super::bounty::classify(text) {
            // A task description answers the guild's state too: being told
            // what the task IS means it is no longer refusing.
            let changed = self.task.as_ref() != Some(&task) || self.refusal.is_some();
            self.task = Some(task);
            self.refusal = None;
            return changed;
        }
        if let Some(refusal) = classify_refusal(text) {
            let changed = self.refusal.as_ref() != Some(&refusal);
            self.refusal = Some(refusal);
            return changed;
        }
        if let Some(vouchers) = vouchers_remaining(text) {
            let changed = self.vouchers != Some(vouchers);
            self.vouchers = Some(vouchers);
            return changed;
        }
        if task_finished(text) {
            self.finished = self.finished.saturating_add(1);
            return true;
        }
        false
    }

    /// The game cleared the bounty stream: what it says next is the task.
    pub fn stream_cleared(&mut self) {
        self.said.clear();
    }

    /// A line the game said on the bounty stream, kept as it said it.
    pub fn stream_said(&mut self, line: &str) {
        self.said.push(line.to_owned());
    }

    /// The bounty stream's lines since the game last cleared it.
    #[must_use]
    pub fn stream_lines(&self) -> &[String] {
        &self.said
    }

    /// The current task. `None`: nobody has asked.
    #[must_use]
    pub const fn task(&self) -> Option<&Task> {
        self.task.as_ref()
    }

    /// The kind of the current task, where one is known.
    #[must_use]
    pub fn kind(&self) -> Option<TaskKind> {
        self.task.as_ref().map(|t| t.kind)
    }

    /// Whether the character has work to do.
    ///
    /// `None` until the game has said. `Some(false)` covers both "not
    /// currently assigned" and a finished task waiting to be turned in --
    /// which is why [`Self::kind`] is what a caller acts on.
    #[must_use]
    pub fn has_work(&self) -> Option<bool> {
        self.task.as_ref().map(|t| t.kind.is_actionable())
    }

    /// Forget everything: a reconnect. The guild re-states all of it the next
    /// time it is asked, and nothing re-sends it unasked.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// The guild taking a task as done: `... says, "All done with that
/// assignment?  Good job, ..."`. The clerk's name and the praise after vary;
/// the question does not.
#[must_use]
pub fn task_finished(line: &str) -> bool {
    line.contains("says, \"All done with that assignment?")
}

/// `You have N expedited task reassignment vouchers remaining`. The count may
/// carry thousands separators, so they are stripped.
#[must_use]
pub fn vouchers_remaining(line: &str) -> Option<u32> {
    let rest = line.trim().strip_prefix("You have ")?;
    let (count, _) = rest.split_once(" expedited task reassignment vouchers remaining")?;
    super::numbers::grouped(count)
}

/// One of the guild's refusals.
#[must_use]
pub fn classify_refusal(line: &str) -> Option<Refusal> {
    let text = line.trim();
    if text.starts_with("You have already been assigned a task") {
        return Some(Refusal::AlreadyAssigned);
    }
    if text.starts_with("I don't have any tasks for you right now") {
        return Some(Refusal::NoneAvailable);
    }
    // `Come back in about 27 minutes if you want another task.` The number is
    // spelled with digits in the script's own pattern (`.*` there, a count
    // here, because a caller wants the number rather than the sentence).
    let rest = text.strip_prefix("Come back in about ")?;
    let (count, tail) = rest.split_once(' ')?;
    tail.starts_with("minute")
        .then(|| count.parse().ok().map(|minutes| Refusal::Wait { minutes }))
        .flatten()
}
