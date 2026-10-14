//! The bars heard and the looks taken, and the rows they yield.
//!
//! The tracker keeps an `Experience` of its own, fed every mind-state bar
//! as it comes ([`Tracker::heard`]), so a burst of bars is still one pulse
//! each, in order. A look ([`Tracker::look`]) compares those totals with the
//! totals last recorded and yields a pulse when they moved; it also reads
//! the character's state for the guild's count and for favor and resource
//! points, yielding a snapshot when one changed. The first bar sets the
//! baseline and yields no pulse, since the gain before it is unknown.
//!
//! # How a pulse's source is told
//!
//! The game's lines say it. The guild taking a task as done counts up in
//! the model (`bounty.finished`): a gain within [`BOUNTY_WINDOW`] of that
//! count rising is the task's reward. A brooch rubbed counts up too
//! (`brooch_rubs`), and `[You have instantly absorbed N experience
//! points!]` sums what was absorbed at once (`instant_absorbed`), whatever
//! brought it. A pulse records that sum since the last pulse as its
//! `instant`, and its source is bounty, brooch, instant or normal in that
//! order of what the lines said. No threshold guesses.

use std::collections::HashMap;

use hydra_ledger::{Pulse, Row, Snapshot, SnapshotKind, Source, Stamp, Who};
use hydra_model::GameState;
use hydra_model::state::character::experience::Experience;
use hydra_protocol::frame::ProgressBar;

/// Seconds after the guild takes a task as done within which a gain is
/// the task's reward.
pub const BOUNTY_WINDOW: i64 = 15;

/// What a snapshot said, to tell the next from it.
type Said = (Option<i64>, Option<i64>, Option<i64>);

/// The bars heard, the totals last recorded, and the snapshots last taken
/// down.
#[derive(Debug, Clone)]
pub struct Tracker {
    who: Who,
    /// The experience as the bars heard say it.
    xp: Experience,
    /// Experience and ascension experience as last recorded; `None` before
    /// the first bar.
    last: Option<(u64, u64)>,
    /// `bounty.finished` as of the last look.
    finished: u32,
    /// When the count last rose, and the gain since has not been claimed.
    bounty_at: Option<i64>,
    /// `brooch_rubs` as of the last look.
    rubs: u32,
    /// When a brooch was last rubbed, and the gain since has not been claimed.
    brooch_at: Option<i64>,
    /// `instant_absorbed` as of the last pulse.
    absorbed: u64,
    /// What each snapshot last said, by kind and name.
    said: HashMap<(SnapshotKind, Option<String>), Said>,
}

impl Tracker {
    /// A tracker for `who`, with nothing heard yet.
    #[must_use]
    pub fn new(who: Who) -> Self {
        Self {
            who,
            xp: Experience::default(),
            last: None,
            finished: 0,
            bounty_at: None,
            rubs: 0,
            brooch_at: None,
            absorbed: 0,
            said: HashMap::new(),
        }
    }

    /// The experience as the session already holds it, for a tracker that
    /// starts after bars have come: the baseline, with no gain.
    pub fn seed(&mut self, xp: &Experience) {
        self.xp = xp.clone();
    }

    /// Snapshots already on file, so the first look does not write them
    /// again unchanged.
    pub fn knows(&mut self, snapshots: &[Snapshot]) {
        for s in snapshots {
            self.said
                .insert((s.kind, s.name.clone()), (s.value, s.weekly, s.total));
        }
    }

    /// A bar of the `expr` dialog heard; `true` when it was the mind-state
    /// bar, and a look is due.
    pub fn heard(&mut self, bar: &ProgressBar) -> bool {
        self.xp.apply_bar(bar) && bar.id == "mindState"
    }

    /// Look, as of `stamp`, with `state` for what the bars do not say: the
    /// rows it yields.
    pub fn look(&mut self, state: &GameState, stamp: Stamp) -> Vec<Row> {
        let mut rows = Vec::new();
        self.note_finished(state.bounty.finished, stamp.at);
        self.note_rubbed(state.character.experience.brooch_rubs, stamp.at);
        let absorbed = state.character.experience.instant_absorbed;
        if let Some(pulse) = self.pulse(stamp, absorbed) {
            rows.push(Row::Pulse(pulse));
        }
        rows.extend(self.snapshots(state, stamp).into_iter().map(Row::Snapshot));
        rows
    }

    /// The guild's count rising opens a bounty window; a reconnect's
    /// cleared count is taken as the new base.
    fn note_finished(&mut self, finished: u32, at: i64) {
        if finished > self.finished {
            self.bounty_at = Some(at);
        }
        self.finished = finished;
    }

    /// A brooch rubbed opens its window, as the guild's word does.
    fn note_rubbed(&mut self, rubs: u32, at: i64) {
        if rubs > self.rubs {
            self.brooch_at = Some(at);
        }
        self.rubs = rubs;
    }

