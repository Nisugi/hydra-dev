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

/// A hunt as the experience reports see it: its span and what it killed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HuntSummary {
    /// The hunt's row id.
    pub id: i64,
    /// When it opened.
    pub started_at: i64,
    /// When it closed: its end when recorded, else its last attack.
    pub ended_at: i64,
    /// Creatures killed in it, whoever's the kill.
    pub kills: i64,
    /// The creature name seen most in it.
    pub mostly: Option<String>,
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
    /// Silver that came to you without a sale: on a search of your own, by
    /// the fossil charm, out of a box, with a bounty's reward.
    Found,
    /// Silver a shop paid for something sold.
    Sold,
    /// Silver a shop took for something bought.
    Bought,
    /// Silver handed to someone.
    Paid,
    /// A pile another character of the household dropped, picked up: theirs
    /// by `found_by`, in this character's hands now; not new silver.
    Picked,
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
            Self::Found => "found",
            Self::Sold => "sold",
            Self::Bought => "bought",
            Self::Paid => "paid",
            Self::Picked => "picked",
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
            "found" => Self::Found,
            "sold" => Self::Sold,
            "bought" => Self::Bought,
            "paid" => Self::Paid,
            "picked" => Self::Picked,
            _ => Self::Fee,
        }
    }

    /// Every kind, in the order a report lists them.
    pub const ALL: [Self; 10] = [
        Self::Found,
        Self::Picked,
        Self::Sold,
        Self::Bought,
        Self::Paid,
        Self::Fee,
        Self::Tip,
        Self::Deposit,
        Self::Withdrawal,
        Self::Bounty,
    ];

    /// Whether the kind is silver coming in.
    #[must_use]
    pub const fn is_income(self) -> bool {
        matches!(self, Self::Found | Self::Sold)
    }

    /// Whether the kind is silver going out, the bank aside.
    #[must_use]
    pub const fn is_outgo(self) -> bool {
        matches!(self, Self::Bought | Self::Paid | Self::Fee | Self::Tip)
    }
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
    /// The shop or person on the other side, when the line names them.
    pub party: Option<String>,
    /// Whose action produced it, when not the character's own: the
    /// searcher whose coins this character picked up. `None`, the
    /// character's.
    pub found_by: Option<String>,
    /// The line, whole.
    pub line: String,
}

/// What an enhancive reading records of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnhanciveEvent {
    /// The item on a list for the first time, or back on one after it was
    /// gone, or with more charges than before: recharged.
    Seen,
    /// The item lost a charge since the last reading.
    Lost,
    /// The item's charged-until time changed.
    Expiry,
    /// The enhancives' benefits came on.
    On,
    /// The enhancives' benefits went off.
    Off,
    /// The item was not on a list it had been on: taken off, put in an
    /// armoire or a container.
    Gone,
}

impl EnhanciveEvent {
    /// Its word in the file.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            EnhanciveEvent::Seen => "seen",
            EnhanciveEvent::Lost => "lost",
            EnhanciveEvent::Expiry => "expiry",
            EnhanciveEvent::On => "on",
            EnhanciveEvent::Off => "off",
            EnhanciveEvent::Gone => "gone",
        }
    }

    /// The event `word` names.
    #[must_use]
    pub fn of_str(word: &str) -> Option<Self> {
        Some(match word {
            "seen" => EnhanciveEvent::Seen,
            "lost" => EnhanciveEvent::Lost,
            "expiry" => EnhanciveEvent::Expiry,
            "on" => EnhanciveEvent::On,
            "off" => EnhanciveEvent::Off,
            "gone" => EnhanciveEvent::Gone,
            _ => return None,
        })
    }
}

/// One reading of an enhancive item: what `inventory enhancive list` said
/// of it when something had changed. Into `enhancive_readings`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnhanciveReading {
    /// Whose.
    pub who: Who,
    /// When the list was read.
    pub stamp: Stamp,
    /// The item as the game names it, article and all.
    pub name: String,
    /// The noun a command targets it by, when the list linked it.
    pub noun: Option<String>,
    /// Where it was: `held` or `worn`.
    pub place: String,
    /// Charges left, for an item charged by count.
    pub current: Option<i64>,
    /// The most it holds, for an item charged by count.
    pub max: Option<i64>,
    /// When it is charged until, in seconds since the epoch, for an item
    /// charged by time.
    pub expires_at: Option<i64>,
    /// That time as the game wrote it.
    pub expires_said: Option<String>,
    /// Whether the enhancives' benefits were on at the reading; none when
    /// the game had not said.
    pub active: Option<bool>,
    /// What the reading records.
    pub event: EnhanciveEvent,
}

/// A row for the writer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// Into `enhancive_readings`. Boxed: a reading is many words, and
    /// every row is the size of its largest.
    Enhancive(Box<EnhanciveReading>),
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
