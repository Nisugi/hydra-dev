//! The ledger: what Hydra records of play, kept across sessions.
//!
//! One `SQLite` file, `hydra.db` at the top of the data folder, holds every
//! character's rows; each row names its instance and character. Hydra is one
//! process, so one [`Writer`] serves every session: recorders hand it rows
//! over a channel and a thread of its own writes them, in short transactions,
//! so no game thread waits on the disk. Reports open a [`Reader`], read-only.
//!
//! - [`row`]: the rows, as the tables hold them.
//! - [`writer`]: the writing thread and the handle recorders hold.
//! - [`reader`]: the read-only side the reports use.
//!
//! The schema is versioned in `SQLite`'s `user_version`; [`Ledger::open`] applies
//! every migration not yet applied, in order. Names are kept once, in
//! `names`, and looked up with [`name_id`].

pub mod reader;
pub mod row;
pub mod writer;

use std::path::{Path, PathBuf};

use rusqlite::Connection;

pub use reader::Reader;
pub use row::{
    EnhanciveEvent, EnhanciveReading, Pulse, Reward, Row, Snapshot, SnapshotKind, Source, Stamp,
    StoreVisit, Transaction, TransactionKind, Who,
};
pub use writer::Writer;

/// Why the ledger could not be opened, written or read: `SQLite`'s word for it.
pub type Error = rusqlite::Error;

/// The ledger file's name inside the data folder.
pub const FILE_NAME: &str = "hydra.db";

