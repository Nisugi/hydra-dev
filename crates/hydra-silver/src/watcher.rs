//! Lines in, transactions heard out.
//!
//! A line reaches the watcher as the runs of text the parser cut it into;
//! it is assembled here and read when the line ends, with the ids of the
//! objects it linked. The `withdraw` line typed is kept, so the note the
//! teller writes for it, which states no amount, is recorded for the amount
//! asked.
//!
//! Coin piles are followed across the household ([`Piles`]): a search or
//! mug of this character's that states silver is waited on, and the coins
//! the room then shows that it did not show before are that pile, born as
//! this character's. A pile this character picks up, by hand or by the
//! fossil charm, is then this character's own (nothing more to record: the
//! search already did), another household character's (recorded as picked
//! up, with the finder named, not as new silver), or unknown (the charm's
//! line states what it held; a hand pickup states nothing).

use std::collections::HashSet;

use hydra_ledger::{Stamp, Transaction, TransactionKind, Who};
use hydra_net::eastern;
use hydra_protocol::frame::{LinkKind, TextFrame};
use hydra_protocol::runs::Runs;

use crate::parse;
use crate::piles::Piles;

/// The noun of a pile of coins on the ground.
const COINS: &str = "coins";

/// A transaction heard, before it has a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// What moved.
    pub kind: TransactionKind,
    /// How much.
    pub amount: i64,
    /// The shop or person on the other side, when the line names them.
    pub party: Option<String>,
    /// Whose search or mug dropped what was picked up, when another's.
    pub found_by: Option<String>,
    /// The line that stated it, whole.
    pub line: String,
}

impl Heard {
    /// The ledger's row for it, heard at `stamp` by `who`, on the Eastern
    /// day `stamp` falls in.
    #[must_use]
    pub fn at(self, who: &Who, stamp: Stamp) -> Transaction {
        Transaction {
            who: who.clone(),
            stamp,
            day: eastern::format(eastern::date(stamp.at)),
            kind: self.kind,
            amount: self.amount,
            party: self.party,
            found_by: self.found_by,
            line: self.line,
        }
    }
}

/// Hears one character's lines, and the lines typed, and notes each
/// transaction.
#[derive(Debug)]
pub struct Watcher<'a> {
    /// Whose lines.
    who: Who,
    /// The piles the household knows.
    piles: &'a Piles,
    /// The line being assembled.
    line: String,
    /// The coins linked in the line being assembled, by id.
    coins_linked: Vec<String>,
    /// The amount the last `withdraw` typed asked for, until a note is
    /// written for it.
    asked: Option<i64>,
    /// Silver a search or mug of this character's just stated, until the
    /// room shows the pile it dropped.
    dropped: Option<i64>,
    /// The coin piles the room showed last, by id.
    coins_in_room: HashSet<String>,
}

impl<'a> Watcher<'a> {
    /// A watcher of `who`'s lines that has heard nothing.
    #[must_use]
    pub fn new(who: Who, piles: &'a Piles) -> Self {
        Self {
            who,
            piles,
            line: String::new(),
            coins_linked: Vec::new(),
            asked: None,
            dropped: None,
            coins_in_room: HashSet::new(),
        }
    }

    /// A line typed to the game. A `withdraw` is remembered for the note
    /// that may answer it.
    pub fn typed(&mut self, line: &str) {
        if let Some(amount) = parse::withdraw_typed(line) {
            self.asked = Some(amount);
        }
    }

    /// One run of text. The transactions it stated, when this run ended a
    /// line that stated any.
    pub fn hear(&mut self, text: &TextFrame) -> Vec<Heard> {
        self.line.push_str(&text.content);
        if let Some(link) = &text.link
            && let LinkKind::Exist { id, noun } = &link.kind
            && noun == COINS
        {
            self.coins_linked.push(id.clone());
        }
        if !text.ends_line {
            return Vec::new();
        }
        let line = std::mem::take(&mut self.line);
        let coins = std::mem::take(&mut self.coins_linked);
        self.hear_line(&line, &coins)
    }

