//! `.trigger` (or `.highlight`): the triggers on the command line, through
//! the same writer as the editor (`hydra_ui::highlight::change`).
//!
//! - `list [words]`: the categories, or the triggers whose name, category
//!   or words hold `words`;
//! - `on <name>` and `off <name>`: a trigger, or a whole category;
//! - `remove <name>`;
//! - `import <file>`: a Wrayth settings file's `<strings>`, `<names>` and
//!   `<ignores>`; or Vellum's highlights, a `highlights.toml` of its or its
//!   whole folder, the global file and every character's. A file is told by
//!   what it holds: Wrayth's is XML, Vellum's TOML.
//!
//! The triggers live in `highlights.toml` in the data folder, where every
//! character's window reads them again within a second of a change.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_session::claimant::Claimed;
use hydra_session::{Notice, NoticeKind, SessionHandle};
use hydra_ui::highlight::{
    HighlightFile, VellumFile, WizardProfile, change, import_vellum, import_wizard, import_wrayth,
};

/// What `.trigger help` says.
const HELP: &[&str] = &[
    "trigger list [words]      the categories; or the triggers whose name, category or words \
     hold the words",
    "trigger on|off <name>     a trigger, or a whole category",
    "trigger remove <name>     take a trigger away",
    "trigger import <file>     a Wrayth settings file's highlights, names and ignores; or Vellum's \
     highlights: a highlights.toml, or its whole .vellum-fe folder, every character's; importing \
     it again replaces what it brought",
    "The editor is Settings' Triggers page, also on the Menu, the hub's and each play window's. \
     `highlight` is another name for `trigger`.",
    "Triggers are kept in highlights.toml in Hydra's data folder; sounds are played from its \
     sounds folder.",
];

/// What a line of `.trigger` asks.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Help,
    List(String),
    Switch(String, bool),
    Remove(String),
    Import(PathBuf),
}

