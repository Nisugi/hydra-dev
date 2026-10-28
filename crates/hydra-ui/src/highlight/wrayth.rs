//! Wrayth's highlights, names and ignores, read into Hydra's highlights.
//!
//! | Wrayth | Hydra |
//! |---|---|
//! | `<strings>` `<h text color bgcolor>` | a highlight of the words, category "Wrayth strings" |
//! | `<names>` | the same, category "Wrayth names" |
//! | `<ignores>` | hides the line, category "Wrayth ignores"; `disable='y'` switches the category off |
//! | `line="y"` | paints the whole line |
//! | `case="y"` | capitals count |
//! | `word="y"` | whole words only. Real exports set it on a few highlights only, so Wrayth matches inside words unless told |
//! | `sound` | its file name, played from the sounds folder: never the path, which names a file on the machine that wrote it ([`super::sound`]) |
//! | `@N` | entry N of the file's `<palette>` |
//! | `skin`, empty | no colour of its own |
//!
//! Each is named by its words, `(2)` after a name already taken, and
//! carries its `origin`, `Wrayth: <file>`, so importing that file again
//! replaces what it brought rather than doubling it.

use std::collections::BTreeMap;

use super::file::{HighlightFile, Rule};
use super::sound;
use crate::theme::{hex, parse_hex};
use crate::wrayth_xml::{Attributes, section, uncommented};

/// The category Wrayth's `<strings>` come in.
const STRINGS: &str = "Wrayth strings";
/// The category Wrayth's `<names>` come in.
const NAMES: &str = "Wrayth names";
/// The category Wrayth's `<ignores>` come in, which its `disable` switches.
const IGNORES: &str = "Wrayth ignores";

/// What an import brought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    /// How many came from `<strings>`, `<names>` and `<ignores>`.
    pub counts: [usize; 3],
    /// How many play a sound.
    pub sounds: usize,
    /// How many an earlier import of the same file had brought, replaced.
    pub replaced: usize,
    /// What could not be brought, a sentence each.
    pub notes: Vec<String>,
}

/// Read Wrayth's settings file `xml` into `file`, each highlight marked
/// with `origin`; what an earlier import from `origin` brought is replaced.
///
/// # Errors
///
/// It has no `<strings>`, `<names>` or `<ignores>`; `file` is unchanged.
pub fn import_wrayth(
    file: &mut HighlightFile,
    xml: &str,
    origin: &str,
) -> Result<Imported, String> {
    let xml = &uncommented(xml);
    let sections: Vec<_> = [(STRINGS, "strings"), (NAMES, "names"), (IGNORES, "ignores")]
        .into_iter()
        .map(|(category, name)| (category, section(xml, name)))
        .collect();
    if sections.iter().all(|(_, found)| found.is_none()) {
        return Err(
            "it has no <strings>, <names> or <ignores>: not a Wrayth settings file".to_owned(),
        );
    }
    let palette: BTreeMap<String, String> = section(xml, "palette")
        .map(|(_, entries, _)| entries)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|mut entry| Some((entry.remove("id")?, entry.remove("color")?)))
        .collect();
    let mut imported = Imported::default();
    let before = file.rules.len();
    file.rules
        .retain(|_, rule| rule.origin.as_deref() != Some(origin));
    imported.replaced = before - file.rules.len();
    for (index, (category, found)) in sections.into_iter().enumerate() {
        let Some((own, entries, unread)) = found else {
            continue;
        };
        if unread > 0 {
            imported.notes.push(format!(
                "{category}: {unread} could not be read, and the rest were"
            ));
        }
        if category == IGNORES {
            let on = own.get("disable").map(String::as_str) != Some("y");
            file.categories.insert(IGNORES.to_owned(), on);
        }
        for entry in entries {
            let Some(rule) = imported.rule(&entry, category, &palette, origin) else {
                continue;
            };
            imported.counts[index] += 1;
            imported.sounds += usize::from(rule.sound.is_some());
            let words = entry.get("text").cloned().unwrap_or_default();
            let name = unique(&words, &file.rules);
            file.rules.insert(name, rule);
        }
    }
    Ok(imported)
}

impl Imported {
    /// The highlight one `<h>` becomes, or `None`, noted, when it cannot be
    /// one.
    fn rule(
        &mut self,
        entry: &Attributes,
        category: &str,
        palette: &BTreeMap<String, String>,
        origin: &str,
    ) -> Option<Rule> {
        let Some(words) = entry.get("text").filter(|words| !words.trim().is_empty()) else {
            self.notes
                .push(format!("an entry in {category} has no words"));
            return None;
        };
        let yes = |key: &str| entry.get(key).map(String::as_str) == Some("y");
        let mut rule = Rule {
            category: category.to_owned(),
            text: Some(words.clone()),
            case_sensitive: yes("case"),
            whole_word: yes("word"),
            origin: Some(origin.to_owned()),
            ..Rule::default()
        };
        // Wrayth's `|` is a letter like any other; Hydra's Words take it as
        // between words, so such words come as the pattern finding them.
        if words.contains('|') {
            rule.regex = Some(if rule.whole_word {
                super::matcher::whole(words)
            } else {
                regex::escape(words)
            });
            rule.text = None;
            rule.whole_word = false;
        }
        if category == IGNORES {
            rule.squelch = true;
            return Some(rule);
        }
        rule.line = yes("line");
        rule.color = self.colour(words, entry.get("color"), palette);
        rule.background = self.colour(words, entry.get("bgcolor"), palette);
        if let Some(written) = entry.get("sound").filter(|sound| !sound.trim().is_empty()) {
            match sound::imported(written) {
                Ok(name) => rule.sound = Some(name),
                Err(why) => self
                    .notes
                    .push(format!("`{words}`: its sound `{written}` {why}")),
            }
        }
        if rule.color.is_none() && rule.background.is_none() && rule.sound.is_none() {
            self.notes
                .push(format!("`{words}` has no colour or sound of its own"));
            return None;
        }
        Some(rule)
    }