    fn pulse(&mut self, stamp: Stamp, absorbed: u64) -> Option<Pulse> {
        let xp = &self.xp;
        let exp = xp.experience?;
        let axp = xp.ascension_experience.unwrap_or(0);
        let (before, before_asc) = self.last.replace((exp, axp))?;
        let exp_gained =
            i64::try_from(exp).unwrap_or(i64::MAX) - i64::try_from(before).unwrap_or(0);
        let axp_gained =
            i64::try_from(axp).unwrap_or(i64::MAX) - i64::try_from(before_asc).unwrap_or(0);
        if exp_gained == 0 && axp_gained == 0 {
            return None;
        }
        // What the game said was absorbed at once since the last pulse; a
        // reconnect's cleared sum is taken as the new base.
        let instant = if absorbed >= self.absorbed {
            i64::try_from(absorbed - self.absorbed).unwrap_or(i64::MAX)
        } else {
            i64::try_from(absorbed).unwrap_or(i64::MAX)
        };
        self.absorbed = absorbed;
        let within = |opened: Option<i64>| opened.is_some_and(|at| stamp.at - at <= BOUNTY_WINDOW);
        let source = if within(self.bounty_at.take()) {
            Source::Bounty
        } else if within(self.brooch_at.take()) {
            Source::Brooch
        } else if instant > 0 {
            Source::Instant
        } else {
            Source::Normal
        };
        Some(Pulse {
            who: self.who.clone(),
            stamp,
            exp,
            axp,
            exp_gained,
            axp_gained,
            instant,
            fxp: xp.field_experience,
            fxp_max: xp.field_experience_max,
            until_next: xp.until_next,
            lumnis: xp.lumnis,
            rpa: xp.rpa.clone(),
            fashlonae: xp.fashlonae,
            mind_percent: xp.mind_percent,
            mind_text: xp.mind_state.clone(),
            source,
        })
    }

    fn snapshots(&mut self, state: &GameState, stamp: Stamp) -> Vec<Snapshot> {
        let mut out = Vec::new();
        if let Some(favor) = state.character.currency.voln_favor {
            self.take(
                &mut out,
                stamp,
                SnapshotKind::Favor,
                None,
                (Some(favor), None, None),
            );
        }
        let standing = &state.character.standing;
        let name = standing.resource_type.map(|r| r.as_str().to_owned());
        if let Some(amounts) = standing.resources {
            self.take(
                &mut out,
                stamp,
                SnapshotKind::Resource,
                name.clone(),
                (
                    None,
                    Some(i64::from(amounts.weekly)),
                    Some(i64::from(amounts.total)),
                ),
            );
        }
        if let Some(suffused) = standing.suffused {
            self.take(
                &mut out,
                stamp,
                SnapshotKind::Suffused,
                name,
                (Some(i64::from(suffused)), None, None),
            );
        }
        out
    }

