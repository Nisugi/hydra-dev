//! What Hydra's walker can cross, and the count of what it cannot yet: the
//! finish line for travel, which is done when the walker can cross every
//! exit the map has.
//!
//! Every exit is crossed by one kind of crossing -- a plain command, a pass
//! through an urchin hub, a list of steps (each step one kind of action), or
//! a named routine -- and priced by one kind of cost. [`kinds`] names them,
//! by the map's own names for its variants, so a kind a later map adds is
//! counted the day it appears, unrun. [`RUNS`] is what the walker runs, and
//! an exit is walked only when every kind it needs is in it.
//!
//! An exit the map gives **no cost** is not a route anywhere -- no walker
//! is meant to take it -- and is not counted.
//!
//! The test at the foot of this file holds the built-in map's count of
//! exits not yet walked **exactly**: a change that makes the walker run more
//! must lower it, and nothing may raise it. Travel is done at zero.

use std::collections::BTreeMap;

use cena_map::{Crossing, Exit, Map, Routine};

/// The kinds the walker runs: every crossing, step and routine the map
/// names, and every cost. `cost Table` is the way out of the Confluence,
/// priced from the instability the walker entered by (`walk::instability`).
/// Travel is done when the map holds nothing else.
pub const RUNS: &[&str] = &[
    "command",
    "pass",
    "cost Fixed",
    "cost Gated",
    "cost Ladder",
    "cost Hasted",
    "cost Table",
    "step Ask",
    "step Await",
    "step AwaitAny",
    "step AwaitArrival",
    "step AwaitFollowers",
    "step Cast",
    "step CastAt",
    "step EmptyHands",
    "step FillHands",
    "step Forget",
    "step KeepMoving",
    "step KeepMovingAny",
    "step Move",
    "step MoveAnyWhile",
    "step MoveByAnyExitBut",
    "step MoveUntilThere",
    "step MoveWhile",
    "step Moves",
    "step MovesFromSetting",
    "step OrderByName",
    "step Pause",
    "step Put",
    "step PutBack",
    "step PutUntil",
    "step PutWhile",
    "step Remember",
    "step Replan",
    "step RestoreSpeech",
    "step RestoreStance",
    "step Round",
    "step RoundUntil",
    "step RoundWhile",
    "step Speak",
    "step Stance",
    "step TakeOut",
    "step TryMove",
    "step WaitUntil",
    "step WanderWhile",
    "routine Confluence",
    "routine Patrol",
    "routine MinotaurMaze",
    "routine Signposts",
    "routine Seeking",
    "routine Trinket",
    "routine GuildPassword",
    "routine DayPass",
    "routine FlightOfSteps",
    "routine BronzeGate",
    "routine ColourBarrier",
    "routine Mirror",
    "routine RingWedges",
    "routine SearchRooms",
    "routine Errand CutterFromMarshtown",
    "routine Errand CutterFromRiversRest",
    "routine Errand GiantFromRiversRest",
    "routine Errand GiantToRiversRest",
    "routine Errand SwordInTheGorge",
    "routine Puzzle AltarLevers",
    "routine Puzzle BridgeWheel",
    "routine Puzzle CrownDoor",
    "routine Puzzle EyeSpyRunes",
    "routine Puzzle FamiliarDoors",
    "routine Puzzle LabyrinthEntry",
    "routine Puzzle MuralOfDeities",
    "routine Puzzle RolarenGate",
    "routine Puzzle RuneStaircase",
    "routine Puzzle ThreePillars",
    "routine Puzzle VaalornDoor",
    "routine Puzzle WorkshopPillars",
];

/// The kinds `exit` needs: its crossing's (each step's action, for a list of
/// steps), and its cost's.
#[must_use]
pub fn kinds(exit: &Exit) -> Vec<String> {
    let mut kinds = match &exit.crossing {
        Crossing::Command(_) => vec!["command".to_owned()],
        Crossing::PassThrough(_) => vec!["pass".to_owned()],
        Crossing::Steps(steps) => steps
            .iter()
            .map(|step| format!("step {}", variant(&step.action)))
            .collect(),
        Crossing::Routine(routine) => vec![format!("routine {}", routine_name(routine))],
        Crossing::Unported(_) => vec!["unported".to_owned()],
        Crossing::Unknown(name) => vec![format!("unknown {name}")],
    };
    kinds.push(match &exit.cost {
        Some(cost) => format!("cost {}", variant(cost)),
        None => "no cost".to_owned(),
    });
    kinds
}

