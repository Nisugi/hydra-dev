//! The Editors window's Aliases page: the aliases, everyone's and the picked
//! character's own, listed by trigger with a search; one opened as its steps on lines,
//! tried on words typed, saved, moved between the two sets, or taken away.
//!
//! The file is `aliases.json` (`hydra_session::alias`), the one `.alias`
//! writes, and every session reads it again when it changes, so a save
//! holds from the next line typed.

use std::path::Path;

use hydra_session::alias::{AliasFile, Whose, change};
use hydra_session::steps;

use crate::picks::Picks;

/// The words between two commands in an alias's target.
const BREAK: &str = "\\r";

/// The page's state, which outlives a frame.
#[derive(Debug, Default)]
pub(crate) struct AliasEditor {
    /// What the list is narrowed to.
    search: String,
    /// The alias open in the pane.
    draft: Option<Draft>,
    /// Words to try the open alias with.
    tried: String,
    /// What the last save or removal said.
    said: Option<String>,
    /// A trigger asked for from outside (`.alias edit <trigger>`), opened
    /// when the page next shows.
    wanted: Option<String>,
    /// The rows picked, as whether everyone's and trigger, to take away.
    picks: Picks<(bool, String)>,
}

/// One alias as it is being edited.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Draft {
    /// Its trigger.
    trigger: String,
    /// Its target, one command or wait a line.
    body: String,
    /// Everyone's, not the character's own.
    everyone: bool,
    /// What it was when opened: its set and trigger, so a save under a new
    /// trigger or in the other set takes the old one away. `None` for a new
    /// alias.
    opened: Option<(bool, String)>,
}

/// Whose aliases the page works for: the character's key in the file and
/// the character's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct For {
    /// The key (`hydra_session::alias::character`).
    pub(crate) key: String,
    /// The name, as the page says it.
    pub(crate) name: String,
}

impl AliasEditor {
    /// Open `trigger` in the pane when the page next shows.
    pub(crate) fn want(&mut self, trigger: &str) {
        self.wanted = Some(trigger.to_owned());
    }