    /// A snapshot, when it says something new.
    fn take(
        &mut self,
        out: &mut Vec<Snapshot>,
        stamp: Stamp,
        kind: SnapshotKind,
        name: Option<String>,
        said: Said,
    ) {
        let key = (kind, name.clone());
        if self.said.get(&key) == Some(&said) {
            return;
        }
        self.said.insert(key, said);
        out.push(Snapshot {
            who: self.who.clone(),
            stamp,
            kind,
            name,
            value: said.0,
            weekly: said.1,
            total: said.2,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_protocol::{Frame, Parser};

    fn who() -> Who {
        Who::new("prime", "Nisugi")
    }

    fn at(t: i64) -> Stamp {
        Stamp {
            at: t,
            game_time: None,
        }
    }

    /// `wire` into the state and the tracker, as the recorder feeds them:
    /// a look after each mind-state bar and at the end.
    fn fed(tracker: &mut Tracker, state: &mut GameState, wire: &str, t: i64) -> Vec<Row> {
        let mut rows = Vec::new();
        for frame in Parser::new().push_bytes(wire.as_bytes()) {
            state.apply(&frame);
            if let Frame::ProgressBar(bar) = &frame
                && tracker.heard(bar)
            {
                rows.extend(tracker.look(state, at(t)));
            }
        }
        rows.extend(tracker.look(state, at(t)));
        rows
    }

    fn bar(exp: u64, axp: u64) -> String {
        format!(
            "<dialogData id='expr'><progressBar id='mindState' value='100' text='must rest' \
             field_exp='1077' max_field_exp='1077' ascension_exp='{axp}' lumnis='3' rpa='2' \
             exp='{exp}' until_next='1543'/></dialogData>\n<prompt time=\"1\">&gt;</prompt>\n"
        )
    }

    const DONE: &str = "A clerk says, \"All done with that assignment?  Good job!\"\n<prompt time=\"2\">&gt;</prompt>\n";

    #[test]
    fn the_first_bar_is_the_baseline_and_a_moved_total_is_a_pulse() {
        let mut state = GameState::default();
        let mut tracker = Tracker::new(who());
        assert!(tracker.look(&state, at(0)).is_empty(), "nothing known");
        assert!(
            fed(&mut tracker, &mut state, &bar(1000, 50), 10).is_empty(),
            "baseline"
        );
        assert!(
            fed(&mut tracker, &mut state, &bar(1000, 50), 20).is_empty(),
            "no change"
        );
        let rows = fed(&mut tracker, &mut state, &bar(1063, 50), 30);
        let [Row::Pulse(pulse)] = rows.as_slice() else {
            panic!("one pulse, got {rows:?}");
        };
        assert_eq!((pulse.exp_gained, pulse.axp_gained), (63, 0));
        assert_eq!(pulse.source, Source::Normal);
        assert_eq!((pulse.lumnis, pulse.rpa.as_deref()), (Some(3), Some("2")));
        assert_eq!(pulse.mind_text.as_deref(), Some("must rest"));
        assert_eq!(pulse.stamp, at(30));
    }

    /// Bars that arrive together are still one pulse each, in order, since
    /// the tracker hears the bars rather than the state after them.
    #[test]
    fn a_burst_of_bars_is_a_pulse_each() {
        let mut state = GameState::default();
        let mut tracker = Tracker::new(who());
        let burst = format!("{}{}{}", bar(1000, 0), bar(1060, 0), bar(1120, 0));
        let rows = fed(&mut tracker, &mut state, &burst, 5);
        let gains: Vec<_> = rows
            .iter()
            .map(|r| match r {
                Row::Pulse(p) => p.exp_gained,
                Row::Snapshot(_) => panic!("no snapshot here"),
            })
            .collect();
        assert_eq!(gains, [60, 60]);
    }

    /// A tracker seeded from a state that has heard bars starts at their
    /// totals: the next bar's gain is from there, not from nothing.
    #[test]
    fn a_seeded_tracker_takes_the_state_s_totals_as_its_baseline() {
        let mut state = GameState::default();
        let mut tracker = Tracker::new(who());
        for frame in Parser::new().push_bytes(bar(1000, 0).as_bytes()) {
            state.apply(&frame);
        }
        tracker.seed(&state.character.experience);
        assert!(tracker.look(&state, at(1)).is_empty(), "baseline, no gain");
        let rows = fed(&mut tracker, &mut state, &bar(1030, 0), 2);
        assert!(matches!(rows.as_slice(), [Row::Pulse(p)] if p.exp_gained == 30));
    }

    const ABSORBED: &str = "[You have instantly absorbed 1,500 experience points!]\n<prompt time=\"2\">&gt;</prompt>\n";
    const RUBBED: &str = "You trace the central orb of blue in your brooch and your fingertips begin to tingle as spiritual energy flows into you.  Within seconds, you feel Lumnis' Vigor course through your veins.\n<prompt time=\"2\">&gt;</prompt>\n";

    #[test]
    fn a_gain_after_the_guild_s_word_is_a_bounty_and_a_lump_is_instant() {
        let mut state = GameState::default();
        let mut tracker = Tracker::new(who());
        fed(&mut tracker, &mut state, &bar(1000, 0), 0);
        fed(&mut tracker, &mut state, DONE, 5);
        let rows = fed(&mut tracker, &mut state, &bar(2500, 0), 12);
        assert!(matches!(rows.as_slice(), [Row::Pulse(p)] if p.source == Source::Bounty));
        // The game says what was absorbed at once; the rest of the gain
        // was the pulse.
        fed(&mut tracker, &mut state, ABSORBED, 35);
        let rows = fed(&mut tracker, &mut state, &bar(4060, 0), 40);
        assert!(
            matches!(rows.as_slice(), [Row::Pulse(p)] if p.source == Source::Instant && p.instant == 1500 && p.exp_gained == 1560),
            "{rows:?}"
        );
        // A brooch rubbed names the lump.
        fed(&mut tracker, &mut state, RUBBED, 45);
        fed(&mut tracker, &mut state, ABSORBED, 46);
        let rows = fed(&mut tracker, &mut state, &bar(5560, 0), 48);
        assert!(
            matches!(rows.as_slice(), [Row::Pulse(p)] if p.source == Source::Brooch && p.instant == 1500),
            "{rows:?}"
        );
        fed(&mut tracker, &mut state, DONE, 50);
        let rows = fed(
            &mut tracker,
            &mut state,
            &bar(5620, 0),
            50 + BOUNTY_WINDOW + 1,
        );
        assert!(
            matches!(rows.as_slice(), [Row::Pulse(p)] if p.source == Source::Normal),
            "the window closed"
        );
    }

    #[test]
    fn favor_is_taken_down_when_it_changes_and_not_when_known() {
        let mut state = GameState::default();
        let mut tracker = Tracker::new(who());
        tracker.knows(&[Snapshot {
            who: who(),
            stamp: at(0),
            kind: SnapshotKind::Favor,
            name: None,
            value: Some(500),
            weekly: None,
            total: None,
        }]);
        let favor = |n: u32| format!("Voln Favor: {n}\n<prompt time=\"1\">&gt;</prompt>\n");
        assert!(
            fed(&mut tracker, &mut state, &favor(500), 1).is_empty(),
            "on file"
        );
        let rows = fed(&mut tracker, &mut state, &favor(525), 2);
        assert!(
            matches!(rows.as_slice(), [Row::Snapshot(s)] if s.kind == SnapshotKind::Favor && s.value == Some(525)),
            "{rows:?}"
        );
        assert!(tracker.look(&state, at(3)).is_empty(), "unchanged");
    }
}
