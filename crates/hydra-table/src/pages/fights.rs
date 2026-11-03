//! The *Fights* pages: how the story shows fights, for every character
//! (`fights.toml`, and the stream rules for keeping fights and loot) and for
//! one, over every character's (the `fights` section of its settings file).
//!
//! A character's page shows each choice as it is in effect, and says when
//! it is every character's: a choice made there is the character's own
//! until it is put back.

use std::path::Path;

use hydra_session::settings_store::SettingsFile;
use hydra_session::stream_rules::Rules;
use hydra_ui::settings::{Page, Row, RowKind, Value};
use hydra_ui::story::fights::{FILE, Fights, Show};

use super::{put, section, switch};

/// A character's *Fights* page's id.
pub const FIGHTS: &str = "fights";

/// The *Fights for every character* page's id.
pub const EVERY: &str = "fights_every";

/// Where a choice not the character's own comes from, as its row says.
const EVERY_CHARACTERS: &str = "every character's";

/// Whether fights are kept in the story: the choices, by their words.
const KEEP_FIGHTS: [(&str, &str); 2] = [
    ("kept", "Kept in the story too"),
    ("moved", "Moved to the combat window"),
];

/// Whether loot is kept in the story: the choices, by their words.
const KEEP_LOOT: [(&str, &str); 2] = [
    ("copied", "Kept in the story too"),
    ("moved", "Moved to the loot window"),
];

/// Each kind of attacker, by its key: what a player calls it, and what its
/// row says.
const ATTACKERS: [(&str, &str, &str); 4] = [
    (
        "you",
        "Your attacks",
        "Your own attacks, spells and maneuvers, as the story shows them.",
    ),
    (
        "companions",
        "Your other characters' attacks",
        "The attacks of Hydra's other characters, the ones it holds beside this one.",
    ),
    (
        "others",
        "Other players' attacks",
        "The attacks of every other player in the room.",
    ),
    (
        "creatures",
        "Creatures' attacks",
        "Creatures' attacks on you and others, and lasting effects no cast owns.",
    ),
];

/// What the story's lines are while a fight is shown each way.
const SHOWN_HELP: &str = "Full: the game's lines. Brief: the attack's first line, then for each \
                          target its rolls and flares, the damage it took and how it was left. \
                          One line: each attack on a line of its own, its roll, damage and crit. Hidden: left out of the story. The combat window always has the \
                          game's lines.";

/// A choice's value, by `key`, in `fights`.
fn value_of(fights: &Fights, key: &str) -> Option<String> {
    let word = |kept: Option<bool>, (on, off): (&str, &str)| {
        kept.map(|kept| if kept { on } else { off }.to_owned())
    };
    match key {
        "keep_fights" => word(fights.keep_fights, ("kept", "moved")),
        "keep_loot" => word(fights.keep_loot, ("copied", "moved")),
        "you" => fights.you.map(|show| show.word().to_owned()),
        "companions" => fights.companions.map(|show| show.word().to_owned()),
        "others" => fights.others.map(|show| show.word().to_owned()),
        "creatures" => fights.creatures.map(|show| show.word().to_owned()),
        "rolls" => word(fights.rolls, ("on", "off")),
        "flares" => word(fights.flares, ("on", "off")),
        "roundtime" => word(fights.roundtime, ("on", "off")),
        _ => None,
    }
}

/// The rows of a *Fights* page: `own` the choices made on it, `shown` the
/// choices in effect, `from` what a row not made here says it is.
fn rows(own: &Fights, shown: &Fights, from: Option<&str>) -> Vec<Row> {
    let row = |key: &str, label: &str, help: &str, kind: RowKind| {
        let here = value_of(own, key).is_some();
        let value = match &kind {
            RowKind::Toggle => Value::On(value_of(shown, key).as_deref() == Some("on")),
            _ => Value::Text(value_of(shown, key).unwrap_or_default()),
        };
        Row {
            key: key.to_owned(),
            label: label.to_owned(),
            help: help.to_owned(),
            kind,
            value,
            here,
            from: (!here).then(|| from.map(str::to_owned)).flatten(),
            needs: None,
        }
    };
    let choices = |pairs: &[(&str, &str)]| {
        RowKind::Choice(
            pairs
                .iter()
                .map(|(word, name)| ((*word).to_owned(), (*name).to_owned()))
                .collect(),
        )
    };
    let ways: Vec<(&str, &str)> = Show::ALL
        .iter()
        .map(|(show, name)| (show.word(), *name))
        .collect();
    let mut rows = vec![
        Row::heading("In the story"),
        row(
            "keep_fights",
            "Fights",
            "Each fight's lines and prompt kept in the story as well as the combat window, or \
             moved there, out of the story while a combat window is open. A room told in a \
             fight -- a fear that made you flee -- always stays.",
            choices(&KEEP_FIGHTS),
        ),
        row(
            "keep_loot",
            "Searches and skins",
            "Each search's and skin's lines kept in the story as well as the loot window, or \
             moved there, out of the story while a loot window is open.",
            choices(&KEEP_LOOT),
        ),
        Row::heading("Attacks"),
    ];
    for (key, label, help) in ATTACKERS {
        rows.push(row(
            key,
            label,
            &format!("{help} {SHOWN_HELP}"),
            choices(&ways),
        ));
    }
    rows.extend([
        Row::heading("Brief blocks"),
        row(
            "rolls",
            "Show the rolls",
            "A brief block shows each target's roll lines: AS and DS, CS and TD, the d100.",
            RowKind::Toggle,
        ),
        row(
            "flares",
            "Show the flares",
            "A brief block shows each target's flare lines, the ones between **.",
            RowKind::Toggle,
        ),
        row(
            "roundtime",
            "Show the roundtime",
            "A brief block shows the game's roundtime lines.",
            RowKind::Toggle,
        ),
    ]);
    rows
}

