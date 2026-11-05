//! The one writer: a thread of its own, fed over a channel.
//!
//! Recorders hold a [`Writer`] and hand it rows. The thread takes what has
//! arrived, writes it all in one transaction, and waits for more. A recorder
//! that must know its rows are on disk calls [`Writer::flush`], which
//! answers once everything sent before it is committed. The thread ends when
//! the last handle is dropped.

use rusqlite::{Connection, params};
use tokio::sync::{mpsc, oneshot};

use crate::row::{EnhanciveReading, Pulse, Reward, Row, Snapshot, StoreVisit, Transaction};
use crate::{Error, Ledger};

/// How many rows may wait in the channel before a recorder waits too.
const QUEUE: usize = 1024;

/// What the channel carries: a row, or a flush to answer.
enum Sent {
    Row(Row),
    /// Answered whether every row since the last flush was written.
    Flush(oneshot::Sender<bool>),
}

/// A handle on the writing thread. Clone it for every recorder.
#[derive(Debug, Clone)]
pub struct Writer {
    tx: mpsc::Sender<Sent>,
}

impl Ledger {
    /// Start the writing thread over this file and hand back its handle.
    ///
    /// # Errors
    ///
    /// The file cannot be opened for writing, or the thread cannot start.
    pub fn writer(&self) -> Result<Writer, Error> {
        let conn = self.connect(false)?;
        let (tx, rx) = mpsc::channel(QUEUE);
        std::thread::Builder::new()
            .name("hydra-ledger".into())
            .spawn(move || {
                hydra_mem::thread(hydra_mem::Part::Ledger);
                run(conn, rx);
            })
            .map_err(|e| {
                Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                    Some(format!("ledger thread: {e}")),
                )
            })?;
        Ok(Writer { tx })
    }
}

impl Writer {
    /// Hand a row to the thread, waiting if the queue is full. `Err` when
    /// the thread has ended.
    ///
    /// # Errors
    ///
    /// The thread has ended.
    pub async fn record(&self, row: Row) -> Result<(), Closed> {
        self.tx.send(Sent::Row(row)).await.map_err(|_| Closed)
    }

    /// Hand a row to the thread without waiting; dropped when the queue is
    /// full or the thread has ended.
    ///
    /// # Errors
    ///
    /// The queue is full, or the thread has ended.
    pub fn try_record(&self, row: Row) -> Result<(), Closed> {
        self.tx.try_send(Sent::Row(row)).map_err(|_| Closed)
    }

    /// Answered once every row sent before it is committed.
    ///
    /// # Errors
    ///
    /// The thread has ended, or a row sent since the last flush could not
    /// be written: a flush never says rows are on disk that are not.
    pub async fn flush(&self) -> Result<(), Closed> {
        let (done, answered) = oneshot::channel();
        self.tx.send(Sent::Flush(done)).await.map_err(|_| Closed)?;
        match answered.await {
            Ok(true) => Ok(()),
            Ok(false) | Err(_) => Err(Closed),
        }
    }
}

/// The writing thread has ended, its queue is full, or rows were lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed;

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the ledger is not taking rows, or lost some")
    }
}

impl std::error::Error for Closed {}

/// The thread: take everything waiting, write it in one transaction, answer
/// the flushes, wait for more.
fn run(mut conn: Connection, mut rx: mpsc::Receiver<Sent>) {
    let mut batch = Vec::new();
    let mut flushes = Vec::new();
    // A batch lost since the last flush was answered.
    let mut lost = false;
    while let Some(first) = rx.blocking_recv() {
        batch.clear();
        flushes.clear();
        take(first, &mut batch, &mut flushes);
        while let Ok(more) = rx.try_recv() {
            take(more, &mut batch, &mut flushes);
        }
        if let Err(e) = write(&mut conn, &batch) {
            // The rows are lost; the recorder that sent them cannot be told
            // which, and a failing disk is not a reason to end the session.
            eprintln!("hydra-ledger: {e}");
            lost = true;
        }
        if !flushes.is_empty() {
            for done in flushes.drain(..) {
                let _ = done.send(!lost);
            }
            lost = false;
        }
    }
}

fn take(sent: Sent, batch: &mut Vec<Row>, flushes: &mut Vec<oneshot::Sender<bool>>) {
    match sent {
        Sent::Row(row) => batch.push(row),
        Sent::Flush(done) => flushes.push(done),
    }
}