/// The schema, one statement block per version, applied in order. Until
/// the first release the one block is rewritten in place and the file is
/// made afresh by the import; after it, a version appends here and nothing
/// earlier changes.
///
/// Names are kept once: `names` holds every flare, spell, gemstone property,
/// effect and piece of gear by its kind and name, and the rows that would
/// repeat the text carry its id. `flares` and `hunt_gemstones` are views
/// over those rows with the names joined back, so a report reads them as
/// tables; the recorder writes `flare_rows` and `gemstone_rows`.
const MIGRATIONS: &[&str] = &[
    // 1: experience pulses and the passive snapshots beside them; combat
    // recorded as hunts, each holding the creatures met, the attacks swung
    // and taken, their rolls, flares and hits, and the statuses that landed
    // (`ours` is decided as a row is written, `kill_credit` says how a
    // creature's killer was chosen); recordings imported, so none is read
    // twice; the gemstones equipped over a hunt, one set per hunt since a
    // set cannot change in combat; what a swing was made with, the hands by
    // the item's id and its name's id; the effects up and the gear worn
    // over a hunt, as intervals from the second each was seen up to the
    // second it was seen gone, so an attack's active set and worn list are
    // the rows around its time. A piece of gear is one name across logins,
    // where its `exist` id is one session's.
    "CREATE TABLE pulses (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        game_time INTEGER,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        exp INTEGER NOT NULL,
        axp INTEGER NOT NULL,
        exp_gained INTEGER NOT NULL DEFAULT 0,
        axp_gained INTEGER NOT NULL DEFAULT 0,
        fxp INTEGER,
        fxp_max INTEGER,
        until_next INTEGER,
        lumnis INTEGER,
        rpa TEXT,
        fashlonae INTEGER,
        mind_percent INTEGER,
        mind_text TEXT,
        source TEXT NOT NULL DEFAULT 'normal',
        instant INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX pulses_who_at ON pulses(instance, character, at);
    CREATE TABLE snapshots (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        game_time INTEGER,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        kind TEXT NOT NULL,
        name TEXT,
        value INTEGER,
        weekly INTEGER,
        total INTEGER
    );
    CREATE INDEX snapshots_who_kind_at ON snapshots(instance, character, kind, at);
    CREATE TABLE names (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        number INTEGER,
        mnemonic TEXT
    );
    CREATE UNIQUE INDEX names_kind_name ON names(kind, name);
    CREATE INDEX names_mnemonic ON names(kind, mnemonic);
    CREATE TABLE hunts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        ended_at INTEGER
    );
    CREATE INDEX hunts_who ON hunts(instance, character, id);
    CREATE TABLE creatures (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        exist_id INTEGER,
        noun TEXT,
        name TEXT,
        first_seen INTEGER,
        last_seen INTEGER,
        killed_at INTEGER,
        killed_by_attack_id INTEGER,
        kill_credit TEXT
    );
    CREATE INDEX creatures_hunt ON creatures(hunt_id);
    CREATE INDEX creatures_exist ON creatures(exist_id);
    CREATE TABLE attacks (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        seq INTEGER NOT NULL,
        occurred_at INTEGER NOT NULL,
        name TEXT NOT NULL,
        parent TEXT,
        parent_weapon TEXT,
        root_attack_id INTEGER,
        parent_attack_id INTEGER,
        parent_confidence TEXT,
        via TEXT,
        creature_id INTEGER REFERENCES creatures(id),
        target_kind TEXT NOT NULL,
        attacker TEXT,
        attacker_exist_id INTEGER,
        weapon TEXT,
        outcome TEXT,
        outcomes_all TEXT,
        aimed INTEGER NOT NULL DEFAULT 0,
        ambush INTEGER NOT NULL DEFAULT 0,
        attack_kind TEXT,
        inbound INTEGER NOT NULL DEFAULT 0,
        orphan INTEGER NOT NULL DEFAULT 0,
        foreign_caster INTEGER NOT NULL DEFAULT 0,
        unowned INTEGER NOT NULL DEFAULT 0,
        ours INTEGER NOT NULL DEFAULT 0,
        chunk_seq INTEGER,
        redirected_from TEXT,
        round INTEGER,
        right_item INTEGER,
        right_gear INTEGER REFERENCES names(id),
        left_item INTEGER,
        left_gear INTEGER REFERENCES names(id)
    );
    CREATE INDEX attacks_hunt ON attacks(hunt_id, seq);
    CREATE INDEX attacks_creature ON attacks(creature_id);
    CREATE INDEX attacks_name ON attacks(hunt_id, name);
    CREATE INDEX attacks_root ON attacks(root_attack_id);
    CREATE TABLE resolutions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        attack_id INTEGER NOT NULL REFERENCES attacks(id),
        flare_id INTEGER,
        seq INTEGER NOT NULL,
        type TEXT NOT NULL,
        attacker_stat INTEGER,
        defender_stat INTEGER,
        modifier INTEGER,
        roll INTEGER,
        bonus INTEGER,
        penalty INTEGER,
        result INTEGER,
        total REAL
    );
    CREATE INDEX resolutions_attack ON resolutions(attack_id);
    CREATE TABLE flare_rows (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        attack_id INTEGER NOT NULL REFERENCES attacks(id),
        seq INTEGER NOT NULL,
        name_id INTEGER NOT NULL REFERENCES names(id),
        damaging INTEGER NOT NULL DEFAULT 0,
        creature_id INTEGER REFERENCES creatures(id),
        weapon TEXT,
        outcome TEXT,
        ours INTEGER NOT NULL DEFAULT 0,
        eligible INTEGER,
        source TEXT
    );
    CREATE INDEX flare_rows_attack ON flare_rows(attack_id);
    CREATE INDEX flare_rows_name ON flare_rows(name_id);
    CREATE VIEW flares AS
        SELECT f.id, f.attack_id, f.seq, n.name, f.damaging, f.creature_id, f.weapon,
               f.outcome, f.ours, f.eligible, f.source, f.name_id
        FROM flare_rows f JOIN names n ON n.id = f.name_id;
    CREATE TABLE hits (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        attack_id INTEGER NOT NULL REFERENCES attacks(id),
        flare_id INTEGER,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        creature_id INTEGER REFERENCES creatures(id),
        seq INTEGER NOT NULL,
        damage INTEGER NOT NULL,
        location TEXT,
        body_part TEXT,
        crit_type TEXT,
        crit_rank INTEGER,
        wound_rank INTEGER,
        fatal INTEGER NOT NULL DEFAULT 0,
        amputated INTEGER NOT NULL DEFAULT 0,
        secondary_location TEXT,
        secondary_rank INTEGER,
        line_seq INTEGER
    );
    CREATE INDEX hits_attack ON hits(attack_id);
    CREATE INDEX hits_creature ON hits(hunt_id, creature_id);
    CREATE INDEX hits_creature_only ON hits(creature_id);
    CREATE INDEX hits_flare ON hits(flare_id);
    CREATE TABLE statuses (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        creature_id INTEGER REFERENCES creatures(id),
        subject TEXT,
        attack_id INTEGER,
        flare_id INTEGER,
        occurred_at INTEGER NOT NULL,
        kind TEXT NOT NULL,
        status TEXT,
        action TEXT,
        value INTEGER,
        spell INTEGER,
        spell_name TEXT,
        cause TEXT,
        source TEXT
    );
    CREATE INDEX statuses_creature ON statuses(hunt_id, creature_id);
    CREATE INDEX statuses_attack ON statuses(attack_id);
    CREATE TABLE imports (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        stamp TEXT NOT NULL,
        path TEXT NOT NULL,
        size INTEGER NOT NULL,
        imported_at INTEGER NOT NULL,
        first_at INTEGER,
        last_at INTEGER,
        hunts INTEGER NOT NULL DEFAULT 0,
        pulses INTEGER NOT NULL DEFAULT 0
    );
    CREATE UNIQUE INDEX imports_session ON imports(instance, character, stamp);
    CREATE TABLE gemstone_rows (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        number INTEGER NOT NULL,
        description TEXT NOT NULL,
        binding TEXT,
        property_id INTEGER NOT NULL REFERENCES names(id),
        rank INTEGER,
        ranks INTEGER
    );
    CREATE INDEX gemstone_rows_hunt ON gemstone_rows(hunt_id);
    CREATE INDEX gemstone_rows_property ON gemstone_rows(property_id);
    CREATE VIEW hunt_gemstones AS
        SELECT g.id, g.hunt_id, g.number, g.description, g.binding, n.mnemonic, n.name,
               g.rank, g.ranks, g.property_id
        FROM gemstone_rows g JOIN names n ON n.id = g.property_id;
    CREATE TABLE hunt_effects (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        name_id INTEGER NOT NULL REFERENCES names(id),
        began_at INTEGER NOT NULL,
        ended_at INTEGER
    );
    CREATE INDEX hunt_effects_hunt ON hunt_effects(hunt_id, name_id);
    CREATE TABLE hunt_gear (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        gear_id INTEGER NOT NULL REFERENCES names(id),
        exist_id INTEGER,
        slot TEXT NOT NULL,
        began_at INTEGER NOT NULL,
        ended_at INTEGER
    );
    CREATE INDEX hunt_gear_hunt ON hunt_gear(hunt_id, gear_id);",
    // 2: the login reward, once a character a day (the game's day, Eastern),
    // kept with the streak the game counted and both lines it said.
    "CREATE TABLE login_rewards (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        game_time INTEGER,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        day TEXT NOT NULL,
        streak INTEGER,
        bridges INTEGER,
        reward TEXT NOT NULL,
        thanks TEXT NOT NULL,
        line TEXT NOT NULL
    );
    CREATE UNIQUE INDEX login_rewards_day ON login_rewards(instance, character, day);",
    // 3: the store's monthly SimuCoins, an account's, one row a visit that
    // claimed or that learned something new of when the next is.
    "CREATE TABLE store_visits (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        account TEXT NOT NULL,
        game TEXT NOT NULL,
        claimed INTEGER NOT NULL,
        message TEXT NOT NULL,
        balance TEXT NOT NULL,
        next_at INTEGER
    );
    CREATE INDEX store_visits_account ON store_visits(account, game, at);",
    // 4: silver and bounty points as the bank and the bounty office state
    // them, one row a line: a deposit, a withdrawal, a fee or a tip paid, or
    // bounty points earned. `day` is the game's day, Eastern, so a day's
    // sums are one query.
    "CREATE TABLE transactions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        game_time INTEGER,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        day TEXT NOT NULL,
        kind TEXT NOT NULL,
        amount INTEGER NOT NULL,
        line TEXT NOT NULL
    );
    CREATE INDEX transactions_who_day ON transactions(instance, character, day, id);",
    // 5: who was on the other side of a transaction (the shop, the person),
    // and whose action produced what this character holds (the searcher
    // whose coins were picked up); null, the character's own.
    "ALTER TABLE transactions ADD COLUMN party TEXT;
    ALTER TABLE transactions ADD COLUMN found_by TEXT;",
    // 6: items as things, not as ids: an item is one row for as long as it
    // is the same thing, and the ids the game gave it, one a session, are
    // its `item_ids`. A relog or the locksmith pool gives an item a new id;
    // the row stays.
    "CREATE TABLE items (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        name TEXT NOT NULL,
        noun TEXT NOT NULL,
        first_seen INTEGER NOT NULL,
        last_seen INTEGER NOT NULL
    );
    CREATE INDEX items_who ON items(instance, character, id);
    CREATE TABLE item_ids (
        item_id INTEGER NOT NULL REFERENCES items(id),
        exist_id TEXT NOT NULL,
        first_seen INTEGER NOT NULL,
        last_seen INTEGER NOT NULL,
        PRIMARY KEY (item_id, exist_id)
    );
    CREATE INDEX item_ids_exist ON item_ids(exist_id, last_seen);",
    // 7: what happened to loot, one row an event: `searched` and `mugged`
    // (a creature, `subject` its name and `exist` its id, `amount` the
    // silver), `found` (an item taken off a creature or out of a box,
    // `item_id` the item, `subject` where from), `box_opened` and
    // `box_coins` (`item_id` the box), `appraised` (`item_id`, `subject`
    // the shop, `amount` offered, `worth` said), `sold` (`item_id`,
    // `subject` the shop, `amount` paid).
    "CREATE TABLE loot_events (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        kind TEXT NOT NULL,
        item_id INTEGER REFERENCES items(id),
        subject TEXT,
        exist TEXT,
        amount INTEGER,
        worth INTEGER
    );
    CREATE INDEX loot_events_who ON loot_events(instance, character, at);
    CREATE INDEX loot_events_item ON loot_events(item_id, at);",
    // 8: what a character carried when the game was last asked (at login
    // and before a quit), one row an item in the game's order: `exist` its
    // id then, `place` its container's name or `worn`, `name` its own.
    // Replaced whole each time, and walked against the inventory the next
    // login shows, so each item's old id becomes its new one. New
    // `loot_events` kinds: `pool_dropped` (`item_id` the box, `subject`
    // its name, `amount` the fee, `worth` the tip) and `pool_returned`
    // (`item_id` the box, `exist` its new id), `pool_returned_ambiguous`
    // when another box of the same short name was waiting too. Later
    // kinds, no table change: `dust_found` (`subject` the creature
    // searched last), `gemstone_found` (`item_id` the gemstone, `subject`
    // the creature), `gemstone_seen` (another's, `subject` the finder),
    // `legendary_found` (`subject` the creature), `legendary_seen`
    // (`subject` the place heralded, none for a distant one), `fled`
    // (a creature sent running, as good as searched), `bauble_smashed`
    // (`item_id` the bauble, its contents `found` in it).
    "CREATE TABLE carried (
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        position INTEGER NOT NULL,
        exist TEXT NOT NULL,
        place TEXT NOT NULL,
        name TEXT NOT NULL,
        at INTEGER NOT NULL,
        PRIMARY KEY (instance, character, position)
    );",
    // 9: a flare's standing follows its attack's: one on a foreign
    // caster's, a foreign target's, an unowned or an orphan attack was
    // never ours, however its line read.
    "UPDATE flare_rows SET ours = 0 WHERE ours = 1 AND attack_id IN (
        SELECT id FROM attacks
        WHERE foreign_caster = 1 OR unowned = 1 OR orphan = 1 OR target_kind = 'foreign');",
    // 10: a flare whose line names no owner was never ours on an unknown
    // attack, and a lasting effect's tick is ours only when a flare of ours
    // set it off on that creature earlier in the hunt.
    "UPDATE flare_rows SET ours = 0 WHERE ours = 1
        AND attack_id IN (SELECT id FROM attacks WHERE name = 'unknown')
        AND name_id IN (SELECT id FROM names WHERE kind = 'flare' AND name IN (
            'advancedspellshielding_gs', 'air_flourish', 'air_gef', 'arboreal_agonyflare',
            'aspear1408_dispel', 'balancefrenzy_doubleflare', 'balancefrenzy_flare',
            'balefire_demonattack', 'bindingshot_gs', 'bloodstone', 'breeze',
            'bs_hallowedreprisal', 'bshatter1106_lorebenefit', 'cold_gef',
            'daynightbringer_anomalyflare', 'demonology_loreflare', 'dispel_flux',
            'dispulsionward_gs', 'earth_flourish', 'earth_gef', 'elink1117_propagation',
            'etherflux_gs', 'fire_flourish', 'fire_gef', 'glowbright', 'greater_sd_darkrasp',
            'greaterrhimar', 'lightning_gef', 'manipulation_loreflare', 'mechanicalquiver',
            'minoracid904_melt', 'minorfire906_ignite', 'minorshock901_stunshock',
            'minorwater903_soak', 'mirthbrand_bravecompanions', 'natures_decay',
            'necromancy_flourish', 'parasite', 'phytomorphic_putrescenceflare',
            'pure_drakar_2ndflare', 'pure_gornar_2ndflare', 'pure_rhimar_2ndflare',
            'pure_zorchar_2ndflare', 'purified_sephwir', 'rangertrinket_resistance',
            'reckoning', 'religion_flourish', 'rusalkan', 'sanguinesacrifice',
            'shadow_daggers', 'shadowdeathweapon', 'smite302_instantdeath', 'spectral_bloom',
            'spirit_animal', 'spirit_animal_echo', 'spirit_animal_growl', 'spore_burst',
            'spore_dispersion', 'spore_environment', 'steam_gef', 'summoning_flourish',
            'telepathy_flourish', 'tetheredstrike_gs', 'thornsfrost_gs', 'thornsimpact_gs',
            'thundercloud', 'tome_spellvault', 'tome_spellweaver', 'valence', 'vialflare',
            'void_gef', 'water_flourish', 'webbingcaughtfire', 'wither_lorebenefit'));
    UPDATE flare_rows SET ours = 0 WHERE ours = 1
        AND name_id IN (SELECT id FROM names WHERE kind = 'flare'
            AND (name LIKE '%\\_loreflaredot' ESCAPE '\\' OR name LIKE '%\\_dot' ESCAPE '\\'
                 OR name LIKE '%\\_burn' ESCAPE '\\'))
        AND NOT EXISTS (
            SELECT 1 FROM flare_rows g JOIN names gn ON gn.id = g.name_id
            JOIN attacks ga ON ga.id = g.attack_id
            WHERE g.ours = 1 AND g.creature_id = flare_rows.creature_id AND g.id < flare_rows.id
              AND ga.hunt_id = (SELECT hunt_id FROM attacks WHERE id = flare_rows.attack_id)
              AND gn.name NOT LIKE '%dot' AND gn.name NOT LIKE '%\\_burn' ESCAPE '\\'
              AND gn.name LIKE (
                SELECT CASE
                    WHEN n.name LIKE '%\\_loreflaredot' ESCAPE '\\' THEN substr(n.name, 1, length(n.name) - 13)
                    WHEN n.name LIKE '%\\_dot' ESCAPE '\\' THEN substr(n.name, 1, length(n.name) - 4)
                    ELSE substr(n.name, 1, length(n.name) - 5)
                END FROM names n WHERE n.id = flare_rows.name_id) || '%');",
    // 11: an item's type, one word from its noun and name (gem, wand,
    // skin, box and the rest), so the reports break down by it. Set as an
    // item is made; a row from before is given its word when a loot
    // recorder opens.
    "ALTER TABLE items ADD COLUMN type TEXT;",
    // 12: what stood beside a sale or an appraisal: `bonus`, the trading
    // and racial bonus in percent the character sold under, so the base
    // value is the amount with it divided out; `town`, where; `shop_kind`,
    // pawn, gem, furrier or other; and `room`, the game's room id, on any
    // event the room was known for. `character_facts` is what the cap is
    // figured from, one row when any of it changes: the account (the cap
    // is an account's, by who searches), level, race, profession, the
    // influence bonus, trading ranks and bonus, and the trading bonus in
    // percent they make.
    "ALTER TABLE loot_events ADD COLUMN bonus INTEGER;
    ALTER TABLE loot_events ADD COLUMN town TEXT;
    ALTER TABLE loot_events ADD COLUMN shop_kind TEXT;
    ALTER TABLE loot_events ADD COLUMN room TEXT;
    CREATE TABLE character_facts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        account TEXT,
        level INTEGER,
        race TEXT,
        profession TEXT,
        influence_bonus INTEGER,
        trading_ranks INTEGER,
        trading_bonus INTEGER,
        bonus INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX character_facts_who ON character_facts(instance, character, at);",
    // 13: a word more on an event: what a failed skinning ruined
    // (`skin_failed`, `subject` the creature).
    "ALTER TABLE loot_events ADD COLUMN note TEXT;",
    // 14: enhancive items as `inventory enhancive list` states them, one
    // row an item each time something of it changed: first seen, a charge
    // lost, its charged-until time moved, the benefits switched on or off,
    // or gone from the list. A rate is counted over the rows.
    "CREATE TABLE enhancive_readings (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        game_time INTEGER,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        name TEXT NOT NULL,
        noun TEXT,
        place TEXT NOT NULL,
        current INTEGER,
        max INTEGER,
        expires_at INTEGER,
        expires_said TEXT,
        active INTEGER,
        event TEXT NOT NULL
    );
    CREATE INDEX enhancive_readings_who ON enhancive_readings(instance, character, id);",
];

