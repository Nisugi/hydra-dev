//! The facts of one chunk into the ledger's rows.
//!
//! The recorder holds a writing connection of its own and the ids it has
//! handed out this hunt: the row of each creature by its `exist` id, and
//! the last damaging attack and the last attack of any kind on each, for
//! crediting a death the room feed confirms later. Each chunk is one transaction.
//!
//! # Kill credit
//!
//! | `kill_credit` | How the killer was chosen |
//! |---|---|
//! | `crit` | a fatal crit on the hit: the killing blow itself |
//! | `last_own_hit` | the room feed confirmed the death; the last damaging attack on it was ours |
//! | `last_hit` | the same, but the last damaging attack was someone else's |
//! | `last_own_attack` | no damaging attack on record; the last attack of any kind on it was ours |
//! | `last_attack` | the same, but that attack was someone else's |
//! | none | the death was confirmed with no attack on record |
//!
//! A damaging attack is one with a hit of more than no damage. An effect's
//! tick with no owning cast, a bleed from a crit among them, is never the
//! last damaging attack: the hit before it stands, so a creature that bleeds
//! out is credited to whoever opened the wound.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use hydra_ledger::{Ledger, Who};
use hydra_model::crit::DamageType;
use hydra_model::state::character::gemstones::{Binding, Gemstones};
use hydra_model::state::combat::attack::AmbushKind;
use hydra_model::state::combat::event::HeldItem;
use hydra_model::state::combat::event::{
    AttackEvent, ChunkFacts, Crit, EventTarget, Fact, FlareEvent, Subject, UcsKind,
};
use hydra_model::state::combat::resolution::Resolution;
use hydra_model::state::combat::target::Actor;
use hydra_model::state::containers::ItemRef;
use hydra_model::state::creatures::body::BodyPart;
use hydra_model::state::effects::ActiveEffect;
use rusqlite::{Connection, Transaction, params};

/// Seconds without a combat event after which a hunt is over.
pub const IDLE_TIMEOUT: i64 = 300;

/// Why a row could not be written: `SQLite`'s word for it.
pub type Error = rusqlite::Error;

/// The hunt under way.
#[derive(Debug, Clone, Copy)]
struct Hunt {
    id: i64,
    /// When its last event happened.
    last_at: i64,
}

/// A chunk's facts into rows, on a connection of the recorder's own.
pub struct Recorder {
    conn: Connection,
    who: Who,
    hunt: Option<Hunt>,
    /// Attacks written this hunt.
    seq: i64,
    /// Chunks seen, for the life of the recorder.
    chunk_seq: i64,
    /// This hunt's creature rows by `exist` id.
    creatures: HashMap<i64, i64>,
    /// The last damaging attack on each creature row: its id, and whether
    /// it was ours.
    last_hit: HashMap<i64, (i64, bool)>,
    /// The last attack of any kind on each creature row, damaging or not.
    last_attack: HashMap<i64, (i64, bool)>,
    /// The flares of ours on each creature this hunt, by creature row: a
    /// lasting effect's tick is ours only when one of these set it off.
    own_flares: HashMap<i64, HashSet<String>>,
    /// Creature rows already marked killed this hunt.
    killed: HashSet<i64>,
    /// The character's gemstones as last carried on a chunk's facts; `None`
    /// until a listing has been.
    gemstones: Option<Arc<Gemstones>>,
    /// The set the hunt under way was written with; `None` when none was
    /// known as it opened.
    hunt_gemstones: Option<Arc<Gemstones>>,
    /// The items worn as last carried on a chunk's facts.
    worn: Option<Arc<Vec<ItemRef>>>,
    /// The hunt's open worn intervals: each item worn, by its id and
    /// name, to its row.
    open_gear: HashMap<(String, String), i64>,
    /// The effects up as last carried on a chunk's facts.
    effects: Option<Arc<Vec<ActiveEffect>>>,
    /// The hunt's open intervals: each effect up, by category and id, to
    /// its row.
    open_effects: HashMap<(String, String), i64>,
}

impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder")
            .field("who", &self.who)
            .field("hunt", &self.hunt)
            .finish_non_exhaustive()
    }
}