/// The choices in effect for every character, as `dir` holds them: the
/// file's, the stream rules' for keeping fights and loot, then the
/// built-in.
fn every(dir: &Path) -> Result<Fights, String> {
    let mut fights = Fights::read(dir)?;
    let rules = Rules::load(dir)?;
    fights.keep_fights = fights.keep_fights.or(rules.combat_kept());
    fights.keep_loot = fights.keep_loot.or(rules.loot_kept());
    Ok(fights.over(&built_in()))
}

/// Every choice as Hydra makes it when no one has.
fn built_in() -> Fights {
    let none = Fights::default();
    Fights {
        keep_fights: None,
        keep_loot: None,
        you: Some(none.you()),
        companions: Some(none.companions()),
        others: Some(none.others()),
        creatures: Some(none.creatures()),
        rolls: Some(none.rolls()),
        flares: Some(none.flares()),
        roundtime: Some(none.roundtime()),
    }
}

/// A character's *Fights* page, its own choices in `file`, every
/// character's in `dir`.
#[must_use]
pub fn page(dir: &Path, file: &SettingsFile, file_name: &str) -> Page {
    let mut page = Page {
        id: FIGHTS.to_owned(),
        title: "Fights".to_owned(),
        file: file_name.to_owned(),
        takes: "at once".to_owned(),
        problem: None,
        rows: Vec::new(),
    };
    let own: Result<Fights, String> = section(file, Fights::SECTION);
    match (own, every(dir)) {
        (Ok(own), Ok(every)) => {
            let shown = own.over(&every);
            page.rows = rows(&own, &shown, Some(EVERY_CHARACTERS));
        }
        (Err(why), _) | (_, Err(why)) => {
            page.problem = Some(format!("Nothing here is changed while {why}"));
        }
    }
    page
}

/// The *Fights for every character* page, as `dir` holds it.
#[must_use]
pub fn every_page(dir: &Path) -> Page {
    let mut page = Page {
        id: EVERY.to_owned(),
        title: "Fights for every character".to_owned(),
        file: FILE.to_owned(),
        takes: "at once".to_owned(),
        problem: None,
        rows: Vec::new(),
    };
    let read = Fights::read(dir).and_then(|file| {
        let rules = Rules::load(dir)?;
        Ok((file, rules))
    });
    match read {
        Ok((file, rules)) => {
            let own = Fights {
                keep_fights: rules.combat_kept(),
                keep_loot: rules.loot_kept(),
                ..file
            };
            page.rows = rows(&own, &own.over(&built_in()), None);
        }
        Err(why) => page.problem = Some(format!("Nothing here is changed while {why}")),
    }
    page
}

/// `key` in `fights` set to `to`, or put back with `None`. What was done.
fn set(fights: &mut Fights, key: &str, to: Option<&str>) -> Result<String, String> {
    let word = to.map(|word| word.trim().trim_matches('"').to_ascii_lowercase());
    let word = word.as_deref();
    let kept = |(on, off): (&str, &str)| -> Result<Option<bool>, String> {
        match word {
            None => Ok(None),
            Some(word) if word == on || word == "on" => Ok(Some(true)),
            Some(word) if word == off || word == "off" => Ok(Some(false)),
            Some(word) => Err(format!("`{word}` is not a choice: say {on} or {off}.")),
        }
    };
    let show = || -> Result<Option<Show>, String> {
        word.map(|word| {
            Show::parse(word)
                .ok_or_else(|| format!("`{word}` is not a choice: say full, brief or hidden."))
        })
        .transpose()
    };
    let label = match key {
        "keep_fights" => {
            fights.keep_fights = kept(("kept", "moved"))?;
            "Fights"
        }
        "keep_loot" => {
            fights.keep_loot = kept(("copied", "moved"))?;
            "Searches and skins"
        }
        "you" => {
            fights.you = show()?;
            "Your attacks"
        }
        "companions" => {
            fights.companions = show()?;
            "Your other characters' attacks"
        }
        "others" => {
            fights.others = show()?;
            "Other players' attacks"
        }
        "creatures" => {
            fights.creatures = show()?;
            "Creatures' attacks"
        }
        "rolls" => {
            fights.rolls = switch(key, word)?;
            "Brief blocks' rolls"
        }
        "flares" => {
            fights.flares = switch(key, word)?;
            "Brief blocks' flares"
        }
        "roundtime" => {
            fights.roundtime = switch(key, word)?;
            "Brief blocks' roundtime"
        }
        other => return Err(format!("The Fights page has no setting {other}.")),
    };
    Ok(match value_of(fights, key) {
        Some(value) => format!("{label}: {value}."),
        None => format!("{label}: back to every character's."),
    })
}