/// A name's id in `names`, made on first sight: `kind` and `name` are the
/// key; `number` and `mnemonic` are kept as first given.
///
/// # Errors
///
/// The file cannot be written or read.
pub fn name_id(
    conn: &Connection,
    kind: &str,
    name: &str,
    number: Option<i64>,
    mnemonic: Option<&str>,
) -> Result<i64, Error> {
    conn.execute(
        "INSERT OR IGNORE INTO names (kind, name, number, mnemonic) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![kind, name, number, mnemonic],
    )?;
    conn.query_row(
        "SELECT id FROM names WHERE kind = ?1 AND name = ?2",
        rusqlite::params![kind, name],
        |r| r.get(0),
    )
}

/// The ledger file, opened and brought to the current schema.
#[derive(Debug, Clone)]
pub struct Ledger {
    path: PathBuf,
}

impl Ledger {
    /// Where the ledger lives under a data folder.
    #[must_use]
    pub fn path_in(data_dir: &Path) -> PathBuf {
        data_dir.join(FILE_NAME)
    }

    /// Open the file at `path`, creating it and its folder when missing, and
    /// apply every migration not yet applied. A table or column the file's
    /// version says it has but it lacks, a build between releases having
    /// numbered the schema differently, is made then, empty, and said.
    ///
    /// # Errors
    ///
    /// The folder or the file cannot be made or opened, or a migration fails.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        if let Some(folder) = path.parent()
            && !folder.as_os_str().is_empty()
        {
            std::fs::create_dir_all(folder).map_err(|e| {
                Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(format!("{}: {e}", folder.display())),
                )
            })?;
        }
        let ledger = Self { path };
        let mut conn = ledger.connect(false)?;
        if convert_early_combat(&mut conn)? {
            eprintln!(
                "[hydra] the ledger at {} held its combat tables as the first builds made them: \
                 brought to the settled shape, every row kept",
                ledger.path.display()
            );
        }
        let mut made = repair(&mut conn)?;
        migrate(&mut conn)?;
        made.extend(repair(&mut conn)?);
        if !made.is_empty() {
            eprintln!(
                "[hydra] the ledger at {} was missing {}, made now, empty: a build between \
                 releases numbered its schema differently",
                ledger.path.display(),
                made.join(", ")
            );
        }
        Ok(ledger)
    }

    /// The file's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Note a recording imported: `who`'s session `stamp`, from `path` of
    /// `size` bytes, spanning `first_at..=last_at`, and what it added.
    ///
    /// # Errors
    ///
    /// The file cannot be written, or the session was noted already.
    #[allow(clippy::too_many_arguments)]
    pub fn note_import(
        &self,
        who: &Who,
        stamp: &str,
        path: &str,
        size: u64,
        span: (Option<i64>, Option<i64>),
        (hunts, pulses): (i64, i64),
    ) -> Result<(), Error> {
        let conn = self.connect(false)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        conn.execute(
            "INSERT INTO imports (instance, character, stamp, path, size, imported_at, first_at,
                last_at, hunts, pulses)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            rusqlite::params![
                who.instance,
                who.character,
                stamp,
                path,
                i64::try_from(size).unwrap_or(i64::MAX),
                now,
                span.0,
                span.1,
                hunts,
                pulses
            ],
        )?;
        Ok(())
    }

    /// A connection for writing, for a recorder that must know each row's
    /// id as it writes the next (a hunt's creatures, attacks, flares and
    /// hits refer to one another). One such recorder per character runs on
    /// a thread of its own; write-ahead logging and the busy timeout let
    /// them share the file.
    ///
    /// # Errors
    ///
    /// The file cannot be opened for writing.
    pub fn writing(&self) -> Result<Connection, Error> {
        self.connect(false)
    }

    /// Drop `who`'s pulses: the ones with no gain, or with `all`, every one.
    /// How many went. Written on a connection of its own, so the answer is
    /// known at once.
    ///
    /// # Errors
    ///
    /// The file cannot be opened or written.
    pub fn prune_pulses(&self, who: &Who, all: bool) -> Result<usize, Error> {
        let conn = self.connect(false)?;
        let sql = if all {
            "DELETE FROM pulses WHERE instance = ?1 AND character = ?2"
        } else {
            "DELETE FROM pulses WHERE instance = ?1 AND character = ?2
             AND exp_gained = 0 AND axp_gained = 0"
        };
        conn.execute(sql, rusqlite::params![who.instance, who.character])
    }

    /// The schema version the file is at.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn version(&self) -> Result<u32, Error> {
        let conn = self.connect(true)?;
        version(&conn)
    }

    /// A connection: read-only, or for writing. Write-ahead logging lets the
    /// reports read while the writer writes; the busy timeout covers the rare
    /// moment both want the file.
    fn connect(&self, read_only: bool) -> Result<Connection, Error> {
        use rusqlite::OpenFlags;
        let flags = if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
        };
        let conn = Connection::open_with_flags(&self.path, flags)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if !read_only {
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        Ok(conn)
    }
}