/// Whether the walker can cross `exit` now: each kind it needs is one of
/// [`RUNS`]. The same answer as [`kinds`] checked against [`RUNS`], without
/// a string made: a route search asks this of every exit it prices.
#[must_use]
pub fn walked(exit: &Exit) -> bool {
    let crossing = match &exit.crossing {
        Crossing::Command(_) => RUNS.contains(&"command"),
        Crossing::PassThrough(_) => RUNS.contains(&"pass"),
        Crossing::Steps(steps) => steps.iter().all(|step| runs("step ", &step.action)),
        Crossing::Routine(Routine::Puzzle { puzzle }) => runs("routine Puzzle ", puzzle),
        Crossing::Routine(Routine::Errand { errand }) => runs("routine Errand ", errand),
        Crossing::Routine(other) => runs("routine ", other),
        Crossing::Unported(_) | Crossing::Unknown(_) => false,
    };
    crossing
        && match &exit.cost {
            Some(cost) => runs("cost ", cost),
            None => RUNS.contains(&"no cost"),
        }
}

/// Whether `prefix` and the name of `value`'s variant make one of [`RUNS`].
fn runs(prefix: &str, value: &impl std::fmt::Debug) -> bool {
    RUNS.iter()
        .filter_map(|run| run.strip_prefix(prefix))
        .any(|name| variant_is(value, name))
}

/// Whether the name of `value`'s variant is `name`: its `Debug` read as far
/// as the name goes and compared as it is written, nothing kept.
fn variant_is(value: &impl std::fmt::Debug, name: &str) -> bool {
    /// Compares what is written to the name left to match, and stops the
    /// formatting at the name's end or the first mismatch.
    struct Matching<'a> {
        left: &'a str,
        matched: bool,
    }
    impl std::fmt::Write for Matching<'_> {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            for c in text.chars() {
                if !c.is_ascii_alphanumeric() {
                    // The name's end: a match when nothing of it is left.
                    self.matched = self.left.is_empty();
                    return Err(std::fmt::Error);
                }
                match self.left.strip_prefix(c) {
                    Some(rest) => self.left = rest,
                    None => return Err(std::fmt::Error),
                }
            }
            Ok(())
        }
    }
    let mut matching = Matching {
        left: name,
        matched: false,
    };
    // Stopped on purpose at the name's end: the error is the stop. A value
    // whose Debug is the bare name alone ends with nothing written after
    // it, and the name left decides.
    match std::fmt::Write::write_fmt(&mut matching, format_args!("{value:?}")) {
        Ok(()) => matching.left.is_empty(),
        Err(_) => matching.matched,
    }
}

/// A routine's name; a puzzle's and an errand's are their own.
fn routine_name(routine: &Routine) -> String {
    match routine {
        Routine::Puzzle { puzzle } => format!("Puzzle {}", variant(puzzle)),
        Routine::Errand { errand } => format!("Errand {}", variant(errand)),
        other => variant(other),
    }
}

/// The name of `value`'s variant, as its `Debug` begins. Formatting stops
/// where the name does: a route search asks this of every exit it looks
/// at, and a step's whole `Debug` -- its commands and its strings -- would be
/// made only to be thrown away.
fn variant(value: &impl std::fmt::Debug) -> String {
    /// Keeps what is written while it is a name, and stops the formatting
    /// at the first character that is not.
    struct Name(String);
    impl std::fmt::Write for Name {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            for c in text.chars() {
                if !c.is_ascii_alphanumeric() {
                    return Err(std::fmt::Error);
                }
                self.0.push(c);
            }
            Ok(())
        }
    }
    let mut name = Name(String::new());
    // Stopped on purpose at the name's end: the error is the stop.
    let _ = std::fmt::Write::write_fmt(&mut name, format_args!("{value:?}"));
    name.0
}

/// Every exit of `map` that is a route somewhere: one with a cost.
fn routes(map: &Map) -> impl Iterator<Item = &Exit> {
    map.rooms()
        .iter()
        .flat_map(|room| &room.exits)
        .filter(|exit| exit.cost.is_some())
}

