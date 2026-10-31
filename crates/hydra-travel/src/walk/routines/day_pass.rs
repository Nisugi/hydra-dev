//! `Routine::DayPass`: a Chronomage day pass between two towns (6 exits).
//!
//! Find the `day_pass_sack`, opening it if it is shut; empty the hands; drop
//! every pass that has expired; `get` one valid for both towns. With none,
//! and `buy_day_pass` saying `yes`, `true` or this route, step to the clerk,
//! unhide, and ask twice -- the first asking is quoted a price, the second
//! pays it. Short of silver, and allowed to fetch it, walk to the bank once,
//! `withdraw 5000`, walk back and ask again. Look at the new pass, step back,
//! `raise` the pass, drag it into the sack -- `put` it in, when the sack is
//! known only by its name -- fill the hands, shut the sack if this opened
//! it. The clerk's word, the step in and out, and the walk to the
//! bank are the town's ([`TOWNS`]); what to ask for is the destination's.
//!
//! # How it behaves, and why
//!
//! - **A pass read is remembered**, by its id and the expiry it states,
//!   under the flag of its two towns ([`memory_of`]): a pass bought, or
//!   one the sack showed. While it is good, the routine `get`s it by id
//!   from wherever it is, with no look in the sack, and the pre-flight
//!   takes it as held. A `get` that leaves the hands empty -- the id
//!   changed with a login, or the pass is gone -- forgets it, and the sack
//!   is looked in as before, which remembers the pass under its new id.
//!   [`read_pass`] and [`flag_for`] are the reading as pure functions, for
//!   the planner's pre-flight.
//! - **"Now" is the game's.** The expiry is compared against
//!   `GameState::game_time` -- the last prompt's server time, so a replay
//!   reads the same. With no prompt seen yet, a pass not stamped `EXPIRED` is
//!   taken as good: the game refuses a dead one when raised, and nothing is
//!   dropped on a guess.
//! - **Both hands are emptied**, not one: `Action::EmptyHands` is what the
//!   trip can owe back, and there is no one-handed form.
//! - **A move that fails ends it.** A failed `Next::Go` gives the hands back
//!   and ends, and the trip looks at where it landed.
//! - **Too poor** answers `Next::Failed`, which gives the exit up for this
//!   trip. A solver cannot write the profile, so `buy_day_pass` is left as it
//!   is.
//! - **No pass and not buying** is `Next::Failed`: the planner's flag should
//!   have priced this exit shut.
//! - Fetching silver is the setting `get_silvers` (`yes`/`true`).
//! - The sack is sent as `#id` when the inventory names it ([`sack_in`]), and
//!   as `my <sack>` when it does not.
//! - Every list is bounded: [`MAX_PASSES`] passes looked at, one bank trip.
//! - **Each look and each asking is answered by its own line** ([`Next::Ask`]).
//!   A reply read up to the first prompt was whatever came first: a stranger
//!   walking in could end the paying `ask`'s window, so the routine took it as
//!   done and the replan bought a second pass; one late `look #pass` could put
//!   an expired pass's text in the next pass's answer, and the valid one was
//!   dropped; a late `look in` read as an empty sack. A paying asking nobody
//!   answered is decided by the hands, which were emptied before it: a pass in
//!   one is the purchase, and none is a failure, which bans the exit rather
//!   than buy again.

use cena_map::{Action, Step};
use hydra_model::{ChunkLine, GameState};
use hydra_protocol::frame::LinkKind;

use super::{Answer, LOOKED_IN, Next, Seen, Solver};

/// What answers `look #<pass>`: the first line of a day pass's description.
const DESCRIBED: Answer = Answer {
    name: "a day pass described",
    test: |line| {
        line.starts_with("Bold calligraphy states simply")
            || line.starts_with("Bold red block letters spelling out")
    },
};

/// What answers asking the clerk: a price, the pass, or too little silver.
const CLERK: Answer = Answer {
    name: "the clerk",
    test: |line| {
        line.contains("says to you")
            || line.contains("quickly hands you")
            || line.contains("don't have enough")
    },
};

/// What every pass flag begins with: `day_pass:imt,wl`.
pub(in crate::walk) const FLAG: &str = "day_pass:";

/// Passes looked at in one sack: the walker's stop, not an estimate.
const MAX_PASSES: usize = 20;
/// The margin either side of the expiry, in seconds.
const MARGIN: i64 = 10;

