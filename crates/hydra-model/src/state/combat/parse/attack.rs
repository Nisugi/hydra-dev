//! Attack initiations: the branch that opens events.
//!
//! Runs in both states -- a new attack while seeking damage closes the
//! previous event -- and is where every modifier armed by an earlier line
//! (ambush, redirect, nock, pre-flares, held rolls) is claimed. One
//! branch, in phases.

use crate::state::combat::attack::{AttackLine, TargetKind, attackerless_line, swing_weapon};
use crate::state::combat::damage::DamageLine;
use crate::state::combat::defs::{Role, defs};
use crate::state::combat::event::{Confidence, EventTarget, Hit, ParentFlare};
use crate::state::combat::resolution::ResolutionKind;
use crate::state::combat::target::Actor;
use crate::state::combat::tracker::ForeignSpell;
use crate::state::lines::ChunkLine;

/// How long a nearby player's multi-round spell stays theirs after its last
/// round, with no closing line seen.
const FOREIGN_SPELL_SECONDS: u32 = 60;

/// Spells left working in a room: their lines name nobody and come for as
/// long as they last, while the caster may have gone and come back. Whose
/// each is, is whose gesture came before it appeared.
const ROOM_SPELLS: [&str; 2] = ["grasp_of_the_grave", "tangleweed"];

/// A volley's arrows, which name nobody and fall for rounds after the line
/// that looses them, which says whose they are.
const VOLLEY: &str = "volley";

/// How long a room spell stays its caster's after it was last seen.
const ROOM_SPELL_SECONDS: u32 = 180;

use super::TREMOR_SECONDS;
use super::cursor::{Cursor, EvId, ReleasedParent, speaks_to_us, starts_you};
use super::{LineCtx, SINGLE_HIT_ATTACKS, SUMMARY_DAMAGE_ATTACKS, UNOWNED_TICK_ATTACKS};

/// A switch artifact's inherited lineage, carried to the event that replaces
/// it on the same line.
struct Lineage {
    root: Option<EvId>,
    parent: Option<EvId>,
    confidence: Option<Confidence>,
}

/// The other player whose volley a line looses.
fn volley_archer(text: &str) -> Option<Actor> {
    let (before, _) = text
        .split_once(" looses arrow after arrow ")
        .or_else(|| text.split_once(" looses bolt after bolt "))?;
    let archer = before.rsplit(", ").next().unwrap_or(before).trim();
    Some(Actor::unlinked(archer))
}