impl Recorder {
    /// A recorder for `who` over `ledger`.
    ///
    /// # Errors
    ///
    /// The file cannot be opened for writing.
    pub fn open(ledger: &Ledger, who: Who) -> Result<Self, Error> {
        Ok(Self {
            conn: ledger.writing()?,
            who,
            hunt: None,
            seq: 0,
            chunk_seq: 0,
            creatures: HashMap::new(),
            last_hit: HashMap::new(),
            last_attack: HashMap::new(),
            own_flares: HashMap::new(),
            killed: HashSet::new(),
            gemstones: None,
            hunt_gemstones: None,
            worn: None,
            open_gear: HashMap::new(),
            effects: None,
            open_effects: HashMap::new(),
        })
    }

    /// The hunt under way, by id.
    #[must_use]
    pub fn hunt(&self) -> Option<i64> {
        self.hunt.map(|h| h.id)
    }

    /// Close the hunt when nothing has happened for [`IDLE_TIMEOUT`] by
    /// `now`: the id of the hunt closed.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn check_idle(&mut self, now: i64) -> Result<Option<i64>, Error> {
        match self.hunt {
            Some(hunt) if now - hunt.last_at >= IDLE_TIMEOUT => self.close(),
            _ => Ok(None),
        }
    }

    /// Close the hunt under way, at its last event's time: its id.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn close(&mut self) -> Result<Option<i64>, Error> {
        let Some(hunt) = self.hunt.take() else {
            return Ok(None);
        };
        self.conn.execute(
            "UPDATE hunts SET ended_at = ?1 WHERE id = ?2",
            params![hunt.last_at, hunt.id],
        )?;
        self.conn.execute(
            "UPDATE hunt_effects SET ended_at = ?1 WHERE hunt_id = ?2 AND ended_at IS NULL",
            params![hunt.last_at, hunt.id],
        )?;
        self.open_effects.clear();
        self.conn.execute(
            "UPDATE hunt_gear SET ended_at = ?1 WHERE hunt_id = ?2 AND ended_at IS NULL",
            params![hunt.last_at, hunt.id],
        )?;
        self.open_gear.clear();
        self.creatures.clear();
        self.last_hit.clear();
        self.last_attack.clear();
        self.own_flares.clear();
        self.killed.clear();
        self.seq = 0;
        self.hunt_gemstones = None;
        Ok(Some(hunt.id))
    }

    /// The worn list a chunk carried: kept for the next hunt, and the hunt
    /// under way brought up to date at `at`: an interval opened for each
    /// item newly worn, closed for each taken off.
    fn take_worn(&mut self, items: &Arc<Vec<ItemRef>>, at: i64) -> Result<(), Error> {
        self.worn = Some(Arc::clone(items));
        if let Some(hunt) = self.hunt {
            self.sync_gear(hunt.id, at)?;
        }
        Ok(())
    }

    /// Open an interval for every item worn that has none, close every
    /// one no longer worn, as of `at`.
    fn sync_gear(&mut self, hunt: i64, at: i64) -> Result<(), Error> {
        let worn: Vec<ItemRef> = self.worn.as_ref().map(|w| w.to_vec()).unwrap_or_default();
        let keys: HashSet<(String, String)> = worn
            .iter()
            .map(|i| (i.id.clone(), i.text.clone()))
            .collect();
        let gone: Vec<(String, String)> = self
            .open_gear
            .keys()
            .filter(|k| !keys.contains(*k))
            .cloned()
            .collect();
        for key in gone {
            if let Some(row) = self.open_gear.remove(&key) {
                self.conn.execute(
                    "UPDATE hunt_gear SET ended_at = ?1 WHERE id = ?2",
                    params![at, row],
                )?;
            }
        }
        for item in worn {
            let key = (item.id.clone(), item.text.clone());
            if self.open_gear.contains_key(&key) {
                continue;
            }
            let gear_id = hydra_ledger::name_id(&self.conn, "gear", &item.text, None, None)?;
            self.conn.execute(
                "INSERT INTO hunt_gear (hunt_id, gear_id, exist_id, slot, began_at)
                 VALUES (?1, ?2, ?3, 'worn', ?4)",
                params![hunt, gear_id, item.id.parse::<i64>().ok(), at],
            )?;
            self.open_gear.insert(key, self.conn.last_insert_rowid());
        }
        Ok(())
    }

    /// The effects a chunk carried: kept for the next hunt, and the hunt
    /// under way brought up to date at `at`: an interval opened for each
    /// newly up, closed for each gone.
    fn take_effects(&mut self, effects: &Arc<Vec<ActiveEffect>>, at: i64) -> Result<(), Error> {
        self.effects = Some(Arc::clone(effects));
        if let Some(hunt) = self.hunt {
            self.sync_effects(hunt.id, at)?;
        }
        Ok(())
    }

    /// Open an interval for every effect up that has none, close every one
    /// whose effect is gone, as of `at`.
    fn sync_effects(&mut self, hunt: i64, at: i64) -> Result<(), Error> {
        let up: Vec<ActiveEffect> = self
            .effects
            .as_ref()
            .map(|e| e.to_vec())
            .unwrap_or_default();
        let keys: HashSet<(String, String)> = up
            .iter()
            .map(|e| (e.category.clone(), e.id.clone()))
            .collect();
        let gone: Vec<(String, String)> = self
            .open_effects
            .keys()
            .filter(|k| !keys.contains(*k))
            .cloned()
            .collect();
        for key in gone {
            if let Some(row) = self.open_effects.remove(&key) {
                self.conn.execute(
                    "UPDATE hunt_effects SET ended_at = ?1 WHERE id = ?2",
                    params![at, row],
                )?;
            }
        }
        for effect in up {
            let key = (effect.category.clone(), effect.id.clone());
            if self.open_effects.contains_key(&key) {
                continue;
            }
            let name_id = hydra_ledger::name_id(
                &self.conn,
                effect_kind(&effect.category),
                &effect.text,
                effect.id.parse::<i64>().ok(),
                None,
            )?;
            self.conn.execute(
                "INSERT INTO hunt_effects (hunt_id, name_id, began_at) VALUES (?1, ?2, ?3)",
                params![hunt, name_id, at],
            )?;
            self.open_effects.insert(key, self.conn.last_insert_rowid());
        }
        Ok(())
    }

    /// The gemstones a chunk carried: kept as the set the next hunt opens
    /// with. The hunt under way takes them when it opened with none known;
    /// a different set ends it, since a set cannot change in combat.
    fn take_gemstones(&mut self, set: &Arc<Gemstones>) -> Result<Option<i64>, Error> {
        let mut closed = None;
        if let Some(hunt) = self.hunt {
            match &self.hunt_gemstones {
                None => {
                    Self::write_gemstones(&self.conn, hunt.id, set)?;
                    self.hunt_gemstones = Some(Arc::clone(set));
                }
                Some(known) if !same_set(known, set) => closed = self.close()?,
                Some(_) => {}
            }
        }
        self.gemstones = Some(Arc::clone(set));
        Ok(closed)
    }

    /// The hunt's rows: each equipped gemstone's properties.
    fn write_gemstones(conn: &Connection, hunt: i64, set: &Gemstones) -> Result<(), Error> {
        let mut stmt = conn.prepare_cached(
            "INSERT INTO gemstone_rows (hunt_id, number, description, binding, property_id, rank, ranks)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for (gemstone, property) in set.equipped_properties() {
            let binding = match gemstone.binding {
                Binding::Greater => Some("greater"),
                Binding::Lesser => Some("lesser"),
                Binding::Unknown => None,
            };
            let property_id = hydra_ledger::name_id(
                conn,
                "property",
                &property.name,
                None,
                Some(&property.mnemonic),
            )?;
            stmt.execute(params![
                hunt,
                gemstone.number,
                gemstone.description,
                binding,
                property_id,
                property.rank.map(|(held, _)| held),
                property.rank.map(|(_, of)| of),
            ])?;
        }
        Ok(())
    }

    /// Record one chunk's facts. `now` stands in for the chunk's own time
    /// when it had none. The id of a hunt closed by the gap before it, when
    /// one was.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn record(&mut self, facts: &ChunkFacts, now: i64) -> Result<Option<i64>, Error> {
        let mut closed = None;
        if let Some(set) = &facts.gemstones {
            closed = self.take_gemstones(set)?;
        }
        let at = facts.at.map_or(now, i64::from);
        if let Some(items) = &facts.worn {
            self.take_worn(items, at)?;
        }
        if let Some(effects) = &facts.effects {
            self.take_effects(effects, at)?;
        }
        // A chunk with the set or the list alone opens no hunt.
        if facts.events.is_empty() && facts.facts.is_empty() {
            return Ok(closed);
        }
        if let Some(hunt) = self.hunt
            && at - hunt.last_at >= IDLE_TIMEOUT
        {
            closed = self.close()?;
        }
        let hunt = match self.hunt {
            Some(hunt) => hunt,
            None => self.open_hunt(at)?,
        };
        self.chunk_seq += 1;
        let tx = self.conn.transaction()?;
        let mut writer = ChunkWriter {
            tx: &tx,
            hunt: hunt.id,
            at,
            chunk_seq: self.chunk_seq,
            seq: &mut self.seq,
            creatures: &mut self.creatures,
            last_hit: &mut self.last_hit,
            last_attack: &mut self.last_attack,
            own_flares: &mut self.own_flares,
            killed: &mut self.killed,
            attack_ids: Vec::new(),
            flare_ids: HashMap::new(),
            room_targets: facts.room_targets,
        };
        writer.write(facts)?;
        tx.commit()?;
        self.hunt = Some(Hunt {
            id: hunt.id,
            last_at: at,
        });
        Ok(closed)
    }

    fn open_hunt(&mut self, at: i64) -> Result<Hunt, Error> {
        self.conn.execute(
            "INSERT INTO hunts (instance, character, started_at) VALUES (?1, ?2, ?3)",
            params![self.who.instance, self.who.character, at],
        )?;
        let hunt = Hunt {
            id: self.conn.last_insert_rowid(),
            last_at: at,
        };
        self.hunt = Some(hunt);
        if let Some(set) = &self.gemstones {
            Self::write_gemstones(&self.conn, hunt.id, set)?;
            self.hunt_gemstones = Some(Arc::clone(set));
        }
        self.sync_effects(hunt.id, at)?;
        self.sync_gear(hunt.id, at)?;
        Ok(hunt)
    }
}

