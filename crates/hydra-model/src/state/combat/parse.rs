//! The combat state machine over one chunk.
//!
//! Turns a prompt-bounded chunk into attack events in one pass over the
//! lines, with the branches in a fixed order -- because that order IS the
//! behaviour: the status handler runs before the flare branch so a
//! flare-and-status line files on the flare it announces; the switcher runs
//! before the outcome branch so an outcome lands on the target it names; the
//! attack branch runs last so a same-line outcome belongs to the event the
//! line opens. Any other order misfiles a line.
//!
//! Each branch is a method on `cursor::Cursor` in its own module, split
//! by what the branch handles rather than by size:
//!
//! | Module | Handles |
//! |---|---|
//! | `cursor` | the working state, the pool, the predicates |
//! | `facts` | statuses, spell losses, UCS |
//! | `flares` | flare announces, sequence and assault brackets |
//! | `switch` | target switching |
//! | `rolls` | roll lines, outcome lines |
//! | `attack` | initiations, and every claim they make |
//! | `damage` | damage, the coup, the crit lookahead |
//! | `finish` | the hold, the orphan sinks, the emit |
//!
//! # What is not here
//!
//! - **Settings.** Everything is tracked, and the recorder is always
//!   subscribed.
//! - **Ingestion provenance.** A chunk belongs to one session's one
//!   connection by construction.
//! - **Room components.** They never reach the chunk; they are routed to the
//!   room model by the stream layer.
//! - **The registry.** Applying these events to creatures -- persisting
//!   them, the death sweep and position recovery -- is the consumer above
//!   this one (`creatures/apply.rs`). `LossCause::Death` is decided from this
//!   chunk's kills alone.
//!
//! # A second-person status target
//!
//! A status def that captures a second-person target (`You are stunned!`
//! through a `(?<target>...)` group) would otherwise go to a name lookup and
//! be dropped by the registry. It is emitted here as `Subject::Us`
//! (`facts.rs`), so nothing is dropped.

mod attack;
mod cursor;
mod damage;
mod facts;
mod finish;
mod flares;
mod rolls;
mod switch;

use crate::state::combat::attack::{AmbushPrefix, AttackLine, RedirectPrefix};
use crate::state::combat::defs::defs;
use crate::state::combat::event::{ChunkFacts, Redirect};
use crate::state::combat::outcome::OutcomeKind;
use crate::state::combat::target::{self, Actor};
use crate::state::combat::tracker::CombatTracker;
use crate::state::lines::{Chunk, ChunkLine};

use cursor::Cursor;

/// Flares whose announce spawns a fresh own swing of the same attack.
pub const ECHO_FLARES: [&str; 2] = ["mirror_image_atk", "hunters_afterimage"];
/// Flares that release an imbedded spell as a separate attack.
pub const SPELL_RELEASING_FLARES: [&str; 1] = ["weapon_cast"];
/// Effect ticks that are the creature's damage but not our deal unless our
/// own cast of that spell on that victim opened them.
pub const UNOWNED_TICK_ATTACKS: [&str; 6] = [
    "pestilence",
    "web",
    "bleed",
    "rot",
    "spiritual_malady",
    "poison_tick",
];
/// Attacks whose initiation line prints a total the next line repeats.
pub const SUMMARY_DAMAGE_ATTACKS: [&str; 1] = ["spiritual_malady"];
/// Side effects with exactly one hit, after which the interrupted attack
/// resumes.
pub const SINGLE_HIT_ATTACKS: [&str; 1] = ["mount_collapse"];
/// The dispel family, for spell-loss cause attribution.
pub const DISPEL_FLARES: [&str; 4] = ["dispel", "sigil_dispel", "dispel_flux", "sigil_bane"];

/// The most creature names kept from chunk to chunk.
const LINKED_NAMES: usize = 256;