/// Every table a migration since the first release added, with the
/// statements that make it in its current shape: the table, its columns
/// including those later migrations added, and its indexes.
///
/// A file stamped at a version by a build between releases, whose
/// migrations were numbered differently, has a table or two missing that
/// the stamp says it has, so [`migrate`] skips the migration that would
/// make it. [`repair`] makes each one missing here, empty, and leaves the
/// rows the file holds as they are. Tables from the first migration are
/// not listed: every build since made them the same way.
const REPAIRS: &[(&str, &str)] = &[
    (
        "login_rewards",
        "CREATE TABLE login_rewards (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at INTEGER NOT NULL,
            game_time INTEGER,
            instance TEXT NOT NULL,
            character TEXT NOT NULL,
            day TEXT NOT NULL,
            streak INTEGER,
            bridges INTEGER,
            reward TEXT NOT NULL,
            thanks TEXT NOT NULL,
            line TEXT NOT NULL
        );
        CREATE UNIQUE INDEX login_rewards_day ON login_rewards(instance, character, day);",
    ),
    (
        "store_visits",
        "CREATE TABLE store_visits (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at INTEGER NOT NULL,
            account TEXT NOT NULL,
            game TEXT NOT NULL,
            claimed INTEGER NOT NULL,
            message TEXT NOT NULL,
            balance TEXT NOT NULL,
            next_at INTEGER
        );
        CREATE INDEX store_visits_account ON store_visits(account, game, at);",
    ),
    (
        "transactions",
        "CREATE TABLE transactions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at INTEGER NOT NULL,
            game_time INTEGER,
            instance TEXT NOT NULL,
            character TEXT NOT NULL,
            day TEXT NOT NULL,
            kind TEXT NOT NULL,
            amount INTEGER NOT NULL,
            line TEXT NOT NULL,
            party TEXT,
            found_by TEXT
        );
        CREATE INDEX transactions_who_day ON transactions(instance, character, day, id);",
    ),
    (
        "items",
        "CREATE TABLE items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            instance TEXT NOT NULL,
            character TEXT NOT NULL,
            name TEXT NOT NULL,
            noun TEXT NOT NULL,
            first_seen INTEGER NOT NULL,
            last_seen INTEGER NOT NULL
        );
        CREATE INDEX items_who ON items(instance, character, id);",
    ),
    (
        "item_ids",
        "CREATE TABLE item_ids (
            item_id INTEGER NOT NULL REFERENCES items(id),
            exist_id TEXT NOT NULL,
            first_seen INTEGER NOT NULL,
            last_seen INTEGER NOT NULL,
            PRIMARY KEY (item_id, exist_id)
        );
        CREATE INDEX item_ids_exist ON item_ids(exist_id, last_seen);",
    ),
    (
        "loot_events",
        "CREATE TABLE loot_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at INTEGER NOT NULL,
            instance TEXT NOT NULL,
            character TEXT NOT NULL,
            kind TEXT NOT NULL,
            item_id INTEGER REFERENCES items(id),
            subject TEXT,
            exist TEXT,
            amount INTEGER,
            worth INTEGER
        );
        CREATE INDEX loot_events_who ON loot_events(instance, character, at);
        CREATE INDEX loot_events_item ON loot_events(item_id, at);",
    ),
    (
        "character_facts",
        "CREATE TABLE character_facts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at INTEGER NOT NULL,
            instance TEXT NOT NULL,
            character TEXT NOT NULL,
            account TEXT,
            level INTEGER,
            race TEXT,
            profession TEXT,
            influence_bonus INTEGER,
            trading_ranks INTEGER,
            trading_bonus INTEGER,
            bonus INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX character_facts_who ON character_facts(instance, character, at);",
    ),
    (
        "carried",
        "CREATE TABLE carried (
            instance TEXT NOT NULL,
            character TEXT NOT NULL,
            position INTEGER NOT NULL,
            exist TEXT NOT NULL,
            place TEXT NOT NULL,
            name TEXT NOT NULL,
            at INTEGER NOT NULL,
            PRIMARY KEY (instance, character, position)
        );",
    ),
    (
        "enhancive_readings",
        "CREATE TABLE enhancive_readings (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        game_time INTEGER,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        name TEXT NOT NULL,
        noun TEXT,
        place TEXT NOT NULL,
        current INTEGER,
        max INTEGER,
        expires_at INTEGER,
        expires_said TEXT,
        active INTEGER,
        event TEXT NOT NULL
    );
    CREATE INDEX enhancive_readings_who ON enhancive_readings(instance, character, id);",
    ),
];

