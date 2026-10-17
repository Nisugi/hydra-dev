//! The creature registry: every creature the feed has shown, keyed by
//! `exist` id, with the current room's roster and what combat did to each.
//!
//! The registry is the id-keyed store, the room roster and housekeeping;
//! [`apply`] is the consumer that turns
//! [`ChunkFacts`](crate::state::combat::ChunkFacts) into creature state.
//! [`instance`] is one creature; [`body`] is where a wound lands.
//!
//! # Where the registry is fed from
//!
//! A creature is registered from a bolded `<a exist>` in `room objs` whose
//! id has a `<crtrStatus>` vouching for it in the same body. On the wire the
//! tag precedes the link it describes.
//!
//! **The frames arrive the other way round.** The parser emits the
//! `Frame::Component` first and the tags its body carried after it
//! (`parser/dispatch.rs`, `inline_paired`: *"After the frame, in wire
//! order"*). So the pairing runs link-first: the `room objs` body's bold
//! links are held in [`Creatures::apply_room_objs`], and each
//! `Frame::CreatureStatus` that follows claims its link in
//! [`Creatures::note_status`]. Either way, a creature is registered when a
//! tag vouches for its link. `<nav>` and each `room objs` refresh clear the
//! roster first.
//!
//! **Two choices, both toward keeping a fact:**
//!
//! 1. A `<crtrStatus>` for a creature already registered is applied at once,
//!    not held for the next room refresh, so a standalone tag for a known
//!    creature does not lag until the next `room objs`. The roster-marking
//!    a refresh does is done on both paths.
//! 2. A combat event that names a creature by `exist` id registers it if the
//!    feed has not yet (`Creatures::ensure`), rather than skipping an
//!    unknown id and losing the damage. An attack on it is proof it exists
//!    and is here -- unless the feed showed it leave in the same chunk: the
//!    facts are applied as the chunk closes, and tell of before it left.
//!
//! # Bounds
//!
//! `MAX_SIZE` instances; housekeeping every `HOUSEKEEPING_INTERVAL` server
//! seconds drops creatures unseen for `CLEANUP_MAX_AGE`, never one on the
//! live roster or the roster just replaced (the mid-refresh shelter).
//! Evictions and refusals are counted.

pub mod ally;
pub mod apply;
pub mod body;
pub mod boons;
pub mod instance;
pub mod prose;

use std::collections::{BTreeMap, VecDeque};

pub use ally::Ally;
pub use body::BodyPart;
pub use instance::CreatureInstance;
pub use prose::{BossPhase, Ending, SpellMark};

use crate::state::combat::target::Actor;
use crate::state::creature::status::{Classification, CreatureStatus};
use crate::state::room::RoomItem;

/// Most instances retained.
pub const MAX_SIZE: usize = 1000;
/// Seconds unseen before housekeeping removes a creature.
pub const CLEANUP_MAX_AGE: u32 = 600;
/// Seconds between housekeeping passes.
pub const HOUSEKEEPING_INTERVAL: u32 = 60;
/// How many touched creatures the death watch remembers (a bounded FIFO).
pub const DEATH_WATCH_MAX: usize = 256;
/// How many announced deaths are remembered, so each is reported once.
pub const DEATH_ANNOUNCED_MAX: usize = 1000;

/// The registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Creatures {
    instances: BTreeMap<i64, CreatureInstance>,
    /// The current room's creatures, in feed order.
    roster: Vec<i64>,
    /// The roster `clear_room` just replaced: sheltered from housekeeping
    /// while the refresh re-marks creatures one at a time.
    previous_roster: Vec<i64>,
    /// `<crtrStatus>` frames no link has vouched for: a standalone tag for
    /// a creature not yet seen. Cleared by the next `room objs` or `<nav>`.
    pending_status: BTreeMap<i64, CreatureStatus>,
    /// Bold `room objs` links awaiting the tag that follows their component:
    /// `(name, noun)` by id.
    pending_links: BTreeMap<i64, (String, String)>,
    /// Creatures an event touched, awaiting a `dead` flag; oldest first.
    death_watch: VecDeque<i64>,
    /// Creatures the FEED said left, by id, with the direction if one was
    /// named: `creature_message.rs`'s flee lines.
    ///
    /// **This is the third condition of the hiding rule** -- "not seen to
    /// leave". A creature off the roster that is in here walked out; one
    /// that is not, and did not die, is unaccounted for.
    ///
    /// An id leaves this map when it reappears on the roster
    /// ([`Self::mark_in_room`]), when the registry drops it (eviction and
    /// `cleanup_old`), and on a reconnect. So it cannot outgrow the thing it
    /// annotates, and a creature that fled, came BACK, and then hid is not
    /// still "seen to leave" -- the one case the inference exists for.
    seen_to_leave: std::collections::BTreeMap<i64, Option<String>>,
    /// Deaths already announced.
    death_announced: VecDeque<i64>,
    /// Per chunk: creatures a message stood up, and the line it was read
    /// on (`None`: after every crit).
    position_recovered: BTreeMap<i64, Option<usize>>,
    /// Creatures off the roster since the last chunk's facts were applied:
    /// gone from `room objs`, or left behind by a `<nav>`. Facts are applied
    /// as the chunk closes and tell of earlier in it, so one about a
    /// creature here does not put it back.
    left_this_chunk: std::collections::BTreeSet<i64>,
    last_housekeeping: Option<u32>,
    evicted: u64,
    refused: u64,
}