/// What one line established before the branches ran.
pub(super) struct LineCtx {
    pub index: usize,
    pub text: String,
    /// ONE attack scan per line, shared by every consumer.
    pub line_attack: Option<AttackLine>,
    /// The line's bolded creature; `None` on an inbound line, whose only
    /// creature link is the attacker.
    pub line_target: Option<Actor>,
    pub line_redirect: Option<RedirectPrefix>,
    /// The id a status applied to on THIS line.
    pub line_status_id: Option<i64>,
    /// An outcome printed ON an initiation line.
    pub same_line_outcome: Option<OutcomeKind>,
    /// This line was a flare announce.
    pub line_flare: bool,
}

/// Parse one chunk into its events and facts.
pub(super) fn parse_chunk(
    tracker: &mut CombatTracker,
    chunk: &Chunk,
    at: Option<u32>,
) -> ChunkFacts {
    let lines: &[ChunkLine] = chunk.lines();
    let mut c = Cursor::new(tracker, lines, at);

    // A bare gesture held over from the previous chunk: re-open it so the
    // spell-result line that begins THIS chunk can supersede it.
    if let Some(mut held) = c.tracker.held_cast.take() {
        held.held = true;
        held.born_line = None;
        let id = c.open(held);
        c.ev_mut(id).root = Some(id);
        c.resume(id);
        c.seeking_damage = true;
    }

    // Who the chunk links, for a line that names one without a link.
    c.linked = lines
        .iter()
        .enumerate()
        .flat_map(|(at, line)| {
            target::creatures_in(line)
                .into_iter()
                .map(move |actor| (at, actor))
        })
        .collect();
    if c.tracker.linked_names.len() > LINKED_NAMES {
        c.tracker.linked_names.clear();
    }
    for (_, actor) in &c.linked {
        c.tracker
            .linked_names
            .insert(actor.name.clone(), actor.clone());
    }
    for (index, line) in lines.iter().enumerate() {
        let text = line.text();
        if text.trim().is_empty() || defs().is_narration(&text) {
            continue;
        }
        let line_attack = AttackLine::classify(line);
        let inbound_line = line_attack.as_ref().is_some_and(|a| a.inbound);
        let mut ctx = LineCtx {
            index,
            line_target: if inbound_line {
                None
            } else {
                target::bolded_link(line)
            },
            line_redirect: RedirectPrefix::classify(line),
            line_attack,
            line_status_id: None,
            same_line_outcome: None,
            line_flare: false,
            text,
        };

        c.note_volley_and_gloves(&ctx.text);
        c.note_stomp(line, &ctx.text);
        c.handle_status(&mut ctx, line);
        c.handle_spell_loss(line);
        c.handle_ucs(line);
        c.handle_flare(&mut ctx, line);
        c.handle_ensorcell_benefit(&ctx, line);
        c.handle_sequence(line);
        c.handle_foreign_spell(line);
        c.handle_assault(&ctx, line);
        c.handle_target_switch(&ctx);
        c.handle_rolls(&mut ctx, line);

        // Prefixes are modifiers on the attack line that follows, never
        // events of their own: arm and move on.
        let amb = AmbushPrefix::classify(line);
        if let Some(a) = amb.clone() {
            c.pending_ambush = Some(a);
        }
        if let Some(rdr) = ctx.line_redirect.clone() {
            c.handle_redirect(&ctx, rdr);
        }
        let attack = if amb.is_some() || ctx.line_redirect.is_some() {
            None
        } else {
            ctx.line_attack.take()
        };

        if let Some(w) = defs().nock_weapon(&ctx.text) {
            c.nocked = Some(w);
        }
        if let Some(atk) = attack {
            c.handle_attack(&ctx, line, atk);
        } else if c.flare_ctx.is_some() || c.seeking_damage {
            c.handle_damage(&ctx, line);
        } else if let Some(d) = crate::state::combat::damage::DamageLine::classify(line) {
            // Damage while seeking an attack: its initiation had no def, or
            // lived in a prior chunk. Sink it rather than drop the fact.
            c.orphan_hits.push(crate::state::combat::event::Hit {
                damage: d.amount,
                crit: None,
                line: index,
            });
        }

        // The line's status belongs to whichever event now holds that
        // target: flag it so the save predicate counts it as a fact.
        if let (Some(sid), Some(cur)) = (ctx.line_status_id, c.current)
            && c.ev(cur).target.id() == Some(sid)
        {
            c.ev_mut(cur).had_status = true;
        }
    }
    c.finish()
}

