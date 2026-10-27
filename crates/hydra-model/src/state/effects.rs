//! Active effects: spells, buffs, debuffs and cooldowns, with when they end.
//!
//! ```text
//! <dialogData id='Buffs' clear='t'></dialogData>
//! <dialogData id='Buffs'><progressBar id='506' value='100' text="Celerity" time='00:01:44'/>...
//! ```
//!
//! Four dialogs, each cleared then refilled on its own. One collection, the
//! dialog kept as each effect's category: "is 515 up?" should not depend on
//! which dialog the game files it under. Ids are mostly spell numbers, but
//! not all; they are kept verbatim.
//!
//! # Live until its end, not while listed
//!
//! The game re-sends an effect only when it changes, so one whose time has
//! run out can still be in the dialog. An effect keeps its end on the
//! server's clock and is live until then. The `time=` remaining is counted
//! from the prompt that follows the refill: counted from the one before, an
//! effect refilled after three idle minutes would read as ending three
//! minutes early.

use std::collections::{BTreeMap, BTreeSet};

use hydra_protocol::frame::ProgressBar;

/// The dialogs that carry effects.
pub const EFFECT_DIALOGS: [&str; 4] = ["Active Spells", "Buffs", "Debuffs", "Cooldowns"];

/// Whether a dialog carries effects.
#[must_use]
pub fn is_effect_dialog(dialog: &str) -> bool {
    EFFECT_DIALOGS.contains(&dialog)
}

/// One effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    /// The dialog it came in: `Buffs`, `Cooldowns`, ...
    pub category: String,
    /// As the dialog shows it: `Celerity`, `Resist Nature (50%)`.
    pub text: String,
    /// The server second it ends; `None` for one with no end, or one whose
    /// time is waiting for the next prompt.
    pub ends_at: Option<u32>,
    /// The bar's `value=`.
    pub percent: u32,
}

/// One effect as it stands, for a record of what was up: the dialog it
/// came in, its id (a spell's number, or the game's own id), and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveEffect {
    /// `Active Spells`, `Buffs`, `Debuffs`, `Cooldowns`.
    pub category: String,
    /// The bar's id: `640` for a spell, the game's own for the rest.
    pub id: String,
    /// As the dialog shows it: `Wall of Thorns`.
    pub text: String,
}

/// Every effect the dialogs list, by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    by_id: BTreeMap<String, Effect>,
    /// Dialogs the game has refilled: an effect absent from one of these is
    /// not up, where one never refilled has said nothing.
    observed: BTreeSet<String>,
    /// Seconds left, by id, for refills the next prompt has yet to date.
    pending: BTreeMap<String, u32>,
    /// The ids put up by a message alone, which a dialog listing the same
    /// name outranks.
    by_message: BTreeSet<String>,
}

impl Effects {
    /// Every effect listed, as it stands, in id order.
    #[must_use]
    pub fn snapshot(&self) -> Vec<ActiveEffect> {
        self.by_id
            .iter()
            .map(|(id, e)| ActiveEffect {
                category: e.category.clone(),
                id: id.clone(),
                text: e.text.clone(),
            })
            .collect()
    }

