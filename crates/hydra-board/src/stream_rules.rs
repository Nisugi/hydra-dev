//! The stream rules every character's session sorts its lines by
//! (`hydra_session::stream_rules`), held by the board for every session it
//! starts, and read from their file in the data folder again when it
//! changes, once a second at most, off the window's thread
//! ([`crate::disk`]). An editor's change ([`change`]) is made to them at
//! once, and to the file with the next batch of saves.
//!
//! A highlight that sends its line to another stream, from a file written
//! before the stream rules or an import, is made a stream rule as the
//! highlights come ([`Folding`]): the rules alone move lines.

use std::path::{Path, PathBuf};

use hydra_session::stream_rules::{self, Rule, Rules, StreamRules};

use crate::highlights::Highlights;

/// The rules file, watched.
#[derive(Debug, Default)]
pub struct Watched {
    /// The read last set, by its generation; `None`, none yet, or one is
    /// wanted at once.
    seen: Option<u64>,
}

impl Watched {
    /// Read the rules file in `dir` into `rules` when it has come, gone or
    /// changed, once a second at most; `repaint` drawn again when a read is
    /// made. What to tell the player: why it did not read, or which rules
    /// cannot be used.
    pub fn read_again(
        &mut self,
        dir: &Path,
        rules: &StreamRules,
        repaint: Option<&crate::disk::Repaint>,
    ) -> Option<String> {
        let path: PathBuf = dir.join(stream_rules::FILE);
        let key = format!("stream rules:{}", path.display());
        let disk = crate::disk::Disk::hydras();
        if self.seen.is_none() {
            disk.look_again(&key);
        }
        let owned = dir.to_owned();
        let (generation, read) =
            disk.kept(&key, &path, repaint, move |_| Some(Rules::load(&owned)))?;
        if self.seen == Some(generation) || crate::store::pending(&path) {
            return None;
        }
        self.seen = Some(generation);
        match read {
            Ok(file) => said(&rules.set(&file)),
            Err(why) => Some(format!("The stream rules were not read: {why}")),
        }
    }
}

/// The player's word on `runs`, a line of `character`'s (`GAME:Name`):
/// part of a fight (`fight`), or not. Its sentence is kept in the chunk
/// kinds' marks in `dir`, the data folder, with the line, the day's player
/// log and the moment, and every table open takes it at once
/// (`hydra_session::chunk_kinds::mark`). What to tell the player.
///
/// # Errors
///
/// The marks file cannot be read or written.
pub fn mark_fight(
    dir: &Path,
    character: &str,
    runs: &[hydra_ui::StyledRun],
    fight: bool,
) -> Result<String, String> {
    use hydra_session::chunk_kinds::{self, Kind, Mark};
    use hydra_session::player_log::writer;
    let mut text = String::new();
    let mut objects = Vec::new();
    for run in runs {
        let start = text.len();
        text.push_str(&run.text);
        if let Some(hydra_ui::RunLink::Object { noun, .. }) = &run.link {
            objects.push(hydra_lookout::Object {
                at: start..text.len(),
                noun: noun.clone(),
            });
        }
    }
    let kind = if fight { Kind::Fight } else { Kind::Other };
    let log = writer::day_path(&writer::root(), character, &hydra_net::date_dir());
    chunk_kinds::mark(
        dir,
        Mark {
            sentence: chunk_kinds::sentence(&text, &objects),
            kind,
            text: text.trim().to_owned(),
            character: character.to_owned(),
            log: log.display().to_string(),
            at: hydra_net::line_time(),
        },
    )?;
    Ok(if fight {
        "Lines like this are part of a fight from now on.".to_owned()
    } else {
        "Lines like this are not part of a fight from now on.".to_owned()
    })
}

/// The stream rules in `dir`, the data folder, set into `rules`: what to
/// tell the player, as [`Watched::read_again`] says it.
#[must_use]
pub fn load(dir: &Path, rules: &StreamRules) -> Option<String> {
    match Rules::load(dir) {
        Ok(file) => said(&rules.set(&file)),
        Err(why) => Some(format!("The stream rules were not read: {why}")),
    }
}

