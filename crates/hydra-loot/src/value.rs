//! What an item was worth before the shop's bonus, and the loot cap
//! figured from it.
//!
//! The game thins loot per account, by the searcher's searches, whoever
//! sells. So every item is credited to its finder, the finder's account is
//! the cap's unit, and a sale only says where the value was realised.
//!
//! An item's own value is read off its own lines, the first rule that
//! fits:
//!
//! 1. an ingot or another no-bonus type: sold or appraised as is;
//! 2. a gem: the loresong's value before any purify, else the gem shop's;
//!    a skin or a bundle: what it was appraised at by hand;
//! 3. the gem shop refused it as too valuable: the pawn cap;
//! 4. appraised and unsold: the cap when the appraisal reaches it, else
//!    the appraisal with the bonus divided out;
//! 5. sold: the cap when sold at exactly the cap, else the sale with the
//!    bonus divided out;
//! 6. nothing of its own: the price book's figure for its name, learned
//!    from every value the rules above established in the household;
//! 7. not in the book: unvalued.
//!
//! A box is worth what came out of it, coins and contents, and the book
//! keeps an average by the box's noun for a box not yet opened. A skin's
//! book value is rough: the furrier's price falls with the character's own
//! cap and with the sell pressure on that creature's skin.

use std::collections::{BTreeMap, HashMap};

use hydra_ledger::Error;
use rusqlite::{Connection, params};

/// The most the pawnshop pays for anything, in every town.
pub const PAWN_CAP: i64 = 25_000;

/// Types the trading bonus does not touch: sold for what they are worth.
const NO_BONUS: &[&str] = &["ingot"];

/// Where an item's value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// A loresong's value.
    Loresong,
    /// The gem shop's appraisal.
    GemAppraisal,
    /// The gem shop refused it as too valuable: the pawn cap.
    Refused,
    /// A shop's appraisal, the bonus divided out.
    Appraisal,
    /// A sale, the bonus divided out.
    Sale,
    /// What came out of it: a box's coins and contents.
    Contents,
    /// The price book's figure for its name.
    Book,
    /// Nothing known.
    Unvalued,
}

impl Basis {
    /// Whether the value is the item's own, not the book's.
    #[must_use]
    pub const fn is_own(self) -> bool {
        !matches!(self, Self::Book | Self::Unvalued)
    }

    /// In a word.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Loresong => "loresong",
            Self::GemAppraisal => "gem shop",
            Self::Refused => "refused, the cap",
            Self::Appraisal => "appraisal",
            Self::Sale => "sale",
            Self::Contents => "contents",
            Self::Book => "book",
            Self::Unvalued => "unvalued",
        }
    }
}

/// One event of an item, as the valuation reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ev {
    kind: String,
    amount: Option<i64>,
    worth: Option<i64>,
    bonus: Option<i64>,
    shop_kind: Option<String>,
    at: i64,
}

/// One item, valued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its row.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its noun.
    pub noun: String,
    /// Its type.
    pub kind: String,
    /// Who found it: the character whose sight made the row.
    pub finder: String,
    /// When it was first seen.
    pub first_seen: i64,
    /// Its value before any bonus, when one is known, and where from.
    pub value: Option<i64>,
    /// Where the value came from.
    pub basis: Basis,
    /// What it sold for, in all, as paid.
    pub sold: i64,
    /// When it sold, the last time.
    pub sold_at: Option<i64>,
    /// Whether it was opened: a box.
    pub opened: bool,
}

/// The price book's entry for a name: the average of the own values
/// established, how many, and the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Entry {
    /// The values' sum.
    pub sum: i64,
    /// How many values.
    pub count: i64,
    /// The last value's moment.
    pub last_at: i64,
}

impl Entry {
    /// The average.
    #[must_use]
    pub fn average(&self) -> i64 {
        if self.count == 0 {
            0
        } else {
            self.sum / self.count
        }
    }
}

/// Every item of an instance valued, and the book learned from them.
#[derive(Debug, Default)]
pub struct Valuation {
    /// The items, by row id.
    pub items: Vec<Item>,
    /// The book: a key ([`Valuation::key`]) to its entry.
    pub book: BTreeMap<String, Entry>,
    /// Each character's account, from the latest facts row; a character
    /// with none is not here.
    pub accounts: HashMap<String, String>,
}