/// What a town's routine needs: its code, its name as a pass spells it, what
/// to ask its clerk for a pass *to* it, the clerk's word, the step to the
/// clerk and back, and the walks to the bank and back to the clerk.
struct Town {
    code: &'static str,
    name: &'static str,
    ask_for: &'static str,
    clerk: &'static str,
    step_in: &'static str,
    step_back: &'static str,
    to_bank: &'static [&'static str],
    from_bank: &'static [&'static str],
}

const TOWNS: [Town; 3] = [
    Town {
        code: "wl",
        name: "Wehnimer's Landing",
        ask_for: "wehnimer",
        clerk: "clerk",
        step_in: "south",
        step_back: "north",
        to_bank: &["up", "north", "out", "north", "go bank", "go arch"],
        from_bank: &[
            "go arch",
            "out",
            "south",
            "go wood-sided shop",
            "south",
            "down",
        ],
    },
    Town {
        code: "imt",
        name: "Icemule Trace",
        ask_for: "icemule",
        clerk: "halfling",
        step_in: "go corridor",
        step_back: "go corridor",
        to_bank: &[
            "out",
            "go gate",
            "southeast",
            "southeast",
            "northeast",
            "southeast",
            "south",
            "west",
            "south",
            "east",
            "east",
            "south",
            "south",
            "east",
            "north",
            "north",
            "go archway",
        ],
        from_bank: &[
            "out",
            "south",
            "south",
            "west",
            "north",
            "north",
            "west",
            "west",
            "north",
            "east",
            "north",
            "northwest",
            "southwest",
            "northwest",
            "northwest",
            "go gate",
            "go door",
        ],
    },
    Town {
        code: "sol",
        name: "Solhaven",
        ask_for: "solhaven",
        clerk: "agent",
        step_in: "out",
        step_back: "go arch",
        to_bank: &[
            "out",
            "down",
            "down",
            "down",
            "down",
            "go ramp",
            "east",
            "northwest",
            "north",
            "north",
            "northwest",
            "north",
            "north",
            "north",
            "north",
            "north",
            "north",
            "northwest",
            "east",
            "go doors",
        ],
        from_bank: &[
            "out",
            "west",
            "southeast",
            "south",
            "south",
            "south",
            "south",
            "south",
            "south",
            "southeast",
            "south",
            "south",
            "southeast",
            "west",
            "climb ramp",
            "climb stairway",
            "up",
            "up",
            "up",
            "go building",
        ],
    },
];

fn town(code: &str) -> Option<&'static Town> {
    TOWNS.iter().find(|town| town.code == code)
}

/// When a pass stops working, as far as looking at it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::walk) enum Expiry {
    /// Stamped `EXPIRED`.
    Stamped,
    /// Server epoch seconds: the stated time read at UTC-5, daylight saving
    /// or not.
    At(i64),
    /// The pass did not say.
    Unsaid,
}

/// What looking at one pass said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::walk) struct Pass {
    /// The two towns, as the pass spells them. `None` on a stamped pass,
    /// which no longer says.
    pub towns: Option<(String, String)>,
    pub expiry: Expiry,
}

impl Pass {
    /// Expired more than [`MARGIN`] seconds before `now`. Not knowing the
    /// time, only the stamp says so.
    pub fn lapsed(&self, now: Option<i64>) -> bool {
        match (self.expiry, now) {
            (Expiry::Stamped, _) => true,
            (Expiry::At(at), Some(now)) => at < now - MARGIN,
            _ => false,
        }
    }

    /// Names these two towns, in either order, and is good for more than
    /// [`MARGIN`] seconds past `now`.
    pub fn serves(&self, one: &str, other: &str, now: Option<i64>) -> bool {
        let named = self
            .towns
            .as_ref()
            .is_some_and(|(a, b)| (a == one && b == other) || (a == other && b == one));
        let live = match (self.expiry, now) {
            (Expiry::At(at), Some(now)) => at > now + MARGIN,
            (Expiry::At(_), None) => true,
            _ => false,
        };
        named && live
    }
}