impl Cursor<'_> {
    /// The `(spell, victim)` key of the `DoT` ownership table.
    fn cast_owner_key(name: &str, target: &EventTarget) -> (String, String) {
        let victim = match target {
            EventTarget::Creature(a) => a.id.map_or_else(|| a.name.clone(), |i| i.to_string()),
            EventTarget::Foreign(n) => n.clone(),
            EventTarget::None => String::new(),
        };
        (name.to_owned(), victim)
    }

    /// The attack branch. `atk` is the line's initiation, already gated:
    /// `None` when an ambush or redirect prefix took the line.
    pub fn handle_attack(&mut self, ctx: &LineCtx, line: &ChunkLine, atk: AttackLine) {
        if atk.name == "cast" && !atk.inbound {
            let whose = if starts_you(&ctx.text) {
                Some(None)
            } else {
                atk.attacker
                    .as_ref()
                    .filter(|a| a.is_player())
                    .map(|a| Some(a.clone()))
            };
            if let Some(whose) = whose {
                self.tracker.rooms.last_gesture = Some((whose, self.at));
            }
        }
        let superseded_cast = self.supersede_bare_cast(ctx, &atk);
        self.note_single_hit_parent(ctx, &atk);
        self.close_previous(ctx, line, &atk);
        let artifact_lineage = self.take_artifact_lineage(ctx);
        let id = self.open_attack_event(ctx, line, atk, superseded_cast);
        let name = self.ev(id).name.clone();
        self.stamp_lineage(id, &ctx.text, artifact_lineage);

        // Record ownership of a DoT from its CAST line. Cast lines carry no
        // inline damage, and inline damage is added below, so this always
        // runs; a "no hits yet" guard would be a tautology here.
        if UNOWNED_TICK_ATTACKS.contains(&name.as_str()) {
            let e = self.ev(id);
            let owner = if e.foreign_caster {
                Some(false)
            } else if e.attacker.is_none() && starts_you(&ctx.text) {
                Some(true)
            } else {
                None
            };
            self.cast_owner
                .insert(Self::cast_owner_key(&name, &e.target), owner);
        }

        // Claimed: the ambush belongs to this attack only.
        self.pending_ambush = None;
        self.current_target = self
            .ev(id)
            .target
            .creature()
            .filter(|a| a.id.is_some())
            .cloned();
        self.bind_assault(id, &name);

        // Inline damage: DoT ticks are the whole event, message and damage in
        // one. Summary-damage attacks print the total the next line repeats.
        if !SUMMARY_DAMAGE_ATTACKS.contains(&name.as_str())
            && let Some(inline) = DamageLine::classify(line)
        {
            self.ev_mut(id).hits.push(Hit {
                damage: inline.amount,
                crit: None,
                line: ctx.index,
            });
        }
        if let Some(o) = ctx.same_line_outcome {
            self.ev_mut(id).outcomes.push(o);
        }
        // The arms' one line says how it ended: pinned, or avoided.
        if self.ev(id).name == "grasp_of_the_grave" {
            let ended = if ctx.text.contains(", but ") {
                crate::state::combat::outcome::OutcomeKind::Evade
            } else {
                crate::state::combat::outcome::OutcomeKind::Hit
            };
            self.ev_mut(id).outcomes.push(ended);
        }

        // A new swing claims pre-flares and held rolls. An inbound
        // attack claims neither: both were produced by OUR weapon. It does
        // claim its own line's reactive flare (the bark's absorb written on
        // the attack's line): that flare is this attack's, not a later
        // swing's, and not an attack of its own.
        if self.ev(id).inbound {
            while self
                .pending_flares
                .last()
                .is_some_and(|f| f.line == ctx.index && f.reactive)
            {
                if let Some(f) = self.pending_flares.pop() {
                    self.ev_mut(id).flares.push(f);
                }
            }
        } else {
            self.claim_pending_flares(id);
            let mut rolls = std::mem::take(&mut self.pending_resolutions);
            self.ev_mut(id).resolutions.append(&mut rolls);
        }
        self.claim_maneuver_rolls(id);
        self.flare_ctx = None;
        self.seeking_damage = true;
    }

    /// A bare gesture `cast` is the WRAPPER for the spell-specific
    /// initiation that follows: hand its rolls and fact-less flares to the
    /// new event and discard it. A HELD cast is superseded only by a
    /// spell-result line, never by a fresh 2p initiation of our own.
    fn supersede_bare_cast(&mut self, ctx: &LineCtx, atk: &AttackLine) -> bool {
        let Some(cur) = self.current else {
            return false;
        };
        let e = self.ev(cur);
        let same_attacker = match (&atk.attacker, &e.attacker) {
            (None, _) => true,
            (Some(a), Some(c)) => a.name == c.name,
            (Some(_), None) => false,
        };
        let supersedes =
            self.bare_cast(cur) && same_attacker && (!e.held || !starts_you(&ctx.text));
        if !supersedes {
            return false;
        }
        // The spell line that follows a creature's gesture seldom names
        // it: the gesture's caster is the spell's.
        if e.attacker.as_ref().is_some_and(|a| !a.is_player()) {
            let caster = e.attacker.clone();
            self.last_inbound_attacker = caster;
        }
        let e = self.ev_mut(cur);
        let mut rolls = std::mem::take(&mut e.resolutions);
        let mut flares = std::mem::take(&mut e.flares);
        rolls.append(&mut self.pending_resolutions);
        self.pending_resolutions = rolls;
        self.pending_flares.append(&mut flares);
        self.current = None;
        true
    }

    /// A one-hit side effect remembers the event it cut in front of; its
    /// own line names ITS victim, so the switcher has already saved the
    /// real parent and left a same-line artifact in `current`.
    fn note_single_hit_parent(&mut self, ctx: &LineCtx, atk: &AttackLine) {
        self.single_hit_parent = None;
        if !SINGLE_HIT_ATTACKS.contains(&atk.name.as_str()) {
            return;
        }
        let cand = match self.current {
            Some(c) if self.ev(c).born_line == Some(ctx.index) => self.events.last().copied(),
            other => other,
        };
        if let Some(c) = cand {
            let e = self.ev(c);
            if !e.inbound && !e.foreign_caster && !e.is_foreign_target() {
                self.single_hit_parent = Some(c);
            }
        }
    }

    /// Save the previous event -- unless the switcher created it on this
    /// very line -- and remember what the new line does to it.
    fn close_previous(&mut self, ctx: &LineCtx, line: &ChunkLine, atk: &AttackLine) {
        let Some(cur) = self.current else {
            return;
        };
        if !self.savable(cur) || self.ev(cur).born_line == Some(ctx.index) {
            return;
        }
        self.save_event(cur);
        let e = self.ev(cur);
        let ours = !(e.inbound || e.foreign_caster || e.is_foreign_target());
        // an inbound attack cutting into our own open swing
        if atk.inbound && ours {
            self.interrupted_own = Some(cur);
        }
        // our swing carrying an UNCLAIMED spell-releasing flare: a weaponless
        // CAST opening now is that flare's spell. One flare releases one spell.
        if !atk.inbound && ours && atk.weapon.is_none() && swing_weapon(line).is_none() {
            let e = self.ev_mut(cur);
            if let Some(rel) = e
                .flares
                .iter_mut()
                .find(|f| Self::releasing(&f.name) && !f.release_claimed)
            {
                rel.release_claimed = true;
                let (flare, weapon) = (rel.name.clone(), rel.weapon.clone());
                self.interrupted_own = Some(cur);
                self.released_parent = Some(ReleasedParent {
                    event: cur,
                    flare,
                    weapon,
                });
            }
        }
        let e = self.ev(cur);
        if e.inbound && e.attacker.is_some() {
            let attacker = e.attacker.clone();
            self.last_inbound_attacker = attacker;
        }
    }

    /// A same-line switch artifact may have claimed held rolls and inherited
    /// lineage: carry both across the replacement.
    fn take_artifact_lineage(&mut self, ctx: &LineCtx) -> Option<Lineage> {
        let cur = self.current?;
        if self.ev(cur).born_line != Some(ctx.index) {
            return None;
        }
        let e = self.ev_mut(cur);
        if !e.resolutions.is_empty() {
            let mut rolls = std::mem::take(&mut e.resolutions);
            rolls.append(&mut self.pending_resolutions);
            self.pending_resolutions = rolls;
        }
        let e = self.ev(cur);
        e.root.is_some().then_some(Lineage {
            root: e.root,
            parent: e.parent,
            confidence: e.parent_confidence,
        })
    }

    /// `cur` is a creature's inbound attack with nothing resolved yet, and
    /// `atk` the same creature's next line: the spell its gesture led to.
    /// `cur` takes the spell's name and stays current.
    fn spell_of_the_cast(&mut self, cur: EvId, atk: &AttackLine) -> Option<EvId> {
        let e = self.ev(cur);
        // The spell line often names no caster ("The radiant burst of
        // light engulfs you!"): the gesture before it did.
        let same = match (&e.attacker, &atk.attacker) {
            (Some(a), Some(b)) => a.id.is_some() && a.id == b.id,
            (Some(_), None) => true,
            _ => false,
        };
        if !(same
            && e.attacker.as_ref().is_some_and(|a| !a.is_player())
            && e.outcomes.is_empty()
            && e.resolutions.is_empty()
            && e.hits.is_empty()
            && e.flares.is_empty())
        {
            return None;
        }
        let e = self.ev_mut(cur);
        e.name.clone_from(&atk.name);
        // A gesture at another creature whose spell reaches us: at us.
        e.inbound = true;
        e.foreign_caster = false;
        e.target = EventTarget::None;
        Some(cur)
    }

    /// Build the event from the line, and make it current.
    /// The creature `named`, a line's words at no link, as the chunk links
    /// it: the game names a spell's target bare on some lines, `Fiery debris
    /// explodes from the ground beneath a troll!`, having linked it on
    /// another. The nearest link before line `at`, else the first after,
    /// else as an earlier chunk last linked it: a spell's later rounds may
    /// come in a chunk with no link to it. A name with no article is a
    /// player's, and is left.
    fn linked_as(&self, named: &str, at: usize) -> Option<Actor> {
        let bare = ["a ", "an ", "the "]
            .iter()
            .find_map(|article| named.strip_prefix(article))?;
        let same = |actor: &&(usize, Actor)| {
            let name = actor.1.name.as_str();
            let name = ["a ", "an ", "the "]
                .iter()
                .find_map(|article| name.strip_prefix(article))
                .unwrap_or(name);
            name == bare
        };
        self.linked
            .iter()
            .filter(same)
            .rfind(|(line, _)| *line < at)
            .or_else(|| self.linked.iter().filter(same).find(|(line, _)| *line > at))
            .map(|(_, actor)| actor.clone())
            .or_else(|| self.tracker.linked_names.get(bare).cloned())
    }

    fn open_attack_event(
        &mut self,
        ctx: &LineCtx,
        line: &ChunkLine,
        atk: AttackLine,
        superseded_cast: bool,
    ) -> EvId {
        let text = &ctx.text;
        // Foreign-attacker latch: a 2p "You..." attack reclaims ownership; a
        // foreign_caster attack arms it, so the actor-less swings of a nearby
        // player's AoE inherit their ownership.
        let our_2p = starts_you(text) && atk.attacker.is_none() && !atk.foreign_caster;
        if our_2p {
            self.foreign_latch = None;
        }
        if atk.foreign_caster
            && let Some(a) = &atk.attacker
        {
            self.foreign_latch = Some(a.name.clone());
        }
        let eff_foreign = atk.foreign_caster
            || (self.foreign_latch.is_some() && atk.attacker.is_none() && !our_2p);
        let (eff_foreign, carried_caster, nobodys) =
            self.foreign_spell_round(&atk, text, eff_foreign);

        // A creature's cast is two lines, the gesture and the spell, and
        // the roll follows the second: the second line is the same attack,
        // not a new one, so the first does not stand with no result.
        if atk.inbound
            && let Some(cur) = self.current
            && let Some(id) = self.spell_of_the_cast(cur, &atk)
        {
            return id;
        }

        let target = match atk.target {
            TargetKind::Creature(a) => EventTarget::Creature(a),
            TargetKind::Foreign(n) => self
                .linked_as(&n, ctx.index)
                .map_or(EventTarget::Foreign(n), EventTarget::Creature),
            TargetKind::None => EventTarget::None,
        };
        // A DoT tick with no owning cast of that spell on THIS victim is
        // unowned: real damage to the creature, not our deal.
        let unowned = UNOWNED_TICK_ATTACKS.contains(&atk.name.as_str())
            && atk.attacker.is_none()
            && !eff_foreign
            && !starts_you(text)
            && self
                .cast_owner
                .get(&Self::cast_owner_key(&atk.name, &target))
                .copied()
                .flatten()
                != Some(true);
        let mut ev = self.blank(&atk.name, target);
        ev.attacker.clone_from(&atk.attacker);
        if carried_caster.is_some() {
            ev.attacker = carried_caster;
        }
        ev.inbound = atk.inbound;
        ev.foreign_caster = eff_foreign;
        // A shake of the ground is the last stomp's warding roll on us.
        if atk.name == "tremors"
            && atk.inbound
            && ev.attacker.is_none()
            && let Some((at, who)) = &self.tracker.tremors
            && self
                .at
                .is_some_and(|now| now.saturating_sub(*at) <= TREMOR_SECONDS)
        {
            ev.attacker = Some(who.clone());
        }
        // A creature's spell line at another creature, after its gesture:
        // the creature's, not ours.
        if !atk.inbound
            && atk.attacker.is_none()
            && !starts_you(text)
            && atk.group.contains("spell")
            && let Some(c) = &self.last_creature_cast
        {
            ev.attacker = Some(c.clone());
            ev.foreign_caster = true;
        }
        // A creature falling on another is ours only when our attack felled it.
        let fell_unfelled = SINGLE_HIT_ATTACKS.contains(&atk.name.as_str())
            && !eff_foreign
            && self.single_hit_parent.is_none();
        ev.unowned = unowned || nobodys || fell_unfelled;
        ev.ambush = self.pending_ambush.as_ref().is_some_and(|a| a.hidden);
        ev.attack_kind = self.pending_ambush.as_ref().map(|a| a.kind);
        ev.redirect = self.pending_redirect.take();
        ev.aimed = atk.aimed;
        ev.weapon = swing_weapon(line).or(atk.weapon);
        ev.via_cast = superseded_cast;
        ev.parent_flare = self.active_spawn.as_ref().map(|s| ParentFlare {
            flare: s.flare.clone(),
            weapon: s.weapon.clone(),
        });
        ev.attack_born = true;
        let id = self.open(ev);
        self.current = Some(id);
        if our_2p {
            self.last_creature_cast = None;
        } else if matches!(atk.name.as_str(), "cast" | "area_cast")
            && let Some(a) = &atk.attacker
            && !a.is_player()
        {
            self.last_creature_cast = Some(a.clone());
        }

        // Only OUR own attack can be the swing the nock announced.
        if !(atk.inbound || eff_foreign) {
            self.nocked = None;
        }
        // A creature's warding-spell effect line that follows its cast is
        // that caster's.
        if atk.inbound
            && atk.attacker.is_none()
            && (superseded_cast || !attackerless_line(line))
            && let Some(lia) = self.last_inbound_attacker.clone()
        {
            self.ev_mut(id).attacker = Some(lia);
        }
        id
    }

    /// Spawn-tree lineage: only what can be asserted, never a positional
    /// guess. Foreign/inbound/unowned/orphan events never join our tree.
    fn stamp_lineage(&mut self, id: EvId, text: &str, artifact: Option<Lineage>) {
        let not_ours = Self::not_ours(self.ev(id));
        let name = self.ev(id).name.clone();
        if let Some(l) = artifact.filter(|_| !not_ours) {
            // Same-line AoE per-target line: the same attack striking another
            // creature sits at the SAME spawn-tree node as its sibling.
            let e = self.ev_mut(id);
            e.root = l.root;
            e.parent = l.parent;
            e.parent_confidence = l.confidence;
        } else if let (Some(_), Some(root), false) = (&self.active_spawn, self.spawn_root, not_ours)
        {
            // blink's bracketed cast: a child DECLARED by the game
            let e = self.ev_mut(id);
            e.root = Some(root);
            e.parent = Some(root);
            e.parent_confidence = Some(Confidence::Bracket);
        } else if let (Some(rp), false) = (self.released_parent.take(), not_ours) {
            // Child of the swing whose flare released it: asserted by
            // adjacency, the same count constraint an echo uses.
            let owner_root = self.ev(rp.event).root.unwrap_or(rp.event);
            let e = self.ev_mut(id);
            e.root = Some(owner_root);
            e.parent = Some(rp.event);
            e.parent_confidence = Some(Confidence::Count);
            e.parent_flare = Some(ParentFlare {
                flare: rp.flare,
                weapon: rp.weapon,
            });
            e.released = true;
        } else if !not_ours
            && self.spawn_root.is_some()
            && starts_you(text)
            && self.pending_echoes.front().is_some_and(|echo| {
                let owner = echo.owner.or(self.spawn_root).unwrap_or_default();
                self.ev(owner).name == name
            })
        {
            // A mirror/afterimage ECHO: N echo flares, N echo swings, paired
            // FIFO. The flare is the attack.
            let echo = self
                .pending_echoes
                .pop_front()
                .unwrap_or_else(|| unreachable!());
            let owner = echo.owner.or(self.spawn_root).unwrap_or_default();
            let root = self.spawn_root;
            let e = self.ev_mut(id);
            e.root = root;
            e.parent = Some(owner);
            e.parent_confidence = Some(Confidence::Count);
            e.parent_flare = Some(ParentFlare {
                flare: echo.flare,
                weapon: echo.weapon,
            });
        } else {
            // every other own attack becomes the root of its OWN tree
            if !not_ours {
                self.spawn_root = Some(id);
            }
            self.ev_mut(id).root = Some(id);
        }
        // A weaponless cast opening while a spell-releasing pre-flare is
        // still unclaimed IS that flare's spell (proc -> spell -> swing).
        if !not_ours
            && !self.ev(id).released
            && self.ev(id).weapon.is_none()
            && self.pending_flares.iter().any(|f| Self::releasing(&f.name))
        {
            self.ev_mut(id).released = true;
            self.pending_release_cast = Some(id);
        }
    }

    /// A creature MANEUVER rolls before its line prints: that held maneuver
    /// roll is its own, not our next swing's -- unless we are mid-sequence
    /// (volley, barrage), which announce themselves. Every OTHER assault
    /// rolls AFTER its round line, so an open one must not block the claim.
    fn claim_maneuver_rolls(&mut self, id: EvId) {
        let barrage_open = self
            .tracker
            .active_assault
            .as_ref()
            .is_some_and(|a| a.name.rolls_before_round());
        if !self.ev(id).inbound
            || self.pending_resolutions.is_empty()
            || self.active_sequence.is_some()
            || self.nocked.is_some()
            || barrage_open
        {
            return;
        }
        let (mut mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_resolutions)
            .into_iter()
            .partition(|r| {
                matches!(
                    r.kind,
                    ResolutionKind::Smr | ResolutionKind::Ssr | ResolutionKind::ManeuverRoll
                )
            });
        self.pending_resolutions = rest;
        self.ev_mut(id).resolutions.append(&mut mine);
    }

    /// Assault binding: while an assault is open, its own targetless rounds
    /// strike the assault target by definition. Any OTHER outbound attack
    /// def mid-assault means the bracket state is stale: drop it.
    fn bind_assault(&mut self, id: EvId, name: &str) {
        let Some(aa) = self.tracker.active_assault.clone() else {
            return;
        };
        let e = self.ev(id);
        if e.inbound || e.is_foreign_target() {
            return;
        }
        if name == aa.name.as_str() || name == "ambush" {
            if self.current_target.is_none() {
                if let Some(t) = aa.target.filter(|a| a.id.is_some()) {
                    self.ev_mut(id).target = EventTarget::Creature(t.clone());
                    self.current_target = Some(t);
                }
            } else if aa.target.is_none()
                && let Some(open) = self.tracker.active_assault.as_mut()
            {
                // barrage's opener names no target: the first named round
                // inside the bracket backfills it
                open.target.clone_from(&self.current_target);
            }
        } else if e.attacker.is_none() && !matches!(name, "unknown" | "companion") && !e.released {
            self.tracker.active_assault = None;
        }
    }

    /// Whether a nearby player's cast or multi-round spell is still fresh
    /// at this chunk's time.
    fn fresh(then: Option<u32>, now: Option<u32>) -> bool {
        then.zip(now)
            .is_none_or(|(then, now)| now.saturating_sub(then) <= FOREIGN_SPELL_SECONDS)
    }

    /// A nearby player's gesture arms a latch for the multi-round spell it
    /// may be: the rounds name nobody and come chunks apart, between our
    /// own swings, so a round of a spell the `foreign_spell` table knows
    /// binds the latch to that spell, and every round after is the
    /// caster's while the latch holds. A round of such a spell is ours only
    /// after our own opening of it; with no opening and no caster in sight
    /// it is nobody's, as a storm walked into is. Whether this line is
    /// foreign, the caster it carries when the latch says so, and whether
    /// it is nobody's.
    fn foreign_spell_round(
        &mut self,
        atk: &AttackLine,
        text: &str,
        eff_foreign: bool,
    ) -> (bool, Option<Actor>, bool) {
        let now = self.at;
        // The gesture: a nearby player's cast arms the latch, or keeps the
        // caster's own latch fresh. Another caster's bound spell in flight
        // is left to finish.
        if atk.foreign_caster
            && atk.name == "cast"
            && let Some(caster) = atk.attacker.as_ref().filter(|a| a.is_player())
        {
            match self.tracker.foreign_spell.as_mut() {
                Some(f) if f.caster.name == caster.name => f.at = now,
                Some(f) if f.name.is_some() && Self::fresh(f.at, now) => {}
                _ => {
                    self.tracker.foreign_spell = Some(ForeignSpell {
                        caster: caster.clone(),
                        name: None,
                        at: now,
                    });
                }
            }
            return (eff_foreign, None, false);
        }
        if atk.name == VOLLEY && atk.attacker.is_none() {
            let key = (self.tracker.rooms.room.clone(), VOLLEY.to_owned());
            return match self.tracker.rooms.spells.get(&key) {
                Some((None, _)) => (false, None, false),
                Some((Some(archer), _)) => (true, Some(archer.clone()), false),
                None => (false, None, true),
            };
        }
        let spell_round =
            atk.group.contains("spell") && atk.attacker.is_none() && !starts_you(text);
        if !spell_round {
            return (eff_foreign, None, false);
        }
        if ROOM_SPELLS.contains(&atk.name.as_str()) {
            if text.contains(" viciously at ") {
                self.room_spell_appears(&atk.name);
            }
            let key = (self.tracker.rooms.room.clone(), atk.name.clone());
            let live = self.tracker.rooms.spells.get_mut(&key).filter(|(_, at)| {
                at.zip(now)
                    .is_none_or(|(at, now)| now.saturating_sub(at) <= ROOM_SPELL_SECONDS)
            });
            return match live {
                Some((whose, at)) => {
                    *at = now;
                    match whose {
                        None => (false, None, false),
                        Some(caster) => (true, Some(caster.clone()), false),
                    }
                }
                None => (false, None, true),
            };
        }
        let latchable = defs()
            .family("foreign_spell")
            .iter()
            .any(|d| d.name == atk.name);
        // A round that speaks to us ("the rainbow around you") is the
        // caster's own view of it: ours, whoever gestured nearby and
        // whether or not our opening was seen.
        if latchable && speaks_to_us(text) {
            return (false, None, false);
        }
        if eff_foreign {
            // Foreign by the chunk's own latch: a multi-round spell's round
            // binds the latch to the caster the gesture named. Any other
            // spell of theirs leaves the latch as it is.
            let caster = self.foreign_latch.as_deref().map(Actor::unlinked);
            if latchable && let Some(caster) = &caster {
                self.tracker.foreign_spell = Some(ForeignSpell {
                    caster: caster.clone(),
                    name: Some(atk.name.clone()),
                    at: now,
                });
            }
            return (true, caster, false);
        }
        // Our own opening of this spell, fresh: its rounds are ours, and
        // each keeps the next fresh, so a long spell stays ours to its end.
        if let Some((name, at)) = self.tracker.own_spell.as_mut()
            && *name == atk.name
            && Self::fresh(Some(*at), now)
        {
            if let Some(now) = now {
                *at = now;
            }
            return (false, None, false);
        }
        if latchable
            && let Some(f) = self.tracker.foreign_spell.as_mut()
            && f.name.as_deref().is_none_or(|n| n == atk.name)
            && Self::fresh(f.at, now)
        {
            f.name = Some(atk.name.clone());
            f.at = now;
            return (true, Some(f.caster.clone()), false);
        }
        // A round of a spell only a caster's opening starts, with neither
        // ours nor theirs in sight: nobody's.
        (false, None, latchable)
    }

    /// The room spell `name` appeared: it is whose gesture came just before,
    /// and nobody's when none did.
    fn room_spell_appears(&mut self, name: &str) {
        let key = (self.tracker.rooms.room.clone(), name.to_owned());
        match self.tracker.rooms.last_gesture.clone() {
            Some((whose, at)) if Self::fresh(at, self.at) => {
                let now = self.at;
                self.tracker.rooms.spells.retain(|_, (_, seen)| {
                    seen.zip(now)
                        .is_none_or(|(seen, now)| now.saturating_sub(seen) <= ROOM_SPELL_SECONDS)
                });
                self.tracker.rooms.spells.insert(key, (whose, now));
            }
            _ => {
                self.tracker.rooms.spells.remove(&key);
            }
        }
    }

    /// A nearby player's multi-round spell let go: the caster's closing
    /// line names them; our own opening of that spell makes its rounds
    /// ours for a while, whoever gestured nearby.
    pub fn handle_foreign_spell(&mut self, line: &ChunkLine) {
        let text = line.text();
        let archer = volley_archer(&text);
        if archer.is_some()
            || text.contains(" you loose arrow after arrow ")
            || text.contains(" you loose bolt after bolt ")
        {
            let key = (self.tracker.rooms.room.clone(), VOLLEY.to_owned());
            self.tracker.rooms.spells.insert(key, (archer, self.at));
        }
        if text.contains(" suddenly sprouts from the ") {
            self.room_spell_appears("tangleweed");
        }
        // The briar's strength goes to its caster, and the game says who.
        if let Some(whose) = text
            .strip_prefix("Thin tendrils of ")
            .and_then(|rest| rest.split_once(" around "))
            .map(|(_, whose)| whose.split([',', '.', '!']).next().unwrap_or(whose).trim())
        {
            let owner = (whose != "you").then(|| Actor::unlinked(whose));
            let key = (self.tracker.rooms.room.clone(), "tangleweed".to_owned());
            self.tracker.rooms.spells.insert(key, (owner, self.at));
        }
        if let Some((def, caps)) = defs().first_match_with_role("foreign_spell", Role::End, &text) {
            let caster = caps.name("attacker").map(|m| m.as_str().trim());
            if self.tracker.foreign_spell.as_ref().is_some_and(|f| {
                f.name.as_deref() == Some(def.name.as_str())
                    && caster.is_none_or(|c| c == f.caster.name)
            }) {
                self.tracker.foreign_spell = None;
            }
        } else if let Some((def, _)) =
            defs().first_match_with_role("foreign_spell", Role::Own, &text)
        {
            if self
                .tracker
                .foreign_spell
                .as_ref()
                .is_some_and(|f| f.name.as_deref() == Some(def.name.as_str()))
            {
                self.tracker.foreign_spell = None;
            }
            self.tracker.own_spell = Some((def.name.clone(), self.at.unwrap_or(0)));
        }
    }

    /// The pre-flare claim.
    ///
    /// A bow's pre-flare names the BOW while the shot names the ARROW, so a
    /// weapon match cannot be required: a pre-flare belongs to this swing
    /// unless a flare from a DIFFERENT weapon already sits on it. A
    /// spell-RELEASING pre-flare rode a swing, never the spell it released:
    /// only an attack that names a weapon may claim it.
    fn claim_pending_flares(&mut self, id: EvId) {
        let pending = std::mem::take(&mut self.pending_flares);
        let mut still = Vec::new();
        for mut f in pending {
            // A creature's attack set it off; it is never a swing's of ours.
            if f.reactive {
                still.push(f);
                continue;
            }
            let releasing = Self::releasing(&f.name);
            let e = self.ev(id);
            let claim = if releasing {
                e.weapon.is_some() && !Self::flare_contradicts_weapon(&f, e)
            } else {
                Self::flare_matches_weapon(&f, e.weapon.as_deref())
                    || !Self::flare_contradicts_weapon(&f, e)
            };
            if !claim {
                still.push(f);
                continue;
            }
            // fired BEFORE the swing line: never the cause of a status the
            // swing's own crit inflicts afterwards
            f.pre = true;
            let cast = if releasing {
                self.pending_release_cast.take()
            } else {
                None
            };
            if cast.is_some() {
                f.release_claimed = true;
            }
            let (flare, weapon) = (f.name.clone(), f.weapon.clone());
            self.ev_mut(id).flares.push(f);
            // ...and the cast that flare released, which printed before this
            // swing, is this swing's child: re-emitted after the swing.
            if let Some(cast) = cast {
                let root = self.ev(id).root.unwrap_or(id);
                let c = self.ev_mut(cast);
                c.root = Some(root);
                c.parent = Some(id);
                c.parent_confidence = Some(Confidence::Count);
                c.parent_flare = Some(ParentFlare { flare, weapon });
                self.events.retain(|&e| e != cast);
                self.released_children.entry(id).or_default().push(cast);
                self.deferred_casts.push(cast);
            }
        }
        self.pending_flares = still;
    }
}