/// Columns a migration added to a table an earlier one made, each with the
/// statement that adds it: made when the table has the rest but not it.
const COLUMN_REPAIRS: &[(&str, &str, &str)] = &[
    (
        "transactions",
        "party",
        "ALTER TABLE transactions ADD COLUMN party TEXT",
    ),
    (
        "transactions",
        "found_by",
        "ALTER TABLE transactions ADD COLUMN found_by TEXT",
    ),
    ("items", "type", "ALTER TABLE items ADD COLUMN type TEXT"),
    (
        "loot_events",
        "bonus",
        "ALTER TABLE loot_events ADD COLUMN bonus INTEGER",
    ),
    (
        "loot_events",
        "town",
        "ALTER TABLE loot_events ADD COLUMN town TEXT",
    ),
    (
        "loot_events",
        "shop_kind",
        "ALTER TABLE loot_events ADD COLUMN shop_kind TEXT",
    ),
    (
        "loot_events",
        "room",
        "ALTER TABLE loot_events ADD COLUMN room TEXT",
    ),
    (
        "loot_events",
        "note",
        "ALTER TABLE loot_events ADD COLUMN note TEXT",
    ),
];

/// The combat tables as the first builds made them, before the schema was
/// settled: `flares` a table holding each flare's name as text, no `names`
/// table, and none of the gemstone, effect or gear tables. Such a file is
/// stamped at a version whose migrations read `flare_rows` and `names`, so
/// it would not open. This brings it to the settled shape, every row kept,
/// in one transaction: `names` filled from the flares' names, each flare a
/// `flare_rows` row under its own id, so the hits that point at it still
/// do; `flares` the view over them; the attacks given the columns added
/// since, empty; the tables that never existed made, empty. Whether there
/// was anything to convert.
fn convert_early_combat(conn: &mut Connection) -> Result<bool, Error> {
    if version(conn)? == 0 || has_table(conn, "names")? || !has_table(conn, "flares")? {
        return Ok(false);
    }
    let tx = conn.transaction()?;
    tx.execute_batch(EARLY_FLARES)?;
    for (column, sql) in EARLY_ATTACK_COLUMNS {
        if !has_column(&tx, "attacks", column)? {
            tx.execute_batch(sql)?;
        }
    }
    for (table, sql) in EARLY_MISSING_TABLES {
        if !has_table(&tx, table)? {
            tx.execute_batch(sql)?;
        }
    }
    tx.commit()?;
    Ok(true)
}

