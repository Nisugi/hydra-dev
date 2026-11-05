//! The read-only side: what the reports ask of the file.
//!
//! A [`Reader`] is one connection opened read-only. Each report opens its
//! own, asks, and drops it; nothing is held between asks.

use rusqlite::{Connection, Row as Sql, params};

use crate::row::{
    EnhanciveEvent, EnhanciveReading, HuntSummary, Pulse, Reward, Snapshot, SnapshotKind, Source,
    Stamp, StoreVisit, Transaction, TransactionKind, Who,
};
use crate::{Error, Ledger};

/// A read-only connection to the ledger.
pub struct Reader {
    conn: Connection,
}

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reader")
    }
}

impl Ledger {
    /// Open the file for reading.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn reader(&self) -> Result<Reader, Error> {
        Ok(Reader {
            conn: self.connect(true)?,
        })
    }
}

/// The columns every pulse query selects, in the order [`pulse`] reads them.
const PULSE_COLUMNS: &str = "at, game_time, instance, character, exp, axp, exp_gained, \
    axp_gained, fxp, fxp_max, until_next, lumnis, rpa, fashlonae, mind_percent, mind_text, \
    source, instant";

/// The columns every snapshot query selects, in the order [`snapshot`] reads them.
const SNAPSHOT_COLUMNS: &str =
    "at, game_time, instance, character, kind, name, value, weekly, total";

/// The columns every login-reward query selects, in the order [`reward`] reads them.
const REWARD_COLUMNS: &str =
    "at, game_time, instance, character, day, streak, bridges, reward, thanks, line";
const TRANSACTION_COLUMNS: &str =
    "at, game_time, instance, character, day, kind, amount, line, party, found_by";

/// A day's transactions summed by kind: each kind that has a row, with its sum.
pub type Sums = Vec<(TransactionKind, i64)>;

impl Reader {
    /// The connection itself, for a report whose queries live with its
    /// tables.
    #[must_use]
    pub const fn connection(&self) -> &Connection {
        &self.conn
    }