    /// One whole line, with the ids of the coin piles it linked. The
    /// transactions it stated.
    pub fn hear_line(&mut self, line: &str, coins: &[String]) -> Vec<Heard> {
        let line = line.trim();
        if parse::is_hand_pickup(line) {
            return coins
                .first()
                .and_then(|id| self.picked(id, line, None))
                .into_iter()
                .collect();
        }
        let mut heard: Vec<Heard> = Vec::new();
        for stated in parse::line(line) {
            if stated.kind == TransactionKind::Found && stated.drops_pile {
                self.dropped = Some(stated.amount);
            }
            if stated.party.as_deref() == Some(parse::CHARM)
                && let Some(id) = coins.first()
            {
                heard.extend(self.picked(id, line, Some(stated.amount)));
                continue;
            }
            heard.push(Heard {
                kind: stated.kind,
                amount: stated.amount,
                party: stated.party,
                found_by: None,
                line: line.to_owned(),
            });
        }
        if parse::is_note_withdrawal(line)
            && let Some(amount) = self.asked.take()
        {
            heard.insert(
                0,
                Heard {
                    kind: TransactionKind::Withdrawal,
                    amount,
                    party: None,
                    found_by: None,
                    line: line.to_owned(),
                },
            );
        }
        heard
    }

    /// The room's objects as the game now shows them. A pile of coins shown
    /// for the first time right after a search or mug of this character's
    /// is the pile it dropped.
    pub fn room_objects(&mut self, body: &Runs) {
        let now: HashSet<String> = body
            .objects()
            .filter_map(|link| match &link.kind {
                LinkKind::Exist { id, noun } if noun == COINS => Some(id.clone()),
                _ => None,
            })
            .collect();
        if let Some(amount) = self.dropped {
            let mut fresh = now.difference(&self.coins_in_room);
            if let Some(id) = fresh.next() {
                self.piles.born(id, &self.who, amount);
                self.dropped = None;
            }
        }
        self.coins_in_room = now;
    }