/// The stomp that starts a tremor.
const STOMP: &str = "slams a gigantic foot down, sending tremors rippling outward";
/// How long a tremor's shakes follow its stomp.
const TREMOR_SECONDS: u32 = 15;

impl Cursor<'_> {
    /// A guardian redirect prefix. UAC shape (corpus: 21 of 130): the
    /// announce comes AFTER the attack line and the roll still lands on the
    /// intended victim -- stamp the open attack as unhonored and arm nothing.
    fn handle_redirect(&mut self, ctx: &LineCtx, rdr: RedirectPrefix) {
        let interceptor = ctx
            .line_target
            .clone()
            .unwrap_or_else(|| Actor::unlinked(&rdr.interceptor));
        let unhonored = self.current.filter(|&cur| {
            let e = self.ev(cur);
            let open_noun = e.target.creature().map(|a| {
                a.noun
                    .clone()
                    .unwrap_or_else(|| a.name.rsplit(' ').next().unwrap_or("").to_owned())
            });
            e.redirect.is_none()
                && e.attack_born
                && open_noun.as_deref().is_none_or(|n| n == rdr.intended)
                && e.resolutions.is_empty()
                && e.hits.is_empty()
                && e.outcomes.is_empty()
        });
        let redirect = Redirect {
            interceptor,
            intended: rdr.intended,
            honored: unhonored.is_none(),
        };
        match unhonored {
            Some(cur) => self.ev_mut(cur).redirect = Some(redirect),
            None => self.pending_redirect = Some(redirect),
        }
    }
}

/// The line that looses a volley: its hails fall over the rounds after.
const VOLLEY_LOOSED: [&str; 2] = [
    "you loose arrow after arrow as fast as you can, filling the sky with a volley",
    "you loose bolt after bolt as fast as you can, filling the sky with a volley",
];
/// One hail of the volley: a round.
const VOLLEY_HAIL: [&str; 2] = [
    "hail of arrows arcs down from above",
    "hail of bolts arcs down from above",
];
/// The volley is spent.
const VOLLEY_ABATES: [&str; 2] = [
    "The air clears as the deadly volley of arrows abates",
    "The air clears as the deadly volley of bolts abates",
];
/// The gauntlets' tell: said before the flare they lend, and it costs stamina.
const GLOVES_TELL: &str = "You feel drained.";

impl Cursor<'_> {
    /// A creature's stomp starts a tremor: the shakes that follow, this
    /// chunk or the next, are its warding rolls on everyone in the room.
    /// The stomp itself is not one of them.
    fn note_stomp(&mut self, line: &ChunkLine, text: &str) {
        if !text.contains(STOMP) {
            return;
        }
        if let (Some(at), Some(who)) = (self.at, target::bolded_link(line)) {
            self.tracker.tremors = Some((at, who));
        }
    }

    /// A volley's rounds counted off its hails, and the gloves' tell armed
    /// for the flare that follows it.
    fn note_volley_and_gloves(&mut self, text: &str) {
        let text = text.trim();
        if VOLLEY_LOOSED.iter().any(|said| text.contains(said)) {
            self.tracker.volley_round = Some(0);
        } else if VOLLEY_HAIL.iter().any(|said| text.contains(said)) {
            self.tracker.volley_round =
                Some(self.tracker.volley_round.unwrap_or(0).saturating_add(1));
        } else if VOLLEY_ABATES.iter().any(|said| text.contains(said)) {
            self.tracker.volley_round = None;
        } else if text == GLOVES_TELL {
            self.gloves_tell = true;
        }
    }
}
