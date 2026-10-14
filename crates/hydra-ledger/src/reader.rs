//! The read-only side: what the reports ask of the file.
//!
//! A [`Reader`] is one connection opened read-only. Each report opens its
//! own, asks, and drops it; nothing is held between asks.

use rusqlite::{Connection, Row as Sql, params};

use crate::row::{Pulse, Snapshot, SnapshotKind, Source, Stamp, Who};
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
    source";

/// The columns every snapshot query selects, in the order [`snapshot`] reads them.
const SNAPSHOT_COLUMNS: &str =
    "at, game_time, instance, character, kind, name, value, weekly, total";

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

    /// Every character with a pulse on file.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn characters(&self) -> Result<Vec<Who>, Error> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT DISTINCT instance, character FROM pulses ORDER BY 1, 2")?;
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
