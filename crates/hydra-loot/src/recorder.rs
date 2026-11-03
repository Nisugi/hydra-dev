//! Each loot event the model read, written as rows against its items.
//!
//! The keeper ([`Identity`]) turns every id in an event into an item row,
//! made on first sight, so an item found on a creature, appraised at a
//! shop and sold is one item in every row. The rows go in `loot_events`,
//! one an event, and one more per item found.
//!
//! A box dropped at the locksmith pool waits in the recorder's [`Pool`]
//! until the attendant hands it back as a new object; the pool is rebuilt
//! from the rows when the recorder opens, so a relog between the two keeps
//! the link. The inventory asked of the game ([`Recorder::inventory`]) is
//! walked against the one kept from the last ask, so each item carried
//! through a relog keeps its row under its new id, and is then kept in
//! its place.

use hydra_ledger::{Error, Ledger, Who};
use hydra_model::state::loot::{ItemRef, LootEvent};
use rusqlite::params;

use crate::facts::{Context, Facts, shop_kind};
use crate::identity::{Identity, ItemId};
use crate::pool::Pool;
use crate::relog::{Carried, walk};

/// One character's loot recorder.
#[derive(Debug)]
pub struct Recorder {
    keeper: Identity,
    who: Who,
    pool: Pool,
    /// What stands beside the event being recorded: its room, and for a
    /// sale or an appraisal the town and the bonus.
    context: Context,
}

/// One `loot_events` row before it is written.
#[derive(Debug, Default, Clone, Copy)]
struct Row<'a> {
    /// `searched`, `mugged`, `found`, `box_opened`, `box_coins`,
    /// `appraised`, `sold`, `pool_dropped`, `pool_returned`,
    /// `pool_returned_ambiguous`, `dust_found`, `gemstone_found`,
    /// `gemstone_seen`, `legendary_found`, `legendary_seen`, `fled`,
    /// `bauble_smashed`, `skinned`, `skin_failed` (`note` what was ruined),
    /// `loresong` (`amount` the worth, `note` the quality), `purified` and
    /// `shattered` (`note` the outcome), `skin_appraised` and
    /// `bundle_valued` (`worth`, `note` the quality), `bundled` (`exist` the
    /// bundle's id, `subject` the container), `gem_refused`, `worthless`,
    /// `sold_bulk` (the container, `amount` for all), `duplicated` (the
    /// source wand), `ransomed` (`amount` the discount).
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
    /// A word more: what a failed skinning ruined, a loresong's or a
    /// skin's quality, a purify's outcome.
    note: Option<&'a str>,
    /// The kind of shop, by the line's shape, when a sale's or an
    /// appraisal's line said; else the shop's name decides.
    shop_kind: Option<&'static str>,
}