/// Where a flare came from when not the weapon's own: the gauntlets lent
/// it (`gloves`), or a gemstone's property fired (`gemstone`).
/// The dictionary kind an effect dialog's rows are kept under.
fn effect_kind(category: &str) -> &'static str {
    match category {
        "Active Spells" => "spell",
        "Buffs" => "buff",
        "Debuffs" => "debuff",
        "Cooldowns" => "cooldown",
        _ => "effect",
    }
}

fn flare_source(flare: &hydra_model::state::combat::event::FlareEvent) -> Option<&'static str> {
    if flare.gloves {
        Some("gloves")
    } else if hydra_model::state::combat::defs::defs()
        .gemstone_property(&flare.name)
        .is_some()
    {
        Some("gemstone")
    } else {
        None
    }
}

/// A property as a set is judged by: the gemstone's number and words, the
/// property's mnemonic and its rank.
type PropertyRow = (u32, String, String, Option<(u8, u8)>);

/// Whether two sets equip the same properties at the same ranks: what a
/// hunt is judged to have run with.
fn same_set(a: &Gemstones, b: &Gemstones) -> bool {
    let rows = |set: &Gemstones| -> Vec<PropertyRow> {
        set.equipped_properties()
            .into_iter()
            .map(|(g, p)| (g.number, g.description.clone(), p.mnemonic.clone(), p.rank))
            .collect()
    };
    rows(a) == rows(b)
}

