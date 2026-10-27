//! What the bank says you have.
//!
//! **Reading only**: the account listing and note values, plus the helpers
//! that turn them into an answer. Depositing and withdrawing send commands
//! and wait, so they belong above this crate.
//!
//! # A bank name can have `Bank` in the middle
//!
//! A `bank account` listing, VERIFIED on a live account:
//!
//! ```text
//!      First Elanith Secured Bank: 586,836,811
//!              Icemule Trace Bank: 3,800,267
//!       Vornavis Bank of Solhaven: 10,627,060
//!                 Four Winds Bank: 425,802,149
//!              Kraken's Fall Bank: 26,743,838
//!                          Total: 1,053,810,125
//! ```
//!
//! A rule requiring the name to **end** in `Bank` would miss `Vornavis Bank
//! of Solhaven`, and with it **10,627,060 silver**. Worse than a missing
//! row: a balance that falls back to 0 for an unknown bank would have a
//! character standing in Solhaven read a balance of **0** while holding 10.6
//! million, and anything trusting that figure would behave as though the
//! account were empty.
//!
//! So the separator is the **last** `": "` on the line, which is what the
//! wire's fixed-width layout actually guarantees, and the name is whatever
//! precedes it. No bank name has to be any particular shape.
//!
//! # What is read without a capture
//!
//! The free-to-play lines (the balance, the maximum, and the single-account
//! `You currently have an account` opener) do **not** appear in the corpus
//! -- no recorded account is free-to-play. They are read anyway and marked
//! UNVERIFIED in the tests, rather than left out: a capped account reading
//! its balance as "unknown" would be worse than reading it from an untested
//! rule.

use crate::state::lines::{Chunk, ChunkLine};

/// Bank note nouns.
pub const NOTE_NOUNS: [&str; 3] = ["note", "scrip", "chit"];

/// The town a bank serves, for the banks whose name does not say it.
pub const TOWN_OF_BANK: [(&str, &str); 1] = [("First Elanith Secured Bank", "Wehnimer's Landing")];

/// Words of a bank's name that name no town.
const BANK_WORDS: [&str; 5] = ["bank", "of", "the", "secured", "first"];

/// One town's balance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BankBalance {
    /// The bank's name as the listing spells it, e.g.
    /// `"Vornavis Bank of Solhaven"`.
    pub bank: String,
    /// Silver on deposit.
    pub silver: u64,
}

/// What `bank account` reported.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    /// Every town's balance, in the order the listing gave them.
    balances: Vec<BankBalance>,
    /// The `Total:` line, when the listing carried one.
    ///
    /// **Read, not summed.** A sum of the rows read would hide a dropped row
    /// -- it is self-consistent and wrong. Keeping the game's own figure
    /// makes a disagreement visible; see [`Self::agrees`].
    total: Option<u64>,
    /// A single-account balance, from `in the amount of N silvers`.
    single: Option<u64>,
    /// The free-to-play cap, from `a maximum of N silvers`.
    max: Option<u64>,
    /// Whether this bank refused access.
    no_access: bool,
    /// Whether a listing has been read at all.
    known: bool,
}

impl Account {
    /// Read a whole `bank account` response.
    pub fn read_chunk(&mut self, chunk: &Chunk) -> bool {
        let texts: Vec<String> = chunk.lines().iter().map(ChunkLine::text).collect();
        self.read_lines(chunk.lines(), &texts)
    }