/// The early `flares` table turned into `names`, `flare_rows` and the
/// `flares` view, every row under its id.
const EARLY_FLARES: &str = "CREATE TABLE names (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kind TEXT NOT NULL,
            name TEXT NOT NULL,
            number INTEGER,
            mnemonic TEXT
        );
        CREATE UNIQUE INDEX names_kind_name ON names(kind, name);
        CREATE INDEX names_mnemonic ON names(kind, mnemonic);
        INSERT INTO names (kind, name) SELECT DISTINCT 'flare', name FROM flares ORDER BY name;
        CREATE TABLE flare_rows (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            attack_id INTEGER NOT NULL REFERENCES attacks(id),
            seq INTEGER NOT NULL,
            name_id INTEGER NOT NULL REFERENCES names(id),
            damaging INTEGER NOT NULL DEFAULT 0,
            creature_id INTEGER REFERENCES creatures(id),
            weapon TEXT,
            outcome TEXT,
            ours INTEGER NOT NULL DEFAULT 0,
            eligible INTEGER,
            source TEXT
        );
        INSERT INTO flare_rows (id, attack_id, seq, name_id, damaging, creature_id, weapon,
                                outcome, ours, eligible)
            SELECT f.id, f.attack_id, f.seq, n.id, f.damaging, f.creature_id, f.weapon,
                   f.outcome, f.ours, f.eligible
            FROM flares f JOIN names n ON n.kind = 'flare' AND n.name = f.name
            ORDER BY f.id;
        CREATE INDEX flare_rows_attack ON flare_rows(attack_id);
        CREATE INDEX flare_rows_name ON flare_rows(name_id);
        DROP TABLE flares;
        CREATE VIEW flares AS
            SELECT f.id, f.attack_id, f.seq, n.name, f.damaging, f.creature_id, f.weapon,
                   f.outcome, f.ours, f.eligible, f.source, f.name_id
            FROM flare_rows f JOIN names n ON n.id = f.name_id;";

