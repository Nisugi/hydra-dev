//! How the story shows fights: for each kind of attacker -- the character,
//! its companions, other players, creatures -- the game's lines, the fight
//! told briefly ([`hydra_session::brief`]), or neither; whether a brief
//! block shows its rolls and its flares; and whether fights and loot are
//! kept in the story as well as their streams, over what the stream rules
//! say.
//!
//! Every character's choices are [`FILE`], in the data folder; a
//! character's own, the `fights` section of its settings file, are over
//! them, a choice at a time ([`Fights::over`]). The combat stream always
//! has the game's lines.

use serde::{Deserialize, Serialize};

use hydra_session::brief::{Attacker, Brief, BriefLine};

use crate::run::{RunLink, StyledRun};

/// Every character's choices, in the data folder.
pub const FILE: &str = "fights.toml";

/// How a kind of attacker's fights are shown in the story.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    /// The game's lines.
    #[default]
    Full,
    /// The fight told briefly.
    Brief,
    /// Each attack told on one line of its own.
    OneLine,
    /// Left out of the story.
    Hidden,
}

impl Show {
    /// Every way, with what a player calls it.
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Full, "Full"),
        (Self::Brief, "Brief"),
        (Self::OneLine, "One line"),
        (Self::Hidden, "Hidden"),
    ];

    /// Its word in a file.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Brief => "brief",
            Self::OneLine => "oneline",
            Self::Hidden => "hidden",
        }
    }

    /// The way `word` names, as a file writes it.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(show, name)| {
                show.word().eq_ignore_ascii_case(word.trim())
                    || name.eq_ignore_ascii_case(word.trim())
            })
            .map(|(show, _)| *show)
    }
}

/// How the story shows fights: each choice unset is another's -- a
/// character's, every character's; every character's, the built-in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fights {
    /// Fights kept in the story as well as the combat stream; unset, as
    /// the stream rule that takes them says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_fights: Option<bool>,
    /// Searches and skins kept in the story as well as the loot stream;
    /// unset, as the stream rule that takes them says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_loot: Option<bool>,
    /// The character's own attacks; full when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub you: Option<Show>,
    /// Hydra's other characters' attacks; brief when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companions: Option<Show>,
    /// Other players' attacks; brief when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub others: Option<Show>,
    /// Creatures' attacks; full when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creatures: Option<Show>,
    /// A brief block shows its rolls; on when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rolls: Option<bool>,
    /// A brief block shows its flares; on when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flares: Option<bool>,
    /// A brief block shows its roundtimes; off when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roundtime: Option<bool>,
}

impl Fights {
    /// The section's name in a character's settings file.
    pub const SECTION: &str = "fights";

    /// These choices over `under`'s: each this sets, this; the rest,
    /// `under`'s.
    #[must_use]
    pub fn over(&self, under: &Self) -> Self {
        Self {
            keep_fights: self.keep_fights.or(under.keep_fights),
            keep_loot: self.keep_loot.or(under.keep_loot),
            you: self.you.or(under.you),
            companions: self.companions.or(under.companions),
            others: self.others.or(under.others),
            creatures: self.creatures.or(under.creatures),
            rolls: self.rolls.or(under.rolls),
            flares: self.flares.or(under.flares),
            roundtime: self.roundtime.or(under.roundtime),
        }
    }

