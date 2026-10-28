//! The Wizard front end's highlight strings and names, read into Hydra's
//! highlights.
//!
//! The Wizard keeps a profile's highlights in two files of one line each,
//! a colour index and the words in quotes, and the sixteen colours the
//! index points into in a third:
//!
//! ```text
//! Widmer.His     014 "uncut diamond"        the user-defined strings
//!                010 "$Voln Favor:"
//! Widmer.Nam     013 "Trog"                 the user-defined names
//! Widmer.Colors  Colors=FFFFFF00000000...   sixteen colours, four bytes each, red first
//! ```
//!
//! | Wizard | Hydra |
//! |---|---|
//! | a `.His` line | a highlight of the words, category "Wizard strings" |
//! | a `.Nam` line | the same, category "Wizard names" |
//! | the index | that entry of the `.Colors` palette, or of the Wizard's own sixteen without the file |
//! | a leading `$` | paints the whole line: the dialog's "Highlight Entire Line", as the file keeps it |
//!
//! The dialog's "Not on Word Boundary" and "Case Sensitive" boxes leave no
//! mark in these files, so every highlight is whole words, capitals aside,
//! which is the Wizard's default. Each is named by its words, `(2)` after a
//! name already taken, and carries its `origin`, `Wizard: <profile>`, so
//! importing the profile again replaces what it brought.

use std::collections::BTreeMap;

use super::file::{HighlightFile, Rule};
use super::wrayth::{Imported, unique};

/// The category of a `.His` line.
pub const STRINGS: &str = "Wizard strings";
/// The category of a `.Nam` line.
pub const NAMES: &str = "Wizard names";

/// The Wizard's sixteen colours as it ships them, red first, for a
/// profile without a `.Colors` file.
const DEFAULT_PALETTE: [&str; 16] = [
    "#FFFFFF", "#000000", "#000080", "#008000", "#008080", "#800000", "#800080", "#808000",
    "#C0C0C0", "#0000FF", "#00FF00", "#00FFFF", "#FF0000", "#FF00FF", "#FFFF00", "#FFFFFF",
];

/// The files of one Wizard profile that hold highlights, each as its text.
#[derive(Debug, Default, Clone)]
pub struct Profile {
    /// `<profile>.His`.
    pub strings: Option<String>,
    /// `<profile>.Nam`.
    pub names: Option<String>,
    /// `<profile>.Colors`.
    pub colors: Option<String>,
}

/// Read a Wizard profile's highlights into `file`, each marked with
/// `origin`; what an earlier import from `origin` brought is replaced.
///
/// # Errors
///
/// The profile has neither strings nor names; `file` is unchanged.
pub fn import_wizard(
    file: &mut HighlightFile,
    profile: &Profile,
    origin: &str,
) -> Result<Imported, String> {
    if profile.strings.is_none() && profile.names.is_none() {
        return Err("it has no .His or .Nam file: not a Wizard profile".to_owned());
    }
    let palette: BTreeMap<usize, String> = profile.colors.as_deref().map_or_else(
        || {
            DEFAULT_PALETTE
                .iter()
                .enumerate()
                .map(|(at, c)| (at, (*c).to_owned()))
                .collect()
        },
        palette,
    );
    let mut imported = Imported::default();
    let before = file.rules.len();
    file.rules
        .retain(|_, rule| rule.origin.as_deref() != Some(origin));
    imported.replaced = before - file.rules.len();
    for (index, (category, text)) in [
        (STRINGS, profile.strings.as_deref()),
        (NAMES, profile.names.as_deref()),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(text) = text else {
            continue;
        };
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let Some((colour, words, whole_line)) = entry(line) else {
                imported
                    .notes
                    .push(format!("{category}: `{line}` could not be read"));
                continue;
            };
            let rule = Rule {
                category: category.to_owned(),
                text: Some(words.to_owned()),
                whole_word: true,
                line: whole_line,
                color: palette.get(&colour).cloned(),
                origin: Some(origin.to_owned()),
                ..Rule::default()
            };
            if rule.color.is_none() {
                imported.notes.push(format!(
                    "{category}: `{words}` names colour {colour}, which the palette has not"
                ));
            }
            imported.counts[index] += 1;
            let name = unique(words, &file.rules);
            file.rules.insert(name, rule);
        }
    }
    Ok(imported)
}