/// Read the answer to `look #<pass>`.
/// `None` when the lines are not a day pass's.
pub(in crate::walk) fn read_pass(lines: &[ChunkLine]) -> Option<Pass> {
    let mut pass: Option<Pass> = None;
    for line in lines {
        let text = line.text();
        if text.starts_with("Bold red block letters spelling out \"EXPIRED\"") {
            return Some(Pass {
                towns: None,
                expiry: Expiry::Stamped,
            });
        }
        if text.starts_with("Bold calligraphy states simply") {
            let (_, rest) = text.split_once("between the towns of ")?;
            let (towns, _) = rest.split_once(", commencing")?;
            let (one, other) = towns.split_once(" and ")?;
            pass = Some(Pass {
                towns: Some((one.to_owned(), other.to_owned())),
                expiry: Expiry::Unsaid,
            });
        } else if let (Some(read), Some(rest)) = (
            pass.as_mut(),
            text.strip_prefix("[Your pass will expire on "),
        ) {
            read.expiry = expiry_of(rest).map_or(Expiry::Unsaid, Expiry::At);
        }
    }
    pass
}

/// `Sun Sep 21 14:03:22 ET 2026.` as epoch seconds at UTC-5.
fn expiry_of(stated: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut words = stated.split_whitespace();
    let (_weekday, month, day, clock, zone, year) = (
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
    );
    (zone == "ET").then_some(())?;
    let month = i64::try_from(MONTHS.iter().position(|is| *is == month)?).ok()? + 1;
    let day: i64 = day.parse().ok()?;
    let year: i64 = year.split('.').next()?.parse().ok()?;
    let mut clock = clock.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second + 5 * 3_600)
}

/// The planner's flag for a pass between these two towns, named as a pass
/// spells them: `day_pass:imt,wl`, the codes in alphabetical order.
pub(in crate::walk) fn flag_for(one: &str, other: &str) -> Option<String> {
    let code = |name: &str| TOWNS.iter().find(|town| town.name == name).map(|t| t.code);
    let (mut first, mut second) = (code(one)?, code(other)?);
    if first > second {
        std::mem::swap(&mut first, &mut second);
    }
    (first != second).then(|| format!("{FLAG}{first},{second}"))
}

/// What is remembered of a pass under its towns' flag: its id and the
/// epoch second it ends, `"1124908932 1793230734"`.
pub(in crate::walk) fn memory_of(id: &str, expiry: i64) -> String {
    format!("{id} {expiry}")
}

/// The id a pass's memory names, while the pass is good for more than
/// [`MARGIN`] seconds past `now`; with no time known, while it is kept.
pub(in crate::walk) fn remembered(memory: &str, now: Option<i64>) -> Option<&str> {
    let (id, at) = memory.split_once(' ')?;
    let at: i64 = at.parse().ok()?;
    now.is_none_or(|now| at > now + MARGIN).then_some(id)
}

/// Whether either hand holds the thing `id`.
fn in_hand(seen: &Seen<'_>, id: Option<&str>) -> bool {
    id.is_some_and(|id| {
        [&seen.state.right_hand, &seen.state.left_hand]
            .into_iter()
            .any(|hand| hand.id() == Some(id))
    })
}

/// The ids of the day passes a `look in` answer shows.
pub(in crate::walk) fn passes_in(lines: &[ChunkLine]) -> Vec<String> {
    let mut ids = Vec::new();
    for link in lines.iter().flat_map(ChunkLine::objects) {
        if let LinkKind::Exist { id, noun } = &link.kind
            && noun == "pass"
            && link.text.contains("day pass")
            && !ids.contains(id)
        {
            ids.push(id.clone());
        }
    }
    ids.truncate(MAX_PASSES);
    ids
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    Start,
    /// The answer is to `look in`; whether opening it has been tried.
    LookedIn(bool),
    Opened,
    Emptied,
    /// The answer is to `look` at pass `.0`.
    Read(usize),
    /// Pass `.0` was dropped; on to the next.
    Dropped(usize),
    Got,
    Raised,
    /// Stepped to the clerk, or walked back from the bank.
    Clerk,
    Unhidden,
    /// Asked this many times since arriving.
    Asked(u32),
    ToBank(usize),
    Withdrew,
    FromBank(usize),
    LookedAtNew,
    SteppedBack,
    /// The pass was put away; the answer says whether the sack took it.
    PutBack,
    /// The shut sack was opened, to put the pass in again.
    Reopened,
    /// Putting things back, then answering `.0` (`true` is `Done`).
    Ending(bool),
}