/// `change` made to `rules`, those every session sorts by, at once, and to
/// their file in `dir`, the data folder, with the next batch of saves: the
/// file as it is then, or the rules built in while there is none. What to
/// say of it, and of the rules that cannot be used.
///
/// # Errors
///
/// Why it cannot be made: nothing is changed.
pub fn change<F>(dir: &Path, rules: &StreamRules, change: F) -> Result<String, String>
where
    F: Fn(&mut Rules) -> Result<String, String> + Send + 'static,
{
    let mut now = rules.current().rules().clone();
    let done = change(&mut now)?;
    let problems = rules.set(&now);
    let path = dir.join(stream_rules::FILE);
    let none = !path.exists();
    crate::store::edit(
        dir,
        &path,
        Box::new(move |text: &str| {
            let mut kept = if none && text.trim().is_empty() {
                Rules::default()
            } else {
                Rules::parse(text)?
            };
            change(&mut kept)?;
            kept.to_toml()
        }),
    );
    Ok(match said(&problems) {
        Some(more) => format!("{done} {more}"),
        None => done,
    })
}

/// The highlights' redirects, made stream rules as they come: each time the
/// highlights change, from their file or an editor.
#[derive(Debug, Default)]
pub struct Folding {
    /// The highlights' generation last looked at.
    seen: Option<u64>,
}

impl Folding {
    /// The redirects of `highlights` made stream rules among `rules`, their
    /// files in `dir`, the data folder, when the highlights have changed
    /// since last looked at ([`fold_redirects`]). What to tell the player.
    pub fn fold(
        &mut self,
        dir: &Path,
        highlights: &Highlights,
        rules: &StreamRules,
    ) -> Option<String> {
        let generation = highlights.generation();
        if self.seen == Some(generation) {
            return None;
        }
        self.seen = Some(generation);
        fold_redirects(dir, highlights, rules)
    }
}

/// Every highlight's redirect made a stream rule, first among `rules`, in
/// the highlights' names' order -- one the rules hold already is not made
/// twice -- and taken off the highlight, a highlight that did nothing else
/// going with it (`HighlightFile::redirects`). Both made at once and to
/// their files in `dir`, the stream rules first, so a redirect is never
/// lost. What to tell the player: which were made, or why none was.
#[must_use]
pub fn fold_redirects(dir: &Path, highlights: &Highlights, rules: &StreamRules) -> Option<String> {
    let file = highlights.file();
    if !file
        .rules
        .values()
        .any(|rule| rule.redirect.is_some() || rule.copy)
    {
        return None;
    }
    let made = file.redirects();
    let mut said = String::new();
    if !made.is_empty() {
        let adding = made.clone();
        let added = change(dir, rules, move |rules| {
            let new: Vec<Rule> = (adding.iter())
                .filter(|rule| !rules.rules.contains(rule))
                .cloned()
                .collect();
            rules.rules.splice(0..0, new);
            Ok(String::new())
        });
        match added {
            Ok(more) => said = more,
            Err(why) => {
                return Some(format!(
                    "The triggers that move lines were not made stream rules: {why}"
                ));
            }
        }
    }
    let taken = highlights.change(dir, |file| {
        file.take_redirects();
        Ok(String::new())
    });
    if let Err(why) = taken {
        return Some(format!(
            "The triggers that move lines are stream rules now, but kept their own: {why}"
        ));
    }
    let names: Vec<&str> = made.iter().map(|rule| rule.name.as_str()).collect();
    (!names.is_empty()).then(|| {
        format!(
            "{} trigger(s) that moved lines to another stream are stream rules now, for every \
             character, on the Streams page: {}.{said}",
            names.len(),
            names.join(", ")
        )
    })
}