    /// Every character's, in `dir`, the data folder: none when it has no
    /// file.
    ///
    /// # Errors
    ///
    /// The file there cannot be read, or is not one of these.
    pub fn read(dir: &std::path::Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|why| format!("{}: {why}", path.display())),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(why) => Err(format!("{}: {why}", path.display())),
        }
    }

    /// Every character's written to `dir`, the data folder; with nothing
    /// set, no file.
    ///
    /// # Errors
    ///
    /// The file could not be written or taken away.
    pub fn write(&self, dir: &std::path::Path) -> Result<(), String> {
        let path = dir.join(FILE);
        if *self == Self::default() {
            return match std::fs::remove_file(&path) {
                Err(why) if why.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("{}: {why}", path.display()))
                }
                _ => Ok(()),
            };
        }
        let text = toml::to_string_pretty(self).map_err(|why| why.to_string())?;
        std::fs::write(&path, text).map_err(|why| format!("{}: {why}", path.display()))
    }

    /// How the character's own attacks are shown.
    #[must_use]
    pub fn you(&self) -> Show {
        self.you.unwrap_or(Show::Full)
    }

    /// How Hydra's other characters' attacks are shown.
    #[must_use]
    pub fn companions(&self) -> Show {
        self.companions.unwrap_or(Show::Brief)
    }

    /// How other players' attacks are shown.
    #[must_use]
    pub fn others(&self) -> Show {
        self.others.unwrap_or(Show::Brief)
    }

    /// How creatures' attacks are shown.
    #[must_use]
    pub fn creatures(&self) -> Show {
        self.creatures.unwrap_or(Show::Full)
    }

    /// Whether a brief block shows its rolls.
    #[must_use]
    pub fn rolls(&self) -> bool {
        self.rolls.unwrap_or(true)
    }

    /// Whether a brief block shows its flares.
    #[must_use]
    pub fn flares(&self) -> bool {
        self.flares.unwrap_or(true)
    }

    /// Whether a brief block shows its roundtimes.
    #[must_use]
    pub fn roundtime(&self) -> bool {
        self.roundtime.unwrap_or(false)
    }

    /// How a fight by `attacker` is shown, `companions` the names of Hydra's
    /// other characters.
    #[must_use]
    pub fn show(&self, attacker: &Attacker, companions: &[String]) -> Show {
        match attacker {
            Attacker::You => self.you(),
            Attacker::Player(name)
                if companions
                    .iter()
                    .any(|companion| companion.eq_ignore_ascii_case(name)) =>
            {
                self.companions()
            }
            Attacker::Player(_) => self.others(),
            Attacker::Creature => self.creatures(),
        }
    }

    /// `brief`'s block as the story shows it, `lines` the runs of each of
    /// its lines: the rolls and the flares as these choices say.
    #[must_use]
    pub fn block(&self, brief: &Brief, lines: &[Vec<StyledRun>]) -> Vec<Vec<StyledRun>> {
        let line = |at: usize| lines.get(at).cloned().unwrap_or_default();
        let mut block = Vec::new();
        for (place, said) in brief.block.iter().enumerate() {
            let mut runs = match said {
                BriefLine::Line(at) => line(*at),
                BriefLine::Cast { at, spell } => {
                    let mut runs = line(*at);
                    cast(&mut runs, spell);
                    runs
                }
                BriefLine::Roll(at) if self.rolls() => line(*at),
                BriefLine::Flare(at) if self.flares() => line(*at),
                BriefLine::Roundtime(at) if self.roundtime() => line(*at),
                BriefLine::Roll(_) | BriefLine::Flare(_) | BriefLine::Roundtime(_) => continue,
                BriefLine::Damage { damage, then } => {
                    let mut runs = vec![StyledRun::plain(&format!("  .. {damage} damage!"))];
                    if let Some(then) = then {
                        let mut after = line(*then);
                        if let Some(first) = after.first_mut() {
                            first.text = first.text.trim_start().to_owned();
                        }
                        runs.push(StyledRun::plain("  "));
                        runs.extend(after);
                    }
                    runs
                }
                BriefLine::Left { target, state } => {
                    let article = if target.name.starts_with(|c: char| "aeiouAEIOU".contains(c)) {
                        "An"
                    } else {
                        "A"
                    };
                    let mut stated = StyledRun::plain(&format!(" is {state}!"));
                    stated.bold = state == "KILLED";
                    vec![
                        StyledRun::plain(&format!("  {article} ")),
                        StyledRun {
                            text: target.name.clone(),
                            bold: true,
                            link: Some(RunLink::Object {
                                exist: target.exist.clone(),
                                noun: target.noun.clone(),
                                coord: None,
                            }),
                            ..StyledRun::default()
                        },
                        stated,
                    ]
                }
            };
            if place == brief.first
                && let Some(shooter) = &brief.shooter
            {
                from_hiding(&mut runs, shooter);
            }
            if place == brief.first && brief.others > 0 {
                others(&mut runs, brief.others);
            }
            block.push(runs);
        }
        block
    }
}