pub(super) struct DayPass {
    from: Option<&'static Town>,
    to: Option<&'static Town>,
    route: String,
    at: At,
    sack: String,
    opened_sack: bool,
    hands_emptied: bool,
    banked: bool,
    passes: Vec<String>,
    pass: Option<String>,
    /// The pass remembered and got by its id, not one the sack showed.
    remembered: Option<String>,
    /// What to remember and forget, done as the routine ends.
    notes: Vec<Action>,
}

fn step(action: Action) -> Step {
    Step { action, when: None }
}

impl DayPass {
    pub fn new(route: &str) -> Self {
        let (from, to) = route.split_once(',').unwrap_or_default();
        DayPass {
            from: town(from),
            to: town(to),
            route: route.to_owned(),
            at: At::Start,
            sack: String::new(),
            opened_sack: false,
            hands_emptied: false,
            banked: false,
            passes: Vec::new(),
            pass: None,
            remembered: None,
            notes: Vec::new(),
        }
    }

    /// The flag of this route's two towns, which a pass is remembered under.
    fn flag(&self) -> Option<String> {
        let (from, to) = (self.from?, self.to?);
        flag_for(from.name, to.name)
    }

    /// Remember the pass `id` as `looked` described it, when it says its
    /// towns and when it ends, and is good past `now`.
    fn note(&mut self, id: &str, looked: &[ChunkLine], now: Option<i64>) {
        let Some(pass) = read_pass(looked) else {
            return;
        };
        let (Some((one, other)), Expiry::At(at)) = (&pass.towns, pass.expiry) else {
            return;
        };
        if !pass.serves(one, other, now) {
            return;
        }
        if let Some(flag) = flag_for(one, other) {
            self.notes.push(Action::Remember(flag, memory_of(id, at)));
        }
    }

    /// The command that puts the pass away: dragging takes two ids; a sack
    /// known only by its name is `put ... in`.
    fn put_away(&self) -> String {
        let pass = self.pass.as_deref().unwrap_or_default();
        if self.sack.starts_with('#') {
            format!("_drag #{pass} {}", self.sack)
        } else {
            format!("put #{pass} in {}", self.sack)
        }
    }

    /// Give back the hands, shut the sack if this opened it, and answer.
    fn end(&mut self, done: bool) -> Next {
        self.at = At::Ending(done);
        if !self.notes.is_empty() {
            return Next::Steps(self.notes.drain(..).map(step).collect());
        }
        if std::mem::take(&mut self.hands_emptied) {
            return Next::Steps(vec![step(Action::FillHands)]);
        }
        if std::mem::take(&mut self.opened_sack) {
            return Next::Put(format!("close {}", self.sack));
        }
        if done { Next::Done } else { Next::Failed }
    }

    fn look_at(&mut self, index: usize, seen: &Seen<'_>) -> Next {
        if let Some(id) = self.passes.get(index) {
            self.at = At::Read(index);
            return Next::Ask(format!("look #{id}"), DESCRIBED);
        }
        if let Some(id) = &self.pass {
            self.at = At::Got;
            return Next::Put(format!("get #{id}"));
        }
        let buying = seen
            .walker
            .settings
            .get(crate::settings::BUY_DAY_PASS)
            .is_some_and(|is| {
                let is = is.to_lowercase();
                is == "yes" || is == "true" || is.split([' ', ';']).any(|word| word == self.route)
            });
        match (buying, self.from) {
            (true, Some(from)) => {
                self.at = At::Clerk;
                Next::Go(from.step_in.to_owned())
            }
            _ => self.end(false),
        }
    }

    fn read(&mut self, index: usize, seen: &Seen<'_>) -> Next {
        let now = seen.state.game_time().map(i64::from);
        let (Some(id), Some(from), Some(to)) = (self.passes.get(index), self.from, self.to) else {
            return self.end(false);
        };
        // Unanswered, the look says nothing of this pass: it is not passed
        // over for another bought.
        if !super::holds(seen.answer, DESCRIBED) {
            return self.end(false);
        }
        if let Some(pass) = read_pass(seen.answer) {
            if pass.lapsed(now) {
                self.at = At::Dropped(index);
                return Next::Put(format!("_drag #{id} drop"));
            }
            if self.pass.is_none() && pass.serves(from.name, to.name, now) {
                self.pass = Some(id.clone());
            }
            let id = id.clone();
            self.note(&id, seen.answer, now);
        }
        self.look_at(index + 1, seen)
    }