    /// A character's pulses with `from <= at < to`, oldest first.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn pulses(&self, who: &Who, from: i64, to: i64) -> Result<Vec<Pulse>, Error> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {PULSE_COLUMNS} FROM pulses
             WHERE instance = ?1 AND character = ?2 AND at >= ?3 AND at < ?4
             ORDER BY at, id"
        ))?;
        let rows = stmt.query_map(params![who.instance, who.character, from, to], pulse)?;
        rows.collect()
    }

    /// A character's newest pulses, newest first, at most `limit`.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn last_pulses(&self, who: &Who, limit: usize) -> Result<Vec<Pulse>, Error> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {PULSE_COLUMNS} FROM pulses
             WHERE instance = ?1 AND character = ?2
             ORDER BY at DESC, id DESC LIMIT ?3"
        ))?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![who.instance, who.character, limit], pulse)?;
        rows.collect()
    }

    /// A character's snapshots of one kind with `from <= at < to`, oldest first.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn snapshots(
        &self,
        who: &Who,
        kind: SnapshotKind,
        from: i64,
        to: i64,
    ) -> Result<Vec<Snapshot>, Error> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {SNAPSHOT_COLUMNS} FROM snapshots
             WHERE instance = ?1 AND character = ?2 AND kind = ?3 AND at >= ?4 AND at < ?5
             ORDER BY at, id"
        ))?;
        let rows = stmt.query_map(
            params![who.instance, who.character, kind.as_str(), from, to],
            snapshot,
        )?;
        rows.collect()
    }

    /// A character's newest snapshot of each kind and name.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn latest_snapshots(&self, who: &Who) -> Result<Vec<Snapshot>, Error> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {SNAPSHOT_COLUMNS} FROM snapshots
             WHERE id IN (SELECT MAX(id) FROM snapshots
                          WHERE instance = ?1 AND character = ?2
                          GROUP BY kind, name)
             ORDER BY kind, name"
        ))?;
        let rows = stmt.query_map(params![who.instance, who.character], snapshot)?;
        rows.collect()
    }

    /// Whether `who`'s session `stamp` was imported already.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn imported(&self, who: &Who, stamp: &str) -> Result<bool, Error> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM imports WHERE instance = ?1 AND character = ?2 AND stamp = ?3",
            params![who.instance, who.character, stamp],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// A hunt of `who`'s on file whose span touches `first..=last`: one
    /// Hydra recorded live, or an earlier import.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn hunt_overlapping(&self, who: &Who, first: i64, last: i64) -> Result<Option<i64>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT h.id FROM hunts h
             WHERE h.instance = ?1 AND h.character = ?2
               AND h.started_at <= ?4
               AND COALESCE(h.ended_at, (SELECT MAX(occurred_at) FROM attacks WHERE hunt_id = h.id), h.started_at) >= ?3
             ORDER BY h.id LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![who.instance, who.character, first, last], |r| {
            r.get(0)
        })?;
        rows.next().transpose()
    }

    /// How many of `who`'s pulses fall in `first..=last`.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn pulses_between(&self, who: &Who, first: i64, last: i64) -> Result<i64, Error> {
        self.conn.query_row(
            "SELECT COUNT(*) FROM pulses WHERE instance = ?1 AND character = ?2 AND at BETWEEN ?3 AND ?4",
            params![who.instance, who.character, first, last],
            |r| r.get(0),
        )
    }

    /// Whether `who` has a pulse at `at` with the total `exp` already.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn has_pulse(&self, who: &Who, at: i64, exp: u64) -> Result<bool, Error> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM pulses WHERE instance = ?1 AND character = ?2 AND at = ?3 AND exp = ?4",
            params![who.instance, who.character, at, i64::try_from(exp).unwrap_or(i64::MAX)],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// A character's hunts that opened with `from <= started_at < to`,
    /// newest first, at most `limit`: each with its span, its kills and
    /// the creature seen most.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn hunts(
        &self,
        who: &Who,
        from: i64,
        to: i64,
        limit: usize,
    ) -> Result<Vec<HuntSummary>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT h.id, h.started_at,
                    COALESCE(h.ended_at, (SELECT MAX(occurred_at) FROM attacks WHERE hunt_id = h.id), h.started_at),
                    (SELECT COUNT(*) FROM creatures c WHERE c.hunt_id = h.id AND c.killed_at IS NOT NULL),
                    (SELECT c.name FROM creatures c WHERE c.hunt_id = h.id AND c.name IS NOT NULL
                       GROUP BY c.name ORDER BY COUNT(*) DESC LIMIT 1)
             FROM hunts h
             WHERE h.instance = ?1 AND h.character = ?2 AND h.started_at >= ?3 AND h.started_at < ?4
             ORDER BY h.id DESC LIMIT ?5",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![who.instance, who.character, from, to, limit], |r| {
            Ok(HuntSummary {
                id: r.get(0)?,
                started_at: r.get(1)?,
                ended_at: r.get(2)?,
                kills: r.get(3)?,
                mostly: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// A character's newest login rewards, newest first, at most `limit`.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn rewards(&self, who: &Who, limit: usize) -> Result<Vec<Reward>, Error> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {REWARD_COLUMNS} FROM login_rewards
             WHERE instance = ?1 AND character = ?2
             ORDER BY at DESC, id DESC LIMIT ?3"
        ))?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![who.instance, who.character, limit], reward)?;
        rows.collect()
    }

    /// Every enhancive reading of the character's, oldest first.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn enhancive_readings(&self, who: &Who) -> Result<Vec<EnhanciveReading>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT at, game_time, instance, character, name, noun, place, current, max,
                    expires_at, expires_said, active, event
             FROM enhancive_readings
             WHERE instance = ?1 AND character = ?2
             ORDER BY id",
        )?;
        let rows = stmt.query_map(params![who.instance, who.character], enhancive_reading)?;
        rows.collect()
    }

    /// The character's newest transactions, newest first, at most `limit`.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn transactions(&self, who: &Who, limit: usize) -> Result<Vec<Transaction>, Error> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {TRANSACTION_COLUMNS} FROM transactions
             WHERE instance = ?1 AND character = ?2
             ORDER BY id DESC LIMIT ?3"
        ))?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![who.instance, who.character, limit], transaction)?;
        rows.collect()
    }

    /// The character's transactions on the Eastern day `day`, summed by
    /// kind: each kind that has a row, with its sum.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn transaction_sums(&self, who: &Who, day: &str) -> Result<Sums, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT kind, SUM(amount) FROM transactions
             WHERE instance = ?1 AND character = ?2 AND day = ?3
             GROUP BY kind",
        )?;
        let rows = stmt.query_map(params![who.instance, who.character, day], |row| {
            Ok((
                TransactionKind::parse(&row.get::<_, String>(0)?),
                row.get::<_, i64>(1)?,
            ))
        })?;
        rows.collect()
    }

    /// Every character with a transaction on the Eastern day `day`, each
    /// with that day's sums by kind, characters in order.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn transaction_sums_everyone(&self, day: &str) -> Result<Vec<(Who, Sums)>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT instance, character, kind, SUM(amount) FROM transactions
             WHERE day = ?1
             GROUP BY instance, character, kind
             ORDER BY instance, character, kind",
        )?;
        let rows = stmt.query_map(params![day], |row| {
            Ok((
                Who::new(row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                TransactionKind::parse(&row.get::<_, String>(2)?),
                row.get::<_, i64>(3)?,
            ))
        })?;
        let mut everyone: Vec<(Who, Sums)> = Vec::new();
        for row in rows {
            let (who, kind, sum) = row?;
            match everyone.last_mut() {
                Some((last, sums)) if *last == who => sums.push((kind, sum)),
                _ => everyone.push((who, vec![(kind, sum)])),
            }
        }
        Ok(everyone)
    }

    /// Every character's newest login reward, characters in order.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn latest_rewards(&self) -> Result<Vec<Reward>, Error> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {REWARD_COLUMNS} FROM login_rewards
             WHERE id IN (SELECT MAX(id) FROM login_rewards GROUP BY instance, character)
             ORDER BY instance, character"
        ))?;
        let rows = stmt.query_map([], reward)?;
        rows.collect()
    }

    /// The newest store visit of each account and family, in order.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn latest_store_visits(&self) -> Result<Vec<StoreVisit>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT at, account, game, claimed, message, balance, next_at FROM store_visits
             WHERE id IN (SELECT MAX(id) FROM store_visits GROUP BY account, game)
             ORDER BY account, game",
        )?;
        let rows = stmt.query_map([], store_visit)?;
        rows.collect()
    }

    /// The newest store visit that claimed, of each account and family.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn latest_store_claims(&self) -> Result<Vec<StoreVisit>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT at, account, game, claimed, message, balance, next_at FROM store_visits
             WHERE id IN (SELECT MAX(id) FROM store_visits WHERE claimed = 1
                          GROUP BY account, game)
             ORDER BY account, game",
        )?;
        let rows = stmt.query_map([], store_visit)?;
        rows.collect()
    }

    /// Whether `who` has a login reward on file for the Eastern `day`.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn has_reward_on(&self, who: &Who, day: &str) -> Result<bool, Error> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM login_rewards WHERE instance = ?1 AND character = ?2 AND day = ?3",
            params![who.instance, who.character, day],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// Every character with a pulse on file.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn characters(&self) -> Result<Vec<Who>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT instance, character FROM pulses
                 UNION SELECT instance, character FROM hunts ORDER BY 1, 2",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Who::new(r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.collect()
    }
}

