//! The controller's rumble: on roundtime or casttime ending, on being
//! stunned, on dying, and when a highlight that names a pattern finds its
//! words.
//!
//! ```toml
//! [controller_rumble]
//! enabled = true
//! roundtime_end = "short"   # hands free again
//! stunned = "long"
//! death = "double"
//!
//! [[controller_rumble.patterns]]
//! name = "knock"
//! strength = 0.6            # 0.05 to 1
//! pulse_ms = 120            # each pulse, 20 to 2000
//! pulses = 3                # 1 to 8
//! gap_ms = 80               # between pulses, at most 2000
//! ```
//!
//! A pattern is `off`, one of Hydra's three (`short`, `long`, `double`),
//! or one of the file's by name; Hydra's win on a name both have. The
//! events are the window with the keyboard's character's; a highlight's are
//! any character's, at most one each [`HIGHLIGHT_GAP`] and the rest let go.

use std::time::{Duration, Instant};

use hydra_model::GameState;

/// The least between two highlights' rumbles.
pub(crate) const HIGHLIGHT_GAP: Duration = Duration::from_millis(1500);

/// A rumble: `pulses` pulses of `strength`, each `pulse_ms` long, `gap_ms`
/// apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Buzz {
    pub(crate) strength: f32,
    pub(crate) pulse_ms: u32,
    pub(crate) pulses: u32,
    pub(crate) gap_ms: u32,
}

impl Buzz {
    /// How long it plays, end to end.
    #[cfg_attr(not(feature = "gamepad"), expect(dead_code))]
    pub(crate) fn length(self) -> Duration {
        Duration::from_millis(u64::from(self.pulses * (self.pulse_ms + self.gap_ms)))
    }
}

/// A pattern of the file's own.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(crate) struct Pattern {
    pub(crate) name: String,
    #[serde(default = "strength")]
    pub(crate) strength: f32,
    #[serde(default = "pulse_ms")]
    pub(crate) pulse_ms: u32,
    #[serde(default = "pulses")]
    pub(crate) pulses: u32,
    #[serde(default = "gap_ms")]
    pub(crate) gap_ms: u32,
}

const fn strength() -> f32 {
    0.7
}
const fn pulse_ms() -> u32 {
    200
}
const fn pulses() -> u32 {
    1
}
const fn gap_ms() -> u32 {
    120
}

/// `[controller_rumble]`.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(crate) struct Rumble {
    #[serde(default = "on")]
    pub(crate) enabled: bool,
    #[serde(default = "short")]
    pub(crate) roundtime_end: String,
    #[serde(default = "long")]
    pub(crate) stunned: String,
    #[serde(default = "double")]
    pub(crate) death: String,
    #[serde(default)]
    pub(crate) patterns: Vec<Pattern>,
}

const fn on() -> bool {
    true
}
fn short() -> String {
    "short".to_owned()
}
fn long() -> String {
    "long".to_owned()
}
fn double() -> String {
    "double".to_owned()
}

impl Default for Rumble {
    fn default() -> Self {
        Self {
            enabled: true,
            roundtime_end: short(),
            stunned: long(),
            death: double(),
            patterns: Vec::new(),
        }
    }
}

impl Rumble {
    /// `[controller_rumble]` in `table`, or why it cannot be read; none when
    /// there is none.
    pub(crate) fn read(table: &toml::Table) -> Option<Result<Self, String>> {
        let written = table.get("controller_rumble")?;
        Some(
            written
                .clone()
                .try_into()
                .map_err(|why: toml::de::Error| format!("[controller_rumble]: {}", why.message())),
        )
    }

    /// The pattern `name`: Hydra's, else the file's, its numbers held to
    /// what a pad can play; none for `off` or one unknown.
    pub(crate) fn pattern(&self, name: &str) -> Option<Buzz> {
        let pulses = |strength, pulse_ms, pulses| Buzz {
            strength,
            pulse_ms,
            pulses,
            gap_ms: 120,
        };
        match name.trim() {
            "short" => Some(pulses(0.5, 160, 1)),
            "long" => Some(pulses(0.9, 450, 1)),
            "double" => Some(pulses(0.8, 180, 2)),
            name => self
                .patterns
                .iter()
                .find(|pattern| pattern.name == name)
                .map(|pattern| Buzz {
                    strength: pattern.strength.clamp(0.05, 1.0),
                    pulse_ms: pattern.pulse_ms.clamp(20, 2000),
                    pulses: pattern.pulses.clamp(1, 8),
                    gap_ms: pattern.gap_ms.min(2000),
                }),
        }
    }
}