    fn ask(&mut self, asked: u32) -> Next {
        let (Some(from), Some(to)) = (self.from, self.to) else {
            return self.end(false);
        };
        self.at = At::Asked(asked + 1);
        Next::Ask(format!("ask {} for {}", from.clerk, to.ask_for), CLERK)
    }

    /// The clerk's answer to the second asking, or a later one.
    fn asked(&mut self, asked: u32, seen: &Seen<'_>) -> Next {
        let held = [&seen.state.right_hand, &seen.state.left_hand]
            .into_iter()
            .find(|hand| hand.noun() == Some("pass"))
            .and_then(|hand| hand.id());
        // The hands were emptied before the asking, so a pass in one is the
        // purchase, whether or not the clerk's line was heard.
        if seen.answered("quickly hands you") || held.is_some() {
            let Some(id) = held else {
                return self.end(true);
            };
            self.pass = Some(id.to_owned());
            self.at = At::LookedAtNew;
            return Next::Ask(format!("look #{id}"), DESCRIBED);
        }
        if seen.answered("don't have enough") {
            let fetch = crate::settings::on(&seen.walker.settings, crate::settings::GET_SILVERS);
            if fetch && !std::mem::replace(&mut self.banked, true) {
                self.at = At::ToBank(0);
                return self.bank(seen);
            }
            return self.end(false);
        }
        // Quoted a price: ask again, but only the once.
        if seen.answered("says to you") && asked < 2 {
            return self.ask(asked);
        }
        // Nobody answered the asking: not done, or the replan buys again.
        self.end(!seen.answer.is_empty())
    }

    /// The next move of a walk, or `None` at its end.
    fn walk(&mut self, dirs: &[&str], index: usize, at: fn(usize) -> At) -> Option<Next> {
        let dir = dirs.get(index)?;
        self.at = at(index + 1);
        Some(Next::Go((*dir).to_owned()))
    }

    /// To the bank, the withdrawal, and back to the clerk.
    fn bank(&mut self, seen: &Seen<'_>) -> Next {
        let Some(from) = self.from else {
            return self.end(false);
        };
        let walked = match self.at {
            At::ToBank(index) => self.walk(from.to_bank, index, At::ToBank),
            At::FromBank(index) => self.walk(from.from_bank, index, At::FromBank),
            _ => self.walk(from.from_bank, 0, At::FromBank),
        };
        match (walked, self.at) {
            (Some(next), _) => next,
            (None, At::ToBank(_)) => {
                self.at = At::Withdrew;
                Next::Put("withdraw 5000".to_owned())
            }
            (None, _) => self.arrive(seen),
        }
    }

    fn arrive(&mut self, seen: &Seen<'_>) -> Next {
        let hiding = ["hidden", "invisible"]
            .iter()
            .any(|flag| seen.walker.flags.get(*flag) == Some(&true));
        if hiding {
            self.at = At::Unhidden;
            return Next::Put("unhide".to_owned());
        }
        self.ask(0)
    }

    fn start(&mut self, seen: &Seen<'_>) -> Next {
        let (Some(name), Some(_), Some(_)) = (
            seen.walker.settings.get(crate::settings::DAY_PASS_SACK),
            self.from,
            self.to,
        ) else {
            return Next::Failed;
        };
        self.sack =
            sack_in(seen.state, name).map_or_else(|| format!("my {name}"), |id| format!("#{id}"));
        // A pass remembered and still good is got by its id, from wherever
        // it is: no look in the sack.
        let now = seen.state.game_time().map(i64::from);
        let known = self.flag().and_then(|flag| {
            let memory = seen.walker.memories.get(&flag)?;
            remembered(memory, now).map(str::to_owned)
        });
        if let Some(id) = known {
            self.pass = Some(id.clone());
            self.remembered = Some(id);
            self.hands_emptied = true;
            self.at = At::Emptied;
            return Next::Steps(vec![step(Action::EmptyHands)]);
        }
        self.at = At::LookedIn(false);
        Next::Ask(format!("look in {}", self.sack), LOOKED_IN)
    }
}