    /// The page drawn in `ui`, the file kept in `data`, for `whose`
    /// character when one is picked.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, data: &Path, whose: Option<&For>) {
        let file = match AliasFile::load(data) {
            Ok(file) => file,
            Err(why) => {
                ui.colored_label(ui.visuals().warn_fg_color, why);
                return;
            }
        };
        if let Some(trigger) = self.wanted.take() {
            self.open(&file, whose, &trigger);
        }
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(260.0, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.list(ui, data, &file, whose),
            );
            ui.separator();
            // The pane laid top-down: inside the row it would flow sideways.
            ui.vertical(|ui| {
                egui::ScrollArea::vertical()
                    .id_salt("alias-pane")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.pane(ui, data, &file, whose));
            });
        });
    }

    /// The list: a search, New, then the character's aliases and
    /// everyone's.
    fn list(&mut self, ui: &mut egui::Ui, data: &Path, file: &AliasFile, whose: Option<&For>) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search")
                    .desired_width(170.0),
            );
            if ui.button("New").clicked() {
                self.draft = Some(Draft {
                    trigger: String::new(),
                    body: String::new(),
                    everyone: whose.is_none(),
                    opened: None,
                });
                self.picks.clear();
                self.said = None;
            }
        });
        let search = self.search.trim().to_lowercase();
        let mut sets: Vec<Set> = Vec::new();
        if let Some(whose) = whose {
            sets.push((
                false,
                format!("{}'s", whose.name),
                listed(file, Whose::Own(&whose.key), &search),
            ));
        }
        sets.push(
            ("Everyone's".to_owned())
                .pipe(|name| (true, name, listed(file, Whose::Everyone, &search))),
        );
        let order: Vec<(bool, String)> = sets
            .iter()
            .flat_map(|(everyone, _, aliases)| {
                aliases
                    .iter()
                    .map(|(trigger, _)| (*everyone, trigger.clone()))
            })
            .collect();
        self.picks.keep(&order);
        let gone = self.picks.remove_bar(ui, "aliases");
        if !gone.is_empty() {
            self.said = Some(remove_picked(data, whose, &gone));
            let open = self.draft.as_ref().and_then(|draft| draft.opened.clone());
            if open.is_some_and(|open| gone.contains(&open)) {
                self.draft = None;
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("aliases-list")
            .show(ui, |ui| {
                for (everyone, heading, aliases) in &sets {
                    ui.add_space(6.0);
                    ui.strong(heading);
                    if aliases.is_empty() {
                        ui.weak("none");
                    }
                    for (trigger, target) in aliases {
                        let open = self
                            .draft
                            .as_ref()
                            .and_then(|draft| draft.opened.as_ref())
                            .is_some_and(|(set, was)| *set == *everyone && was == trigger);
                        let key = (*everyone, trigger.clone());
                        if ui
                            .selectable_label(open || self.picks.has(&key), trigger)
                            .on_hover_text(lines_of(target))
                            .clicked()
                            && self.picks.click(ui, &key, &order)
                        {
                            self.draft = Some(Draft {
                                trigger: trigger.clone(),
                                body: lines_of(target),
                                everyone: *everyone,
                                opened: Some((*everyone, trigger.clone())),
                            });
                            self.said = None;
                        }
                    }
                }
            });
    }

    /// The pane: the open alias, or a word on picking one.
    fn pane(&mut self, ui: &mut egui::Ui, data: &Path, file: &AliasFile, whose: Option<&For>) {
        let Some(draft) = &mut self.draft else {
            crate::form::hint(
                ui,
                "An alias is a word typed in place of one or more commands. Pick one on the \
                 left, or make a new one.",
            );
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Trigger");
            ui.add(
                egui::TextEdit::singleline(&mut draft.trigger)
                    .hint_text("the word typed")
                    .desired_width(160.0),
            );
            ui.add_space(12.0);
            if let Some(whose) = whose {
                ui.radio_value(&mut draft.everyone, false, format!("{}'s", whose.name));
            }
            ui.radio_value(&mut draft.everyone, true, "Everyone's");
        });
        crate::form::hint(
            ui,
            "One command or wait a line: s2 waits two seconds, rt the roundtime, ct the cast \
             time. \\? is what was typed after the trigger, \\1 \\2... its first, second... word. \
             A line is sent as typed, through Lich when Lich takes typing.",
        );
        // The box grows with its lines; the pane as a whole scrolls.
        let rows = draft.body.lines().count().clamp(6, 40);
        ui.add(
            egui::TextEdit::multiline(&mut draft.body)
                .code_editor()
                .desired_rows(rows)
                .desired_width(f32::INFINITY),
        );
        let target = target_of(&draft.body);
        let problem = steps::steps(&target.replace(BREAK, "\r")).err();
        if let Some(why) = &problem {
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        ui.horizontal(|ui| {
            ui.label("Try with");
            ui.add(
                egui::TextEdit::singleline(&mut self.tried)
                    .hint_text("words after the trigger")
                    .desired_width(200.0),
            );
        });
        if problem.is_none() && !draft.trigger.trim().is_empty() {
            match tried(&draft.trigger, &target, &self.tried) {
                Ok(lines) => {
                    for line in lines {
                        ui.monospace(line);
                    }
                }
                Err(why) => {
                    ui.colored_label(ui.visuals().warn_fg_color, why);
                }
            }
        }
        let (mut save, mut remove) = (false, false);
        ui.horizontal(|ui| {
            save = ui
                .add_enabled(problem.is_none(), egui::Button::new("Save"))
                .clicked();
            if draft.opened.is_some() {
                remove = ui.button("Take away").clicked();
            }
        });
        // The draft copied, so the page's own state can change below.
        let snapshot = draft.clone();
        if save {
            self.said = Some(save_draft(data, file, whose, &snapshot, &target));
            if let Some(open) = &mut self.draft {
                open.opened = Some((snapshot.everyone, snapshot.trigger.trim().to_owned()));
            }
        }
        if remove {
            self.said = Some(remove_draft(data, whose, &snapshot));
            self.draft = None;
        }
        if let Some(said) = &self.said {
            ui.weak(said);
        }
    }

    /// `trigger` opened from the file, the character's before everyone's.
    fn open(&mut self, file: &AliasFile, whose: Option<&For>, trigger: &str) {
        let own = whose.and_then(|whose| {
            file.of(Whose::Own(&whose.key))
                .and_then(|aliases| found(aliases, trigger))
                .map(|(trigger, target)| (false, trigger, target))
        });
        let picked = own.or_else(|| {
            file.of(Whose::Everyone)
                .and_then(|aliases| found(aliases, trigger))
                .map(|(trigger, target)| (true, trigger, target))
        });
        self.draft = Some(match picked {
            Some((everyone, trigger, target)) => Draft {
                body: lines_of(&target),
                opened: Some((everyone, trigger.clone())),
                trigger,
                everyone,
            },
            None => Draft {
                trigger: trigger.to_owned(),
                body: String::new(),
                everyone: whose.is_none(),
                opened: None,
            },
        });
        match self.draft.as_ref().and_then(|draft| draft.opened.clone()) {
            Some(opened) => self.picks.only(&opened),
            None => self.picks.clear(),
        }
    }
}