/// The rules that cannot be used, `problems`, as the player is told: the
/// first three, and how many more.
fn said(problems: &[String]) -> Option<String> {
    (!problems.is_empty()).then(|| {
        let more = problems.len().saturating_sub(3);
        format!(
            "{} stream rule(s) not used: {}{}",
            problems.len(),
            problems[..problems.len().min(3)].join("; "),
            if more > 0 {
                format!("; and {more} more")
            } else {
                String::new()
            }
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules in the data folder are set into the rules every session
    /// sorts by; one that cannot be used is said, and a file that is not
    /// one leaves the rules as they were.
    #[test]
    fn the_rules_file_is_set_into_the_rules_shared() {
        let dir = std::env::temp_dir().join(format!("hydra-board-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        let shared = StreamRules::default();
        std::fs::write(
            dir.join(stream_rules::FILE),
            "[[rule]]\nname = \"Rocks\"\ntext = \"rock\"\nto = \"rocks\"\n\n\
             [[rule]]\nname = \"Broken\"\nregex = \"(\"\nto = \"x\"\n",
        )
        .expect("write");
        let told = load(&dir, &shared).expect("one not used");
        assert!(
            told.starts_with("1 stream rule(s) not used: Broken"),
            "{told}"
        );
        let line = stream_rules::Line {
            stream: "main",
            text: "You see a rock.",
            links: &[],
            fighting: false,
            looted: false,
            marked: false,
        };
        assert_eq!(
            shared
                .current()
                .sort(&line)
                .map(|sorted| sorted.to.to_owned()),
            Some("rocks".to_owned())
        );
        std::fs::write(dir.join(stream_rules::FILE), "not = [toml").expect("write");
        assert!(
            load(&dir, &shared).is_some_and(|told| told.contains("not read")),
            "said"
        );
        assert!(shared.current().sort(&line).is_some(), "left as they were");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A highlight that moves its line is made a stream rule, first among
    /// the rules, and taken off the highlight, which goes when it did
    /// nothing else; both files say so once saved. Looked at again, nothing
    /// more is made.
    #[test]
    fn a_highlights_redirect_is_made_a_stream_rule() {
        use hydra_ui::highlight::{HighlightFile, Rule as Highlight};
        let dir = std::env::temp_dir().join(format!("hydra-board-fold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        let mut file = HighlightFile::default();
        file.rules.insert(
            "lnet".to_owned(),
            Highlight {
                text: Some("[LNet]".to_owned()),
                redirect: Some("lnet".to_owned()),
                ..Highlight::default()
            },
        );
        file.rules.insert(
            "loot".to_owned(),
            Highlight {
                text: Some("silver".to_owned()),
                color: Some("#ecc013".to_owned()),
                redirect: Some("loot".to_owned()),
                copy: true,
                ..Highlight::default()
            },
        );
        file.save(&dir).expect("written");
        let highlights = Highlights::default();
        highlights.set(file);
        let rules = StreamRules::default();
        let mut folding = Folding::default();
        let said = folding.fold(&dir, &highlights, &rules).expect("told");
        assert!(said.starts_with("2 trigger(s)"), "{said}");
        let names: Vec<String> = (rules.current().rules().rules.iter())
            .map(|rule| rule.name.clone())
            .collect();
        assert_eq!(names, ["lnet", "loot", "Combat", "Loot"]);
        let now = highlights.file();
        assert!(!now.rules.contains_key("lnet"), "it did nothing else");
        assert_eq!(now.rules["loot"].redirect, None);
        assert_eq!(folding.fold(&dir, &highlights, &rules), None, "none left");
        crate::store::flush();
        let written = Rules::load(&dir).expect("the stream rules");
        assert_eq!(written.rules.len(), 4);
        let kept = HighlightFile::load(&dir).expect("the highlights");
        assert_eq!(kept.rules.keys().collect::<Vec<_>>(), ["loot"]);
        assert!(kept.rules["loot"].redirect.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A change is made to the rules every session sorts by at once, and
    /// to the file once the batch is saved: with no file, to the rules
    /// built in; a change that cannot be made changes nothing.
    #[test]
    fn a_change_is_made_at_once_and_to_the_file() {
        let dir = std::env::temp_dir().join(format!("hydra-board-change-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        let shared = StreamRules::default();
        let rocks = stream_rules::Rule {
            text: Some("rock".to_owned()),
            regex: None,
            ..stream_rules::Rule::like(Some("main"), "x", &[], "rocks")
        };
        let added = rocks.clone();
        let said = change(&dir, &shared, move |rules| {
            rules.rules.insert(0, added.clone());
            Ok("Added.".to_owned())
        })
        .expect("made");
        assert_eq!(said, "Added.");
        assert_eq!(
            shared.current().rules().rules,
            [
                rocks.clone(),
                stream_rules::Rule::fighting(),
                stream_rules::Rule::looting()
            ]
        );
        crate::store::flush();
        let written = Rules::load(&dir).expect("written");
        assert_eq!(
            written.rules,
            [
                rocks,
                stream_rules::Rule::fighting(),
                stream_rules::Rule::looting()
            ]
        );
        let refused = change(&dir, &shared, |_| Err("No.".to_owned()));
        assert_eq!(refused, Err("No.".to_owned()));
        assert_eq!(shared.current().rules().rules.len(), 3, "unchanged");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