impl Creatures {
    // --- lookup ---------------------------------------------------------

    /// A creature by id.
    #[must_use]
    pub fn get(&self, id: i64) -> Option<&CreatureInstance> {
        self.instances.get(&id)
    }

    /// Give `actor` the fuller name its record carries when the line
    /// shortened it: `the giant warg` of a niveous giant warg. Only a
    /// record name that ends in the line's own is taken, so a record made
    /// from a line's raw link text never overwrites a cleaned name.
    pub fn rename_actor(&self, actor: &mut crate::state::combat::target::Actor) {
        if let Some(id) = actor.id.filter(|id| *id > 0)
            && let Some(known) = self.get(id)
            && known.name.len() > actor.name.len()
            && known
                .name
                .strip_suffix(actor.name.as_str())
                .is_some_and(|before| before.ends_with(' '))
        {
            actor.name.clone_from(&known.name);
        }
    }

    /// A creature by id, to change it.
    pub fn get_mut(&mut self, id: i64) -> Option<&mut CreatureInstance> {
        self.instances.get_mut(&id)
    }

    /// Every registered creature.
    pub fn all(&self) -> impl Iterator<Item = &CreatureInstance> {
        self.instances.values()
    }

    /// How many are registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    /// Is nothing registered?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// The current room's creature ids, in feed order.
    #[must_use]
    pub fn room_ids(&self) -> &[i64] {
        &self.roster
    }

    /// Every tracked creature in the room (`in_room`).
    pub fn in_room(&self) -> impl Iterator<Item = &CreatureInstance> {
        self.roster.iter().filter_map(|id| self.instances.get(id))
    }

    /// Attackable hostile creatures in the room: room membership from the
    /// roster, not a
    /// stale client target; `valid_target` and the `hostile` flag.
    pub fn targets(&self) -> impl Iterator<Item = &CreatureInstance> {
        self.in_room()
            .filter(|c| c.valid_target() && c.flag(Classification::Hostile))
    }

    /// Instances dropped to the size bound.
    #[must_use]
    pub const fn evicted(&self) -> u64 {
        self.evicted
    }

    /// Registrations refused because the room alone filled the registry.
    #[must_use]
    pub const fn refused(&self) -> u64 {
        self.refused
    }

    /// `<crtrStatus>` frames still waiting for their link.
    #[must_use]
    pub fn pending_status_count(&self) -> usize {
        self.pending_status.len()
    }

    /// Is this creature on the death watch?
    #[must_use]
    pub fn is_watching(&self, id: i64) -> bool {
        self.death_watch.contains(&id)
    }

    // --- registration ---------------------------------------------------

    /// Register or look up a creature, marking it present in the room.
    ///
    /// `None` when the registry is full of creatures in the current room --
    /// counted in [`Self::refused`].
    pub fn register(
        &mut self,
        id: i64,
        name: &str,
        noun: Option<&str>,
        now: Option<u32>,
    ) -> Option<&mut CreatureInstance> {
        self.mark_in_room(id);
        self.housekeep(now);
        if self.instances.contains_key(&id) {
            let c = self.instances.get_mut(&id)?;
            c.touch_seen(now);
            return Some(c);
        }
        if self.instances.len() >= MAX_SIZE {
            self.evict_stalest();
            if self.instances.len() >= MAX_SIZE {
                self.refused = self.refused.saturating_add(1);
                return None;
            }
        }
        // Its tag's characters: one no other creature here has (`targetid`).
        let taken = self
            .in_room()
            .filter(|c| c.id != id)
            .filter_map(|c| c.mark().map(|mark| mark.unique));
        let mark = crate::targetid::assign(id, taken);
        let mut creature = CreatureInstance::new(id, noun, name, now);
        creature.set_mark(mark);
        self.instances.insert(id, creature);
        self.instances.get_mut(&id)
    }

