//! The rows, as the tables hold them.
//!
//! Every row names whose it is ([`Who`]) and when ([`Stamp`]): the wall
//! clock in seconds since the epoch, UTC, and the game's own clock when the
//! prompt had said it. Days are a report's concern, counted on the game's
//! Eastern day when asked.

/// Whose row: the instance the character plays on and the character's name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Who {
    /// The game instance, as the roster names it (`prime`, `platinum`, ...).
    pub instance: String,
    /// The character's name.
    pub character: String,
}

impl Who {
    /// A pair.
    #[must_use]
    pub fn new(instance: impl Into<String>, character: impl Into<String>) -> Self {
        Self {
            instance: instance.into(),
            character: character.into(),
        }
    }
}

/// When a row happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stamp {
    /// Seconds since the Unix epoch, UTC.
    pub at: i64,
    /// The game's clock at the prompt that closed the chunk, when known.
    pub game_time: Option<u32>,
}

impl Stamp {
    /// Now, by the wall clock, with the game's clock beside it when known.
    #[must_use]
    pub fn now(game_time: Option<u32>) -> Self {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        Self { at, game_time }
    }
}

/// How a pulse's experience came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// An absorption pulse, the mind draining into experience.
    Normal,
    /// A bounty's reward: a task was finished within the window before it.
    Bounty,
    /// A brooch rubbed: the orb's experience, absorbed at once.
    Brooch,
    /// Absorbed at once from anything not yet named: books handed in, an
    /// award.
    Instant,
    /// Typed in by hand.
    Manual,
}

impl Source {
    /// As the table stores it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Bounty => "bounty",
            Self::Brooch => "brooch",
            Self::Instant => "instant",
            Self::Manual => "manual",
        }
    }

    /// From the table's word; an unknown word reads as normal.
    #[must_use]
    pub fn parse(word: &str) -> Self {
        match word {
            "bounty" => Self::Bounty,
            "brooch" => Self::Brooch,
            "instant" => Self::Instant,
            "manual" => Self::Manual,
            _ => Self::Normal,
        }
    }
}

/// One change of experience, as the mind-state bar reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pulse {
    /// Whose.
    pub who: Who,
    /// When.
    pub stamp: Stamp,
    /// Total experience after the pulse.
    pub exp: u64,
    /// Total ascension experience after the pulse.
    pub axp: u64,
    /// Experience this pulse brought (negative only by hand).
    pub exp_gained: i64,
    /// Ascension experience this pulse brought.
    pub axp_gained: i64,
    /// How much of the gain the game said was absorbed at once, from its
    /// own lines since the last pulse.
    pub instant: i64,
    /// Field experience held after the pulse.
    pub fxp: Option<u32>,
    /// The field experience pool's size.
    pub fxp_max: Option<u32>,
    /// Experience left to the next level.
    pub until_next: Option<u32>,
    /// Lumnis multiplier, when active.
    pub lumnis: Option<u32>,
    /// RPA multiplier as the game wrote it, when active.
    pub rpa: Option<String>,
    /// Fash'lo'nae's gift: 1 redeemed but idle, 2 active.
    pub fashlonae: Option<u32>,
    /// Mind fullness, percent.
    pub mind_percent: Option<u32>,
    /// Mind fullness, as the bar said it.
    pub mind_text: Option<String>,
    /// How the experience came.
    pub source: Source,
}

/// What a snapshot measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapshotKind {
    /// Voln favor.
    Favor,
    /// A profession resource: weekly and total.
    Resource,
    /// Suffused resource points.
    Suffused,
}

impl SnapshotKind {
    /// As the table stores it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Favor => "favor",
            Self::Resource => "resource",
            Self::Suffused => "suffused",
        }
    }

    /// From the table's word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "favor" => Some(Self::Favor),
            "resource" => Some(Self::Resource),
            "suffused" => Some(Self::Suffused),
            _ => None,
        }
    }
}