/// `runs`, a shot from hiding's first line, naming the one who made it:
/// `Nisugi fires a faewood arrow from hiding at a troll!`.
fn from_hiding(runs: &mut [StyledRun], shooter: &str) {
    for run in runs {
        if let Some((shot, rest)) = run.text.split_once(" flies out of the shadows toward ") {
            let shot = shot.strip_prefix("A ").map_or_else(
                || shot.replacen("An ", "an ", 1),
                |shot| format!("a {shot}"),
            );
            run.text = format!("{shooter} fires {shot} from hiding at {rest}");
            return;
        }
    }
}

/// `runs`, an attack's first line, saying it reached `others` more:
/// `... at a troll and 2 others.`
fn others(runs: &mut Vec<StyledRun>, others: usize) {
    if let Some(last) = runs
        .iter_mut()
        .rev()
        .find(|run| !run.text.trim().is_empty())
    {
        let trimmed = last.text.trim_end();
        let cut = trimmed
            .strip_suffix(['.', '!'])
            .unwrap_or(trimmed)
            .to_owned();
        last.text = cut;
    }
    let said = if others == 1 {
        " and 1 other.".to_owned()
    } else {
        format!(" and {others} others.")
    };
    runs.push(StyledRun::plain(&said));
}

/// `a` or `an`, as `name` begins.
fn article<'a>(name: &str, a: &'a str, an: &'a str) -> &'a str {
    if name.starts_with(|c: char| "aeiouAEIOU".contains(c)) {
        an
    } else {
        a
    }
}

/// `brief`'s attacks, each on one line: a linked target, the die and the
/// endroll, how it resolved, the damage and the worst crit.
#[must_use]
pub fn one_line(brief: &Brief) -> Vec<Vec<StyledRun>> {
    brief
        .told
        .iter()
        .map(|told| {
            let link = |exist: String, noun: String| {
                Some(RunLink::Object {
                    exist,
                    noun,
                    coord: None,
                })
            };
            let mut runs = Vec::new();
            match &told.who {
                _ if told.ours => runs.push(StyledRun::plain("You ")),
                Some(who) => {
                    // A creature's name wants its article; a player's does not.
                    if who.id.is_some_and(|id| id >= 0) {
                        runs.push(StyledRun::plain(article(&who.name, "A ", "An ")));
                    }
                    runs.push(StyledRun {
                        text: who.name.clone(),
                        link: who.id.and_then(|id| {
                            link(id.to_string(), who.noun.clone().unwrap_or_default())
                        }),
                        ..StyledRun::default()
                    });
                    runs.push(StyledRun::plain(" "));
                }
                None => {}
            }
            runs.push(StyledRun::plain(&format!("{} ", told.doing)));
            if let Some(target) = &told.target {
                runs.push(StyledRun::plain(article(&target.name, "a ", "an ")));
                runs.push(StyledRun {
                    text: target.name.clone(),
                    bold: true,
                    link: link(target.exist.clone(), target.noun.clone()),
                    ..StyledRun::default()
                });
            } else if let Some(at) = &told.at {
                runs.push(StyledRun::plain(at));
            } else if told.inbound {
                runs.push(StyledRun::plain("you"));
            }
            let mut said = Vec::new();
            if let Some((die, result)) = told.roll {
                said.push(format!("{die:+} = {result:+}"));
            }
            said.extend(told.outcome.map(str::to_owned));
            if told.damage > 0 {
                said.push(format!("{} dmg", told.damage));
            }
            said.extend(told.crit.clone());
            if !said.is_empty() {
                runs.push(StyledRun::plain(&format!(": {}", said.join(", "))));
            }
            if told.killed {
                runs.push(StyledRun::plain(", "));
                runs.push(StyledRun {
                    text: "KILLED".to_owned(),
                    bold: true,
                    ..StyledRun::default()
                });
            }
            runs
        })
        .collect()
}