/// One set of aliases listed: whether everyone's, its heading, and its
/// aliases as trigger and target.
type Set = (bool, String, Vec<(String, String)>);

/// A small pipe, so a one-off value reads in order.
trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}

impl<T> Pipe for T {}

/// `whose` aliases holding `search` in trigger or target, in order.
fn listed(file: &AliasFile, whose: Whose<'_>, search: &str) -> Vec<(String, String)> {
    file.of(whose)
        .map(|aliases| {
            aliases
                .iter()
                .filter(|(trigger, target)| {
                    search.is_empty()
                        || trigger.to_lowercase().contains(search)
                        || target.to_lowercase().contains(search)
                })
                .map(|(trigger, target)| (trigger.clone(), target.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// The alias `trigger` names in `aliases`, capitals aside: its spelling
/// and target.
fn found(
    aliases: &std::collections::BTreeMap<String, String>,
    trigger: &str,
) -> Option<(String, String)> {
    aliases
        .iter()
        .find(|(have, _)| have.eq_ignore_ascii_case(trigger))
        .map(|(have, target)| (have.clone(), target.clone()))
}

/// A target's steps, one a line.
fn lines_of(target: &str) -> String {
    steps::pieces(&target.replace(BREAK, "\r")).join("\n")
}

/// The body's lines as a target, blank lines left out.
fn target_of(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(BREAK)
}

/// What `trigger words` would send with the target `target`: a line each.
fn tried(trigger: &str, target: &str, words: &str) -> Result<Vec<String>, String> {
    let mut file = AliasFile::default();
    file.put(Whose::Everyone, trigger.trim(), target)?;
    let line = format!("{} {}", trigger.trim(), words.trim());
    let expanded = file
        .expand(None, line.trim())
        .ok_or_else(|| "the trigger does not fit its own line".to_owned())??;
    let mut lines: Vec<String> = expanded
        .steps
        .iter()
        .map(|step| match step {
            steps::Step::Line(line) => line.clone(),
            steps::Step::Wait(wait) => format!("(wait {:.1}s)", wait.as_secs_f32()),
            other => steps::said(std::slice::from_ref(other)),
        })
        .collect();
    if let Some(rest) = expanded.dropped {
        lines.push(format!("(`{rest}` has nowhere to go and is not sent)"));
    }
    Ok(lines)
}

/// `draft` saved as `target`: what was done.
fn save_draft(
    data: &Path,
    file: &AliasFile,
    whose: Option<&For>,
    draft: &Draft,
    target: &str,
) -> String {
    let trigger = draft.trigger.trim();
    if trigger.is_empty() {
        return "Not saved: an alias needs a trigger.".to_owned();
    }
    if !draft.everyone && whose.is_none() {
        return "Not saved: pick a character for its own aliases, or make it everyone's."
            .to_owned();
    }
    let set = |everyone: bool| -> Whose<'_> {
        if everyone {
            Whose::Everyone
        } else {
            Whose::Own(whose.map_or("", |whose| whose.key.as_str()))
        }
    };
    let taken = !draft.everyone
        && file
            .of(set(true))
            .is_some_and(|aliases| found(aliases, trigger).is_some());
    let done = change(data, |file| {
        if let Some((was_everyone, was)) = &draft.opened
            && (*was_everyone != draft.everyone || !was.eq_ignore_ascii_case(trigger))
        {
            file.remove(set(*was_everyone), was);
        }
        file.put(set(draft.everyone), trigger, target)
            .map(|before| before.is_some())
    });
    match done {
        Ok(replaced) => {
            let mut said = format!(
                "Saved: {trigger}, {}{}.",
                if draft.everyone {
                    "everyone's".to_owned()
                } else {
                    whose.map_or_else(String::new, |whose| format!("{}'s", whose.name))
                },
                if replaced {
                    ", in place of what it was"
                } else {
                    ""
                }
            );
            if taken {
                said.push_str(" Everyone's alias of that name is behind it for this character.");
            }
            said
        }
        Err(why) => format!("Not saved: {why}"),
    }
}

/// The aliases `picked`, as whether everyone's and trigger, taken away:
/// what that did.
fn remove_picked(data: &Path, whose: Option<&For>, picked: &[(bool, String)]) -> String {
    let key = whose.map_or("", |whose| whose.key.as_str());
    let done = change(data, |file| {
        Ok(picked
            .iter()
            .filter(|(everyone, trigger)| {
                let set = if *everyone {
                    Whose::Everyone
                } else {
                    Whose::Own(key)
                };
                file.remove(set, trigger).is_some()
            })
            .count())
    });
    match done {
        Ok(1) => format!("Taken away: {}.", picked[0].1),
        Ok(count) => format!("{count} aliases taken away."),
        Err(why) => format!("Not taken away: {why}"),
    }
}

/// `draft`'s alias taken away: what was done.
fn remove_draft(data: &Path, whose: Option<&For>, draft: &Draft) -> String {
    let Some((everyone, trigger)) = &draft.opened else {
        return "Nothing to take away: it was never saved.".to_owned();
    };
    let set = if *everyone {
        Whose::Everyone
    } else {
        Whose::Own(whose.map_or("", |whose| whose.key.as_str()))
    };
    match change(data, |file| Ok(file.remove(set, trigger).is_some())) {
        Ok(true) => format!("Taken away: {trigger}."),
        Ok(false) => format!("{trigger} was not there."),
        Err(why) => format!("Not taken away: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_goes_to_lines_and_back() {
        let target = ";go bank\\rs2\\rwithdr 20000 silver\\rrt\\rstow all box";
        let body = lines_of(target);
        assert_eq!(body, ";go bank\ns2\nwithdr 20000 silver\nrt\nstow all box");
        assert_eq!(target_of(&format!("{body}\n\n")), target);
    }

    #[test]
    fn a_try_shows_what_would_be_sent() {
        let lines = tried(
            "s",
            "get \\1 from my \\2\\rsell \\1\\rs1\\rstow all",
            "sword back",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            lines,
            vec![
                "get sword from my back",
                "sell sword",
                "(wait 1.0s)",
                "stow all"
            ]
        );
        assert!(tried("x", "s61", "").is_err(), "a wait too long");
    }

    #[test]
    fn a_draft_is_saved_moved_and_taken_away() {
        let dir = std::env::temp_dir().join(format!("hydra-gui-aliases-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        let whose = For {
            key: "Prime_Nisugi".to_owned(),
            name: "Nisugi".to_owned(),
        };
        let file = AliasFile::default();
        let draft = Draft {
            trigger: "ls".to_owned(),
            body: "look".to_owned(),
            everyone: false,
            opened: None,
        };
        let said = save_draft(&dir, &file, Some(&whose), &draft, "look");
        assert!(said.starts_with("Saved: ls, Nisugi's"), "{said}");
        let file = AliasFile::load(&dir).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            file.of(Whose::Own("Prime_Nisugi"))
                .and_then(|a| a.get("ls"))
                .map(String::as_str),
            Some("look")
        );
        // Moved to everyone's under a new name: the old one goes.
        let moved = Draft {
            trigger: "l".to_owned(),
            body: "look".to_owned(),
            everyone: true,
            opened: Some((false, "ls".to_owned())),
        };
        save_draft(&dir, &file, Some(&whose), &moved, "look");
        let file = AliasFile::load(&dir).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            file.of(Whose::Own("Prime_Nisugi"))
                .is_none_or(|a| !a.contains_key("ls"))
        );
        assert_eq!(
            file.of(Whose::Everyone)
                .and_then(|a| a.get("l"))
                .map(String::as_str),
            Some("look")
        );
        let gone = Draft {
            opened: Some((true, "l".to_owned())),
            ..moved
        };
        assert_eq!(remove_draft(&dir, Some(&whose), &gone), "Taken away: l.");
        let file = AliasFile::load(&dir).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            file.of(Whose::Everyone)
                .is_none_or(std::collections::BTreeMap::is_empty)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
