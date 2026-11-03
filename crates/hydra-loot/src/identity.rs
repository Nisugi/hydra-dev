//! The keeper: one a character, holding which item row each id of the
//! session names, and writing both as they are first seen.
//!
//! An id seen for the first time with no item to belong to makes a new
//! item. An id learned to be an old item's new one ([`Identity::renamed`])
//! joins that item's ids. Every sight moves the item's and the id's
//! `last_seen`.

use std::collections::HashMap;

use hydra_ledger::{Error, Ledger, Who};
use rusqlite::{Connection, params};

/// How long an id seen by another character still names the same thing:
/// a day, well past any hunt and short of the game reusing it.
const SAME_ID_SECONDS: i64 = 24 * 60 * 60;

/// An item's row id in the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemId(pub i64);

/// The keeper of one character's items.
#[derive(Debug)]
pub struct Identity {
    conn: Connection,
    who: Who,
    /// The item each id of this session names.
    by_exist: HashMap<String, ItemId>,
}

impl Identity {
    /// A keeper for `who`, writing to `ledger`, knowing no id yet.
    ///
    /// # Errors
    ///
    /// The ledger cannot be opened for writing.
    pub fn open(ledger: &Ledger, who: Who) -> Result<Self, Error> {
        Ok(Self {
            conn: ledger.writing()?,
            who,
            by_exist: HashMap::new(),
        })
    }