/// The columns the attacks gained after the early builds, each with the
/// statement that adds it.
const EARLY_ATTACK_COLUMNS: &[(&str, &str)] = &[
    ("round", "ALTER TABLE attacks ADD COLUMN round INTEGER"),
    (
        "right_item",
        "ALTER TABLE attacks ADD COLUMN right_item INTEGER",
    ),
    (
        "right_gear",
        "ALTER TABLE attacks ADD COLUMN right_gear INTEGER REFERENCES names(id)",
    ),
    (
        "left_item",
        "ALTER TABLE attacks ADD COLUMN left_item INTEGER",
    ),
    (
        "left_gear",
        "ALTER TABLE attacks ADD COLUMN left_gear INTEGER REFERENCES names(id)",
    ),
];

/// The tables the early builds never had, each with the statements that
/// make it, its indexes and its view.
const EARLY_MISSING_TABLES: &[(&str, &str)] = &[
    (
        "gemstone_rows",
        "CREATE TABLE gemstone_rows (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                hunt_id INTEGER NOT NULL REFERENCES hunts(id),
                number INTEGER NOT NULL,
                description TEXT NOT NULL,
                binding TEXT,
                property_id INTEGER NOT NULL REFERENCES names(id),
                rank INTEGER,
                ranks INTEGER
            );
            CREATE INDEX gemstone_rows_hunt ON gemstone_rows(hunt_id);
            CREATE INDEX gemstone_rows_property ON gemstone_rows(property_id);
            CREATE VIEW hunt_gemstones AS
                SELECT g.id, g.hunt_id, g.number, g.description, g.binding, n.mnemonic, n.name,
                       g.rank, g.ranks, g.property_id
                FROM gemstone_rows g JOIN names n ON n.id = g.property_id;",
    ),
    (
        "hunt_effects",
        "CREATE TABLE hunt_effects (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                hunt_id INTEGER NOT NULL REFERENCES hunts(id),
                name_id INTEGER NOT NULL REFERENCES names(id),
                began_at INTEGER NOT NULL,
                ended_at INTEGER
            );
            CREATE INDEX hunt_effects_hunt ON hunt_effects(hunt_id, name_id);",
    ),
    (
        "hunt_gear",
        "CREATE TABLE hunt_gear (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                hunt_id INTEGER NOT NULL REFERENCES hunts(id),
                gear_id INTEGER NOT NULL REFERENCES names(id),
                exist_id INTEGER,
                slot TEXT NOT NULL,
                began_at INTEGER NOT NULL,
                ended_at INTEGER
            );
            CREATE INDEX hunt_gear_hunt ON hunt_gear(hunt_id, gear_id);",
    ),
];