    /// Mark an id present in the room. `true` when newly added.
    ///
    /// **Arriving cancels a departure.** A creature on the roster again is
    /// here, so whatever the feed said about it leaving is history -- and if
    /// it now vanishes, that departure must not account for it.
    pub fn mark_in_room(&mut self, id: i64) -> bool {
        if self.roster.contains(&id) {
            return false;
        }
        self.left_this_chunk.remove(&id);
        self.roster.push(id);
        self.seen_to_leave.remove(&id);
        true
    }

    /// Ids that were in the room and are not now.
    ///
    /// Valid only between a roster rebuild and the next one:
    /// [`Self::clear_room`] moves the roster to `previous_roster`, so this is
    /// the difference the last restatement made.
    ///
    /// **Says nothing about WHY** — dead, walked off, or hidden. The caller
    /// decides, and `GameState::note_vanished` is the one that does.
    pub fn departed(&self) -> impl Iterator<Item = i64> + '_ {
        self.previous_roster
            .iter()
            .copied()
            .filter(|id| !self.roster.contains(id))
    }

    /// Record a departure the feed showed, if this line shows one.
    ///
    /// **Reads the markup** (`departure.rs`): the creature's `exist` id and the
    /// `<d>` direction link are both in the line, so there is no name lookup
    /// and no bestiary dependency. Only a creature this room knows is recorded
    /// -- a line about someone else's fight is not this room's news.
    pub fn read_departure(&mut self, line: &crate::state::lines::ChunkLine) -> Option<i64> {
        let departure = crate::state::departure::classify(line)?;
        self.instances.contains_key(&departure.id).then(|| {
            self.note_fled(departure.id, Some(departure.direction));
            departure.id
        })
    }

    /// The feed said this creature left, and which way if it said.
    ///
    /// Recorded per id rather than as a one-shot flag: two creatures can flee
    /// in one chunk, and a behavior asking about the second must not get the
    /// first's answer.
    pub fn note_fled(&mut self, id: i64, direction: Option<String>) {
        self.seen_to_leave.insert(id, direction);
    }

    /// Whether the feed said this creature left, and which way.
    ///
    /// `None`: nothing said so. `Some(None)`: it left and no direction was
    /// named, which is a real case -- *"slowly backs away, its teeth bared"*
    /// is a flee line with no direction in it.
    #[must_use]
    pub fn fled(&self, id: i64) -> Option<Option<&str>> {
        self.seen_to_leave.get(&id).map(|d| d.as_deref())
    }

    /// Creatures that left the room with nothing accounting for it: **gone, not
    /// dead, and not seen to leave.**
    ///
    /// All three conditions are needed: gone just means not in the room, not
    /// hid, and departed-and-not-dead is satisfied by a creature that simply
    /// walked out. The departure lines supply the third condition.
    ///
    /// **Still evidence rather than proof.** A creature can leave by a route
    /// the bestiary has no line for, and this reports it as unaccounted for; a
    /// consumer should treat the answer as "worth looking" rather than "it is
    /// certainly hiding".
    pub fn vanished_unaccounted(&self) -> impl Iterator<Item = i64> + '_ {
        self.departed().filter(move |id| {
            // An ending a line stated (`prose.rs`) accounts for it too.
            self.fled(*id).is_none()
                && !self
                    .instances
                    .get(id)
                    .is_some_and(|c| c.dead() || c.ending().is_some())
        })
    }

    /// Empty the roster; the registry is untouched.
    pub fn clear_room(&mut self) {
        self.previous_roster = std::mem::take(&mut self.roster);
        self.left_this_chunk
            .extend(self.previous_roster.iter().copied());
    }

    /// A `<nav>`: the roster and anything held belong to the room left.
    pub fn on_nav(&mut self) {
        self.clear_room();
        self.forget_marks();
        self.pending_status.clear();
        self.pending_links.clear();
    }

    /// A `<crtrStatus>` arrived. A known creature takes it at once
    /// (choice 1 in the module doc); a held `room objs` link is claimed,
    /// registering the creature; otherwise the tag is held.
    pub fn note_status(&mut self, status: CreatureStatus, times: (Option<u32>, Option<u32>)) {
        let Ok(id) = status.id.parse::<i64>() else {
            return;
        };
        let (seen, _) = times;
        if let Some(c) = self.instances.get_mut(&id) {
            c.sync_crtr_status_at(&status, times);
        } else if let Some((name, noun)) = self.pending_links.remove(&id) {
            if let Some(c) = self.register(id, &name, Some(&noun), seen) {
                c.sync_crtr_status_at(&status, times);
            }
        } else {
            self.pending_status.insert(id, status);
        }
    }

    /// A `room objs` body arrived: rebuild the roster from its bold links.
    ///
    /// A creature already known is re-marked present. One with a held tag is
    /// registered now. The rest are held for the tags that follow the
    /// component -- a bold link no tag ever vouches for (a ridden mount) is
    /// never registered.
    pub fn apply_room_objs(&mut self, items: &[RoomItem], times: (Option<u32>, Option<u32>)) {
        let (now, _) = times;
        self.clear_room();
        self.pending_links.clear();
        for item in items {
            let Ok(id) = item.id.parse::<i64>() else {
                continue;
            };
            if self.instances.contains_key(&id) {
                // Listed, so here: whatever a line said (`prose.rs`).
                if let Some(c) = self.register(id, &item.text, Some(&item.noun), now) {
                    c.relisted();
                }
            } else if let Some(status) = self.pending_status.remove(&id) {
                if let Some(c) = self.register(id, &item.text, Some(&item.noun), now) {
                    c.sync_crtr_status_at(&status, times);
                }
            } else {
                self.pending_links
                    .insert(id, (item.text.clone(), item.noun.clone()));
            }
        }
        self.pending_status.clear();
    }

    /// A combat event named this creature: register it if the feed has not
    /// (choice 2 in the module doc). Players and fixtures (non-positive
    /// ids) are never creatures.
    ///
    /// A creature that left the room in this chunk is not registered again:
    /// what the facts say happened to it, happened before it left.
    pub(super) fn ensure(&mut self, actor: &Actor, now: Option<u32>) -> Option<i64> {
        let id = actor.id.filter(|&i| i > 0)?;
        if self.left_this_chunk.contains(&id) {
            return self.instances.contains_key(&id).then_some(id);
        }
        if !self.instances.contains_key(&id) && actor.name.is_empty() {
            return None;
        }
        self.register(id, &actor.name, actor.noun.as_deref(), now)?;
        Some(id)
    }

    /// The one creature named `name`, if exactly one is -- a status line
    /// that names its creature rather than linking it. Named whole, or by
    /// the end of its name (`lizard` for a cave lizard), an article before
    /// it set aside: never by a part of a word, or `Liz` standing up would
    /// stand the lizard up.
    pub(super) fn only_named(&self, name: &str) -> Option<i64> {
        let lowered = name.trim().to_ascii_lowercase();
        let wanted = ["the ", "a ", "an "]
            .iter()
            .find_map(|article| lowered.strip_prefix(article))
            .unwrap_or(&lowered);
        if wanted.is_empty() {
            return None;
        }
        let ending = format!(" {wanted}");
        let mut found = self
            .instances
            .values()
            .filter(|c| {
                let have = c.name.to_ascii_lowercase();
                have == wanted || have.ends_with(&ending)
            })
            .map(|c| c.id);
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    // --- housekeeping -----------------------------------------------------

    /// Ids housekeeping never evicts: the live roster and the one before it.
    fn sheltered(&self, id: i64) -> bool {
        self.roster.contains(&id) || self.previous_roster.contains(&id)
    }

    /// Drop creatures unseen for `max_age` seconds; returns how many.
    pub fn cleanup_old(&mut self, now: Option<u32>, max_age: u32) -> usize {
        let Some(now) = now else {
            return 0;
        };
        let cutoff = now.saturating_sub(max_age);
        let before = self.instances.len();
        let shelter: Vec<i64> = self
            .instances
            .keys()
            .copied()
            .filter(|id| self.sheltered(*id))
            .collect();
        self.instances.retain(|id, c| {
            shelter.contains(id) || c.last_seen_at.is_none_or(|seen| seen >= cutoff)
        });
        // Trimmed WITH the registry, as the field doc promises.
        let instances = &self.instances;
        self.seen_to_leave
            .retain(|id, _| instances.contains_key(id));
        let removed = before - self.instances.len();
        self.evicted = self.evicted.saturating_add(removed as u64);
        removed
    }

    /// `cleanup_old` at most once per `HOUSEKEEPING_INTERVAL`.
    fn housekeep(&mut self, now: Option<u32>) -> usize {
        let Some(n) = now else {
            return 0;
        };
        if self
            .last_housekeeping
            .is_some_and(|last| n.saturating_sub(last) < HOUSEKEEPING_INTERVAL)
        {
            return 0;
        }
        self.last_housekeeping = Some(n);
        self.cleanup_old(now, CLEANUP_MAX_AGE)
    }

    /// Evict the least-recently-seen creature not in the room, preferring
    /// one outside the previous room too.
    fn evict_stalest(&mut self) -> Option<i64> {
        let candidates: Vec<(i64, Option<u32>)> = self
            .instances
            .values()
            .filter(|c| !self.roster.contains(&c.id))
            .map(|c| (c.id, c.last_seen_at))
            .collect();
        let preferred: Vec<&(i64, Option<u32>)> = candidates
            .iter()
            .filter(|(id, _)| !self.previous_roster.contains(id))
            .collect();
        let pool: Vec<&(i64, Option<u32>)> = if preferred.is_empty() {
            candidates.iter().collect()
        } else {
            preferred
        };
        let (id, _) = pool.into_iter().min_by_key(|(_, seen)| *seen)?;
        let id = *id;
        self.instances.remove(&id);
        self.seen_to_leave.remove(&id);
        self.evicted = self.evicted.saturating_add(1);
        Some(id)
    }

    // --- death watch ------------------------------------------------------

    /// Remember a creature an event touched, until a room refresh flags it
    /// dead or it leaves the registry.
    pub(super) fn watch_for_death(&mut self, id: i64) {
        self.death_watch.retain(|&w| w != id);
        self.death_watch.push_back(id);
        while self.death_watch.len() > DEATH_WATCH_MAX {
            self.death_watch.pop_front();
        }
    }

    /// Every watched creature now flagged dead, each once.
    pub(super) fn sweep_deaths(&mut self) -> Vec<Actor> {
        let mut dead = Vec::new();
        let watched: Vec<i64> = self.death_watch.iter().copied().collect();
        for id in watched {
            let Some(c) = self.instances.get(&id) else {
                self.death_watch.retain(|&w| w != id);
                continue;
            };
            // A kill a line stated (`prose.rs`) may never be flagged.
            if !(c.flag(Classification::Dead) || c.ending().is_some_and(Ending::killed)) {
                continue;
            }
            self.death_watch.retain(|&w| w != id);
            if self.death_announced.contains(&id) {
                continue;
            }
            self.death_announced.push_back(id);
            while self.death_announced.len() > DEATH_ANNOUNCED_MAX {
                self.death_announced.pop_front();
            }
            dead.push(Actor {
                id: Some(id),
                noun: c.noun.clone(),
                name: c.name.clone(),
            });
        }
        dead
    }

    // --- position recovery, per chunk -------------------------------------

    /// A new chunk: recoveries are per chunk.
    pub(super) fn begin_chunk(&mut self) {
        self.position_recovered.clear();
    }

    /// A message stood the creature up at `line`. Keeps the LATEST.
    pub(super) fn note_recovery(&mut self, id: i64, line: Option<usize>) {
        let prev = self.position_recovered.get(&id).copied();
        let later = match (prev, line) {
            (None, _) | (Some(Some(_)), None) => true,
            (Some(None), _) => false,
            (Some(Some(p)), Some(l)) => l >= p,
        };
        if later {
            self.position_recovered.insert(id, line);
        }
    }

    /// A later knockdown MESSAGE outranks the recovery.
    pub(super) fn clear_recovery(&mut self, id: i64) {
        self.position_recovered.remove(&id);
    }

    /// Did a message stand the creature up AFTER a crit on `crit_line`?
    /// A crit with no line falls back to "any recovery this chunk".
    pub(super) fn recovered_after(&self, id: i64, crit_line: Option<usize>) -> bool {
        match (self.position_recovered.get(&id), crit_line) {
            (None, _) => false,
            (Some(None), _) | (Some(Some(_)), None) => true,
            (Some(Some(at)), Some(line)) => *at > line,
        }
    }

    /// Forget who is in the room; keep what combat learned about each. The
    /// model's own reconnect invalidation, run on the session's reconnect,
    /// calls this.
    pub fn invalidate_for_reconnect(&mut self) {
        self.roster.clear();
        self.previous_roster.clear();
        // Departures are about the room the old connection was watching, the
        // same as the rosters they annotate.
        self.seen_to_leave.clear();
        self.pending_status.clear();
        self.pending_links.clear();
        self.position_recovered.clear();
        self.left_this_chunk.clear();
    }

    /// A chunk's facts are applied: who left during it is history now.
    pub(super) fn end_chunk(&mut self) {
        self.left_this_chunk.clear();
    }
}