    /// [`Self::read_chunk`], given each line's text already rendered.
    ///
    /// # A refusal is not a listing
    ///
    /// This model sees no commands, only what came back -- and the refusal
    /// line answers a `WITHDRAW` at a bank holding no account for you as
    /// well as a `bank account`. If a chunk that merely CONTAINED the refusal
    /// opened a fresh, empty account and replaced the listing, one refused
    /// withdrawal would erase every balance.
    ///
    /// So only a listing's own opener replaces the account. A refusal outside
    /// one sets [`Self::no_access`] -- which is true in both contexts: this
    /// bank will not serve you -- and keeps the balances, which a refusal says
    /// nothing about. A line someone SAID is neither.
    ///
    /// **Open question**: true command scoping needs the session to tell the
    /// model which command a chunk answers, and no such input exists.
    pub(crate) fn read_lines(&mut self, lines: &[ChunkLine], texts: &[String]) -> bool {
        let heard = || {
            lines
                .iter()
                .zip(texts)
                .filter(|(line, _)| !line.is_spoken())
                .map(|(_, text)| text.as_str())
        };
        if !heard().any(opens_account) {
            if heard().any(|text| no_access(text.trim())) && !self.no_access {
                self.no_access = true;
                return true;
            }
            return false;
        }
        let mut fresh = Self {
            known: true,
            ..Self::default()
        };
        for text in heard() {
            fresh.read_line(text);
        }
        let changed = *self != fresh;
        *self = fresh;
        changed
    }

    /// Read one line of the response.
    fn read_line(&mut self, text: &str) {
        let trimmed = text.trim();
        if no_access(trimmed) {
            self.no_access = true;
            return;
        }
        // **The listing's rows AND its total are indented; the prose around
        // them is not.** That is what separates a balance from a sentence
        // quoting a figure, and it applies to `Total:` for the same reason it
        // applies to a town row -- an unindented `Total: 9` is something
        // being said, not the listing speaking.
        let indented = text.len() != trimmed.len();
        if !indented {
            return;
        }
        if let Some(silver) = trimmed
            .strip_prefix("Total:")
            .and_then(|rest| number(rest.trim()))
        {
            self.total = Some(silver);
            return;
        }
        // `in the amount of N silvers` / `a maximum of N silvers`.
        if let Some(silver) = after(trimmed, "in the amount of") {
            self.single = Some(silver);
        }
        if let Some(silver) = after(trimmed, "a maximum of") {
            self.max = Some(silver);
        }
        // A town row. **Split on the LAST `": "`**, not on a `" Bank: "`
        // literal -- see the module doc for the 10.6 million silver that
        // costs.
        if let Some((bank, amount)) = trimmed.rsplit_once(": ")
            && let Some(silver) = number(amount)
            && !bank.is_empty()
        {
            self.balances.push(BankBalance {
                bank: bank.to_owned(),
                silver,
            });
        }
    }

    /// Every town's balance, as the listing gave them.
    #[must_use]
    pub fn balances(&self) -> &[BankBalance] {
        &self.balances
    }

    /// The balance at a named bank.
    #[must_use]
    pub fn at(&self, bank: &str) -> Option<u64> {
        self.balances
            .iter()
            .find(|b| b.bank == bank)
            .map(|b| b.silver)
    }

    /// The bank serving a town, by the room's location.
    ///
    /// Three passes: an exact prefix first, then a looser containment
    /// either way, then the town's own word in the location (`Solhaven` of
    /// `the free port of Solhaven`, for `Vornavis Bank of Solhaven`). A bank
    /// whose name says no town is known by [`TOWN_OF_BANK`]. An empty
    /// location matches nothing.
    #[must_use]
    pub fn local(&self, location: &str) -> Option<&BankBalance> {
        let location = location.trim();
        if location.is_empty() {
            return None;
        }
        // Matched against the bank's name with `Bank` REMOVED, because that
        // word is in the name and never in the location: the row says
        // `Four Winds Bank` and the room says `Four Winds Isle`.
        //
        // Keeping the whole name in the stored fact is what lets `Vornavis
        // Bank of Solhaven` be read at all (see the module doc), so the
        // stripping happens here, the one place that needs it.
        self.balances
            .iter()
            .find(|b| location.starts_with(town_of(&b.bank)))
            .or_else(|| {
                self.balances.iter().find(|b| {
                    let town = town_of(&b.bank);
                    location.contains(town) || town.contains(location)
                })
            })
            .or_else(|| {
                let lower = location.to_lowercase();
                self.balances.iter().find(|b| {
                    let town = TOWN_OF_BANK
                        .iter()
                        .find_map(|(bank, town)| (*bank == b.bank).then_some(*town));
                    match town {
                        Some(town) => lower.contains(&town.to_lowercase()),
                        None => b
                            .bank
                            .split_whitespace()
                            .filter(|word| !BANK_WORDS.contains(&word.to_lowercase().as_str()))
                            .any(|word| lower.contains(&word.to_lowercase())),
                    }
                })
            })
    }