    /// The item the id `exist` names, seen at `at` as `name` (its noun
    /// `noun`): the one already known for it, or a new one made now, typed
    /// from its noun and name.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn item(&mut self, exist: &str, name: &str, noun: &str, at: i64) -> Result<ItemId, Error> {
        if let Some(id) = self.by_exist.get(exist).copied() {
            self.seen(id, exist, at)?;
            return Ok(id);
        }
        // Another character of the household saw this id lately: the game
        // names one thing by one id for everyone in the room, so what they
        // found is what this character holds.
        if let Some(id) = self.seen_by_another(exist, at)? {
            self.wears(id, exist, at)?;
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO items (instance, character, name, noun, first_seen, last_seen, type)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
            params![
                self.who.instance,
                self.who.character,
                name,
                noun,
                at,
                crate::types::classify(noun, name)
            ],
        )?;
        let id = ItemId(self.conn.last_insert_rowid());
        self.wears(id, exist, at)?;
        Ok(id)
    }

    /// The connection the keeper writes on, for rows written beside its own.
    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// The item an id names, if the keeper has seen the id.
    #[must_use]
    pub fn known(&self, exist: &str) -> Option<ItemId> {
        self.by_exist.get(exist).copied()
    }

    /// The item of this character's that last wore the id `exist`, whenever
    /// that was: an id of a session now over.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn wore(&self, exist: &str) -> Result<Option<ItemId>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT item_ids.item_id FROM item_ids
             JOIN items ON items.id = item_ids.item_id
             WHERE item_ids.exist_id = ?1 AND items.instance = ?2 AND items.character = ?3
             ORDER BY item_ids.last_seen DESC LIMIT 1",
        )?;
        let found = stmt
            .query_row(
                params![exist, self.who.instance, self.who.character],
                |row| row.get::<_, i64>(0),
            )
            .map(ItemId);
        match found {
            Ok(id) => Ok(Some(id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The id `exist`, seen at `at`, is the item `id`'s new one: after a
    /// relog or a return from the pool.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn renamed(&mut self, id: ItemId, exist: &str, at: i64) -> Result<(), Error> {
        self.wears(id, exist, at)
    }

    /// Every id of this session forgotten: the session ended, and the next
    /// one's ids are new.
    pub fn session_ended(&mut self) {
        self.by_exist.clear();
    }

    /// The item of this instance that wore the id `exist` within the last
    /// day, if one did: another character's, seen in the same room.
    fn seen_by_another(&self, exist: &str, at: i64) -> Result<Option<ItemId>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT item_ids.item_id FROM item_ids
             JOIN items ON items.id = item_ids.item_id
             WHERE item_ids.exist_id = ?1 AND items.instance = ?2
               AND item_ids.last_seen > ?3
             ORDER BY item_ids.last_seen DESC LIMIT 1",
        )?;
        let found = stmt
            .query_row(
                params![exist, self.who.instance, at - SAME_ID_SECONDS],
                |row| row.get::<_, i64>(0),
            )
            .map(ItemId);
        match found {
            Ok(id) => Ok(Some(id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The item `id` wears the id `exist` from `at`.
    fn wears(&mut self, id: ItemId, exist: &str, at: i64) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO item_ids (item_id, exist_id, first_seen, last_seen)
             VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT (item_id, exist_id) DO UPDATE SET last_seen = excluded.last_seen",
            params![id.0, exist, at],
        )?;
        self.by_exist.insert(exist.to_owned(), id);
        self.seen(id, exist, at)
    }

    /// The item `id`, as `exist`, seen again at `at`.
    fn seen(&self, id: ItemId, exist: &str, at: i64) -> Result<(), Error> {
        self.conn.execute(
            "UPDATE items SET last_seen = MAX(last_seen, ?2) WHERE id = ?1",
            params![id.0, at],
        )?;
        self.conn.execute(
            "UPDATE item_ids SET last_seen = MAX(last_seen, ?3) WHERE item_id = ?1 AND exist_id = ?2",
            params![id.0, exist, at],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn ids_of(conn: &Connection, item: ItemId) -> Vec<(String, i64, i64)> {
        let mut stmt = conn
            .prepare("SELECT exist_id, first_seen, last_seen FROM item_ids WHERE item_id = ?1 ORDER BY first_seen")
            .unwrap_or_else(|e| panic!("{e}"));
        let rows = stmt
            .query_map(params![item.0], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap_or_else(|e| panic!("{e}"));
        rows.map(|row| row.unwrap_or_else(|e| panic!("{e}")))
            .collect()
    }

    #[test]
    fn an_id_another_character_saw_lately_is_the_same_item() {
        let scratch = Scratch::new("household");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let mut hers =
            Identity::open(&ledger, Who::new("prime", "Zoleta")).unwrap_or_else(|e| panic!("{e}"));
        let mut his =
            Identity::open(&ledger, Who::new("prime", "Nisugi")).unwrap_or_else(|e| panic!("{e}"));
        let mut other = Identity::open(&ledger, Who::new("platinum", "Nisugi"))
            .unwrap_or_else(|e| panic!("{e}"));
        let ruby = hers
            .item("892682691", "flickering snowfire ruby", "ruby", 1_000)
            .unwrap_or_else(|e| panic!("{e}"));
        let his_ruby = his
            .item("892682691", "flickering snowfire ruby", "ruby", 1_300)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(his_ruby, ruby, "the same id in the same room");
        let elsewhere = other
            .item("892682691", "flickering snowfire ruby", "ruby", 1_300)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(elsewhere, ruby, "another instance's id is another thing");
        let later = his
            .item(
                "892682692",
                "some dashing samite boots",
                "boots",
                1_300 + SAME_ID_SECONDS,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(later, ruby);
    }

    #[test]
    fn an_id_makes_an_item_once_and_a_new_id_joins_it() {
        let scratch = Scratch::new("identity");
        let ledger = Ledger::open(scratch.file()).unwrap_or_else(|e| panic!("{e}"));
        let who = Who::new("prime", "Nisugi");
        let mut keeper = Identity::open(&ledger, who).unwrap_or_else(|e| panic!("{e}"));
        let wand = keeper
            .item("892676300", "white starstone wand", "wand", 100)
            .unwrap_or_else(|e| panic!("{e}"));
        let again = keeper
            .item("892676300", "white starstone wand", "wand", 150)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(wand, again);
        assert_eq!(keeper.known("892676300"), Some(wand));
        assert_eq!(keeper.known("1"), None);
        // A relog: the session's ids are gone, and the wand wears a new one.
        keeper.session_ended();
        assert_eq!(keeper.known("892676300"), None);
        keeper
            .renamed(wand, "900000001", 200)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(keeper.known("900000001"), Some(wand));
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            ids_of(&conn, wand),
            vec![
                ("892676300".to_owned(), 100, 150),
                ("900000001".to_owned(), 200, 200)
            ]
        );
        let (name, last): (String, i64) = conn
            .query_row(
                "SELECT name, last_seen FROM items WHERE id = ?1",
                params![wand.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(name, "white starstone wand");
        assert_eq!(last, 200);
    }
}
