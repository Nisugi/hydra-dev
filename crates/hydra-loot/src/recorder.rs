//! Each loot event the model read, written as rows against its items.
//!
//! The keeper ([`Identity`]) turns every id in an event into an item row,
//! made on first sight, so an item found on a creature, appraised at a
//! shop and sold is one item in every row. The rows go in `loot_events`,
//! one an event, and one more per item found.

use hydra_ledger::{Error, Ledger, Who};
use hydra_model::state::loot::{ItemRef, LootEvent};
use rusqlite::params;

use crate::identity::{Identity, ItemId};

/// One character's loot recorder.
#[derive(Debug)]
pub struct Recorder {
    keeper: Identity,
    who: Who,
}

/// One `loot_events` row before it is written.
#[derive(Debug, Default, Clone, Copy)]
struct Row<'a> {
    /// `searched`, `mugged`, `found`, `box_opened`, `box_coins`,
    /// `appraised`, `sold`.
    kind: &'a str,
    /// The item it is about, when it is about one.
    item: Option<ItemId>,
    /// The creature, box or shop it concerns, by name.
    subject: Option<&'a str>,
    /// The creature's or box's id, when the subject has one.
    exist: Option<&'a str>,
    /// The silver: found, gathered, offered or paid.
    amount: Option<i64>,
    /// What a shop said an item is worth, beyond its offer.
    worth: Option<i64>,
}

/// An object's name as a subject: its name, or its noun when the game gave
/// no name (a box opened is known by its window's title alone).
fn named(object: &ItemRef) -> &str {
    if object.name.is_empty() {
        &object.noun
    } else {
        &object.name
    }
}

impl Recorder {
    /// A recorder for `who`, writing to `ledger`.
    ///
    /// # Errors
    ///
    /// The ledger cannot be opened for writing.
    pub fn open(ledger: &Ledger, who: Who) -> Result<Self, Error> {
        Ok(Self {
            keeper: Identity::open(ledger, who.clone())?,
            who,
        })
    }

