//! `.ec` (or `.ecaster`): the caster on the command line (`hydra_cast`).
//!
//! - `on`, `off`, `status`: whether a typed spell number or spell alias is
//!   cast;
//! - `alias <spell> <name>`, `alias clear <name>`: a name typed in place of
//!   a spell number;
//! - `verb <spell or alias> <cast|channel|evoke|clear>`: always cast that
//!   way;
//! - `stance <spell or alias> <stance|clear>`: cast from that stance, back
//!   to guarded after;
//! - `hide <spell>`: on the hide list, or off it again;
//! - `set <option> on|off`: channel, conserve, safety, stance, hide;
//! - `help`: what there is, and the settings as they are.
//!
//! Kept in the character's settings file, which its caster reads again
//! whenever it changes.

use std::path::Path;
use std::sync::Arc;

use hydra_cast::CasterSettings;
use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle, settings_store};

/// What `.ec help` says before the settings.
const HELP: &[&str] = &[
    "ec on|off|status                   cast a spell number or spell alias typed, as 901 kobold or zap 2",
    "ec alias <spell> <name>            typing <name> casts <spell>; ec alias clear <name> takes it away",
    "ec verb <spell|alias> <verb>       always cast, channel or evoke it; clear for the usual",
    "ec stance <spell|alias> <stance>   cast it from that stance, back to guarded after; clear for none",
    "ec hide <spell>                    hide after it (with ec set hide on); again to stop",
    "ec set <option> on|off             channel   channel what can be channeled",
    "                                   conserve  not without mana enough, or at a target not here",
    "                                   safety    no attack spell with no live target here",
    "                                   stance    aimed spells from offensive, back to guarded after",
    "                                   hide      hide after the spells on the hide list",
];

/// What a line of `.ec` asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Help,
    Switch(bool),
    Status,
    Alias(String, String),
    ClearAlias(String),
    Verb(String, String),
    Stance(String, String),
    Hide(String),
    Set(String, String),
}

/// `line`, without its symbol, as `.ec`: `None` when it is not one, an
/// error when it says what it cannot.
fn parse(line: &str) -> Option<Result<Asked, String>> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let (first, rest) = words.split_first()?;
    if !(first.eq_ignore_ascii_case("ec") || first.eq_ignore_ascii_case("ecaster")) {
        return None;
    }
    let verb = rest.first().map(|word| word.to_ascii_lowercase());
    let two = |say: &str| match rest {
        [_, a, b] => Ok(((*a).to_owned(), (*b).to_owned())),
        _ => Err(format!("say it as `ec {say}`.")),
    };
    Some(match (verb.as_deref(), rest.len()) {
        (None | Some("help"), _) => Ok(Asked::Help),
        (Some("on"), 1) => Ok(Asked::Switch(true)),
        (Some("off"), 1) => Ok(Asked::Switch(false)),
        (Some("status"), 1) => Ok(Asked::Status),
        (Some("alias"), _)
            if rest
                .get(1)
                .is_some_and(|word| word.eq_ignore_ascii_case("clear")) =>
        {
            match rest {
                [_, _, name] => Ok(Asked::ClearAlias((*name).to_owned())),
                _ => Err("say it as `ec alias clear <name>`.".to_owned()),
            }
        }
        (Some("alias"), _) => two("alias <spell> <name>").map(|(a, b)| Asked::Alias(a, b)),
        (Some("verb"), _) => {
            two("verb <spell> <cast|channel|evoke|clear>").map(|(a, b)| Asked::Verb(a, b))
        }
        (Some("stance"), _) => {
            two("stance <spell> <stance|clear>").map(|(a, b)| Asked::Stance(a, b))
        }
        (Some("set"), _) => two("set <option> on|off").map(|(a, b)| Asked::Set(a, b)),
        (Some("hide"), 2) => Ok(Asked::Hide(rest[1].to_owned())),
        (Some("hide"), _) => Err("say it as `ec hide <spell>`.".to_owned()),
        (Some(other), _) => Err(format!(
            "there is no `ec {other}`; `ec help` lists what there is."
        )),
    })
}

/// `.ec` on the command line of the character the roster calls
/// `roster_name` (`GAME:Name`), saying what it did on `handle`.
pub(crate) fn family(handle: SessionHandle, roster_name: String) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let asked = parse(line)?;
        let table = matches!(asked, Ok(Asked::Help));
        let said = asked.and_then(|asked| {
            let who = who(&roster_name)?;
            run(&crate::account::data_dir(), (&who.0, &who.1), asked)
        });
        let notice = match said {
            Ok(lines) if table => Notice::table(NoticeKind::Info, lines),
            Ok(lines) => Notice::prose(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, format!("Caster: {why}")),
        };
        handle.say_unlogged(notice.answering());
        Some(Claimed::Done)
    })
}

/// The instance and name of the character the roster calls `roster_name`.
fn who(roster_name: &str) -> Result<(String, String), String> {
    let (game, name) = roster_name
        .split_once(':')
        .ok_or_else(|| format!("{roster_name} is not a character's name."))?;
    let instance = hydra_net::instance(game).ok_or_else(|| format!("{game} is not a game."))?;
    Ok((instance.to_owned(), name.to_owned()))
}

