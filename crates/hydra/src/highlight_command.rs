//! `.highlight` (or `.trigger`): the highlights on the command
//! line, through the same writer as the editor (`hydra_ui::highlight::change`).
//!
//! - `list [words]`: the categories, or the highlights whose name, category
//!   or words hold `words`;
//! - `on <name>` and `off <name>`: a highlight, or a whole category;
//! - `remove <name>`;
//! - `import <file>`: a Wrayth settings file's `<strings>`, `<names>` and
//!   `<ignores>`.
//!
//! The highlights live in `highlights.toml` in the data folder, where every
//! character's window reads them again within a second of a change.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_ui::highlight::{HighlightFile, change, import_wrayth};

/// What `.highlight help` says.
const HELP: &[&str] = &[
    "highlight list [words]    the categories; or the highlights whose name, category or words \
     hold the words",
    "highlight on|off <name>   a highlight, or a whole category",
    "highlight remove <name>   take a highlight away",
    "highlight import <file>   a Wrayth settings file's highlights, names and ignores; importing \
     it again replaces what it brought",
    "The Highlights button on the hub opens the editor.",
    "Highlights are kept in highlights.toml in Hydra's data folder; sounds are played from its \
     sounds folder.",
];

/// What a line of `.highlight` asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Help,
    List(String),
    Switch(String, bool),
    Remove(String),
    Import(PathBuf),
}