    /// One effect, if listed.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Effect> {
        self.by_id.get(id)
    }

    /// Every listed effect, by id.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Effect)> {
        self.by_id.iter().map(|(id, effect)| (id.as_str(), effect))
    }

    /// The effects of one dialog.
    pub fn in_category<'a>(
        &'a self,
        category: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a Effect)> {
        self.iter()
            .filter(move |(_, effect)| effect.category == category)
    }

    /// Whether the game has refilled this dialog.
    #[must_use]
    pub fn saw_category(&self, category: &str) -> bool {
        self.observed.contains(category)
    }

    /// Whether an effect is up at server second `now`. `None` when it is not
    /// listed: the caller decides what a missing one means, with
    /// [`Self::saw_category`].
    #[must_use]
    pub fn active(&self, id: &str, now: u32) -> Option<bool> {
        let effect = self.by_id.get(id)?;
        Some(match (effect.ends_at, self.pending.get(id)) {
            (Some(ends), _) => now < ends,
            (None, Some(secs)) => *secs > 0,
            (None, None) => true,
        })
    }

    /// Whether the effect `id` is up in `category` at server second `now`:
    /// `Some(false)` when the game has listed that category in full without
    /// it, `None` when it never has. An id listed under another category
    /// says nothing about this one, since each refills on its own.
    #[must_use]
    pub fn active_in(&self, category: &str, id: &str, now: u32) -> Option<bool> {
        if self
            .by_id
            .get(id)
            .is_some_and(|effect| effect.category == category)
        {
            return self.active(id, now);
        }
        self.saw_category(category).then_some(false)
    }

    /// Whether an effect of this name is up in a dialog at server second
    /// `now`, for the effects a dialog lists by name rather than spell
    /// number. Names compare loosely: case, apostrophes and `:`/`_`/`-` aside.
    /// `None` when the dialog has never been refilled; `Some(false)` when it
    /// has and the name is not in it.
    #[must_use]
    pub fn active_named(&self, category: &str, name: &str, now: u32) -> Option<bool> {
        let name = fold_name(name);
        let mut found = self
            .in_category(category)
            .filter(|(_, effect)| fold_name(&effect.text) == name)
            .peekable();
        if found.peek().is_none() {
            return self.saw_category(category).then_some(false);
        }
        Some(found.any(|(id, _)| self.active(id, now) == Some(true)))
    }

    /// Seconds an effect has left at server second `now`. `None` when it is
    /// not listed or has no end.
    #[must_use]
    pub fn remaining(&self, id: &str, now: u32) -> Option<u32> {
        match self.by_id.get(id)?.ends_at {
            Some(ends) => Some(ends.saturating_sub(now)),
            None => self.pending.get(id).copied(),
        }
    }

    /// A refill of one dialog begins: its effects go; the others' stay.
    pub fn clear_category(&mut self, category: &str) {
        self.by_id.retain(|_, effect| effect.category != category);
        let by_id = &self.by_id;
        self.pending.retain(|id, _| by_id.contains_key(id));
        self.by_message.retain(|id| by_id.contains_key(id));
        self.observed.insert(category.to_owned());
    }

    /// List an effect with no time to count: one with no end, or one whose
    /// end is already dated.
    pub fn insert(&mut self, id: String, effect: Effect) {
        self.pending.remove(&id);
        self.by_id.insert(id, effect);
    }

    /// `id` taken out: an effect whose down message was seen. Nothing for
    /// one not there.
    pub fn remove(&mut self, id: &str) {
        self.by_id.remove(id);
        self.pending.remove(id);
        self.by_message.remove(id);
    }

    /// `id` put up by its message alone, lasting `secs` from `now` when
    /// given: whether it was. Not while a dialog lists an effect of the
    /// same name, which knows better; and a dialog that comes to list it
    /// takes this one down.
    pub fn insert_by_message(
        &mut self,
        id: String,
        effect: Effect,
        secs: Option<u32>,
        now: Option<u32>,
    ) -> bool {
        let name = fold_name(&effect.text);
        let listed = self
            .by_id
            .iter()
            .any(|(had, listed)| !self.by_message.contains(had) && fold_name(&listed.text) == name);
        if listed {
            return false;
        }
        match secs {
            Some(secs) => self.insert_lasting(id.clone(), effect, secs, now),
            None => self.insert(id.clone(), effect),
        }
        self.by_message.insert(id);
        true
    }

    /// List an effect with `secs` left: dated from `now` when there is a
    /// clock, else held for the next prompt to date.
    pub fn insert_lasting(&mut self, id: String, mut effect: Effect, secs: u32, now: Option<u32>) {
        if let Some(now) = now {
            effect.ends_at = Some(now.saturating_add(secs));
            self.insert(id, effect);
        } else {
            effect.ends_at = None;
            self.by_id.insert(id.clone(), effect);
            self.pending.insert(id, secs);
        }
    }

    /// How many effects are listed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// Whether none are.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// One bar of an effect dialog. Its time is always dated by the NEXT
    /// prompt, never the last (see the module doc).
    fn insert_bar(&mut self, category: &str, bar: &ProgressBar) {
        let effect = Effect {
            category: category.to_owned(),
            text: bar.text.clone(),
            ends_at: None,
            percent: bar.percent,
        };
        // The dialog knows better than a message did: the same effect put
        // up by its message, under Lich's number, comes down.
        let name = fold_name(&bar.text);
        let doubled: Vec<String> = self
            .by_message
            .iter()
            .filter(|id| **id != bar.id)
            .filter(|id| {
                self.by_id
                    .get(*id)
                    .is_some_and(|had| fold_name(&had.text) == name)
            })
            .cloned()
            .collect();
        for id in doubled {
            self.remove(&id);
        }
        self.by_message.remove(&bar.id);
        match bar.time_remaining_secs {
            Some(secs) => self.insert_lasting(bar.id.clone(), effect, secs, None),
            None => self.insert(bar.id.clone(), effect),
        }
    }

    /// For a reconnect: hold what each effect had LEFT at server second
    /// `then`, to date it again from the new connection's first prompt. The
    /// server's clock runs while the character is logged off and its spells
    /// do not, so keeping the absolute end would charge the outage against
    /// every buff.
    pub(super) fn unanchor(&mut self, then: u32) {
        for (id, effect) in &mut self.by_id {
            if let Some(ends) = effect.ends_at.take() {
                self.pending.insert(id.clone(), ends.saturating_sub(then));
            }
        }
    }

    /// A prompt: date every refill waiting on one.
    pub(super) fn anchor(&mut self, now: u32) {
        for (id, secs) in std::mem::take(&mut self.pending) {
            if let Some(effect) = self.by_id.get_mut(&id) {
                effect.ends_at = Some(now.saturating_add(secs));
            }
        }
    }
}