    /// The total the game stated, or `None` if it stated none.
    ///
    /// **Not a sum of [`Self::balances`].** See the field doc.
    #[must_use]
    pub fn total(&self) -> Option<u64> {
        self.total
    }

    /// The sum of the rows this listing was read from.
    #[must_use]
    pub fn sum_of_balances(&self) -> u64 {
        self.balances.iter().map(|b| b.silver).sum()
    }

    /// Whether the stated total matches the rows read.
    ///
    /// `None` when the game stated no total. **`Some(false)` means a row was
    /// missed** -- the condition that would hide a bank's silver, and which a
    /// sum-based total cannot express.
    #[must_use]
    pub fn agrees(&self) -> Option<bool> {
        self.total.map(|total| total == self.sum_of_balances())
    }

    /// A single-account balance, where the bank reports one figure.
    #[must_use]
    pub fn single(&self) -> Option<u64> {
        self.single
    }

    /// The free-to-play cap, when the bank stated one.
    #[must_use]
    pub fn max(&self) -> Option<u64> {
        self.max
    }

    /// Whether this bank refused access.
    #[must_use]
    pub fn no_access(&self) -> bool {
        self.no_access
    }

    /// Whether any `bank account` response has been read.
    #[must_use]
    pub fn is_known(&self) -> bool {
        self.known
    }
}

/// A bank note the game has described.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The note's `exist` id, when the line carried a link.
    pub id: Option<String>,
    /// What it is worth.
    pub silver: u64,
}

/// Read a `read <note>` reply.
///
/// VERIFIED on real wire -- the corpus carries the form with a link, and the
/// note's id is kept from it:
///
/// ```text
/// The Mist Harbor <a exist="46215417" noun="note">promissory note</a>
///   has a value of 42,170 silver and reads, "Hold in right hand to use."
/// ```
#[must_use]
pub fn note_line(line: &ChunkLine) -> Option<Note> {
    let text = line.text();
    let silver = after(&text, "has a value of")?;
    // `and reads` is what separates a note's own value from any other
    // sentence carrying the phrase.
    if !text.contains("and reads") {
        return None;
    }
    let id = line
        .objects()
        .find(|link| {
            matches!(&link.kind, hydra_protocol::frame::LinkKind::Exist { noun, .. }
                if NOTE_NOUNS.contains(&noun.as_str()))
        })
        .and_then(|link| match &link.kind {
            hydra_protocol::frame::LinkKind::Exist { id, .. } => Some(id.clone()),
            _ => None,
        });
    Some(Note { id, silver })
}

/// A bank's name with the word `Bank` taken out.
///
/// `"Four Winds Bank"` -> `"Four Winds"`, and
/// `"Vornavis Bank of Solhaven"` -> `"Vornavis of Solhaven"`. Used only for
/// matching a room's location, never for the name a caller sees.
fn town_of(bank: &str) -> &str {
    bank.strip_suffix(" Bank").unwrap_or(bank)
}

/// Whether a line opens a `bank account` LISTING.
///
/// The refusal is not an opener: see [`Account::read_lines`] for why a
/// refusal alone does not open one.
fn opens_account(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.starts_with("You currently have the following amounts on deposit")
        || trimmed.starts_with("You currently have an account")
}

/// The no-access refusal, case-insensitive.
fn no_access(text: &str) -> bool {
    text.to_lowercase().contains("you don't have access")
}

/// The number following a phrase, e.g. `"a maximum of 50,000 silvers"` -> 50000.
fn after(text: &str, phrase: &str) -> Option<u64> {
    let (_, rest) = text.split_once(phrase)?;
    number(rest.split_whitespace().next()?)
}

/// A comma-grouped silver figure, forgiving only the sentence's own trailing
/// punctuation (`"50,000."`). The number itself goes through the shared strict
/// reader (`state/numbers.rs`).
fn number(text: &str) -> Option<u64> {
    crate::state::numbers::grouped(text.trim().trim_end_matches(['.', ',']))
}