/// A change to a character's *Fights* page: `key` to `to` in `file`'s
/// `fights` section. What was done.
///
/// # Errors
///
/// The section does not read, the page has no such setting, or `to` is
/// not one of its choices.
pub fn change(file: &mut SettingsFile, key: &str, to: Option<&str>) -> Result<String, String> {
    let mut fights: Fights = section(file, Fights::SECTION)?;
    let said = set(&mut fights, key, to)?;
    put(file, Fights::SECTION, &fights)?;
    Ok(said)
}

/// A change to the *Fights for every character* page: `key` to `to`, in
/// `fights.toml` in `dir`, or, keeping fights or loot, in the stream rules.
/// What was done.
///
/// # Errors
///
/// A file does not read or cannot be written, the page has no such
/// setting, or `to` is not one of its choices.
pub fn every_change(dir: &Path, key: &str, to: Option<&str>) -> Result<String, String> {
    if matches!(key, "keep_fights" | "keep_loot") {
        let mut rules = Rules::load(dir).map_err(|why| format!("Nothing was changed: {why}"))?;
        let mut asked = Fights::default();
        set(&mut asked, key, to)?;
        let keep = if key == "keep_fights" {
            asked.keep_fights
        } else {
            asked.keep_loot
        };
        let said = match (key, keep) {
            ("keep_fights", keep) => rules.keep_combat(keep.unwrap_or(true))?,
            (_, keep) => rules.keep_loot(keep.unwrap_or(true))?,
        };
        let text = rules.to_toml()?;
        let path = dir.join(hydra_session::stream_rules::FILE);
        std::fs::write(&path, text).map_err(|why| format!("{}: {why}", path.display()))?;
        return Ok(said);
    }
    let mut fights = Fights::read(dir).map_err(|why| format!("Nothing was changed: {why}"))?;
    let said = set(&mut fights, key, to)?;
    fights.write(dir)?;
    Ok(said.replace("back to every character's", "as Hydra has it"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-fights-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        dir
    }

    fn value(page: &Page, key: &str) -> (Value, bool, Option<String>) {
        let row = page.rows.iter().find(|row| row.key == key).expect("a row");
        (row.value.clone(), row.here, row.from.clone())
    }

    #[test]
    fn a_characters_page_shows_every_characters_choice_until_it_makes_its_own() {
        let dir = dir("own");
        every_change(&dir, "others", Some("hidden")).expect("every character's");
        let mut file = SettingsFile::new("Prime", "Ashryn");
        let shown = page(&dir, &file, "Prime_Ashryn.settings.json");
        assert_eq!(
            value(&shown, "others"),
            (
                Value::Text("hidden".to_owned()),
                false,
                Some(EVERY_CHARACTERS.to_owned())
            )
        );
        change(&mut file, "others", Some("full")).expect("its own");
        let shown = page(&dir, &file, "Prime_Ashryn.settings.json");
        assert_eq!(
            value(&shown, "others"),
            (Value::Text("full".to_owned()), true, None)
        );
        change(&mut file, "others", None).expect("put back");
        let shown = page(&dir, &file, "Prime_Ashryn.settings.json");
        assert_eq!(value(&shown, "others").0, Value::Text("hidden".to_owned()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeping_fights_for_every_character_is_the_stream_rules() {
        let dir = dir("keep");
        let said = every_change(&dir, "keep_fights", Some("moved")).expect("changed");
        assert!(said.contains("moved"), "{said}");
        let rules = Rules::load(&dir).expect("written");
        assert_eq!(rules.combat_kept(), Some(false));
        every_change(&dir, "keep_loot", Some("moved")).expect("changed");
        assert_eq!(Rules::load(&dir).expect("written").loot_kept(), Some(false));
        let shown = every_page(&dir);
        assert_eq!(
            value(&shown, "keep_fights").0,
            Value::Text("moved".to_owned())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_word_that_is_no_choice_is_refused() {
        let mut file = SettingsFile::new("Prime", "Ashryn");
        assert!(change(&mut file, "you", Some("loud")).is_err());
        assert!(change(&mut file, "keep_fights", Some("maybe")).is_err());
        assert!(change(&mut file, "nothing", Some("on")).is_err());
    }
}