/// An amount with a bonus in percent divided out, rounded.
#[must_use]
pub fn base(amount: i64, bonus: Option<i64>) -> i64 {
    match bonus {
        Some(bonus) if bonus > 0 => {
            let scaled = amount * 100 * 2 + (100 + bonus);
            scaled / (2 * (100 + bonus))
        }
        _ => amount,
    }
}

/// An item's own value from its events, by the rules, with where from.
fn own_value(kind: &str, events: &[Ev]) -> (Option<i64>, Basis) {
    let sold = events.iter().rfind(|e| e.kind == "sold");
    let appraised = |shop: Option<&str>| {
        events
            .iter()
            .filter(|e| e.kind == "appraised")
            .filter(|e| shop.is_none_or(|shop| e.shop_kind.as_deref() == Some(shop)))
            .filter_map(|e| e.worth.or(e.amount).map(|v| (v, e.bonus)))
            .max_by_key(|(v, _)| *v)
    };
    if NO_BONUS.contains(&kind) {
        if let Some(sale) = sold.and_then(|e| e.amount) {
            return (Some(sale), Basis::Sale);
        }
        if let Some((v, _)) = appraised(None) {
            return (Some(v), Basis::Appraisal);
        }
        return (None, Basis::Unvalued);
    }
    if kind == "gem" {
        if let Some(sung) = events
            .iter()
            .find(|e| e.kind == "loresong")
            .and_then(|e| e.amount)
        {
            return (Some(sung), Basis::Loresong);
        }
        if let Some((v, _)) = appraised(Some("gem")) {
            return (Some(v), Basis::GemAppraisal);
        }
    }
    if kind == "skin"
        && let Some(by_hand) = events
            .iter()
            .filter(|e| e.kind == "skin_appraised" || e.kind == "bundle_valued")
            .filter_map(|e| e.worth)
            .max()
    {
        return (Some(by_hand), Basis::Appraisal);
    }
    if events.iter().any(|e| e.kind == "gem_refused") {
        return (Some(PAWN_CAP), Basis::Refused);
    }
    match sold.and_then(|e| e.amount.map(|a| (a, e.bonus))) {
        Some((amount, _)) if amount == PAWN_CAP => (Some(PAWN_CAP), Basis::Sale),
        Some((amount, bonus)) => (Some(base(amount, bonus)), Basis::Sale),
        None => match appraised(None) {
            Some((v, _)) if v >= PAWN_CAP => (Some(PAWN_CAP), Basis::Appraisal),
            Some((v, bonus)) => (Some(base(v, bonus)), Basis::Appraisal),
            None => (None, Basis::Unvalued),
        },
    }
}

impl Valuation {
    /// The book's key for an item: a box by its noun, anything else by its
    /// name, lowercased.
    #[must_use]
    pub fn key(kind: &str, name: &str, noun: &str) -> String {
        if kind == "box" {
            format!("box:{}", noun.to_ascii_lowercase())
        } else {
            name.to_ascii_lowercase()
        }
    }

    /// Every item of `instance` valued, the book learned from the values
    /// the rules established, and each character's account.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn of(conn: &Connection, instance: &str) -> Result<Self, Error> {
        let mut items = Self::load_items(conn, instance)?;
        let (events, contents) = Self::load_events(conn, instance)?;
        let mut book: BTreeMap<String, Entry> = BTreeMap::new();
        Self::value_each(&mut items, &events, &mut book);
        Self::value_boxes(&mut items, &events, &contents, &mut book);
        let accounts: HashMap<String, String> = conn
            .prepare_cached(
                "SELECT character, account FROM character_facts
                 WHERE instance = ?1 AND account IS NOT NULL ORDER BY id",
            )?
            .query_map(params![instance], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<(String, String)>, _>>()?
            .into_iter()
            .collect();
        Ok(Self {
            items,
            book,
            accounts,
        })
    }

    /// Every item row of `instance`, unvalued yet.
    fn load_items(conn: &Connection, instance: &str) -> Result<Vec<Item>, Error> {
        conn.prepare_cached(
            "SELECT id, name, noun, COALESCE(type, 'other'), character, first_seen
             FROM items WHERE instance = ?1 ORDER BY id",
        )?
        .query_map(params![instance], |row| {
            Ok(Item {
                id: row.get(0)?,
                name: row.get(1)?,
                noun: row.get(2)?,
                kind: row.get(3)?,
                finder: row.get(4)?,
                first_seen: row.get(5)?,
                value: None,
                basis: Basis::Unvalued,
                sold: 0,
                sold_at: None,
                opened: false,
            })
        })?
        .collect()
    }