/// Every kind the map uses: how many exits need it, and whether it is run.
#[must_use]
pub fn census(map: &Map) -> BTreeMap<String, (usize, bool)> {
    let mut census = BTreeMap::new();
    for exit in routes(map) {
        let mut needs = kinds(exit);
        needs.sort_unstable();
        needs.dedup();
        for kind in needs {
            let runs = RUNS.contains(&kind.as_str());
            census.entry(kind).or_insert((0, runs)).0 += 1;
        }
    }
    census
}

/// How many of the map's exits the walker cannot cross yet, of how many.
#[must_use]
pub fn unwalked(map: &Map) -> (usize, usize) {
    let (mut not, mut all) = (0, 0);
    for exit in routes(map) {
        all += 1;
        if !walked(exit) {
            not += 1;
        }
    }
    (not, all)
}

/// The census as lines a person reads: what is left, most-used first.
#[must_use]
pub fn report(map: &Map) -> Vec<String> {
    let (not, all) = unwalked(map);
    let mut left: Vec<(String, usize)> = census(map)
        .into_iter()
        .filter(|(_, (_, runs))| !runs)
        .map(|(kind, (exits, _))| (kind, exits))
        .collect();
    left.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut lines = vec![format!(
        "Travel walks {} of the map's {all} exits; {not} are left, needing {} kinds:",
        all - not,
        left.len()
    )];
    lines.extend(
        left.into_iter()
            .map(|(kind, exits)| format!("  {exits:>6}  {kind}")),
    );
    lines
}

#[cfg(test)]
mod tests {
    use cena_map::Cost;

    use super::*;

    /// The ratchet: the built-in map's exits not yet walked, held exactly.
    /// Lower it when the walker runs more; it may never rise.
    const UNWALKED: usize = 0;

    #[test]
    fn the_count_of_what_is_not_walked_yet() {
        let map = cena_map::binary::decode(cena_gs_map::GS_MAP).expect("the built-in map");
        let (not, all) = unwalked(&map);
        assert_eq!(not, UNWALKED, "{}", report(&map).join("\n"));
        assert!(all >= not);
    }

    /// `walked`, which makes no string, agrees with `kinds` checked
    /// against `RUNS` for every exit of the built-in map, and for one of
    /// each kind the map does not have.
    #[test]
    fn walked_agrees_with_the_kinds_named() {
        let map = cena_map::binary::decode(cena_gs_map::GS_MAP).expect("the built-in map");
        let by_kinds = |exit: &Exit| kinds(exit).iter().all(|kind| RUNS.contains(&kind.as_str()));
        for exit in map.rooms().iter().flat_map(|room| &room.exits) {
            assert_eq!(walked(exit), by_kinds(exit), "{:?}", kinds(exit));
        }
        let made = |crossing, cost| Exit {
            to: cena_map::RoomId(1),
            kind: cena_map::ExitKind::Cardinal,
            crossing,
            cost,
            dirto: None,
        };
        for exit in [
            made(
                Crossing::Unknown("ghost".to_owned()),
                Some(Cost::Fixed(0.2)),
            ),
            made(Crossing::Command("north".to_owned()), None),
        ] {
            assert_eq!(walked(&exit), by_kinds(&exit), "{:?}", kinds(&exit));
        }
    }

    /// Nothing in the map is beyond the vocabulary: every exit is a kind the
    /// walker can be taught.
    #[test]
    fn the_map_holds_nothing_unported() {
        let map = cena_map::binary::decode(cena_gs_map::GS_MAP).expect("the built-in map");
        let strays: Vec<String> = census(&map)
            .into_keys()
            .filter(|kind| kind.starts_with("unported") || kind.starts_with("unknown"))
            .collect();
        assert_eq!(strays, Vec::<String>::new());
    }

    #[test]
    fn an_exit_is_walked_only_when_all_it_needs_is_run() {
        let exit = |crossing| Exit {
            to: cena_map::RoomId(1),
            kind: cena_map::ExitKind::Cardinal,
            crossing,
            cost: Some(Cost::Fixed(0.2)),
            dirto: None,
        };
        let north = exit(Crossing::Command("north".into()));
        assert_eq!(kinds(&north), ["command", "cost Fixed"]);
        assert!(walked(&north), "a plain exit is walked");
        let mut free = north.clone();
        free.cost = None;
        assert_eq!(kinds(&free), ["command", "no cost"]);
        assert!(!walked(&free));
    }
}