    /// The event, heard at `at`, written.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn record(&mut self, event: &LootEvent, at: i64) -> Result<(), Error> {
        match event {
            LootEvent::Searched {
                creature,
                silver,
                items,
            } => {
                self.insert(
                    Row {
                        kind: "searched",
                        subject: Some(named(creature)),
                        exist: Some(&creature.id),
                        amount: *silver,
                        ..Row::default()
                    },
                    at,
                )?;
                self.found(items, creature, at)
            }
            LootEvent::Mugged { creature, silver } => self.insert(
                Row {
                    kind: "mugged",
                    subject: Some(named(creature)),
                    exist: Some(&creature.id),
                    amount: *silver,
                    ..Row::default()
                },
                at,
            ),
            LootEvent::BoxOpened { container, items } => {
                let id = self.item(container, at)?;
                self.insert(
                    Row {
                        kind: "box_opened",
                        item: Some(id),
                        subject: Some(named(container)),
                        exist: Some(&container.id),
                        ..Row::default()
                    },
                    at,
                )?;
                self.found(items, container, at)
            }
            LootEvent::BoxCoins { container, silver } => {
                let id = self.item(container, at)?;
                self.insert(
                    Row {
                        kind: "box_coins",
                        item: Some(id),
                        subject: Some(named(container)),
                        exist: Some(&container.id),
                        amount: Some(*silver),
                        ..Row::default()
                    },
                    at,
                )
            }
            LootEvent::Appraised {
                item,
                worth,
                offered,
                shop,
            } => {
                let id = self.item(item, at)?;
                self.insert(
                    Row {
                        kind: "appraised",
                        item: Some(id),
                        subject: Some(shop),
                        amount: Some(*offered),
                        worth: *worth,
                        ..Row::default()
                    },
                    at,
                )
            }
            LootEvent::Sold { item, silver, shop } => {
                let id = self.item(item, at)?;
                self.insert(
                    Row {
                        kind: "sold",
                        item: Some(id),
                        subject: Some(shop),
                        amount: Some(*silver),
                        ..Row::default()
                    },
                    at,
                )
            }
        }
    }

    /// The session's ids are over: a new connection names everything anew.
    pub fn session_ended(&mut self) {
        self.keeper.session_ended();
    }

    /// Each of `items` found on or in `from`: its row, and a `found` event.
    fn found(&mut self, items: &[ItemRef], from: &ItemRef, at: i64) -> Result<(), Error> {
        for item in items {
            let id = self.item(item, at)?;
            self.insert(
                Row {
                    kind: "found",
                    item: Some(id),
                    subject: Some(named(from)),
                    exist: Some(&from.id),
                    ..Row::default()
                },
                at,
            )?;
        }
        Ok(())
    }

    /// The item row for `item`, seen at `at`.
    fn item(&mut self, item: &ItemRef, at: i64) -> Result<ItemId, Error> {
        self.keeper.item(&item.id, named(item), &item.noun, at)
    }

    fn insert(&self, row: Row<'_>, at: i64) -> Result<(), Error> {
        self.keeper.connection().execute(
            "INSERT INTO loot_events (at, instance, character, kind, item_id, subject, exist,
                amount, worth)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                at,
                self.who.instance,
                self.who.character,
                row.kind,
                row.item.map(|id| id.0),
                row.subject,
                row.exist,
                row.amount,
                row.worth,
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row read back: kind, item, subject, amount.
    type Read = (String, Option<i64>, Option<String>, Option<i64>);

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("hydra-loot-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn file(&self) -> std::path::PathBuf {
            self.0.join("hydra.db")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn item(id: &str, name: &str, noun: &str) -> ItemRef {
        ItemRef {
            id: id.to_owned(),
            name: name.to_owned(),
            noun: noun.to_owned(),
        }
    }

    fn rows(ledger: &Ledger) -> Vec<Read> {
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        let mut stmt = conn
            .prepare("SELECT kind, item_id, subject, amount FROM loot_events ORDER BY id")
            .unwrap_or_else(|e| panic!("{e}"));
        stmt.query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap_or_else(|e| panic!("{e}"))
        .map(|row| row.unwrap_or_else(|e| panic!("{e}")))
        .collect()
    }

    fn row(kind: &str, item: Option<i64>, subject: &str, amount: Option<i64>) -> Read {
        (kind.to_owned(), item, Some(subject.to_owned()), amount)
    }

    #[test]
    fn an_item_found_appraised_and_sold_is_one_item() {
        let scratch = Scratch::new("recorder");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let mut recorder =
            Recorder::open(&ledger, Who::new("prime", "Zoleta")).unwrap_or_else(|e| panic!("{e}"));
        let ruby = item("892682691", "flickering snowfire ruby", "ruby");
        let shop = "The jeweler Etaenia";
        for (event, at) in [
            (
                LootEvent::Searched {
                    creature: item("892673796", "gigas berserker", "berserker"),
                    silver: Some(563),
                    items: vec![ruby.clone()],
                },
                100,
            ),
            (
                LootEvent::Appraised {
                    item: ruby.clone(),
                    worth: None,
                    offered: 4000,
                    shop: shop.to_owned(),
                },
                200,
            ),
            (
                LootEvent::Sold {
                    item: ruby,
                    silver: 4000,
                    shop: shop.to_owned(),
                },
                300,
            ),
        ] {
            recorder
                .record(&event, at)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        let items: i64 = conn
            .query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(items, 1, "the ruby is one item");
        assert_eq!(
            rows(&ledger),
            vec![
                row("searched", None, "gigas berserker", Some(563)),
                row("found", Some(1), "gigas berserker", None),
                row("appraised", Some(1), shop, Some(4000)),
                row("sold", Some(1), shop, Some(4000)),
            ]
        );
    }

    #[test]
    fn a_box_is_an_item_its_contents_found_in_it() {
        let scratch = Scratch::new("box");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let mut recorder =
            Recorder::open(&ledger, Who::new("prime", "Nisugi")).unwrap_or_else(|e| panic!("{e}"));
        let trunk = item("687814376", "", "trunk");
        recorder
            .record(
                &LootEvent::BoxOpened {
                    container: trunk.clone(),
                    items: vec![item("687814389", "miniature sorcerer figurine", "figurine")],
                },
                100,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        recorder
            .record(
                &LootEvent::BoxCoins {
                    container: trunk,
                    silver: 1576,
                },
                101,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            rows(&ledger),
            vec![
                row("box_opened", Some(1), "trunk", None),
                row("found", Some(2), "trunk", None),
                row("box_coins", Some(1), "trunk", Some(1576)),
            ]
        );
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        let name: String = conn
            .query_row("SELECT name FROM items WHERE id = 1", [], |row| row.get(0))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(name, "trunk", "a box named by nothing but its noun");
    }
}