/// Find the sack among what is worn, four ways, in order: by noun, by whole
/// name, by the end of the name, and by its words in order within the name.
pub(in crate::walk) fn sack_in(state: &GameState, named: &str) -> Option<String> {
    let lower = named.to_lowercase();
    let worn = || state.inventory_snapshot.on_person();
    let in_order = |name: &str| {
        let name = name.to_lowercase();
        let mut from = 0;
        lower.split(' ').all(|word| {
            name.get(from..)
                .and_then(|rest| rest.find(word))
                .is_some_and(|found| {
                    from += found + word.len();
                    true
                })
        })
    };
    worn()
        .find(|item| item.noun == named)
        .or_else(|| worn().find(|item| item.name == named))
        .or_else(|| worn().find(|item| item.name.to_lowercase().ends_with(&lower)))
        .or_else(|| worn().find(|item| in_order(&item.name)))
        .map(|item| item.id.clone())
}

impl Solver for DayPass {
    fn next(&mut self, seen: &Seen<'_>) -> Next {
        let from = self.from;
        match self.at {
            At::Start => self.start(seen),
            At::LookedIn(tried) => {
                // Unanswered, the look says nothing of what is in the sack:
                // a pass is not bought on the strength of it.
                if !super::holds(seen.answer, LOOKED_IN) {
                    return self.end(false);
                }
                if seen.answered("closed") {
                    if tried {
                        // Still shut: what is in it is not known.
                        return self.end(false);
                    }
                    self.at = At::Opened;
                    return Next::Put(format!("open {}", self.sack));
                }
                self.passes = passes_in(seen.answer);
                self.at = At::Emptied;
                // Emptied once only: a second emptying would owe back
                // nothing.
                if std::mem::replace(&mut self.hands_emptied, true) {
                    return self.look_at(0, seen);
                }
                Next::Steps(vec![step(Action::EmptyHands)])
            }
            At::Opened => {
                self.opened_sack = seen.answered("You open");
                self.at = At::LookedIn(true);
                Next::Ask(format!("look in {}", self.sack), LOOKED_IN)
            }
            At::Emptied => self.look_at(0, seen),
            At::Read(index) => self.read(index, seen),
            At::Dropped(index) => self.look_at(index + 1, seen),
            // The remembered pass did not come to hand: forgotten, and the
            // sack looked in as before.
            At::Got if self.remembered.is_some() && !in_hand(seen, self.remembered.as_deref()) => {
                self.remembered = None;
                self.pass = None;
                if let Some(flag) = self.flag() {
                    self.notes.push(Action::Forget(flag));
                }
                self.at = At::LookedIn(false);
                Next::Ask(format!("look in {}", self.sack), LOOKED_IN)
            }
            At::Got | At::SteppedBack => match &self.pass {
                Some(id) => {
                    self.at = At::Raised;
                    Next::Put(format!("raise #{id}"))
                }
                None => self.end(true),
            },
            At::Raised => {
                self.at = At::PutBack;
                Next::Put(self.put_away())
            }
            // A remembered pass skips the look that would have found the
            // sack shut: shut, it is opened, the pass put in, and the sack
            // shut again at the end.
            At::PutBack
                if !self.opened_sack
                    && seen.answered("closed")
                    && in_hand(seen, self.pass.as_deref()) =>
            {
                self.opened_sack = true;
                self.at = At::Reopened;
                Next::Put(format!("open {}", self.sack))
            }
            At::Reopened => {
                self.at = At::Ending(true);
                Next::Put(self.put_away())
            }
            At::PutBack => self.end(true),
            // A move of the bank walk failed: the walker is on the way,
            // at neither end of the exit. Failed, so the exit is banned,
            // rather than Done, which would only plan the trip again.
            At::Clerk | At::ToBank(_) | At::FromBank(_) if !seen.ok => self.end(false),
            At::Clerk => self.arrive(seen),
            At::Unhidden => self.ask(0),
            // The first asking is only quoted a price.
            At::Asked(1) if !self.banked => self.ask(1),
            At::Asked(asked) => self.asked(asked, seen),
            At::ToBank(_) | At::Withdrew | At::FromBank(_) => self.bank(seen),
            At::LookedAtNew => {
                if let Some(id) = self.pass.clone() {
                    let now = seen.state.game_time().map(i64::from);
                    self.note(&id, seen.answer, now);
                }
                self.at = At::SteppedBack;
                Next::Go(from.map_or("", |town| town.step_back).to_owned())
            }
            At::Ending(done) => self.end(done),
        }
    }
}

#[cfg(test)]
mod tests;