fn write(conn: &mut Connection, batch: &[Row]) -> Result<(), Error> {
    if batch.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction()?;
    for row in batch {
        match row {
            Row::Pulse(pulse) => insert_pulse(&tx, pulse)?,
            Row::Snapshot(snapshot) => insert_snapshot(&tx, snapshot)?,
            Row::Reward(reward) => insert_reward(&tx, reward)?,
            Row::Store(visit) => insert_store(&tx, visit)?,
            Row::Transaction(transaction) => insert_transaction(&tx, transaction)?,
            Row::Enhancive(reading) => insert_enhancive(&tx, reading)?,
        }
    }
    tx.commit()
}

fn insert_enhancive(conn: &Connection, r: &EnhanciveReading) -> Result<(), Error> {
    conn.execute(
        "INSERT INTO enhancive_readings (at, game_time, instance, character, name, noun, place,
            current, max, expires_at, expires_said, active, event)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            r.stamp.at,
            r.stamp.game_time,
            r.who.instance,
            r.who.character,
            r.name,
            r.noun,
            r.place,
            r.current,
            r.max,
            r.expires_at,
            r.expires_said,
            r.active,
            r.event.as_str(),
        ],
    )?;
    Ok(())
}

fn insert_pulse(conn: &Connection, p: &Pulse) -> Result<(), Error> {
    conn.execute(
        "INSERT INTO pulses (at, game_time, instance, character, exp, axp, exp_gained,
            axp_gained, fxp, fxp_max, until_next, lumnis, rpa, fashlonae, mind_percent,
            mind_text, source, instant)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        params![
            p.stamp.at,
            p.stamp.game_time,
            p.who.instance,
            p.who.character,
            i64::try_from(p.exp).unwrap_or(i64::MAX),
            i64::try_from(p.axp).unwrap_or(i64::MAX),
            p.exp_gained,
            p.axp_gained,
            p.fxp,
            p.fxp_max,
            p.until_next,
            p.lumnis,
            p.rpa,
            p.fashlonae,
            p.mind_percent,
            p.mind_text,
            p.source.as_str(),
            p.instant,
        ],
    )?;
    Ok(())
}

fn insert_snapshot(conn: &Connection, s: &Snapshot) -> Result<(), Error> {
    conn.execute(
        "INSERT INTO snapshots (at, game_time, instance, character, kind, name, value,
            weekly, total)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            s.stamp.at,
            s.stamp.game_time,
            s.who.instance,
            s.who.character,
            s.kind.as_str(),
            s.name,
            s.value,
            s.weekly,
            s.total,
        ],
    )?;
    Ok(())
}

/// A day's reward is kept once: a second for the same day is the same one
/// heard again (a replay, an import), and is let go. The exception is a day
/// noted only as given before (an empty reward): the real reward, when it
/// comes, takes its place.
fn insert_transaction(conn: &Connection, t: &Transaction) -> Result<(), Error> {
    conn.execute(
        "INSERT INTO transactions (at, game_time, instance, character, day, kind, amount, line,
            party, found_by)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            t.stamp.at,
            t.stamp.game_time,
            t.who.instance,
            t.who.character,
            t.day,
            t.kind.as_str(),
            t.amount,
            t.line,
            t.party,
            t.found_by,
        ],
    )?;
    Ok(())
}

fn insert_reward(conn: &Connection, r: &Reward) -> Result<(), Error> {
    conn.execute(
        "INSERT INTO login_rewards (at, game_time, instance, character, day, streak,
            bridges, reward, thanks, line)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (instance, character, day) DO UPDATE SET
            at = excluded.at, game_time = excluded.game_time, streak = excluded.streak,
            bridges = excluded.bridges, reward = excluded.reward,
            thanks = excluded.thanks, line = excluded.line
         WHERE login_rewards.reward = '' AND excluded.reward <> ''",
        params![
            r.stamp.at,
            r.stamp.game_time,
            r.who.instance,
            r.who.character,
            r.day,
            r.streak,
            r.bridges,
            r.reward,
            r.thanks,
            r.line,
        ],
    )?;
    Ok(())
}

fn insert_store(conn: &Connection, v: &StoreVisit) -> Result<(), Error> {
    conn.execute(
        "INSERT INTO store_visits (at, account, game, claimed, message, balance, next_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            v.at, v.account, v.game, v.claimed, v.message, v.balance, v.next_at
        ],
    )?;
    Ok(())
}