    /// Every item's events, by its row, and each box's contents: the
    /// `found` rows whose `exist` is one of the box's ids, by the box's row.
    #[allow(clippy::type_complexity)]
    fn load_events(
        conn: &Connection,
        instance: &str,
    ) -> Result<(HashMap<i64, Vec<Ev>>, HashMap<i64, Vec<i64>>), Error> {
        let box_ids: HashMap<String, i64> = conn
            .prepare_cached(
                "SELECT item_ids.exist_id, item_ids.item_id FROM item_ids
                 JOIN items ON items.id = item_ids.item_id
                 WHERE items.instance = ?1 AND items.type = 'box'",
            )?
            .query_map(params![instance], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let rows = conn
            .prepare_cached(
                "SELECT item_id, kind, amount, worth, bonus, shop_kind, exist, at
                 FROM loot_events WHERE instance = ?1 AND item_id IS NOT NULL
                 ORDER BY at, id",
            )?
            .query_map(params![instance], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    Ev {
                        kind: row.get(1)?,
                        amount: row.get(2)?,
                        worth: row.get(3)?,
                        bonus: row.get(4)?,
                        shop_kind: row.get(5)?,
                        at: row.get(7)?,
                    },
                    row.get::<_, Option<String>>(6)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut events: HashMap<i64, Vec<Ev>> = HashMap::new();
        let mut contents: HashMap<i64, Vec<i64>> = HashMap::new();
        for (item, ev, exist) in rows {
            if ev.kind == "found"
                && let Some(box_id) = exist.as_deref().and_then(|e| box_ids.get(e))
            {
                contents.entry(*box_id).or_default().push(item);
            }
            events.entry(item).or_default().push(ev);
        }
        Ok((events, contents))
    }

    /// Every item's own value but a box's, the book taught by each, then
    /// the book's figure for what has none of its own.
    fn value_each(
        items: &mut [Item],
        events: &HashMap<i64, Vec<Ev>>,
        book: &mut BTreeMap<String, Entry>,
    ) {
        let none = Vec::new();
        for item in items.iter_mut() {
            let evs = events.get(&item.id).unwrap_or(&none);
            item.sold = evs
                .iter()
                .filter(|e| e.kind == "sold")
                .filter_map(|e| e.amount)
                .sum();
            item.sold_at = evs.iter().rfind(|e| e.kind == "sold").map(|e| e.at);
            item.opened = evs.iter().any(|e| e.kind == "box_opened");
            if item.kind == "box" {
                continue;
            }
            let (value, basis) = own_value(&item.kind, evs);
            item.value = value;
            item.basis = basis;
            if let Some(value) = value {
                let entry = book
                    .entry(Self::key(&item.kind, &item.name, &item.noun))
                    .or_default();
                entry.sum += value;
                entry.count += 1;
                entry.last_at = entry.last_at.max(item.first_seen);
            }
        }
        for item in items.iter_mut() {
            if item.kind != "box"
                && item.value.is_none()
                && let Some(entry) = book.get(&Self::key(&item.kind, &item.name, &item.noun))
            {
                item.value = Some(entry.average());
                item.basis = Basis::Book;
            }
        }
    }

    /// A box opened is its coins and contents, and teaches the book its
    /// noun; a box not yet opened takes the book's figure.
    fn value_boxes(
        items: &mut [Item],
        events: &HashMap<i64, Vec<Ev>>,
        contents: &HashMap<i64, Vec<i64>>,
        book: &mut BTreeMap<String, Entry>,
    ) {
        let none = Vec::new();
        let by_id: HashMap<i64, Option<i64>> =
            items.iter().map(|item| (item.id, item.value)).collect();
        for item in items.iter_mut() {
            if item.kind != "box" || !item.opened {
                continue;
            }
            let evs = events.get(&item.id).unwrap_or(&none);
            let coins: i64 = evs
                .iter()
                .filter(|e| e.kind == "box_coins")
                .filter_map(|e| e.amount)
                .sum();
            let inside: i64 = contents.get(&item.id).map_or(0, |held| {
                held.iter()
                    .filter_map(|id| by_id.get(id).copied().flatten())
                    .sum()
            });
            item.value = Some(coins + inside);
            item.basis = Basis::Contents;
            let entry = book
                .entry(Self::key("box", &item.name, &item.noun))
                .or_default();
            entry.sum += coins + inside;
            entry.count += 1;
            entry.last_at = entry.last_at.max(item.first_seen);
        }
        for item in items.iter_mut() {
            if item.kind == "box"
                && !item.opened
                && let Some(entry) = book.get(&Self::key("box", &item.name, &item.noun))
            {
                item.value = Some(entry.average());
                item.basis = Basis::Book;
            }
        }
    }

    /// The account a character is played on, or nothing known.
    #[must_use]
    pub fn account_of(&self, character: &str) -> Option<&str> {
        self.accounts.get(character).map(String::as_str)
    }

    /// The characters played on `account`, as the ledger knows them, joined
    /// by "&": the name an account goes by in a report, which never prints
    /// the account itself. A key no character is played on is a character
    /// standing in for an account and is its own name.
    #[must_use]
    pub fn played_on(&self, account: &str) -> String {
        let mut names: Vec<&str> = self
            .accounts
            .iter()
            .filter(|(_, a)| a.as_str() == account)
            .map(|(c, _)| c.as_str())
            .collect();
        if names.is_empty() {
            return account.to_owned();
        }
        names.sort_unstable();
        names.join(" & ")
    }

    /// The items first seen in `[from, to)`.
    pub fn seen_in(&self, from: i64, to: i64) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(move |item| item.first_seen >= from && item.first_seen < to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: &str, amount: Option<i64>, bonus: Option<i64>, shop: Option<&str>) -> Ev {
        Ev {
            kind: kind.to_owned(),
            amount,
            worth: None,
            bonus,
            shop_kind: shop.map(str::to_owned),
            at: 0,
        }
    }

    #[test]
    fn a_bonus_is_divided_out() {
        assert_eq!(base(1_170, Some(17)), 1_000);
        assert_eq!(base(1_000, None), 1_000);
        assert_eq!(base(1_000, Some(0)), 1_000);
        assert_eq!(base(1_280, Some(28)), 1_000);
    }

    #[test]
    fn the_rules_in_order() {
        assert_eq!(
            own_value("ingot", &[ev("sold", Some(5_000), Some(20), Some("gem"))]),
            (Some(5_000), Basis::Sale)
        );
        assert_eq!(
            own_value(
                "gem",
                &[
                    ev("loresong", Some(3_000), None, None),
                    ev("sold", Some(3_600), Some(20), Some("gem"))
                ]
            ),
            (Some(3_000), Basis::Loresong)
        );
        assert_eq!(
            own_value(
                "gem",
                &[ev("appraised", Some(2_400), Some(20), Some("gem"))]
            ),
            (Some(2_400), Basis::GemAppraisal)
        );
        assert_eq!(
            own_value("wand", &[ev("gem_refused", None, None, None)]),
            (Some(PAWN_CAP), Basis::Refused)
        );
        let mut by_hand = ev("skin_appraised", None, None, None);
        by_hand.worth = Some(2_100);
        assert_eq!(
            own_value(
                "skin",
                &[by_hand, ev("sold", Some(1_450), Some(17), Some("furrier"))]
            ),
            (Some(2_100), Basis::Appraisal)
        );
        assert_eq!(
            own_value(
                "wand",
                &[ev("appraised", Some(30_000), Some(20), Some("pawn"))]
            ),
            (Some(PAWN_CAP), Basis::Appraisal)
        );
        assert_eq!(
            own_value(
                "wand",
                &[ev("appraised", Some(1_200), Some(20), Some("pawn"))]
            ),
            (Some(1_000), Basis::Appraisal)
        );
        assert_eq!(
            own_value(
                "wand",
                &[
                    ev("appraised", Some(1_200), Some(20), Some("pawn")),
                    ev("sold", Some(1_200), Some(20), Some("pawn"))
                ]
            ),
            (Some(1_000), Basis::Sale)
        );
        assert_eq!(
            own_value(
                "jewelry",
                &[ev("sold", Some(PAWN_CAP), Some(20), Some("pawn"))]
            ),
            (Some(PAWN_CAP), Basis::Sale)
        );
        assert_eq!(
            own_value("wand", &[ev("found", None, None, None)]),
            (None, Basis::Unvalued)
        );
    }

    #[test]
    fn the_book_values_what_has_no_value_of_its_own_and_a_box_is_its_contents() {
        let dir = std::env::temp_dir().join(format!("hydra-loot-value-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ledger =
            hydra_ledger::Ledger::open(dir.join("hydra.db")).unwrap_or_else(|e| panic!("{e}"));
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        conn.execute_batch(
            "INSERT INTO items (id, instance, character, name, noun, first_seen, last_seen, type) VALUES
                (1, 'prime', 'Zoleta', 'smooth amber wand', 'wand', 100, 100, 'wand'),
                (2, 'prime', 'Zoleta', 'smooth amber wand', 'wand', 200, 200, 'wand'),
                (3, 'prime', 'Zoleta', 'iron strongbox', 'strongbox', 300, 300, 'box'),
                (4, 'prime', 'Zoleta', 'blue crystal', 'crystal', 310, 310, 'magic'),
                (5, 'prime', 'Dicate', 'iron strongbox', 'strongbox', 400, 400, 'box'),
                (6, 'prime', 'Dicate', 'odd thing', 'thing', 500, 500, 'other');
             INSERT INTO item_ids (item_id, exist_id, first_seen, last_seen) VALUES
                (3, '33', 300, 300), (5, '55', 400, 400);
             INSERT INTO loot_events (at, instance, character, kind, item_id, subject, exist, amount, worth, bonus, shop_kind) VALUES
                (100, 'prime', 'Zoleta', 'found', 1, 'gigas berserker', '9', NULL, NULL, NULL, NULL),
                (150, 'prime', 'Nisugi', 'sold', 1, 'Cendadric', NULL, 1200, NULL, 20, 'pawn'),
                (200, 'prime', 'Zoleta', 'found', 2, 'gigas berserker', '9', NULL, NULL, NULL, NULL),
                (300, 'prime', 'Zoleta', 'found', 3, 'gigas berserker', '9', NULL, NULL, NULL, NULL),
                (305, 'prime', 'Zoleta', 'box_opened', 3, 'strongbox', '33', NULL, NULL, NULL, NULL),
                (310, 'prime', 'Zoleta', 'found', 4, 'strongbox', '33', NULL, NULL, NULL, NULL),
                (311, 'prime', 'Zoleta', 'box_coins', 3, 'strongbox', '33', 500, NULL, NULL, NULL),
                (350, 'prime', 'Nisugi', 'sold', 4, 'Cendadric', NULL, 240, NULL, 20, 'pawn'),
                (400, 'prime', 'Dicate', 'found', 5, 'gigas skald', '8', NULL, NULL, NULL, NULL);
             INSERT INTO character_facts (at, instance, character, account) VALUES
                (1, 'prime', 'Zoleta', 'second'), (2, 'prime', 'Nisugi', 'nisugi');",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let valued = Valuation::of(&conn, "prime").unwrap_or_else(|e| panic!("{e}"));
        let of = |id: i64| {
            valued
                .items
                .iter()
                .find(|item| item.id == id)
                .unwrap_or_else(|| panic!("item {id}"))
        };
        assert_eq!((of(1).value, of(1).basis), (Some(1_000), Basis::Sale));
        assert_eq!((of(2).value, of(2).basis), (Some(1_000), Basis::Book));
        assert_eq!((of(4).value, of(4).basis), (Some(200), Basis::Sale));
        assert_eq!((of(3).value, of(3).basis), (Some(700), Basis::Contents));
        assert_eq!((of(5).value, of(5).basis), (Some(700), Basis::Book));
        assert_eq!((of(6).value, of(6).basis), (None, Basis::Unvalued));
        assert_eq!(of(1).sold, 1_200);
        assert_eq!(valued.book["smooth amber wand"].count, 1);
        assert_eq!(valued.book["box:strongbox"].average(), 700);
        assert_eq!(valued.account_of("Zoleta"), Some("second"));
        assert_eq!(valued.account_of("Dicate"), None);
        assert_eq!(valued.seen_in(300, 401).count(), 3);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
