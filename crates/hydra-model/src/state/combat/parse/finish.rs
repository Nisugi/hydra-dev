//! End of chunk: the hold, the orphan sinks, the emit, and resolving each
//! event's lineage to indices.

use std::collections::BTreeMap;

use crate::state::combat::defs::defs;
use crate::state::combat::event::{AttackEvent, ChunkFacts, EventTarget, Fact};
use crate::state::combat::outcome::OutcomeKind;
use crate::state::combat::target::Actor;

use super::cursor::Cursor;

impl Cursor<'_> {
    /// Orphaned rolls no attack claimed (trailing rider maneuvers, a
    /// bespoke initiation): a synthetic unknown bound to the creature being
    /// fought. Without it, 21% of exchanges were measured lost. Rolls that
    /// followed a nearby player's lines are theirs.
    fn bind_orphaned_rolls(&mut self) {
        if self.pending_resolutions.is_empty() {
            return;
        }
        let anchor = self.current_target.clone().or_else(|| {
            self.events
                .last()
                .and_then(|&id| self.ev(id).target.creature().cloned())
        });
        let Some(anchor) = anchor.filter(|a| a.id.is_some()) else {
            return;
        };
        let mut ev = self.blank("unknown", EventTarget::Creature(anchor));
        ev.resolutions.append(&mut self.pending_resolutions);
        if let Some(name) = &self.foreign_latch {
            ev.attacker = Some(Actor::unlinked(name));
            ev.foreign_caster = true;
        }
        let id = self.open(ev);
        self.events.push(id);
    }

    /// Close the chunk and produce its facts.
    pub fn finish(mut self) -> ChunkFacts {
        // A shake of the ground that did not fell us: the game prints
        // nothing for a warding made, so the shake stands as it.
        for id in 0..self.pool.len() {
            let e = &self.pool[id];
            if e.name == "tremors" && e.inbound && e.outcomes.is_empty() && e.attack_born {
                self.pool[id].outcomes.push(OutcomeKind::Resisted);
            }
        }
        // The last event -- unless it is a bare gesture whose spell result
        // has not arrived: "You gesture at X." ends a chunk, and the lash
        // opens the next. Held for ONE chunk.
        if let Some(cur) = self.current {
            let e = self.ev(cur);
            // A creature's attack rolled but not yet resolved is held the
            // same way: its "Warded off!" or its fear's result can come
            // after the prompt.
            let rolled_inbound = e.inbound
                && !e.held
                && e.outcomes.is_empty()
                && e.hits.is_empty()
                && !e.resolutions.is_empty();
            if (self.bare_cast(cur) && !e.held && e.attacker.is_none()) || rolled_inbound {
                let mut held = e.clone();
                held.root = None;
                held.parent = None;
                self.tracker.held_cast = Some(held);
                // Queued already by an earlier line: it leaves with the
                // next chunk, not this one.
                self.events.retain(|&id| id != cur);
            } else if self.savable(cur) {
                self.save_event(cur);
            }
        }

        self.bind_orphaned_rolls();

        // The orphan sink: targetless, never applied, exists for recorders.
        if !self.orphan_hits.is_empty()
            || !self.orphan_outcomes.is_empty()
            || !self.pending_resolutions.is_empty()
        {
            let mut ev = self.blank("unknown", EventTarget::None);
            ev.hits.append(&mut self.orphan_hits);
            ev.outcomes.append(&mut self.orphan_outcomes);
            ev.resolutions.append(&mut self.pending_resolutions);
            ev.orphan = true;
            let id = self.open(ev);
            self.events.push(id);
        }

        // Pre-flares no swing claimed. Ones that resolved damage against a
        // known target are HELD for one chunk (dispel-on-nock); one already
        // held once is wrapped as its own event so the damage is not dropped.
        let pending = std::mem::take(&mut self.pending_flares);
        // A reactive flare no attack line preceded: the bark absorbed a blow
        // the reader has no line for. The blow was real and was stopped, so
        // it is an inbound attack of its own, intercepted.
        // Only a barrier's: a sidestep or a warding's flare says nothing
        // was stopped.
        let (reactive, pending): (Vec<_>, Vec<_>) = pending
            .into_iter()
            .partition(|f| f.reactive && defs().barrier(&f.name).is_some());
        // The game prints an absorb before the maneuver it absorbed: a
        // reactive flare with no attack line before it goes to the first
        // inbound attack of the chunk that has no barrier of its own yet.
        let mut reactive = reactive;
        let mut kept = Vec::new();
        for f in reactive.drain(..) {
            let later = self.events.iter().copied().find(|id| {
                let e = self.ev(*id);
                // A flare after the attack's line is claimed as it is read,
                // so what is still pending here came before any attack.
                e.inbound && !e.flares.iter().any(|g| g.reactive)
            });
            match later {
                Some(id) => self.ev_mut(id).flares.push(f),
                None => kept.push(f),
            }
        }
        let reactive = kept;
        for f in reactive {
            let mut ev = self.blank("unknown", EventTarget::None);
            ev.inbound = true;
            ev.attacker.clone_from(&f.attacker);
            ev.outcomes.push(OutcomeKind::Intercept);
            ev.flares.push(f);
            let id = self.open(ev);
            self.events.push(id);
        }
        let (hold, wrap): (Vec<_>, Vec<_>) = pending
            .into_iter()
            .partition(|f| f.target.is_some() && !f.hits.is_empty() && !f.held);
        self.tracker.held_pre_flares = hold;
        for f in wrap {
            let Some(target) = f.target.clone() else {
                continue;
            };
            if f.hits.is_empty() {
                continue;
            }
            let mut ev = self.blank(&f.name, EventTarget::Creature(target));
            ev.weapon = f.weapon.as_ref().map(|w| w.name.clone());
            ev.flares.push(f);
            let id = self.open(ev);
            self.events.push(id);
        }

        // a deferred cast whose swing never saved still carries its facts
        for c in std::mem::take(&mut self.deferred_casts) {
            if !self.events.contains(&c) {
                self.events.push(c);
            }
        }

        self.emit()
    }

    /// Resolve pool ids to emit indices, as `process` resolves object
    /// references to uids: an unemitted root is self, an unemitted parent is
    /// none, an unemitted status event is none.
    fn emit(self) -> ChunkFacts {
        let index: BTreeMap<usize, usize> = self
            .events
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, i))
            .collect();
        let mut pool = self.pool;
        let events: Vec<AttackEvent> = self
            .events
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let mut e = std::mem::take(&mut pool[id]);
                e.root = Some(e.root.and_then(|r| index.get(&r).copied()).unwrap_or(i));
                e.parent = e.parent.and_then(|p| index.get(&p).copied());
                e
            })
            .collect();
        let facts: Vec<Fact> = self
            .facts
            .into_iter()
            .map(|f| match f {
                Fact::Status {
                    subject,
                    status,
                    action,
                    event,
                    flare_seq,
                    line,
                } => Fact::Status {
                    subject,
                    status,
                    action,
                    event: event.and_then(|e| index.get(&e).copied()),
                    flare_seq,
                    line,
                },
                other => other,
            })
            .collect();
        let marks =
            crate::state::combat::marks::line_marks(&events, &facts, &self.announced, self.lines);
        let round = self.tracker.volley_round.filter(|r| *r > 0);
        let mut events = events;
        for ev in &mut events {
            if ev.name == "volley" && !ev.inbound {
                ev.round = round;
            }
        }
        ChunkFacts {
            events,
            facts,
            at: self.at,
            marks,
            // Stamped by the state as the chunk closes, from the room and
            // the character.
            room_targets: 0,
            gemstones: None,
            worn: None,
            effects: None,
        }
    }
}