impl<'a> Row<'a> {
    /// The row with its note.
    fn with_note(mut self, note: &'a str) -> Self {
        self.note = (!note.is_empty()).then_some(note);
        self
    }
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
        let keeper = Identity::open(ledger, who.clone())?;
        crate::types::backfill(keeper.connection())?;
        let pool = replayed_pool(&keeper, &who)?;
        Ok(Self {
            keeper,
            who,
            pool,
            context: Context::default(),
        })
    }

    /// The event, heard at `at`, written, with nothing known of where.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn record(&mut self, event: &LootEvent, at: i64) -> Result<(), Error> {
        self.record_in(event, at, &Context::default())
    }

    /// The character's facts at `at`, written when they changed.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn facts(&self, facts: &Facts, at: i64) -> Result<(), Error> {
        facts.record(self.keeper.connection(), &self.who, at)?;
        Ok(())
    }

    /// The event, heard at `at` in `context`, written: every row of it
    /// carries the room, and a sale's or an appraisal's the town, the
    /// bonus and the kind of shop.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn record_in(
        &mut self,
        event: &LootEvent,
        at: i64,
        context: &Context,
    ) -> Result<(), Error> {
        self.context = context.clone();
        let written = self.write(event, at);
        self.context = Context::default();
        written
    }

    /// The event's rows.
    fn write(&mut self, event: &LootEvent, at: i64) -> Result<(), Error> {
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
            LootEvent::Appraised { .. } | LootEvent::Sold { .. } => self.shop(event, at),
            LootEvent::Loresong { .. }
            | LootEvent::Purified { .. }
            | LootEvent::SkinAppraised { .. }
            | LootEvent::BundleValued { .. }
            | LootEvent::Bundled { .. }
            | LootEvent::Refused { .. }
            | LootEvent::Worthless { .. }
            | LootEvent::SoldBulk { .. }
            | LootEvent::Duplicated { .. }
            | LootEvent::Ransomed { .. } => self.valued(event, at),
            LootEvent::PoolDropped { .. }
            | LootEvent::PoolReturned { .. }
            | LootEvent::Skinned { .. }
            | LootEvent::SkinFailed { .. } => self.pool_or_skin(event, at),
            LootEvent::DustFound { .. }
            | LootEvent::GemstoneFound { .. }
            | LootEvent::LegendaryFound { .. }
            | LootEvent::Fled { .. }
            | LootEvent::BaubleSmashed { .. } => self.rare(event, at),
        }
    }

    /// A box left at the pool or handed back, or a creature skinned.
    fn pool_or_skin(&mut self, event: &LootEvent, at: i64) -> Result<(), Error> {
        match event {
            LootEvent::PoolDropped {
                container,
                tip,
                fee,
            } => self.pool_dropped(container, *tip, *fee, at),
            LootEvent::PoolReturned { container } => self.pool_returned(container, at),
            LootEvent::Skinned { creature, yielded } => self.skinned(creature, yielded, at),
            LootEvent::SkinFailed { creature, ruined } => self.insert(
                Row {
                    kind: "skin_failed",
                    subject: Some(named(creature)),
                    exist: Some(&creature.id),
                    worth: None,
                    ..Row::default()
                }
                .with_note(ruined),
                at,
            ),
            _ => Ok(()),
        }
    }

    /// A shop's appraisal or sale: the item's row, and the kind of shop by
    /// the line's shape.
    fn shop(&mut self, event: &LootEvent, at: i64) -> Result<(), Error> {
        match event {
            LootEvent::Appraised {
                item,
                worth,
                offered,
                shop,
                trade,
            } => {
                let id = self.item(item, at)?;
                self.insert(
                    Row {
                        kind: "appraised",
                        item: Some(id),
                        subject: Some(shop),
                        amount: Some(*offered),
                        worth: *worth,
                        shop_kind: trade.as_str(),
                        ..Row::default()
                    },
                    at,
                )
            }
            LootEvent::Sold {
                item,
                silver,
                shop,
                trade,
            } => {
                let id = self.item(item, at)?;
                self.insert(
                    Row {
                        kind: "sold",
                        item: Some(id),
                        subject: Some(shop),
                        amount: Some(*silver),
                        shop_kind: trade.as_str(),
                        ..Row::default()
                    },
                    at,
                )
            }
            _ => Ok(()),
        }
    }

    /// A value line: a loresong, a purify, a skin or bundle appraised by
    /// hand, a skin bundled, a refusal, a container sold whole, a wand
    /// duplicated, a ring given up.
    fn valued(&mut self, event: &LootEvent, at: i64) -> Result<(), Error> {
        let row = match event {
            LootEvent::Loresong {
                item,
                worth,
                quality,
            } => Row {
                kind: "loresong",
                item: Some(self.item(item, at)?),
                amount: Some(*worth),
                ..Row::default()
            }
            .with_note(quality),
            LootEvent::Purified { item, outcome } => Row {
                kind: if *outcome == hydra_model::state::loot::Purify::Shattered {
                    "shattered"
                } else {
                    "purified"
                },
                item: Some(self.item(item, at)?),
                ..Row::default()
            }
            .with_note(outcome.as_str()),
            LootEvent::SkinAppraised {
                item,
                worth,
                quality,
            } => Row {
                kind: "skin_appraised",
                item: Some(self.item(item, at)?),
                worth: Some(*worth),
                ..Row::default()
            }
            .with_note(quality),
            LootEvent::BundleValued { bundle, worth } => Row {
                kind: "bundle_valued",
                item: Some(self.item(bundle, at)?),
                worth: Some(*worth),
                ..Row::default()
            },
            LootEvent::Bundled {
                skin,
                bundle,
                container,
            } => Row {
                kind: "bundled",
                item: Some(self.item(skin, at)?),
                subject: container.as_ref().map(named),
                exist: bundle.as_ref().map(|b| b.id.as_str()),
                ..Row::default()
            },
            LootEvent::Refused { item, shop } => Row {
                kind: "gem_refused",
                item: Some(self.item(item, at)?),
                subject: Some(shop),
                shop_kind: Some("gem"),
                ..Row::default()
            },
            LootEvent::Worthless { item, shop } => Row {
                kind: "worthless",
                item: Some(self.item(item, at)?),
                subject: Some(shop),
                shop_kind: Some("pawn"),
                ..Row::default()
            },
            LootEvent::SoldBulk {
                container,
                silver,
                shop,
                trade,
            } => Row {
                kind: "sold_bulk",
                item: Some(self.item(container, at)?),
                subject: Some(shop),
                amount: *silver,
                shop_kind: trade.as_str(),
                ..Row::default()
            },
            LootEvent::Duplicated { source } => Row {
                kind: "duplicated",
                item: Some(self.item(source, at)?),
                ..Row::default()
            },
            LootEvent::Ransomed { item, discount } => Row {
                kind: "ransomed",
                item: Some(self.item(item, at)?),
                subject: Some("the Chronomage's agent"),
                amount: Some(*discount),
                ..Row::default()
            },
            _ => return Ok(()),
        };
        self.insert(row, at)
    }

    /// A creature skinned: what it yielded, an item of its own.
    fn skinned(&mut self, creature: &ItemRef, yielded: &ItemRef, at: i64) -> Result<(), Error> {
        let id = self.item(yielded, at)?;
        self.insert(
            Row {
                kind: "skinned",
                item: Some(id),
                subject: Some(named(creature)),
                exist: Some(&creature.id),
                ..Row::default()
            },
            at,
        )
    }

    /// A rare find: dust, a gemstone, a legendary treasure, a creature
    /// fled, a bauble smashed.
    fn rare(&mut self, event: &LootEvent, at: i64) -> Result<(), Error> {
        match event {
            LootEvent::DustFound { creature } => self.insert(
                Row {
                    kind: "dust_found",
                    subject: creature.as_ref().map(named),
                    exist: creature.as_ref().map(|c| c.id.as_str()),
                    ..Row::default()
                },
                at,
            ),
            LootEvent::GemstoneFound {
                item,
                finder,
                creature,
            } => {
                let id = self.item(item, at)?;
                let (kind, subject) = match finder {
                    None => ("gemstone_found", creature.as_ref().map(named)),
                    Some(finder) => ("gemstone_seen", Some(finder.as_str())),
                };
                self.insert(
                    Row {
                        kind,
                        item: Some(id),
                        subject,
                        exist: creature.as_ref().map(|c| c.id.as_str()),
                        ..Row::default()
                    },
                    at,
                )
            }
            LootEvent::LegendaryFound {
                elsewhere,
                creature,
            } => {
                let (kind, subject) = match elsewhere {
                    None => ("legendary_found", creature.as_ref().map(named)),
                    Some(place) => ("legendary_seen", place.as_deref()),
                };
                self.insert(
                    Row {
                        kind,
                        subject,
                        exist: creature.as_ref().map(|c| c.id.as_str()),
                        ..Row::default()
                    },
                    at,
                )
            }
            LootEvent::Fled { creature } => self.insert(
                Row {
                    kind: "fled",
                    subject: Some(named(creature)),
                    exist: Some(&creature.id),
                    ..Row::default()
                },
                at,
            ),
            LootEvent::BaubleSmashed { bauble, items } => {
                let id = self.item(bauble, at)?;
                self.insert(
                    Row {
                        kind: "bauble_smashed",
                        item: Some(id),
                        subject: Some(named(bauble)),
                        exist: Some(&bauble.id),
                        ..Row::default()
                    },
                    at,
                )?;
                self.found(items, bauble, at)
            }
            _ => Ok(()),
        }
    }

    /// A box left at the pool: its row, and the box waiting for its return.
    fn pool_dropped(
        &mut self,
        container: &ItemRef,
        tip: i64,
        fee: i64,
        at: i64,
    ) -> Result<(), Error> {
        let id = self.item(container, at)?;
        self.pool.dropped(id, named(container));
        self.insert(
            Row {
                kind: "pool_dropped",
                item: Some(id),
                subject: Some(named(container)),
                exist: Some(&container.id),
                amount: Some(fee),
                worth: Some(tip),
                note: None,
                shop_kind: None,
            },
            at,
        )
    }

    /// A box handed back: the oldest box of that name waiting is the one
    /// back, now under the new id; a box dropped while Hydra was not
    /// watching is a new item.
    fn pool_returned(&mut self, container: &ItemRef, at: i64) -> Result<(), Error> {
        let (id, kind) = match self.pool.returned(named(container)) {
            Some(back) => {
                self.keeper.renamed(back.item, &container.id, at)?;
                let kind = if back.ambiguous {
                    "pool_returned_ambiguous"
                } else {
                    "pool_returned"
                };
                (back.item, kind)
            }
            None => (self.item(container, at)?, "pool_returned"),
        };
        self.insert(
            Row {
                kind,
                item: Some(id),
                subject: Some(named(container)),
                exist: Some(&container.id),
                ..Row::default()
            },
            at,
        )
    }

    /// The inventory the game answered at `at`, walked against the one kept
    /// from the last ask: each item in the same place with the same name
    /// keeps its row under its new id. Then `now` is kept in its place.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn inventory(&mut self, now: &[Carried], at: i64) -> Result<(), Error> {
        let before = self.kept()?;
        for (old, new) in walk(&before, now) {
            if old == new {
                continue;
            }
            if let Some(id) = self.keeper.wore(&old)? {
                self.keeper.renamed(id, &new, at)?;
            }
        }
        let conn = self.keeper.connection();
        conn.execute(
            "DELETE FROM carried WHERE instance = ?1 AND character = ?2",
            params![self.who.instance, self.who.character],
        )?;
        let mut insert = conn.prepare_cached(
            "INSERT INTO carried (instance, character, position, exist, place, name, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for (position, item) in now.iter().enumerate() {
            insert.execute(params![
                self.who.instance,
                self.who.character,
                position,
                item.exist,
                item.place,
                item.name,
                at
            ])?;
        }
        Ok(())
    }

    /// What was carried at the last ask, in the game's order.
    fn kept(&self) -> Result<Vec<Carried>, Error> {
        let mut stmt = self.keeper.connection().prepare_cached(
            "SELECT exist, place, name FROM carried
             WHERE instance = ?1 AND character = ?2 ORDER BY position",
        )?;
        let rows = stmt.query_map(params![self.who.instance, self.who.character], |row| {
            Ok(Carried {
                exist: row.get(0)?,
                place: row.get(1)?,
                name: row.get(2)?,
            })
        })?;
        rows.collect()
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

    /// How many boxes of this character's wait in the pool.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.pool.len()
    }

    fn insert(&self, row: Row<'_>, at: i64) -> Result<(), Error> {
        let sale = matches!(row.kind, "appraised" | "sold" | "sold_bulk");
        let (bonus, town) = if sale {
            (self.context.bonus, self.context.town.as_deref())
        } else {
            (None, None)
        };
        let kind = row
            .shop_kind
            .or_else(|| sale.then(|| row.subject.map(shop_kind)).flatten());
        self.keeper.connection().execute(
            "INSERT INTO loot_events (at, instance, character, kind, item_id, subject, exist,
                amount, worth, bonus, town, shop_kind, room, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
                bonus,
                town,
                kind,
                self.context.room.as_deref(),
                row.note,
            ],
        )?;
        Ok(())
    }
}