/// A value the game states only in a report's text, taken down when it
/// changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Whose.
    pub who: Who,
    /// When.
    pub stamp: Stamp,
    /// What.
    pub kind: SnapshotKind,
    /// The resource's name, for a resource or suffused row.
    pub name: Option<String>,
    /// Favor, or suffused points.
    pub value: Option<i64>,
    /// A resource's weekly points.
    pub weekly: Option<i64>,
    /// A resource's total points.
    pub total: Option<i64>,
}

/// A day's login reward, as the game gave it on the character's login.
///
/// One per character per Eastern day: the game gives the reward once a day,
/// and a second row for the same day is the same reward seen again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reward {
    /// Whose.
    pub who: Who,
    /// When the lines were heard.
    pub stamp: Stamp,
    /// The game's day, Eastern, as `YYYY-MM-DD`.
    pub day: String,
    /// The consecutive days the game counted; none on the first.
    pub streak: Option<i64>,
    /// The login bridges the game said it used to keep the streak.
    pub bridges: Option<i64>,
    /// The reward, as the game named it: `500 fame`, `1 Random Magical Crystal`.
    /// Empty for a day noted only as given before Hydra saw it.
    pub reward: String,
    /// The line that thanked the player for logging in, whole.
    pub thanks: String,
    /// The line that named the reward, whole.
    pub line: String,
}

/// A visit to the store for the month's Simucoins: an account's, not a
/// character's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreVisit {
    /// The account.
    pub account: String,
    /// The store's family: `GS` or `DR`.
    pub game: String,
    /// When, seconds since the epoch, UTC.
    pub at: i64,
    /// Whether this visit claimed the bonus; otherwise it found it taken.
    pub claimed: bool,
    /// What the store said.
    pub message: String,
    /// The balance it showed.
    pub balance: String,
    /// When the next bonus is, when the store said.
    pub next_at: Option<i64>,
}

/// What a transaction was: silver banked or taken, paid away, or bounty
/// points earned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionKind {
    /// Silver put in the bank: coins or notes handed to the teller.
    Deposit,
    /// Silver taken from the bank: coins handed over, or a note written.
    Withdrawal,
    /// Silver paid for a service: a note's surcharge, a locksmith's fee, a
    /// creditor's bill.
    Fee,
    /// Silver given on top of a fee.
    Tip,
    /// Bounty points earned for a task done.
    Bounty,
}

impl TransactionKind {
    /// As the table stores it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Deposit => "deposit",
            Self::Withdrawal => "withdrawal",
            Self::Fee => "fee",
            Self::Tip => "tip",
            Self::Bounty => "bounty",
        }
    }

    /// From the table's word; an unknown word reads as a fee.
    #[must_use]
    pub fn parse(word: &str) -> Self {
        match word {
            "deposit" => Self::Deposit,
            "withdrawal" => Self::Withdrawal,
            "tip" => Self::Tip,
            "bounty" => Self::Bounty,
            _ => Self::Fee,
        }
    }

    /// Every kind, in the order a report lists them.
    pub const ALL: [Self; 5] = [
        Self::Deposit,
        Self::Withdrawal,
        Self::Fee,
        Self::Tip,
        Self::Bounty,
    ];
}

/// One line's worth of silver or bounty points, as the game stated it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    /// Whose.
    pub who: Who,
    /// When the line was heard.
    pub stamp: Stamp,
    /// The game's day, Eastern, as `YYYY-MM-DD`.
    pub day: String,
    /// What it was.
    pub kind: TransactionKind,
    /// How much: silver, or bounty points.
    pub amount: i64,
    /// The line, whole.
    pub line: String,
}

/// A row for the writer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// Into `pulses`.
    Pulse(Pulse),
    /// Into `snapshots`.
    Snapshot(Snapshot),
    /// Into `login_rewards`.
    Reward(Reward),
    /// Into `store_visits`.
    Store(StoreVisit),
    /// Into `transactions`.
    Transaction(Transaction),
}