fn pulse(r: &Sql<'_>) -> Result<Pulse, Error> {
    Ok(Pulse {
        stamp: Stamp {
            at: r.get(0)?,
            game_time: r.get(1)?,
        },
        who: Who::new(r.get::<_, String>(2)?, r.get::<_, String>(3)?),
        exp: u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
        axp: u64::try_from(r.get::<_, i64>(5)?).unwrap_or(0),
        exp_gained: r.get(6)?,
        axp_gained: r.get(7)?,
        fxp: r.get(8)?,
        fxp_max: r.get(9)?,
        until_next: r.get(10)?,
        lumnis: r.get(11)?,
        rpa: r.get(12)?,
        fashlonae: r.get(13)?,
        mind_percent: r.get(14)?,
        mind_text: r.get(15)?,
        source: Source::parse(&r.get::<_, String>(16)?),
        instant: r.get(17)?,
    })
}

fn snapshot(r: &Sql<'_>) -> Result<Snapshot, Error> {
    let kind: String = r.get(4)?;
    Ok(Snapshot {
        stamp: Stamp {
            at: r.get(0)?,
            game_time: r.get(1)?,
        },
        who: Who::new(r.get::<_, String>(2)?, r.get::<_, String>(3)?),
        kind: SnapshotKind::parse(&kind).unwrap_or(SnapshotKind::Favor),
        name: r.get(5)?,
        value: r.get(6)?,
        weekly: r.get(7)?,
        total: r.get(8)?,
    })
}

fn reward(row: &Sql<'_>) -> Result<Reward, Error> {
    Ok(Reward {
        stamp: Stamp {
            at: row.get(0)?,
            game_time: row.get(1)?,
        },
        who: Who::new(row.get::<_, String>(2)?, row.get::<_, String>(3)?),
        day: row.get(4)?,
        streak: row.get(5)?,
        bridges: row.get(6)?,
        reward: row.get(7)?,
        thanks: row.get(8)?,
        line: row.get(9)?,
    })
}

fn enhancive_reading(row: &Sql<'_>) -> Result<EnhanciveReading, Error> {
    let word: String = row.get(12)?;
    Ok(EnhanciveReading {
        stamp: Stamp {
            at: row.get(0)?,
            game_time: row.get(1)?,
        },
        who: Who::new(row.get::<_, String>(2)?, row.get::<_, String>(3)?),
        name: row.get(4)?,
        noun: row.get(5)?,
        place: row.get(6)?,
        current: row.get(7)?,
        max: row.get(8)?,
        expires_at: row.get(9)?,
        expires_said: row.get(10)?,
        active: row.get(11)?,
        event: EnhanciveEvent::of_str(&word).unwrap_or(EnhanciveEvent::Seen),
    })
}

fn transaction(row: &Sql<'_>) -> Result<Transaction, Error> {
    Ok(Transaction {
        stamp: Stamp {
            at: row.get(0)?,
            game_time: row.get(1)?,
        },
        who: Who::new(row.get::<_, String>(2)?, row.get::<_, String>(3)?),
        day: row.get(4)?,
        kind: TransactionKind::parse(&row.get::<_, String>(5)?),
        amount: row.get(6)?,
        line: row.get(7)?,
        party: row.get(8)?,
        found_by: row.get(9)?,
    })
}

fn store_visit(row: &Sql<'_>) -> Result<StoreVisit, Error> {
    Ok(StoreVisit {
        at: row.get(0)?,
        account: row.get(1)?,
        game: row.get(2)?,
        claimed: row.get(3)?,
        message: row.get(4)?,
        balance: row.get(5)?,
        next_at: row.get(6)?,
    })
}