/// A name as it compares: lower case, apostrophes dropped, `:`/`_`/`-` as
/// spaces, runs of spaces as one.
fn fold_name(name: &str) -> String {
    name.to_lowercase()
        .replace('\'', "")
        .replace([':', '_', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Shroud of Deception's spell number: while it is up, `info` reports a false
/// race, profession, gender and age.
pub const SHROUD_OF_DECEPTION: &str = "1212";

impl super::GameState {
    /// Whether Shroud of Deception is up, as the active spells list it, at
    /// the game's time as the last prompt gave it: read while frames are
    /// applied, so a session and its replay decide alike. With the game's
    /// clock not yet known, listed is taken as up: refusing one true
    /// identity costs less than keeping a false one.
    /// Whether the spell called `name` is up now in the active spells. By
    /// name: a bar's id is the spell's number for some (Wall of Thorns is
    /// `640`) and an id of the game's own for others (Barkskin's is not
    /// `605`).
    pub(super) fn spell_is_up(&self, name: &str) -> bool {
        match self.game_time {
            Some(now) => self.effects.active_named("Active Spells", name, now) == Some(true),
            None => self
                .effects
                .in_category("Active Spells")
                .any(|(_, effect)| effect.text.eq_ignore_ascii_case(name)),
        }
    }

    pub(super) fn shroud_is_up(&self) -> bool {
        match self.game_time {
            Some(now) => {
                self.effects
                    .active_in("Active Spells", SHROUD_OF_DECEPTION, now)
                    == Some(true)
            }
            None => self
                .effects
                .get(SHROUD_OF_DECEPTION)
                .is_some_and(|effect| effect.category == "Active Spells"),
        }
    }

    /// `<dialogData id=... clear='t'>`: an effect dialog is about to refill.
    pub(super) fn clear_dialog(&mut self, id: &str) {
        if EFFECT_DIALOGS.contains(&id) {
            self.effects.clear_category(id);
        }
    }

    /// A `<progressBar>` inside an effect dialog; `false` for any other bar.
    pub(super) fn apply_effect_bar(&mut self, bar: &ProgressBar) -> bool {
        match bar.dialog.as_deref() {
            Some(dialog) if EFFECT_DIALOGS.contains(&dialog) => {
                self.effects.insert_bar(dialog, bar);
                true
            }
            _ => false,
        }
    }
}