/// The pool as the rows leave it: every drop-off and return of `who`'s
/// replayed in order, so the boxes still waiting are those dropped and not
/// yet handed back.
fn replayed_pool(keeper: &Identity, who: &Who) -> Result<Pool, Error> {
    let mut stmt = keeper.connection().prepare(
        "SELECT kind, item_id, subject FROM loot_events
         WHERE instance = ?1 AND character = ?2 AND kind LIKE 'pool_%'
         ORDER BY id",
    )?;
    let rows = stmt.query_map(params![who.instance, who.character], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<i64>>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;
    let mut pool = Pool::new();
    for row in rows {
        let (kind, item, name) = row?;
        let (Some(item), Some(name)) = (item, name) else {
            continue;
        };
        if kind == "pool_dropped" {
            pool.dropped(ItemId(item), &name);
        } else {
            pool.returned(&name);
        }
    }
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_model::state::loot::Trade;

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

    /// A row's kind, room, town, bonus and shop kind, as read back.
    type SaleRead = (
        String,
        Option<String>,
        Option<String>,
        Option<i64>,
        Option<String>,
    );

    #[test]
    fn a_sale_carries_the_room_the_town_the_bonus_and_the_shop_s_kind() {
        let scratch = Scratch::new("context");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let mut recorder =
            Recorder::open(&ledger, Who::new("prime", "Nisugi")).unwrap_or_else(|e| panic!("{e}"));
        let wand = item("1", "smooth amber wand", "wand");
        recorder
            .record_in(
                &LootEvent::Searched {
                    creature: item("9", "gigas berserker", "berserker"),
                    silver: Some(100),
                    items: vec![wand.clone()],
                },
                10,
                &Context::in_room(Some("7120")),
            )
            .unwrap_or_else(|e| panic!("{e}"));
        let context = Context {
            room: Some("3030".to_owned()),
            town: Some("Wehnimer's Landing".to_owned()),
            bonus: Some(17),
        };
        recorder
            .record_in(
                &LootEvent::Sold {
                    item: wand,
                    silver: 1_170,
                    shop: "Cendadric".to_owned(),
                    trade: Trade::Pawn,
                },
                20,
                &context,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        let rows: Vec<SaleRead> = conn
            .prepare("SELECT kind, room, town, bonus, shop_kind FROM loot_events ORDER BY id")
            .unwrap_or_else(|e| panic!("{e}"))
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .unwrap_or_else(|e| panic!("{e}"))
            .collect::<Result<_, _>>()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            rows,
            vec![
                (
                    "searched".to_owned(),
                    Some("7120".to_owned()),
                    None,
                    None,
                    None
                ),
                (
                    "found".to_owned(),
                    Some("7120".to_owned()),
                    None,
                    None,
                    None
                ),
                (
                    "sold".to_owned(),
                    Some("3030".to_owned()),
                    Some("Wehnimer's Landing".to_owned()),
                    Some(17),
                    Some("pawn".to_owned())
                ),
            ]
        );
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
                    trade: Trade::Gem,
                },
                200,
            ),
            (
                LootEvent::Sold {
                    item: ruby,
                    silver: 4000,
                    shop: shop.to_owned(),
                    trade: Trade::Gem,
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
    fn a_gemstone_is_found_at_your_feet_and_seen_at_another_s() {
        let scratch = Scratch::new("gemstone");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let mut recorder =
            Recorder::open(&ledger, Who::new("prime", "Zoleta")).unwrap_or_else(|e| panic!("{e}"));
        let warg = item("9", "giant warg", "warg");
        for (event, at) in [
            (
                LootEvent::DustFound {
                    creature: Some(warg.clone()),
                },
                100,
            ),
            (
                LootEvent::GemstoneFound {
                    item: item("12", "rough crystalline geode", "geode"),
                    finder: None,
                    creature: Some(warg.clone()),
                },
                101,
            ),
            (
                LootEvent::GemstoneFound {
                    item: item("13", "pear-cut golden jewel", "jewel"),
                    finder: Some("Nisugi".to_owned()),
                    creature: Some(warg.clone()),
                },
                102,
            ),
            (
                LootEvent::LegendaryFound {
                    elsewhere: Some(None),
                    creature: Some(warg),
                },
                103,
            ),
        ] {
            recorder
                .record(&event, at)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            rows(&ledger),
            vec![
                row("dust_found", None, "giant warg", None),
                row("gemstone_found", Some(1), "giant warg", None),
                row("gemstone_seen", Some(2), "Nisugi", None),
                ("legendary_seen".to_owned(), None, None, None),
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
    #[test]
    fn a_box_back_from_the_pool_is_the_box_dropped_even_after_a_reopen() {
        let scratch = Scratch::new("pool");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let who = Who::new("prime", "Nisugi");
        let mut recorder = Recorder::open(&ledger, who.clone()).unwrap_or_else(|e| panic!("{e}"));
        recorder
            .record(
                &LootEvent::PoolDropped {
                    container: item("1", "rune-incised iron strongbox", "strongbox"),
                    tip: 300,
                    fee: 2536,
                },
                100,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(recorder.waiting(), 1);
        // A relog between: the recorder opens anew and still has the box.
        drop(recorder);
        let mut recorder = Recorder::open(&ledger, who).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(recorder.waiting(), 1, "the pool is rebuilt from the rows");
        recorder
            .record(
                &LootEvent::PoolReturned {
                    container: item("2", "iron strongbox", "strongbox"),
                },
                200,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(recorder.waiting(), 0);
        assert_eq!(
            recorder.keeper.known("2"),
            Some(ItemId(1)),
            "the new id is the old box"
        );
        assert_eq!(
            rows(&ledger),
            vec![
                row(
                    "pool_dropped",
                    Some(1),
                    "rune-incised iron strongbox",
                    Some(2536)
                ),
                row("pool_returned", Some(1), "iron strongbox", None),
            ]
        );
    }

    #[test]
    fn the_inventory_after_a_relog_renames_what_was_carried() {
        let scratch = Scratch::new("relog");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let who = Who::new("prime", "Nisugi");
        let mut recorder = Recorder::open(&ledger, who.clone()).unwrap_or_else(|e| panic!("{e}"));
        let ruby = item("10", "flickering snowfire ruby", "ruby");
        recorder
            .record(
                &LootEvent::Searched {
                    creature: item("9", "gigas berserker", "berserker"),
                    silver: None,
                    items: vec![ruby],
                },
                100,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        let carried = |exist: &str| crate::relog::Carried {
            exist: exist.to_owned(),
            place: "a nacreous plumille cloak".to_owned(),
            name: "a flickering snowfire ruby".to_owned(),
        };
        // Before the quit: the ruby in the cloak.
        recorder
            .inventory(&[carried("10")], 200)
            .unwrap_or_else(|e| panic!("{e}"));
        recorder.session_ended();
        // After the login: the same ruby, in the same place, a new id.
        recorder
            .inventory(&[carried("20")], 300)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(recorder.keeper.known("20"), Some(ItemId(1)));
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        let kept: Vec<String> = conn
            .prepare("SELECT exist FROM carried ORDER BY position")
            .unwrap_or_else(|e| panic!("{e}"))
            .query_map([], |row| row.get(0))
            .unwrap_or_else(|e| panic!("{e}"))
            .map(|row| row.unwrap_or_else(|e| panic!("{e}")))
            .collect();
        assert_eq!(
            kept,
            vec!["20".to_owned()],
            "the latest inventory is what is kept"
        );
    }
}