/// What the game said of the character the last time it was looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Watch {
    /// Whose: its session.
    session: Option<u32>,
    busy: bool,
    stunned: bool,
    dead: bool,
}

/// A moment the pad rumbles at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Moment {
    /// Roundtime or casttime over: the hands free again.
    Free,
    Stunned,
    Died,
}

impl Watch {
    /// The moments since the character of `session` was last looked at, as
    /// `state` says it is now: none the first time it is looked at, so a
    /// window gaining the keyboard does not rumble for what was already so.
    pub(crate) fn moments(&mut self, session: u32, state: &GameState) -> Vec<Moment> {
        let now = Self {
            session: Some(session),
            busy: state.in_roundtime() == Some(true) || state.in_casttime() == Some(true),
            stunned: state.status.get("stunned"),
            dead: state.status.get("dead"),
        };
        let was = std::mem::replace(self, now);
        if was.session != Some(session) {
            return Vec::new();
        }
        let mut moments = Vec::new();
        if was.busy && !now.busy {
            moments.push(Moment::Free);
        }
        if now.stunned && !was.stunned {
            moments.push(Moment::Stunned);
        }
        if now.dead && !was.dead {
            moments.push(Moment::Died);
        }
        moments
    }
}

/// When a highlight's rumble last played, for the gap between them.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Highlighted {
    last: Option<Instant>,
}

impl Highlighted {
    /// The first of `named` to play at `now`, if the last was long enough
    /// ago; the rest let go.
    pub(crate) fn take(&mut self, named: Vec<String>, now: Instant) -> Option<String> {
        let first = named.into_iter().next()?;
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < HIGHLIGHT_GAP)
        {
            return None;
        }
        self.last = Some(now);
        Some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each moment once as it comes, none for what was so already, and
    /// none for another character's window gaining the keyboard.
    #[test]
    fn each_moment_rumbles_once() {
        let mut watch = Watch::default();
        let mut state = GameState::default();
        state.status.set("stunned", true);
        assert!(watch.moments(1, &state).is_empty(), "first looked at");
        state.status.set("stunned", false);
        assert!(watch.moments(1, &state).is_empty(), "coming out is quiet");
        state.status.set("stunned", true);
        assert_eq!(watch.moments(1, &state), vec![Moment::Stunned]);
        assert!(watch.moments(1, &state).is_empty(), "still stunned");
        state.status.set("dead", true);
        assert!(watch.moments(2, &state).is_empty(), "another's window");
        let mut alive = GameState::default();
        alive.status.set("stunned", true);
        assert!(watch.moments(1, &alive).is_empty());
        assert_eq!(watch.moments(1, &state), vec![Moment::Died]);
    }

    /// Hydra's three patterns, the file's by name, held to what a pad can
    /// play; `off` and an unknown name, none.
    #[test]
    fn patterns_are_hydras_or_the_files() {
        let table: toml::Table = r#"
[controller_rumble]
death = "knock"

[[controller_rumble.patterns]]
name = "knock"
strength = 3.0
pulses = 20
"#
        .parse()
        .expect("toml");
        let rumble = Rumble::read(&table).expect("there").expect("read");
        assert_eq!(rumble.roundtime_end, "short");
        assert_eq!(rumble.death, "knock");
        let knock = rumble.pattern("knock").expect("knock");
        assert!((knock.strength - 1.0).abs() < f32::EPSILON);
        assert_eq!((knock.pulse_ms, knock.pulses, knock.gap_ms), (200, 8, 120));
        assert_eq!(
            rumble.pattern("double").map(|double| double.pulses),
            Some(2)
        );
        assert_eq!(rumble.pattern("off"), None);
        assert_eq!(rumble.pattern("nothing"), None);
        assert!(
            Rumble::read(&"controller_rumble = 1".parse().expect("toml"))
                .expect("there")
                .is_err()
        );
    }

    /// One highlight's rumble a gap, the rest let go, not kept.
    #[test]
    fn highlights_rumble_a_gap_apart() {
        let mut highlighted = Highlighted::default();
        let now = Instant::now();
        assert_eq!(highlighted.take(vec![], now), None);
        assert_eq!(
            highlighted.take(vec!["short".into(), "long".into()], now),
            Some("short".into())
        );
        assert_eq!(
            highlighted.take(vec!["long".into()], now + Duration::from_millis(500)),
            None
        );
        assert_eq!(
            highlighted.take(vec!["long".into()], now + HIGHLIGHT_GAP),
            Some("long".into())
        );
    }
}