/// Do what was `asked` for the character `name` on `instance`, its file in
/// the data folder `dir`. What to say, a line each.
fn run(dir: &Path, (instance, name): (&str, &str), asked: Asked) -> Result<Vec<String>, String> {
    let one = |said: String| vec![format!("Caster: {said}")];
    Ok(match asked {
        Asked::Help => {
            let settings = read(dir, (instance, name))?;
            HELP.iter()
                .map(|&line| line.to_owned())
                .chain(std::iter::once(String::new()))
                .chain(settings.listed())
                .collect()
        }
        Asked::Status => one(if read(dir, (instance, name))?.on {
            "typed spells are cast.".to_owned()
        } else {
            "typed spells are sent as typed: ec on casts them.".to_owned()
        }),
        Asked::Switch(on) => one(change(dir, (instance, name), |settings| {
            Ok(settings.switch(on))
        })?),
        Asked::Alias(spell, alias) => one(change(dir, (instance, name), |settings| {
            settings.alias(&spell, &alias)
        })?),
        Asked::ClearAlias(alias) => one(change(dir, (instance, name), |settings| {
            settings.clear_alias(&alias)
        })?),
        Asked::Verb(which, verb) => one(change(dir, (instance, name), |settings| {
            settings.set_verb(&which, &verb)
        })?),
        Asked::Stance(which, stance) => one(change(dir, (instance, name), |settings| {
            settings.set_stance(&which, &stance)
        })?),
        Asked::Hide(spell) => one(change(dir, (instance, name), |settings| {
            settings.toggle_hide(&spell)
        })?),
        Asked::Set(option, value) => one(change(dir, (instance, name), |settings| {
            settings.set_option(&option, &value)
        })?),
    })
}

/// The character's caster settings as its file says.
fn read(dir: &Path, (instance, name): (&str, &str)) -> Result<CasterSettings, String> {
    settings_store::load(dir, instance, name)
        .map_err(|why| why.to_string())?
        .section(CasterSettings::SECTION)
        .map_err(|why| format!("its caster settings do not read: {why}"))
}

/// Change the character's caster settings by `change`, and write the file,
/// with its lock held. A file that does not read is never written over.
fn change(
    dir: &Path,
    (instance, name): (&str, &str),
    change: impl FnOnce(&mut CasterSettings) -> Result<String, String>,
) -> Result<String, String> {
    let path = settings_store::settings_path(dir, instance, name)
        .ok_or_else(|| format!("{name} is not a name a file can have."))?;
    hydra_session::store::changing(&path, || {
        let mut file = settings_store::load(dir, instance, name)
            .map_err(|why| format!("Nothing was changed: {why}"))?;
        let mut settings: CasterSettings =
            file.section(CasterSettings::SECTION).map_err(|why| {
                format!("Nothing was changed: its caster settings do not read: {why}")
            })?;
        let said = change(&mut settings)?;
        file.set_section(CasterSettings::SECTION, &settings)
            .map_err(|why| format!("Not saved: {why}"))?;
        settings_store::save(dir, &file).map_err(|why| format!("Not saved: {why}"))?;
        Ok(said)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_parse() {
        assert_eq!(parse("look"), None);
        assert_eq!(parse("ec"), Some(Ok(Asked::Help)));
        assert_eq!(parse("ECASTER on"), Some(Ok(Asked::Switch(true))));
        assert_eq!(parse("ec status"), Some(Ok(Asked::Status)));
        assert_eq!(
            parse("ec alias 901 zap"),
            Some(Ok(Asked::Alias("901".to_owned(), "zap".to_owned())))
        );
        assert_eq!(
            parse("ec alias clear zap"),
            Some(Ok(Asked::ClearAlias("zap".to_owned())))
        );
        assert_eq!(
            parse("ec verb zap evoke"),
            Some(Ok(Asked::Verb("zap".to_owned(), "evoke".to_owned())))
        );
        assert_eq!(
            parse("ec set hide on"),
            Some(Ok(Asked::Set("hide".to_owned(), "on".to_owned())))
        );
        assert_eq!(
            parse("ec hide 901"),
            Some(Ok(Asked::Hide("901".to_owned())))
        );
        assert!(matches!(parse("ec alias 901"), Some(Err(_))));
        assert!(matches!(parse("ec hide"), Some(Err(_))));
        assert!(matches!(parse("ec frob"), Some(Err(_))));
    }

    /// Switched, set and listed, and kept in the character's file.
    #[test]
    fn the_settings_are_kept_in_the_characters_file() {
        let dir = std::env::temp_dir().join(format!("hydra-ec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let me = ("Prime", "Ashryn");
        assert_eq!(
            run(&dir, me, Asked::Status).unwrap(),
            ["Caster: typed spells are sent as typed: ec on casts them."]
        );
        run(&dir, me, Asked::Switch(true)).unwrap();
        run(&dir, me, Asked::Alias("901".to_owned(), "zap".to_owned())).unwrap();
        run(&dir, me, Asked::Verb("zap".to_owned(), "evoke".to_owned())).unwrap();
        assert!(run(&dir, me, Asked::Verb("zap".to_owned(), "incant".to_owned())).is_err());
        let kept = read(&dir, me).unwrap();
        assert!(kept.on);
        assert_eq!(kept.aliases.get("zap"), Some(&901));
        let help = run(&dir, me, Asked::Help).unwrap();
        assert!(
            help.iter().any(|line| line == "Aliases: zap 901"),
            "{help:?}"
        );
        assert!(
            help.iter().any(|line| line == "Verbs: zap evoke"),
            "{help:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