    /// A Wrayth colour as `#rrggbb`: its own, or its palette entry's; `None`
    /// for `skin`, for none, and, noted, for one that does not read.
    fn colour(
        &mut self,
        words: &str,
        written: Option<&String>,
        palette: &BTreeMap<String, String>,
    ) -> Option<String> {
        let written = written?.trim();
        if written.is_empty() || written.eq_ignore_ascii_case("skin") {
            return None;
        }
        let colour = match written.strip_prefix('@') {
            Some(entry) => {
                let Some(colour) = palette.get(entry) else {
                    self.notes.push(format!(
                        "`{words}`: its colour {written} is not in the file's palette"
                    ));
                    return None;
                };
                colour.as_str()
            }
            None => written,
        };
        let read = parse_hex(colour).map(hex);
        if read.is_none() {
            self.notes
                .push(format!("`{words}`: its colour `{colour}` is not #rrggbb"));
        }
        read
    }
}

/// `words` as a name no highlight in `taken` has: the words, then `(2)`,
/// `(3)`.
pub(super) fn unique(words: &str, taken: &BTreeMap<String, Rule>) -> String {
    let mut name = words.to_owned();
    let mut count = 1;
    while taken.contains_key(&name) {
        count += 1;
        name = format!("{words} ({count})");
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<settings><palette><i id='6' color='#FF3300'/></palette>\
        <strings><h bgcolor=\"\" color=\"#ff8000\" line=\"y\" text=\"[LNet]-\"/>\
        <h color=\"@6\" text=\"GSIV\" word=\"y\" sound=\"C:\\Sounds\\ding.wav\"/>\
        <h color=\"skin\" text=\"nothing\"/><h color=\"#12\" bgcolor=\"#000000\" text=\"odd\"/></strings>\
        <names><h bgcolor=\"#311c1c\" case=\"y\" color=\"#ecc013\" text=\"Bastique\"/></names>\
        <ignores disable='y'><h text=\"is moving too erratically for that.\"/></ignores></settings>";

    #[test]
    fn strings_names_and_ignores_come_in_and_again_replace_themselves() {
        let mut file = HighlightFile::default();
        file.rules.insert(
            "Bastique".to_owned(),
            Rule {
                text: Some("Bastique".to_owned()),
                ..Rule::default()
            },
        );
        let imported = import_wrayth(&mut file, XML, "Wrayth: 70682.xml").unwrap();
        assert_eq!(imported.counts, [3, 1, 1]);
        assert_eq!(imported.sounds, 1);
        assert_eq!(imported.notes.len(), 2, "{:?}", imported.notes);
        let lnet = &file.rules["[LNet]-"];
        assert!(lnet.line && !lnet.whole_word);
        assert_eq!(lnet.color.as_deref(), Some("#ff8000"));
        assert_eq!(lnet.background, None, "empty is the skin's");
        let gsiv = &file.rules["GSIV"];
        assert!(gsiv.whole_word);
        assert_eq!(gsiv.color.as_deref(), Some("#ff3300"));
        assert_eq!(
            gsiv.sound.as_deref(),
            Some("ding.wav"),
            "the file name alone"
        );
        assert_eq!(file.rules["odd"].background.as_deref(), Some("#000000"));
        let name = &file.rules["Bastique (2)"];
        assert!(name.case_sensitive);
        assert_eq!(name.category, NAMES);
        assert!(file.rules["is moving too erratically for that."].squelch);
        assert!(!file.category_on(IGNORES), "disable='y'");

        let again = import_wrayth(&mut file, XML, "Wrayth: 70682.xml").unwrap();
        assert_eq!(again.replaced, 5);
        assert_eq!(file.rules.len(), 6, "the player's own and the five");
        assert!(import_wrayth(&mut file, "<settings/>", "x").is_err());
    }

    /// Wrayth's `|` is a letter: words with one come as the pattern
    /// finding them as written, not as words with `|` between.
    #[test]
    fn a_bar_in_wrayths_words_is_found_as_written() {
        let xml = "<settings><strings>\
            <h color=\"#ff0000\" text=\"a|b\" word=\"y\"/>\
            <h color=\"#ff0000\" text=\"|-\"/></strings></settings>";
        let mut file = HighlightFile::default();
        import_wrayth(&mut file, xml, "Wrayth: x.xml").unwrap();
        let word = &file.rules["a|b"];
        assert_eq!(
            (word.text.as_deref(), word.regex.as_deref()),
            (None, Some(r"\ba\|b\b"))
        );
        assert_eq!(file.rules["|-"].regex.as_deref(), Some(r"\|\-"));
        let matcher = crate::highlight::Matcher::new(&file, "GS3:Ashryn").0;
        let response = matcher.respond(&[crate::StyledRun::plain("a|b, a and b |-")]);
        let painted: Vec<_> = response
            .runs
            .iter()
            .filter(|run| run.color.is_some())
            .map(|run| run.text.as_str())
            .collect();
        assert_eq!(painted, ["a|b", "|-"]);
    }
}