/// A gesture told as the spell it cast, its links kept: `Zoleta casts Blood
/// Burst at a warg.`. A line that is no gesture has the spell put after it.
fn cast(runs: &mut Vec<StyledRun>, spell: &str) {
    for run in runs.iter_mut() {
        if run.text.contains(" gestures at ") {
            run.text = run
                .text
                .replace(" gestures at ", &format!(" casts {spell} at "));
            return;
        }
        if run.text.starts_with("You gesture at ") {
            run.text = run
                .text
                .replacen("You gesture at ", &format!("You cast {spell} at "), 1);
            return;
        }
    }
    runs.push(StyledRun::plain(&format!(" ({spell})")));
}

#[cfg(test)]
mod tests {
    use hydra_session::brief::Target;

    use super::*;

    #[test]
    fn a_characters_own_choice_is_over_every_characters() {
        let every = Fights {
            others: Some(Show::Hidden),
            rolls: Some(false),
            ..Fights::default()
        };
        let own = Fights {
            others: Some(Show::Full),
            ..Fights::default()
        };
        let chosen = own.over(&every);
        assert_eq!(chosen.others(), Show::Full);
        assert!(!chosen.rolls());
        assert_eq!(chosen.companions(), Show::Brief, "built in");
        assert_eq!(chosen.you(), Show::Full, "built in");
    }

    #[test]
    fn a_companion_is_told_by_name_and_anyone_else_is_another() {
        let fights = Fights {
            companions: Some(Show::Full),
            others: Some(Show::Hidden),
            ..Fights::default()
        };
        let companions = vec!["Dicate".to_owned()];
        assert_eq!(
            fights.show(&Attacker::Player("dicate".to_owned()), &companions),
            Show::Full
        );
        assert_eq!(
            fights.show(&Attacker::Player("Ashryn".to_owned()), &companions),
            Show::Hidden
        );
    }

    fn plain(runs: &[StyledRun]) -> String {
        runs.iter().map(|run| run.text.as_str()).collect()
    }

    #[test]
    fn a_block_says_the_damage_the_state_and_the_others_and_leaves_out_what_is_off() {
        let brief = Brief {
            attacker: Attacker::Player("Ashryn".to_owned()),
            lines: vec![
                "Ashryn gestures at a troll!".to_owned(),
                "  CS: +538 - TD: +434 + CvA: -10 + d100: +27 == +121".to_owned(),
                " ** The staff flares! **".to_owned(),
                "   The blow shatters the troll's skull.".to_owned(),
            ],
            block: vec![
                BriefLine::Line(0),
                BriefLine::Roll(1),
                BriefLine::Flare(2),
                BriefLine::Damage {
                    damage: 47,
                    then: Some(3),
                },
                BriefLine::Left {
                    target: Target {
                        exist: "123".to_owned(),
                        noun: "troll".to_owned(),
                        name: "ice troll".to_owned(),
                    },
                    state: "KILLED".to_owned(),
                },
            ],
            first: 0,
            others: 2,
            left_over: Vec::new(),
            shooter: None,
            told: Vec::new(),
        };
        let lines: Vec<Vec<StyledRun>> = brief
            .lines
            .iter()
            .map(|line| vec![StyledRun::plain(line)])
            .collect();
        let fights = Fights {
            rolls: Some(false),
            ..Fights::default()
        };
        let block: Vec<String> = fights
            .block(&brief, &lines)
            .iter()
            .map(|runs| plain(runs))
            .collect();
        assert_eq!(
            block,
            [
                "Ashryn gestures at a troll and 2 others.",
                " ** The staff flares! **",
                "  .. 47 damage!  The blow shatters the troll's skull.",
                "  An ice troll is KILLED!",
            ]
        );
        let killed = fights.block(&brief, &lines);
        assert!(
            killed[3]
                .iter()
                .any(|run| run.link.is_some() && run.text == "ice troll"),
            "the creature is a link"
        );
    }
}