/// `line`, without its symbol, as `.highlight`: `None` when it is not one,
/// an error when it says what it cannot.
fn parse(line: &str) -> Option<Result<Asked, String>> {
    let line = line.trim();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !(word.eq_ignore_ascii_case("highlight") || word.eq_ignore_ascii_case("trigger")) {
        return None;
    }
    let rest = rest.trim();
    let (verb, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let rest = rest.trim().trim_matches('"');
    Some(match verb.to_ascii_lowercase().as_str() {
        "" | "help" => Ok(Asked::Help),
        "list" => Ok(Asked::List(rest.to_owned())),
        "on" | "off" | "remove" if rest.is_empty() => {
            Err(format!("say which, as `highlight {verb} <name>`."))
        }
        "on" => Ok(Asked::Switch(rest.to_owned(), true)),
        "off" => Ok(Asked::Switch(rest.to_owned(), false)),
        "remove" => Ok(Asked::Remove(rest.to_owned())),
        "import" if rest.is_empty() => {
            Err("say which file, as `highlight import <file>`.".to_owned())
        }
        "import" => Ok(Asked::Import(PathBuf::from(rest))),
        other => Err(format!(
            "there is no `highlight {other}`; `highlight help` lists what there is."
        )),
    })
}

/// `.highlight` on a character's command line, saying what it did on
/// `handle`.
pub(crate) fn family(handle: SessionHandle) -> crate::commands::Handler {
    Arc::new(move |line: &str, _| {
        let asked = parse(line)?;
        // The usage and a listing have columns; what was done is a sentence.
        let table = matches!(asked, Ok(Asked::Help | Asked::List(_)));
        let said = asked.and_then(|asked| run(&crate::account::data_dir(), asked));
        let notice = match said {
            Ok(lines) if table => Notice::table(NoticeKind::Info, lines),
            Ok(lines) => Notice::prose(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, format!("Highlights: {why}")),
        };
        handle.say_unlogged(notice.answering());
        Some(Claimed::Done)
    })
}

/// Do what was `asked`, the highlights file in the data folder `dir`. What
/// to say, a line each.
fn run(dir: &Path, asked: Asked) -> Result<Vec<String>, String> {
    let one = |said: String| vec![format!("Highlights: {said}")];
    Ok(match asked {
        Asked::Help => HELP.iter().map(|&line| line.to_owned()).collect(),
        Asked::List(words) => list(&HighlightFile::load(dir)?, &words),
        Asked::Switch(name, on) => one(change(dir, |file| file.switch(&name, on))?),
        Asked::Remove(name) => one(format!(
            "{} is taken away.",
            change(dir, |file| file.remove(&name))?
        )),
        Asked::Import(file) => vec![import(dir, &file)?],
    })
}

/// The most highlights a list shows.
const LISTED: usize = 40;

/// The categories, each with how many and whether on; or, given `words`,
/// the highlights whose name, category or words hold them.
fn list(file: &HighlightFile, words: &str) -> Vec<String> {
    if file.rules.is_empty() {
        return vec!["Highlights: none yet. `highlight import <file>` brings Wrayth's.".to_owned()];
    }
    let words = words.trim().to_lowercase();
    if words.is_empty() {
        let mut said = vec![format!(
            "Highlights: {}, in these categories:",
            file.rules.len()
        )];
        for category in file.category_names() {
            let count = file
                .rules
                .values()
                .filter(|rule| rule.category == category)
                .count();
            let off = if file.category_on(&category) {
                ""
            } else {
                " (off)"
            };
            said.push(format!("  {category}: {count}{off}"));
        }
        said.push("`highlight list <words>` lists the highlights holding them.".to_owned());
        return said;
    }
    let found: Vec<String> = file
        .rules
        .iter()
        .filter(|(name, rule)| {
            [
                Some(name.as_str()),
                Some(rule.category.as_str()),
                rule.text.as_deref(),
                rule.regex.as_deref(),
            ]
            .into_iter()
            .flatten()
            .any(|said| said.to_lowercase().contains(&words))
        })
        .map(|(name, rule)| {
            let looks = rule.regex.as_ref().map_or_else(
                || format!("\"{}\"", rule.text.as_deref().unwrap_or_default()),
                |regex| format!("/{regex}/"),
            );
            let off = if rule.off || !file.category_on(&rule.category) {
                " (off)"
            } else {
                ""
            };
            format!("  {name} [{}]: {looks}{off}", rule.category)
        })
        .collect();
    let mut said = vec![format!("Highlights holding \"{words}\": {}", found.len())];
    let more = found.len().saturating_sub(LISTED);
    said.extend(found.into_iter().take(LISTED));
    if more > 0 {
        said.push(format!("  and {more} more"));
    }
    said
}

/// Import the Wrayth settings file `file` into the highlights file in the
/// data folder `dir`. What was done.
fn import(dir: &Path, file: &Path) -> Result<String, String> {
    let xml = std::fs::read_to_string(file)
        .map_err(|why| format!("{} cannot be read: {why}.", file.display()))?;
    let shown = file.file_name().map_or_else(
        || file.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let origin = format!("Wrayth: {shown}");
    let (imported, ignores_on) = change(dir, |highlights| {
        let imported = import_wrayth(highlights, &xml, &origin)
            .map_err(|why| format!("{}: {why}.", file.display()))?;
        Ok((imported, highlights.category_on("Wrayth ignores")))
    })
    .map_err(|why| format!("{why} Nothing was imported."))?;
    let [strings, names, ignores] = imported.counts;
    let mut said = format!(
        "Highlights: from {shown}, {strings} highlight(s), {names} name(s) and {ignores} ignore(s)"
    );
    if imported.replaced > 0 {
        let _ = write!(
            said,
            ", in place of the {} it brought before",
            imported.replaced
        );
    }
    said.push('.');
    if ignores > 0 && !ignores_on {
        said.push_str(" The ignores are off, as Wrayth had them.");
    }
    if imported.sounds > 0 {
        let _ = write!(
            said,
            " {} play a sound: put the files in {}.",
            imported.sounds,
            dir.join("sounds").display()
        );
    }
    if !imported.notes.is_empty() {
        let more = imported.notes.len().saturating_sub(3);
        let _ = write!(
            said,
            " Left out: {}{}.",
            imported.notes[..imported.notes.len().min(3)].join("; "),
            if more > 0 {
                format!("; and {more} more")
            } else {
                String::new()
            }
        );
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_parse() {
        assert_eq!(parse("look"), None);
        assert_eq!(parse("highlight"), Some(Ok(Asked::Help)));
        assert_eq!(
            parse("trigger import \"C:/Wrayth/GS4/70682.xml\""),
            Some(Ok(Asked::Import(PathBuf::from("C:/Wrayth/GS4/70682.xml"))))
        );
        assert!(matches!(parse("highlight import"), Some(Err(_))));
        assert_eq!(
            parse("highlight list"),
            Some(Ok(Asked::List(String::new())))
        );
        assert_eq!(
            parse("highlight off Wrayth names"),
            Some(Ok(Asked::Switch("Wrayth names".to_owned(), false)))
        );
        assert!(matches!(parse("highlight remove"), Some(Err(_))));
        assert!(matches!(parse("highlight fly"), Some(Err(_))));
    }

    #[test]
    fn an_import_is_written_and_a_broken_file_is_never_written_over() {
        let dir =
            std::env::temp_dir().join(format!("hydra-highlight-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let xml = dir.join("70682.xml");
        std::fs::write(
            &xml,
            "<settings><strings><h color=\"#ff8000\" line=\"y\" text=\"[LNet]-\"/></strings>\
             <ignores disable='y'><h text=\"erratically\"/></ignores></settings>",
        )
        .unwrap();
        let said = import(&dir, &xml).unwrap();
        assert!(said.contains("1 highlight(s)"), "{said}");
        assert!(said.contains("ignores are off"), "{said}");
        let file = HighlightFile::load(&dir).unwrap();
        assert_eq!(file.rules.len(), 2);
        let said = import(&dir, &xml).unwrap();
        assert!(said.contains("in place of the 2"), "{said}");
        let listed = run(&dir, Asked::List(String::new())).unwrap();
        assert!(
            listed
                .iter()
                .any(|line| line.contains("Wrayth ignores: 1 (off)")),
            "{listed:?}"
        );
        let listed = run(&dir, Asked::List("lnet".to_owned())).unwrap();
        assert_eq!(listed.len(), 2, "{listed:?}");
        run(&dir, Asked::Switch("[lnet]-".to_owned(), false)).unwrap();
        assert!(HighlightFile::load(&dir).unwrap().rules["[LNet]-"].off);
        run(&dir, Asked::Remove("[LNet]-".to_owned())).unwrap();
        assert!(run(&dir, Asked::Remove("[LNet]-".to_owned())).is_err());

        std::fs::write(
            dir.join(hydra_ui::highlight::FILE),
            "[highlight.x]\nlook = 3\n",
        )
        .unwrap();
        assert!(import(&dir, &xml).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join(hydra_ui::highlight::FILE)).unwrap(),
            "[highlight.x]\nlook = 3\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