/// One chunk's writing, inside its transaction.
struct ChunkWriter<'a> {
    tx: &'a Transaction<'a>,
    hunt: i64,
    at: i64,
    chunk_seq: i64,
    seq: &'a mut i64,
    creatures: &'a mut HashMap<i64, i64>,
    last_hit: &'a mut HashMap<i64, (i64, bool)>,
    last_attack: &'a mut HashMap<i64, (i64, bool)>,
    own_flares: &'a mut HashMap<i64, HashSet<String>>,
    killed: &'a mut HashSet<i64>,
    /// The attack row of each event, by its index in the chunk.
    attack_ids: Vec<i64>,
    /// The flare row of each `(event, flare_seq)`, `flare_seq` 1-based.
    flare_ids: HashMap<(usize, usize), i64>,
    room_targets: usize,
}

impl ChunkWriter<'_> {
    fn write(&mut self, facts: &ChunkFacts) -> Result<(), Error> {
        for event in &facts.events {
            let id = self.attack(event)?;
            self.attack_ids.push(id);
        }
        // Lineage, now that every event has its row.
        for (index, event) in facts.events.iter().enumerate() {
            let id = self.attack_ids[index];
            let root = event
                .root
                .and_then(|r| self.attack_ids.get(r).copied())
                .unwrap_or(id);
            let parent = event.parent.and_then(|p| self.attack_ids.get(p).copied());
            self.tx.execute(
                "UPDATE attacks SET root_attack_id = ?1, parent_attack_id = ?2 WHERE id = ?3",
                params![root, parent, id],
            )?;
        }
        for (index, event) in facts.events.iter().enumerate() {
            self.body(index, event)?;
        }
        for fact in &facts.facts {
            self.fact(fact)?;
        }
        Ok(())
    }

    /// The creature's row this hunt, made on first sight. `None` for an
    /// actor with no `exist` id, or a player.
    fn creature(&mut self, actor: &Actor) -> Result<Option<i64>, Error> {
        let Some(exist) = actor.id.filter(|id| *id > 0) else {
            return Ok(None);
        };
        if let Some(&row) = self.creatures.get(&exist) {
            // A line may shorten the name; the fullest form seen is kept.
            self.tx.execute(
                "UPDATE creatures SET last_seen = ?1,
                    name = CASE WHEN length(?3) > length(COALESCE(name, '')) THEN ?3 ELSE name END
                 WHERE id = ?2",
                params![self.at, row, actor.name],
            )?;
            return Ok(Some(row));
        }
        self.tx.execute(
            "INSERT INTO creatures (hunt_id, exist_id, noun, name, first_seen, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![self.hunt, exist, actor.noun, actor.name, self.at],
        )?;
        let row = self.tx.last_insert_rowid();
        self.creatures.insert(exist, row);
        Ok(Some(row))
    }

    fn attack(&mut self, event: &AttackEvent) -> Result<i64, Error> {
        *self.seq += 1;
        let (creature, target_kind) = match &event.target {
            EventTarget::Creature(actor) => (self.creature(actor)?, "creature"),
            EventTarget::Foreign(_) => (None, "foreign"),
            EventTarget::None if event.inbound => (None, "self"),
            EventTarget::None => (None, "none"),
        };
        let outcomes: Vec<&str> = event.outcomes.iter().map(|o| o.as_str()).collect();
        let outcomes_all = (outcomes.len() > 1).then(|| outcomes.join(","));
        let gear = |item: Option<&HeldItem>| -> Result<Option<i64>, Error> {
            item.map(|i| hydra_ledger::name_id(self.tx, "gear", &i.name, None, None))
                .transpose()
        };
        let right_gear = gear(event.hands.as_ref().and_then(|h| h.right.as_ref()))?;
        let left_gear = gear(event.hands.as_ref().and_then(|h| h.left.as_ref()))?;
        self.tx.execute(
            "INSERT INTO attacks (hunt_id, seq, occurred_at, name, parent, parent_weapon,
                parent_confidence, via, creature_id, target_kind, attacker, attacker_exist_id,
                weapon, outcome, outcomes_all, aimed, ambush, attack_kind, inbound, orphan,
                foreign_caster, unowned, ours, chunk_seq, redirected_from,
                round, right_item, right_gear, left_item, left_gear)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30)",
            params![
                self.hunt,
                *self.seq,
                self.at,
                event.name,
                event.parent_flare.as_ref().map(|p| p.flare.clone()),
                event
                    .parent_flare
                    .as_ref()
                    .and_then(|p| p.weapon.as_ref().map(|w| w.name.clone())),
                event.parent_confidence.map(|c| match c {
                    hydra_model::state::combat::event::Confidence::Bracket => "bracket",
                    hydra_model::state::combat::event::Confidence::Count => "count",
                }),
                event.via_cast.then_some("cast"),
                creature,
                target_kind,
                event.attacker.as_ref().map(|a| a.name.clone()),
                event.attacker.as_ref().and_then(|a| a.id),
                event.weapon,
                outcomes.first(),
                outcomes_all,
                event.aimed,
                event.ambush,
                event.attack_kind.map(AmbushKind::as_str),
                event.inbound,
                event.orphan,
                event.foreign_caster,
                event.unowned,
                event.is_ours(),
                self.chunk_seq,
                event.redirect.as_ref().map(|r| r.intended.clone()),
                event.round,
                event
                    .hands
                    .as_ref()
                    .and_then(|h| h.right.as_ref())
                    .and_then(|i| i.id),
                right_gear,
                event
                    .hands
                    .as_ref()
                    .and_then(|h| h.left.as_ref())
                    .and_then(|i| i.id),
                left_gear,
            ],
        )?;
        Ok(self.tx.last_insert_rowid())
    }

    /// An event's rolls, hits, flares and their hits, now that its row and
    /// its lineage are written.
    fn body(&mut self, index: usize, event: &AttackEvent) -> Result<(), Error> {
        let attack = self.attack_ids[index];
        let swing_creature = match &event.target {
            EventTarget::Creature(actor) => self.creature(actor)?,
            _ => None,
        };
        for (seq, r) in event.resolutions.iter().enumerate() {
            self.resolution(attack, None, seq + 1, r)?;
        }
        // The attack's own hits land on its creature; an inbound attack's
        // land on us, a creature of none.
        let own_target = if event.inbound { None } else { swing_creature };
        for (seq, hit) in event.hits.iter().enumerate() {
            self.hit(attack, None, own_target, seq + 1, hit)?;
        }
        if let Some(creature) = own_target {
            self.touched(
                creature,
                attack,
                event.is_ours(),
                &event.hits,
                event.unowned,
            );
        }
        for (seq, flare) in event.flares.iter().enumerate() {
            let (flare_id, ours) = self.flare(
                attack,
                seq + 1,
                flare,
                swing_creature,
                event.flares_can_be_ours(),
                event.name != "unknown",
            )?;
            self.flare_ids.insert((index, seq + 1), flare_id);
            let target = match flare.target.as_ref().filter(|a| a.id.is_some()) {
                Some(actor) => self.creature(actor)?,
                None if event.inbound => None,
                None => swing_creature,
            };
            for (hseq, r) in flare.resolutions.iter().enumerate() {
                self.resolution(attack, Some(flare_id), hseq + 1, r)?;
            }
            for (hseq, hit) in flare.hits.iter().enumerate() {
                self.hit(attack, Some(flare_id), target, hseq + 1, hit)?;
            }
            if let Some(creature) = target {
                self.touched(
                    creature,
                    attack,
                    ours && !event.inbound,
                    &flare.hits,
                    event.unowned,
                );
            }
        }
        Ok(())
    }

    /// An attack or flare that reached `creature`: always its last attack,
    /// and its last damaging one when a hit did damage and the attack is not
    /// an unowned tick.
    fn touched(
        &mut self,
        creature: i64,
        attack: i64,
        ours: bool,
        hits: &[hydra_model::state::combat::event::Hit],
        unowned: bool,
    ) {
        self.last_attack.insert(creature, (attack, ours));
        if !unowned && hits.iter().any(|h| h.damage > 0) {
            self.last_hit.insert(creature, (attack, ours));
        }
    }

    fn resolution(
        &self,
        attack: i64,
        flare: Option<i64>,
        seq: usize,
        r: &Resolution,
    ) -> Result<(), Error> {
        self.tx.execute(
            "INSERT INTO resolutions (attack_id, flare_id, seq, type, attacker_stat,
                defender_stat, modifier, roll, bonus, penalty, result, total)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                attack,
                flare,
                i64::try_from(seq).unwrap_or(0),
                r.kind.as_str(),
                r.attacker_stat,
                r.defender_stat,
                r.modifier,
                r.roll,
                r.bonus,
                r.penalty,
                r.result,
                r.total,
            ],
        )?;
        Ok(())
    }

    fn flare(
        &mut self,
        attack: i64,
        seq: usize,
        flare: &FlareEvent,
        swing_creature: Option<i64>,
        can_be_ours: bool,
        named: bool,
    ) -> Result<(i64, bool), Error> {
        let creature = match flare.target.as_ref().filter(|a| a.id.is_some()) {
            Some(actor) => self.creature(actor)?,
            None => swing_creature,
        };
        // Ours by its line and its attack; then a tick is ours only when a
        // flare of ours set it off on that creature, and a line that names
        // no owner is ours only on a named swing of ours.
        let defs = hydra_model::state::combat::defs::defs();
        let ours = flare.is_ours()
            && can_be_ours
            && match hydra_model::state::combat::defs::Defs::tick_of(&flare.name) {
                Some(start) => creature.is_some_and(|c| {
                    self.own_flares
                        .get(&c)
                        .is_some_and(|names| names.iter().any(|n| n.starts_with(start)))
                }),
                None => named || defs.names_its_owner(&flare.name),
            };
        if ours
            && hydra_model::state::combat::defs::Defs::tick_of(&flare.name).is_none()
            && let Some(c) = creature
        {
            self.own_flares
                .entry(c)
                .or_default()
                .insert(flare.name.clone());
        }
        // What a spreading flare could have reached: the room's living
        // hostiles less the one it was fired at. A flare that rides each
        // target of a swing but spreads to no other is not one.
        let eligible = defs
            .spreads(&flare.name)
            .then(|| i64::try_from(self.room_targets.saturating_sub(1)).unwrap_or(0));
        let name_id = hydra_ledger::name_id(self.tx, "flare", &flare.name, None, None)?;
        self.tx.execute(
            "INSERT INTO flare_rows (attack_id, seq, name_id, damaging, creature_id, weapon, outcome,
                ours, eligible, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                attack,
                i64::try_from(seq).unwrap_or(0),
                name_id,
                flare.damaging,
                creature,
                flare.weapon.as_ref().map(|w| w.name.clone()),
                flare
                    .outcomes
                    .first()
                    .map(|o| o.as_str().to_owned())
                    .or_else(|| flare.kind.clone()),
                ours,
                eligible,
                flare_source(flare),
            ],
        )?;
        Ok((self.tx.last_insert_rowid(), ours))
    }

    fn hit(
        &mut self,
        attack: i64,
        flare: Option<i64>,
        creature: Option<i64>,
        seq: usize,
        hit: &hydra_model::state::combat::event::Hit,
    ) -> Result<(), Error> {
        let crit = hit.crit.as_ref();
        self.tx.execute(
            "INSERT INTO hits (attack_id, flare_id, hunt_id, creature_id, seq, damage, location,
                body_part, crit_type, crit_rank, wound_rank, fatal, amputated,
                secondary_location, secondary_rank, line_seq)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                attack,
                flare,
                self.hunt,
                creature,
                i64::try_from(seq).unwrap_or(0),
                hit.damage,
                crit.map(|c| c.location.as_str()),
                crit.and_then(|c| BodyPart::from_location(c.location))
                    .map(BodyPart::as_str),
                crit.and_then(|c| c.damage_type).map(DamageType::as_str),
                crit.and_then(|c| c.rank),
                crit.and_then(|c| c.wound_rank),
                crit.is_some_and(|c| c.fatal),
                crit.is_some_and(|c| c.amputated),
                crit.and_then(|c| c.secondary_wound)
                    .map(|w| w.location.as_str()),
                crit.and_then(|c| c.secondary_wound).map(|w| w.wound_rank),
                i64::try_from(hit.line).unwrap_or(0),
            ],
        )?;
        if let (Some(creature), Some(crit)) = (creature, crit)
            && crit.fatal
        {
            self.kill(creature, Some(attack), Some("crit"))?;
        }
        Ok(())
    }

    /// A creature killed, once: the first word on it stands.
    fn kill(
        &mut self,
        creature: i64,
        attack: Option<i64>,
        credit: Option<&str>,
    ) -> Result<(), Error> {
        if self.killed.contains(&creature) {
            return Ok(());
        }
        self.killed.insert(creature);
        self.tx.execute(
            "UPDATE creatures SET killed_at = ?1, killed_by_attack_id = ?2, kill_credit = ?3
             WHERE id = ?4",
            params![self.at, attack, credit, creature],
        )?;
        Ok(())
    }

    // One arm per kind of fact: splitting them would hide the match.
    #[allow(clippy::too_many_lines)]
    fn fact(&mut self, fact: &Fact) -> Result<(), Error> {
        match fact {
            Fact::Status {
                subject,
                status,
                action,
                event,
                flare_seq,
                ..
            } => {
                let (creature, name) = match subject {
                    Subject::Creature(actor) => (self.creature(actor)?, actor.name.clone()),
                    Subject::Us => (None, "self".to_owned()),
                };
                let (attack, flare) = self.rode(*event, *flare_seq);
                self.status_row(
                    creature,
                    &name,
                    attack,
                    flare,
                    "status",
                    Some(status.as_str()),
                    Some(match action {
                        hydra_model::state::combat::status::StatusAction::Add => "add",
                        hydra_model::state::combat::status::StatusAction::Remove => "remove",
                    }),
                    None,
                    None,
                    None,
                )
            }
            Fact::Stun {
                creature,
                rounds,
                event,
                flare_seq,
            } => {
                let row = self.creature(creature)?;
                let (attack, flare) = self.rode(Some(*event), *flare_seq);
                self.status_row(
                    row,
                    &creature.name,
                    attack,
                    flare,
                    "stun",
                    Some("stunned"),
                    Some("add"),
                    Some(i64::from(*rounds)),
                    None,
                    None,
                )
            }
            Fact::Roundtime {
                creature,
                seconds,
                event,
                flare_seq,
            } => {
                let row = self.creature(creature)?;
                let (attack, flare) = self.rode(Some(*event), *flare_seq);
                self.status_row(
                    row,
                    &creature.name,
                    attack,
                    flare,
                    "roundtime",
                    Some("roundtime"),
                    Some("add"),
                    Some(i64::from(*seconds)),
                    None,
                    None,
                )
            }
            Fact::SpellLoss {
                subject,
                spell,
                spell_name,
                cause,
            } => {
                let row = self.creature(subject)?;
                let cause = cause.map(|c| match c {
                    hydra_model::state::combat::event::LossCause::Dispel => "dispel",
                    hydra_model::state::combat::event::LossCause::Death => "death",
                });
                self.status_row(
                    row,
                    &subject.name,
                    None,
                    None,
                    "spell_loss",
                    None,
                    Some("remove"),
                    None,
                    Some((spell.map(i64::from), spell_name.as_str())),
                    cause,
                )
            }
            Fact::Ucs { creature, kind } => {
                let row = self.creature(creature)?;
                let (status, value) = match kind {
                    UcsKind::Position(tier) => ("position", Some(tier.as_str())),
                    UcsKind::PositionInbound(tier) => ("position_inbound", Some(tier.as_str())),
                    UcsKind::Tierup(attack) => ("tierup", Some(attack.as_str())),
                    UcsKind::SmiteOn => ("smite", Some("on")),
                    UcsKind::SmiteOff => ("smite", Some("off")),
                };
                self.status_row(
                    row,
                    &creature.name,
                    None,
                    None,
                    "ucs",
                    Some(status),
                    value,
                    None,
                    None,
                    None,
                )
            }
            Fact::Dead { creature } => {
                let Some(row) = self.creature(creature)? else {
                    return Ok(());
                };
                match (
                    self.last_hit.get(&row).copied(),
                    self.last_attack.get(&row).copied(),
                ) {
                    (Some((attack, true)), _) => self.kill(row, Some(attack), Some("last_own_hit")),
                    (Some((attack, false)), _) => self.kill(row, Some(attack), Some("last_hit")),
                    (None, Some((attack, true))) => {
                        self.kill(row, Some(attack), Some("last_own_attack"))
                    }
                    (None, Some((attack, false))) => {
                        self.kill(row, Some(attack), Some("last_attack"))
                    }
                    (None, None) => self.kill(row, None, None),
                }
            }
        }
    }

    /// The attack and flare rows a fact rode, when it rode one.
    fn rode(&self, event: Option<usize>, flare_seq: Option<usize>) -> (Option<i64>, Option<i64>) {
        let attack = event.and_then(|e| self.attack_ids.get(e).copied());
        let flare = event
            .zip(flare_seq)
            .and_then(|key| self.flare_ids.get(&key).copied());
        (attack, flare)
    }

    #[allow(clippy::too_many_arguments)]
    fn status_row(
        &self,
        creature: Option<i64>,
        subject: &str,
        attack: Option<i64>,
        flare: Option<i64>,
        kind: &str,
        status: Option<&str>,
        action: Option<&str>,
        value: Option<i64>,
        spell: Option<(Option<i64>, &str)>,
        cause: Option<&str>,
    ) -> Result<(), Error> {
        self.tx.execute(
            "INSERT INTO statuses (hunt_id, creature_id, subject, attack_id, flare_id,
                occurred_at, kind, status, action, value, spell, spell_name, cause, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                self.hunt,
                creature,
                subject,
                attack,
                flare,
                self.at,
                kind,
                status,
                action,
                value,
                spell.and_then(|(number, _)| number),
                spell.map(|(_, name)| name),
                cause,
                if attack.is_some() { "direct" } else { "window" },
            ],
        )?;
        Ok(())
    }
}

/// A crit's place on the figure, for a report that draws wounds.
#[must_use]
pub fn body_part(crit: &Crit) -> Option<&'static str> {
    BodyPart::from_location(crit.location).map(BodyPart::as_str)
}