/// Whether the file has a table called `name`.
fn has_table(conn: &Connection, name: &str) -> Result<bool, Error> {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |row| row.get::<_, i64>(0),
    )
    .map(|n| n > 0)
}

/// Whether `table` has a column called `column`.
fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, Error> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
    for name in names {
        if name? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Make every table and column the file's version says it has but it
/// lacks ([`REPAIRS`], [`COLUMN_REPAIRS`]), each in its own transaction,
/// the version left as it is. What was made, by name, for the caller to
/// say. A file at version zero is new and gets nothing here: its
/// migrations make it whole.
///
/// This runs before the migrations as well as after, since a migration
/// that alters a table the file lacks fails before any repair could make
/// it. A table made here in its current shape is one a later migration
/// may try to make or widen again; [`migrate`] takes that as done.
fn repair(conn: &mut Connection) -> Result<Vec<String>, Error> {
    let mut made = Vec::new();
    if version(conn)? == 0 {
        return Ok(made);
    }
    for (table, sql) in REPAIRS {
        if has_table(conn, table)? {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.commit()?;
        made.push((*table).to_owned());
    }
    for (table, column, sql) in COLUMN_REPAIRS {
        if !has_table(conn, table)? || has_column(conn, table, column)? {
            continue;
        }
        conn.execute_batch(sql)?;
        made.push(format!("{table}.{column}"));
    }
    Ok(made)
}

/// The schema version a connection's file is at: `user_version`.
fn version(conn: &Connection) -> Result<u32, Error> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// Whether a migration failed because what it makes is there already: a
/// table or a column [`repair`] made before it ran. The migration's work
/// is done, so it is taken as applied.
fn already_there(error: &Error) -> bool {
    let message = error.to_string();
    message.contains("already exists") || message.contains("duplicate column name")
}

/// Apply every migration past the file's version, each in its own
/// transaction with the version bumped inside it. One whose table or
/// column the repair made already is taken as applied.
fn migrate(conn: &mut Connection) -> Result<(), Error> {
    let at = version(conn)?;
    // A file from a schema this Hydra does not know: made by a newer one,
    // or by an older one before the schema was settled. Say so rather than
    // read it wrong.
    if at as usize > MIGRATIONS.len() {
        return Err(Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISMATCH),
            Some(format!(
                "the ledger is at schema {at}, which this Hydra does not know: move {FILE_NAME} aside and import the recordings again"
            )),
        ));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(at as usize) {
        let next = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let tx = conn.transaction()?;
        match tx.execute_batch(sql) {
            Ok(()) => {}
            Err(e) if already_there(&e) => {}
            Err(e) => return Err(e),
        }
        tx.pragma_update(None, "user_version", next)?;
        tx.commit()?;
    }
    Ok(())
}
