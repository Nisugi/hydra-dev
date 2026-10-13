//! A creature's own lines, marked by what they say: its death, a spell it is
//! preparing, a special about to land, or its rising or shaking off a stun.
//! A line that links a creature is matched against that creature's messages
//! in the bestiary (`hydra_model::state::creature_message`), and one that is
//! one of them takes the kind's preset, which the theme colours as it does
//! the game's own presets: the player writes no highlight for them.
//!
//! The creature is found by its link's noun, every bestiary creature with
//! that noun tried in turn, and only its handful of messages of the kinds
//! here compared, as text with placeholders rather than as patterns: a line
//! with no creature in it costs nothing, and one with costs microseconds.
//!
//! A creature the bestiary lacks, or a wording it does not record --
//! a boon's adjective before the name, say -- leaves its line unmarked.

use hydra_model::state::creature::{MessageKind, by_noun};
use hydra_model::state::creature_message::classify;

use crate::run::{RunLink, StyledRun};

/// The preset of a creature's death.
pub const DEATH: &str = "creature_death";
/// The preset of a creature preparing a spell.
pub const PREP: &str = "creature_prep";
/// The preset of a creature about to land a special.
pub const TRIGGER: &str = "creature_trigger";
/// The preset of a creature standing up or shaking off a stun.
pub const RECOVER: &str = "creature_recover";

/// The kinds of message looked for, first match winning.
const KINDS: [MessageKind; 5] = [
    MessageKind::Death,
    MessageKind::SpellPrep,
    MessageKind::Trigger,
    MessageKind::Stand,
    MessageKind::StunBreak,
];

/// The preset `line` takes, if it is a death, a spell prep, a special or a
/// recovery of a creature it links.
#[must_use]
pub fn preset(line: &[StyledRun]) -> Option<&'static str> {
    let mut nouns: Vec<&str> = Vec::new();
    for run in line {
        if let Some(RunLink::Object { noun, .. }) = &run.link
            && !nouns.iter().any(|seen| seen.eq_ignore_ascii_case(noun))
        {
            nouns.push(noun);
        }
    }
    if nouns.is_empty() {
        return None;
    }
    let text: String = line.iter().map(|run| run.text.as_str()).collect();
    let found = nouns
        .into_iter()
        .flat_map(by_noun)
        .find_map(|creature| classify(creature, &text, &KINDS))?;
    Some(match found.kind {
        MessageKind::Death => DEATH,
        MessageKind::SpellPrep => PREP,
        MessageKind::Trigger => TRIGGER,
        _ => RECOVER,
    })
}

/// Mark `line` with its preset, if it is a creature's line: every run of it
/// without a preset of its own takes it. A link and a creature's name keep
/// their own colours over it ([`crate::run_token`]).
pub fn mark(line: &mut [StyledRun]) {
    if let Some(preset) = preset(line) {
        for run in line.iter_mut().filter(|run| run.preset.is_none()) {
            run.preset = Some(preset.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line as the game sends it: `before`, the creature's name linked by
    /// `noun` and bold, then `after`.
    fn line(before: &str, name: &str, noun: &str, after: &str) -> Vec<StyledRun> {
        vec![
            StyledRun::plain(before),
            StyledRun {
                bold: true,
                link: Some(RunLink::Object {
                    exist: "1234".to_owned(),
                    noun: noun.to_owned(),
                    coord: None,
                }),
                ..StyledRun::plain(name)
            },
            StyledRun::plain(after),
        ]
    }

    /// Each kind of a creature's own line, as the bestiary records it, takes
    /// its preset.
    #[test]
    fn each_kind_of_creature_line_takes_its_preset() {
        for (want, line) in [
            (
                DEATH,
                line(
                    "A ",
                    "grim gigas skald",
                    "skald",
                    " slumps, his eyes dull and unfocused.",
                ),
            ),
            (
                DEATH,
                line(
                    "The ",
                    "kobold",
                    "kobold",
                    " crumples to a heap on the ground and dies.",
                ),
            ),
            (
                PREP,
                line(
                    "An ",
                    "Agresh troll chieftain",
                    "chieftain",
                    " mutters, \"Srlarloror'rt srar 'mrosrdnragh srar 'r'rar s'r'vr'r'rawrd!\"",
                ),
            ),
            (
                TRIGGER,
                line(
                    "An ",
                    "ashen patrician vampire",
                    "vampire",
                    " flicks a finger impatiently at you!",
                ),
            ),
            (
                RECOVER,
                line("An ", "Agresh bear", "bear", " stands up and growls!"),
            ),
            (
                RECOVER,
                line("An ", "arctic titan", "titan", " shakes off the stun!"),
            ),
        ] {
            assert_eq!(preset(&line), Some(want), "{line:?}");
        }
    }

    /// A line that names a creature but is none of its own lines, a line
    /// with no creature in it, and a creature the bestiary lacks are left
    /// as they are.
    #[test]
    fn other_lines_are_left_unmarked() {
        let mut lines = [
            line(
                "You notice a number of the briar's nettles scrape into a ",
                "grim gigas skald",
                "skald",
                "'s skin.",
            ),
            vec![StyledRun::plain("Roundtime: 4 sec.")],
            line(
                "A ",
                "glimmering moth",
                "moth",
                " slumps, its eyes dull and unfocused.",
            ),
        ];
        for line in &mut lines {
            assert_eq!(preset(line), None, "{line:?}");
            let before = line.clone();
            mark(line);
            assert_eq!(*line, before);
        }
    }

    /// Marked, the plain words take the preset; a run with a preset of its
    /// own keeps it; the creature's name keeps its link and bold, so it is
    /// still drawn as a creature.
    #[test]
    fn marking_leaves_a_runs_own_preset_and_the_name_its_colour() {
        let mut marked = line(
            "A ",
            "grim gigas skald",
            "skald",
            " slumps, his eyes dull and unfocused.",
        );
        marked[2].preset = Some("speech".to_owned());
        mark(&mut marked);
        let presets: Vec<_> = marked.iter().map(|run| run.preset.as_deref()).collect();
        assert_eq!(presets, [Some(DEATH), Some(DEATH), Some("speech")]);
        assert_eq!(
            crate::run_token(&marked[1]),
            Some(crate::theme::Token::Creature)
        );
        assert_eq!(
            crate::run_token(&marked[0]),
            Some(crate::theme::Token::CreatureDeath)
        );
    }
}