    /// The pile `id` picked up, by hand or by the charm, which `stated` what
    /// it held when it did: what to record, if anything.
    fn picked(&mut self, id: &str, line: &str, stated: Option<i64>) -> Option<Heard> {
        match self.piles.taken(id) {
            Some(birth) if birth.who == self.who => None,
            Some(birth) => Some(Heard {
                kind: TransactionKind::Picked,
                amount: stated.unwrap_or(birth.amount),
                party: stated.map(|_| parse::CHARM.to_owned()),
                found_by: Some(birth.who.character),
                line: line.to_owned(),
            }),
            None => stated.map(|amount| Heard {
                kind: TransactionKind::Found,
                amount,
                party: Some(parse::CHARM.to_owned()),
                found_by: None,
                line: line.to_owned(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use hydra_protocol::frame::{Link, Style};
    use hydra_protocol::runs::Run;

    use super::*;

    fn run(content: &str, ends_line: bool) -> TextFrame {
        TextFrame {
            content: content.to_owned(),
            stream: String::new(),
            style: Style::default(),
            link: None,
            inner_link: None,
            ends_line,
        }
    }

    fn coins(id: &str) -> Link {
        Link {
            kind: LinkKind::Exist {
                id: id.to_owned(),
                noun: "coins".to_owned(),
            },
            text: "some silver coins".to_owned(),
            coord: None,
        }
    }

    fn room_with(ids: &[&str]) -> Runs {
        Runs {
            runs: ids
                .iter()
                .map(|id| Run {
                    text: "some silver coins".to_owned(),
                    style: Style::default(),
                    link: Some(coins(id)),
                    inner_link: None,
                })
                .collect(),
        }
    }

    const CHARM_LINE: &str = "You summon a swarm of corpse flies from your silvery fossil charm, which takes off in search of silvers.  They locate a stack of 686 coins on the ground, reclaiming them and returning to you.  The corpse flies retreat back inside the charm.";

    #[test]
    fn a_line_split_across_runs_is_read_whole() {
        let piles = Piles::default();
        let mut watcher = Watcher::new(Who::new("prime", "Nisugi"), &piles);
        assert!(
            watcher
                .hear(&run("You deposit 7,800 silvers into ", false))
                .is_empty()
        );
        let heard = watcher.hear(&run("your account.  The teller nods.", true));
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].kind, TransactionKind::Deposit);
        assert_eq!(heard[0].amount, 7800);
        assert_eq!(
            heard[0].line,
            "You deposit 7,800 silvers into your account.  The teller nods."
        );
    }

    #[test]
    fn a_note_is_recorded_for_the_withdraw_typed() {
        let bond = "The teller purses her lips and says, \"Hmm, we will have to give you a Northwatch bond note for that amount.\"  The teller makes some marks on a blank note and hands it to you, saying \"That is a 50 silver surcharge.  Have a nice day.\"";
        let piles = Piles::default();
        let mut watcher = Watcher::new(Who::new("prime", "Nisugi"), &piles);
        watcher.typed("withdraw 5139");
        let heard = watcher.hear_line(bond, &[]);
        assert_eq!(
            heard.iter().map(|h| (h.kind, h.amount)).collect::<Vec<_>>(),
            vec![
                (TransactionKind::Withdrawal, 5139),
                (TransactionKind::Fee, 50)
            ]
        );
        // The withdraw is spent: a second note with none asked is its fee alone.
        let again = watcher.hear_line(bond, &[]);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].kind, TransactionKind::Fee);
    }

    #[test]
    fn another_s_search_dropped_the_pile_this_charm_took() {
        let piles = Piles::default();
        let zoleta = Who::new("prime", "Zoleta");
        let nisugi = Who::new("prime", "Nisugi");
        let mut hers = Watcher::new(zoleta.clone(), &piles);
        let mut his = Watcher::new(nisugi, &piles);
        hers.room_objects(&room_with(&["1"]));
        let found = hers.hear_line("He had 686 silvers on him.", &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, TransactionKind::Found);
        hers.room_objects(&room_with(&["1", "892676299"]));
        let picked = his.hear_line(CHARM_LINE, &["892676299".to_owned()]);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].kind, TransactionKind::Picked);
        assert_eq!(picked[0].amount, 686);
        assert_eq!(picked[0].found_by.as_deref(), Some("Zoleta"));
        assert_eq!(picked[0].party.as_deref(), Some("charm"));
    }

    #[test]
    fn one_s_own_pile_is_counted_once_and_a_stranger_s_by_the_charm() {
        let piles = Piles::default();
        let mut own = Watcher::new(Who::new("prime", "Nisugi"), &piles);
        own.room_objects(&room_with(&[]));
        assert_eq!(own.hear_line("She had 450 silvers on her.", &[]).len(), 1);
        own.room_objects(&room_with(&["7"]));
        assert!(own.hear_line(CHARM_LINE, &["7".to_owned()]).is_empty());
        let stranger = own.hear_line(CHARM_LINE, &["8".to_owned()]);
        assert_eq!(stranger.len(), 1);
        assert_eq!(stranger[0].kind, TransactionKind::Found);
        assert_eq!(stranger[0].amount, 686);
        assert_eq!(stranger[0].found_by, None);
    }

    #[test]
    fn a_hand_pickup_counts_only_a_household_pile() {
        let piles = Piles::default();
        let monstr = Who::new("prime", "Monstr");
        let mut theirs = Watcher::new(monstr, &piles);
        let mut his = Watcher::new(Who::new("prime", "Nisugi"), &piles);
        theirs.room_objects(&room_with(&[]));
        let mugged = theirs.hear_line("You rifle her pockets and discover 311 silvers!", &[]);
        assert_eq!(mugged[0].kind, TransactionKind::Found);
        assert_eq!(mugged[0].party.as_deref(), Some("mug"));
        theirs.room_objects(&room_with(&["55"]));
        let picked = his.hear_line("You pick up some silver coins.", &["55".to_owned()]);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].kind, TransactionKind::Picked);
        assert_eq!(picked[0].amount, 311);
        assert_eq!(picked[0].found_by.as_deref(), Some("Monstr"));
        assert!(
            his.hear_line("You pick up some silver coins.", &["56".to_owned()])
                .is_empty()
        );
    }

    #[test]
    fn a_heard_row_falls_on_the_eastern_day() {
        let heard = Heard {
            kind: TransactionKind::Bounty,
            amount: 1609,
            party: None,
            found_by: None,
            line: "[You have earned 1609 bounty points, 770 experience points, and 1983 silver.]"
                .to_owned(),
        };
        let who = Who::new("prime", "Nisugi");
        // 1760000001 is 2025-10-09 08:53:21Z, the 9th Eastern.
        let row = heard.at(
            &who,
            Stamp {
                at: 1_760_000_001,
                game_time: None,
            },
        );
        assert_eq!(row.day, "2025-10-09");
        assert_eq!(row.amount, 1609);
        assert_eq!(row.who, who);
    }
}