/// `line`, without its symbol, as `.trigger`: `None` when it is not one,
/// an error when it says what it cannot.
fn parse(line: &str) -> Option<Result<Asked, String>> {
    let line = line.trim();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !(word.eq_ignore_ascii_case("trigger") || word.eq_ignore_ascii_case("highlight")) {
        return None;
    }
    let rest = rest.trim();
    let (verb, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let rest = rest.trim().trim_matches('"');
    Some(match verb.to_ascii_lowercase().as_str() {
        "" | "help" => Ok(Asked::Help),
        "list" => Ok(Asked::List(rest.to_owned())),
        "on" | "off" | "remove" if rest.is_empty() => {
            Err(format!("say which, as `trigger {verb} <name>`."))
        }
        "on" => Ok(Asked::Switch(rest.to_owned(), true)),
        "off" => Ok(Asked::Switch(rest.to_owned(), false)),
        "remove" => Ok(Asked::Remove(rest.to_owned())),
        "import" if rest.is_empty() => {
            Err("say which file, as `trigger import <file>`.".to_owned())
        }
        "import" => Ok(Asked::Import(PathBuf::from(rest))),
        other => Err(format!(
            "there is no `trigger {other}`; `trigger help` lists what there is."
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
            Ok(lines) if table => crate::commands::table_or_help(lines, HELP),
            Ok(lines) => Notice::prose(NoticeKind::Info, lines),
            Err(why) => Notice::line(NoticeKind::Error, format!("Triggers: {why}")),
        };
        handle.say(notice.answering());
        Some(Claimed::Done)
    })
}

/// Do what was `asked`, the highlights file in the data folder `dir`. What
/// to say, a line each.
fn run(dir: &Path, asked: Asked) -> Result<Vec<String>, String> {
    let one = |said: String| vec![format!("Triggers: {said}")];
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
        return vec![
            "Triggers: none yet. `trigger import <file>` brings Wrayth's or Vellum's.".to_owned(),
        ];
    }
    let words = words.trim().to_lowercase();
    if words.is_empty() {
        let mut said = vec![format!(
            "Triggers: {}, in these categories:",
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
        said.push("`trigger list <words>` lists the triggers holding them.".to_owned());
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
    let mut said = vec![format!("Triggers holding \"{words}\": {}", found.len())];
    let more = found.len().saturating_sub(LISTED);
    said.extend(found.into_iter().take(LISTED));
    if more > 0 {
        said.push(format!("  and {more} more"));
    }
    said
}

/// Import `file` into the highlights file in the data folder `dir`: a
/// Wrayth settings file, one of Vellum's highlights files, or Vellum's
/// folder. What was done.
fn import(dir: &Path, file: &Path) -> Result<String, String> {
    let file = &home_expanded(file);
    if file.is_dir() {
        let profiles = hydra_board::wizard_import::profiles(file);
        if profiles
            .values()
            .any(|p| p.strings.is_some() || p.names.is_some())
        {
            return wizard(dir, &profiles);
        }
        return vellum_folder(dir, file);
    }
    let text = std::fs::read_to_string(file)
        .map_err(|why| format!("{} cannot be read: {why}.", file.display()))?;
    if text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
    {
        wrayth(dir, file, &text)
    } else {
        vellum_file(dir, file, text)
    }
}

/// `path` with a leading `~` as the home folder, as a shell would have it.
fn home_expanded(path: &Path) -> PathBuf {
    let Ok(rest) = path.strip_prefix("~") else {
        return path.to_owned();
    };
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| path.to_owned(), |home| PathBuf::from(home).join(rest))
}

/// The name a file goes by in what is said: its own, without the folders.
fn file_shown(file: &Path) -> String {
    file.file_name().map_or_else(
        || file.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Vellum's folder of highlights: `global/highlights.toml`, every
/// character's, and `profiles/<character>/highlights.toml`, that
/// character's alone; `profiles/default` is every character's too.
fn vellum_files(folder: &Path) -> Result<Vec<VellumFile>, String> {
    let read = |path: &Path| {
        std::fs::read_to_string(path)
            .map_err(|why| format!("{} cannot be read: {why}.", path.display()))
    };
    let mut files = Vec::new();
    let global = folder.join("global").join("highlights.toml");
    if global.is_file() {
        files.push(VellumFile {
            text: read(&global)?,
            character: None,
            shown: "global".to_owned(),
        });
    }
    let mut profiles: Vec<(String, PathBuf)> = std::fs::read_dir(folder.join("profiles"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    (name, entry.path().join("highlights.toml"))
                })
                .filter(|(_, path)| path.is_file())
                .collect()
        })
        .unwrap_or_default();
    profiles.sort_by_key(|(name, _)| name.to_lowercase());
    for (name, path) in profiles {
        let character = (!name.eq_ignore_ascii_case("default")).then(|| name.clone());
        files.push(VellumFile {
            text: read(&path)?,
            character,
            shown: name,
        });
    }
    Ok(files)
}

/// Import Vellum's folder `folder`: its global highlights and every
/// character's.
fn vellum_folder(dir: &Path, folder: &Path) -> Result<String, String> {
    let files = vellum_files(folder)?;
    if files.is_empty() {
        return Err(format!(
            "{} holds no Vellum highlights: Vellum keeps them in global/highlights.toml and \
             profiles/<character>/highlights.toml.",
            folder.display()
        ));
    }
    let characters = files.iter().filter(|file| file.character.is_some()).count();
    let what = format!(
        "Vellum's folder {}, {characters} character(s){}",
        file_shown(folder),
        if files.iter().any(|file| file.character.is_none()) {
            " and every character's"
        } else {
            ""
        }
    );
    vellum(
        dir,
        &files,
        &format!("Vellum: {}", file_shown(folder)),
        &what,
    )
}

/// Import one of Vellum's highlights files, `file`: a character's when it
/// sits in `profiles/<character>/`, every character's otherwise.
fn vellum_file(dir: &Path, file: &Path, text: String) -> Result<String, String> {
    let character = file
        .parent()
        .filter(|parent| {
            parent
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|profiles| profiles.eq_ignore_ascii_case("profiles"))
        })
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.eq_ignore_ascii_case("default"));
    let shown = character.clone().unwrap_or_else(|| file_shown(file));
    let what = match &character {
        Some(name) => format!("Vellum's highlights for {name}"),
        None => format!("Vellum's {}", file_shown(file)),
    };
    let origin = format!("Vellum: {shown}");
    let files = [VellumFile {
        text,
        character,
        shown,
    }];
    vellum(dir, &files, &origin, &what)
}

/// Import Vellum's `files` with `origin`, saying they were `what`.
fn vellum(dir: &Path, files: &[VellumFile], origin: &str, what: &str) -> Result<String, String> {
    let imported = change(dir, |highlights| import_vellum(highlights, files, origin))
        .map_err(|why| format!("{why}. Nothing was imported."))?;
    let mut said = format!("Triggers: from {what}, {} trigger(s)", imported.count);
    if imported.replaced > 0 {
        let _ = write!(
            said,
            ", in place of the {} it brought before",
            imported.replaced
        );
    }
    said.push('.');
    said.push_str(&sounds_said(dir, imported.sounds));
    said.push_str(&left_out(&imported.notes));
    Ok(said)
}

/// What is said of `sounds` highlights that play a sound: where their
/// files go.
fn sounds_said(dir: &Path, sounds: usize) -> String {
    if sounds == 0 {
        return String::new();
    }
    format!(
        " {sounds} play a sound: put the files in {}.",
        dir.join("sounds").display()
    )
}

/// What is said of what an import left out: the first three, and how many
/// more.
fn left_out(notes: &[String]) -> String {
    if notes.is_empty() {
        return String::new();
    }
    let more = notes.len().saturating_sub(3);
    format!(
        " Left out: {}{}.",
        notes[..notes.len().min(3)].join("; "),
        if more > 0 {
            format!("; and {more} more")
        } else {
            String::new()
        }
    )
}

/// Import each Wizard profile of `profiles` that has highlights: its
/// strings, names and palette, marked `Wizard: <profile>`.
fn wizard(
    dir: &Path,
    profiles: &std::collections::BTreeMap<String, hydra_board::wizard_import::Profile>,
) -> Result<String, String> {
    let mut said = Vec::new();
    for (name, files) in profiles {
        if files.strings.is_none() && files.names.is_none() {
            continue;
        }
        let read = |path: &Option<PathBuf>| {
            path.as_ref()
                .and_then(|path| std::fs::read_to_string(path).ok())
        };
        let profile = WizardProfile {
            strings: read(&files.strings),
            names: read(&files.names),
            colors: read(&files.colors),
        };
        let origin = format!("Wizard: {name}");
        let imported = change(dir, |highlights| {
            import_wizard(highlights, &profile, &origin).map_err(|why| format!("{name}: {why}."))
        })
        .map_err(|why| format!("{why} Nothing was imported."))?;
        let [strings, names, _] = imported.counts;
        let mut line = format!(
            "Triggers: from the Wizard profile {name}, {strings} highlight(s) and {names} name(s)"
        );
        if imported.replaced > 0 {
            let _ = write!(
                line,
                ", in place of the {} it brought before",
                imported.replaced
            );
        }
        line.push('.');
        if files.colors.is_none() {
            line.push_str(" No .Colors file: the Wizard's own sixteen colours served.");
        }
        line.push_str(&left_out(&imported.notes));
        said.push(line);
    }
    Ok(said.join(" "))
}

/// Import the Wrayth settings file `file`, its text `xml`.
fn wrayth(dir: &Path, file: &Path, xml: &str) -> Result<String, String> {
    let shown = file_shown(file);
    let origin = format!("Wrayth: {shown}");
    let (imported, ignores_on) = change(dir, |highlights| {
        let imported = import_wrayth(highlights, xml, &origin)
            .map_err(|why| format!("{}: {why}.", file.display()))?;
        Ok((imported, highlights.category_on("Wrayth ignores")))
    })
    .map_err(|why| format!("{why} Nothing was imported."))?;
    let [strings, names, ignores] = imported.counts;
    let mut said = format!(
        "Triggers: from {shown}, {strings} highlight(s), {names} name(s) and {ignores} ignore(s)"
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
    said.push_str(&sounds_said(dir, imported.sounds));
    said.push_str(&left_out(&imported.notes));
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

    /// Vellum's folder is imported at once: its global highlights every
    /// character's, each character's own to that character, and copies
    /// alike made one. A Vellum file alone is told from Wrayth's by what it
    /// holds, and is its character's by the folder it sits in.
    #[test]
    fn vellums_folder_and_a_file_of_it_are_imported() {
        let root =
            std::env::temp_dir().join(format!("hydra-highlight-vellum-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (dir, vellum) = (root.join("data"), root.join(".vellum-fe"));
        std::fs::create_dir_all(&dir).unwrap();
        let friends = "[friends]\npattern = \"Mandrill\"\nfg = \"#ff00ff\"\nbold = true\n";
        for (folder, text) in [
            (
                "global",
                "[ambient]\npattern = \"A cool breeze\"\nsquelch = true\n",
            ),
            ("profiles/Abem", friends),
            ("profiles/Cogruel", friends),
        ] {
            let folder = vellum.join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("highlights.toml"), text).unwrap();
        }

        let said = import(&dir, &vellum).unwrap();
        assert!(
            said.contains(
                "from Vellum's folder .vellum-fe, 2 character(s) and every character's, \
                 2 trigger(s)"
            ),
            "{said}"
        );
        assert!(said.contains("Left out: bold, on 1 highlight(s)"), "{said}");
        let file = HighlightFile::load(&dir).unwrap();
        assert!(file.rules["ambient"].characters.is_empty(), "everyone's");
        assert_eq!(file.rules["friends"].characters, ["Abem", "Cogruel"]);
        let said = import(&dir, &vellum).unwrap();
        assert!(said.contains("in place of the 2"), "{said}");

        let abem = vellum.join("profiles").join("Abem").join("highlights.toml");
        let said = import(&dir, &abem).unwrap();
        assert!(
            said.contains("from Vellum's highlights for Abem, 1 trigger(s)"),
            "{said}"
        );
        let file = HighlightFile::load(&dir).unwrap();
        assert_eq!(file.rules["friends (2)"].characters, ["Abem"]);

        let empty = root.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let refused = import(&dir, &empty).unwrap_err();
        assert!(refused.contains("holds no Vellum highlights"), "{refused}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