/// One line of a `.His` or `.Nam`: its colour index, its words, and
/// whether they paint the whole line (`$`).
fn entry(line: &str) -> Option<(usize, &str, bool)> {
    let (index, quoted) = line.split_once(char::is_whitespace)?;
    let index = index.parse::<usize>().ok()?;
    let words = quoted.trim().strip_prefix('"')?.strip_suffix('"')?;
    let (words, whole_line) = words
        .strip_prefix('$')
        .map_or((words, false), |rest| (rest, true));
    let words = words.trim();
    (!words.is_empty()).then_some((index, words, whole_line))
}

/// The palette of a `.Colors` file: its `Colors=` hex, four bytes an
/// entry, red, green, blue and a spare, as `#RRGGBB` each.
fn palette(text: &str) -> BTreeMap<usize, String> {
    let hex = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("Colors="))
        .unwrap_or_default()
        .trim();
    hex.as_bytes()
        .chunks(8)
        .enumerate()
        .filter_map(|(at, chunk)| {
            let chunk = std::str::from_utf8(chunk).ok()?;
            let rgb = chunk.get(..6)?;
            u32::from_str_radix(rgb, 16).ok()?;
            Some((at, format!("#{}", rgb.to_ascii_uppercase())))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLORS: &str = "[Palette]\nColors_sz=40000000\nColors=FFFFFF0000000000000080000080000000808000800000008000800080800000C0C0C0000000FF0000FF000000FFFF00FF000000FF00FF00FFFF0000FFFFFF00\n";

    #[test]
    fn strings_and_names_come_in_their_colours() {
        let mut file = HighlightFile::default();
        let profile = Profile {
            strings: Some("014 \"uncut diamond\"\n010 \"$Voln Favor:\"\n".to_owned()),
            names: Some("013 \"Trog\"\n".to_owned()),
            colors: Some(COLORS.to_owned()),
        };
        let imported =
            import_wizard(&mut file, &profile, "Wizard: Widmer").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(imported.counts, [2, 1, 0]);
        assert!(imported.notes.is_empty(), "{:?}", imported.notes);
        let diamond = &file.rules["uncut diamond"];
        assert_eq!(diamond.color.as_deref(), Some("#FFFF00"));
        assert!(!diamond.line);
        assert!(diamond.whole_word);
        assert_eq!(diamond.category, STRINGS);
        let favor = &file.rules["Voln Favor:"];
        assert!(favor.line, "a leading $ paints the line");
        assert_eq!(favor.color.as_deref(), Some("#00FF00"));
        let trog = &file.rules["Trog"];
        assert_eq!(trog.category, NAMES);
        assert_eq!(trog.color.as_deref(), Some("#FF00FF"));
        assert_eq!(trog.origin.as_deref(), Some("Wizard: Widmer"));
    }

    #[test]
    fn importing_again_replaces_and_the_default_palette_serves() {
        let mut file = HighlightFile::default();
        let profile = Profile {
            strings: Some("012 \"wand\"\n".to_owned()),
            ..Profile::default()
        };
        import_wizard(&mut file, &profile, "Wizard: Widmer").unwrap_or_else(|e| panic!("{e}"));
        let again =
            import_wizard(&mut file, &profile, "Wizard: Widmer").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(again.replaced, 1);
        assert_eq!(file.rules.len(), 1);
        assert_eq!(file.rules["wand"].color.as_deref(), Some("#FF0000"));
        assert!(import_wizard(&mut file, &Profile::default(), "x").is_err());
    }

    #[test]
    fn a_line_that_is_not_an_entry_is_said() {
        let mut file = HighlightFile::default();
        let profile = Profile {
            strings: Some("garbage\n099 \"far\"\n".to_owned()),
            ..Profile::default()
        };
        let imported =
            import_wizard(&mut file, &profile, "Wizard: X").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(imported.counts[0], 1);
        assert_eq!(imported.notes.len(), 2, "{:?}", imported.notes);
    }
}
