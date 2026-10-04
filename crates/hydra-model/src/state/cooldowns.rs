//! Which characters a spell has locked out.
//!
//! Tracks the spell cooldowns a casting puts on the characters it lands on.
//!
//! # Two cast mechanics, two ways of learning the target
//!
//! The spells that look at the group members are the ones that are self cast
//! but affect your group.
//!
//! | Kind | Cast | How the target is learned |
//! |---|---|---|
//! | [`CooldownKind::Group`] | **on yourself**, lands on everyone grouped | it is not — stamp every member |
//! | [`CooldownKind::Target`] | at one character | the `target-start` message names them |
//!
//! Five spells declare one, and the invariant is checked over the whole table
//! in `spells.rs`: every `target` cooldown has a `target-start` message and no
//! `group` cooldown has one, because a self-cast names nobody.
//!
//! # The group case is optimistic, and bounded
//!
//! The caster's **only** notice that a group casting landed is a clause inside
//! their own start message — each of the three is one pattern with `your
//! group` as an optional part, and the presence of `your group` tells the two
//! views apart.
//!
//! So everyone grouped at the time is stamped. A member who was out of range,
//! or who was already on cooldown from an earlier casting, gets a stamp that
//! is too early — the next casting corrects it, so the error is bounded by
//! one cooldown and does not accumulate.
//!
//! **A member still locked out is skipped rather than re-stamped**: they did
//! not receive this casting, so their own cooldown keeps running. Getting
//! that wrong would extend a cooldown every time someone else got a buff.
//!
//! # Keyed by noun, and the target case needs no group
//!
//! A target cooldown counts whoever the spell landed on, in or out of the
//! group: seeing someone else put a target on cooldown is as useful as doing
//! it yourself.
//!
//! # Nothing here sends
//!
//! Reading the group's members must never send `GROUP` and wait for a reply
//! that only the reading thread could parse. Nothing here sends anything, so
//! the hazard does not arise -- but it is the kind of constraint worth
//! keeping in mind for any caller.

use std::collections::BTreeMap;

use crate::spells::{self, CooldownKind};
use crate::state::GameState;
use crate::state::group::Member;

/// When each character becomes castable again, by spell number then noun.
///
/// Expiries in server seconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cooldowns {
    /// Spell number -> member noun -> the server second it expires.
    expiries: BTreeMap<u16, BTreeMap<String, u32>>,
}

impl Cooldowns {
    /// Stamp every member for a group casting.
    ///
    /// Returns how many were stamped. A member **already locked out is
    /// skipped**, not re-stamped — see the module doc.
    pub fn record_group(&mut self, spell: u16, members: &[Member], now: u32) -> usize {
        let Some(seconds) = spells::spell(spell).and_then(|s| s.cooldown(CooldownKind::Group))
        else {
            return 0;
        };
        let expires = now.saturating_add(seconds);
        let held = self.expiries.entry(spell).or_default();
        let mut stamped = 0;
        for member in members {
            // Still locked out: they did not receive this casting, so their
            // own cooldown keeps running rather than being extended by it.
            if held.get(&member.noun).is_some_and(|at| *at > now) {
                continue;
            }
            held.insert(member.noun.clone(), expires);
            stamped += 1;
        }
        stamped
    }

    /// Stamp one character a spell landed on.
    ///
    /// **Not restricted to the group**: the cooldown belongs to the character,
    /// so it counts whoever cast it and whether or not they are grouped.
    pub fn record_target(&mut self, spell: u16, noun: &str, now: u32) -> bool {
        let Some(seconds) = spells::spell(spell).and_then(|s| s.cooldown(CooldownKind::Target))
        else {
            return false;
        };
        self.expiries
            .entry(spell)
            .or_default()
            .insert(noun.to_owned(), now.saturating_add(seconds));
        true
    }

    /// Seconds before a character can receive this spell again.
    ///
    /// **Zero when nothing is recorded**, which is the right answer: a
    /// character nobody has seen
    /// buffed is castable, and `None` would make every caller handle a case
    /// that means "yes".
    #[must_use]
    pub fn remaining(&self, spell: u16, noun: &str, now: u32) -> u32 {
        self.expiries
            .get(&spell)
            .and_then(|held| held.get(noun))
            .map_or(0, |at| at.saturating_sub(now))
    }

    /// Whether this character can receive the spell now.
    #[must_use]
    pub fn ready(&self, spell: u16, noun: &str, now: u32) -> bool {
        self.remaining(spell, noun, now) == 0
    }

    /// Forget everything.
    ///
    /// Called on a reconnect: these are stamps on **other people**, taken
    /// against a clock this session was keeping, and both assumptions break
    /// while we are away.
    pub fn clear(&mut self) {
        self.expiries.clear();
    }

    /// Whether anything is recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.expiries.is_empty()
    }
}

impl GameState {
    /// Stamp a cooldown a closing chunk's line started.
    ///
    /// # What drives [`Cooldowns`]
    ///
    /// This is the production caller of `record_group` and `record_target`.
    /// A cooldown tracker that is never fed answers "ready" forever, which is
    /// the one answer that makes a buff behavior waste casts.
    ///
    /// The input is the caster's start message, when it says `your group`, and the third-person
    /// message naming a target. [`crate::spells::cooldown_landing`] reads
    /// both from the spell table's messages, and `close_chunk` calls this per
    /// line, after that line's group event. `now` is the prompt's server
    /// second, the clock every other stamp in this model uses.
    pub(super) fn record_cooldown(&mut self, landing: &crate::spells::CooldownLanding, now: u32) {
        match landing {
            crate::spells::CooldownLanding::Group { spell } => {
                self.cooldowns
                    .record_group(*spell, self.group.members(), now);
            }
            crate::spells::CooldownLanding::Target { spell, noun } => {
                self.cooldowns.record_target(*spell, noun, now);
            }
        }
    }

    /// Which of the current group a spell would actually affect.
    ///
    /// Empty when the group is
    /// empty or every member is locked out — and **also** when the server
    /// time is unknown, because a cooldown cannot be judged without a clock.
    #[must_use]
    pub fn spell_cooldown_ready(&self, spell: u16) -> Vec<&Member> {
        let Some(now) = self.game_time_now() else {
            return Vec::new();
        };
        self.group
            .members()
            .iter()
            .filter(|member| self.cooldowns.ready(spell, &member.noun, now))
            .collect()
    }

    /// Seconds before a character can receive this spell again.
    ///
    /// `None` when the server time is unknown, which is distinct from the
    /// `0` that means "ready now".
    #[must_use]
    pub fn spell_cooldown_left(&self, spell: u16, noun: &str) -> Option<u32> {
        Some(self.cooldowns.remaining(spell, noun, self.game_time_now()?))
    }
}
