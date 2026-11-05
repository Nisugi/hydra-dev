//! The Reports window: every report the ledger answers, for any character
//! it holds, read without typing.
//!
//! One window for the process. Its top strip picks the character, the
//! scope a report runs over (the latest hunt, every hunt, the last so
//! many, one by id, or between two) and the name a report may take. Down
//! the left, a search box over the reports' names and what they show, and
//! the reports under it by family, each a click; the flares recorded for
//! the character are listed by name under a fold of their own. The pane
//! shows the report as the command would say it, its links live: a link
//! runs that report in the pane, and *Back* and *Forward* walk what has
//! been run. *Export* writes the report shown to a file under the data
//! folder's `reports`. A hunt closing runs the report shown again, so a
//! hunt's numbers are current without a click.
//!
//! The attack and creature listings are paged: a row above the pane turns
//! *Recent* on, with how many, sets the rows a page, and walks the pages.
//!
//! The reports are the command families' own (`hydra_exp`,
//! `hydra_combat_log`): the window composes the command, runs it on a
//! thread of its own against the ledger file, and draws the answer as
//! blocks (`hydra_report`): a heading, facts, a table sortable by a click
//! on a header, a chart painted in the theme's colours, a note, or lines
//! of text with their links live (`draw`). Only the reports: what writes
//! the ledger is typed, never clicked. Nothing is sent to the game.

use std::path::Path;
use std::sync::{Arc, Mutex};

use hydra_combat_log::Listing;
use hydra_ledger::{Ledger, Who};
use hydra_report::Report;
use hydra_ui::theme::Token;

use crate::theme;

pub(crate) mod draw;
#[cfg(test)]
mod tests;

/// The scope picked in the strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pick {
    /// The latest hunt.
    #[default]
    Latest,
    /// Every hunt.
    All,
    /// The last so many.
    Last,
    /// One hunt by id.
    Hunt,
    /// Between two: hunt ids for combat, times for the experience report
    /// over a span.
    Between,
}

impl Pick {
    const ALL: [Pick; 5] = [
        Pick::Latest,
        Pick::All,
        Pick::Last,
        Pick::Hunt,
        Pick::Between,
    ];

    const fn label(self) -> &'static str {
        match self {
            Pick::Latest => "Latest hunt",
            Pick::All => "Every hunt",
            Pick::Last => "Last n hunts",
            Pick::Hunt => "One hunt",
            Pick::Between => "Between",
        }
    }
}

/// A report listed: a family's catalogue entry, or a flare by name.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Listed {
    Exp(&'static hydra_exp::Entry),
    Combat(&'static hydra_combat_log::Entry),
    Rewards(&'static hydra_rewards::Entry),
    Silver(&'static hydra_silver::Entry),
    Loot(&'static hydra_loot::Entry),
    Enhancives(&'static hydra_enhancives::Entry),
    Flare(String),
}

impl Listed {
    fn name(&self) -> &str {
        match self {
            Listed::Exp(entry) => entry.name,
            Listed::Combat(entry) => entry.name,
            Listed::Rewards(entry) => entry.name,
            Listed::Silver(entry) => entry.name,
            Listed::Loot(entry) => entry.name,
            Listed::Enhancives(entry) => entry.name,
            Listed::Flare(name) => name,
        }
    }

    fn blurb(&self) -> String {
        match self {
            Listed::Exp(entry) => entry.blurb.to_owned(),
            Listed::Combat(entry) => entry.blurb.to_owned(),
            Listed::Rewards(entry) => entry.blurb.to_owned(),
            Listed::Silver(entry) => entry.blurb.to_owned(),
            Listed::Loot(entry) => entry.blurb.to_owned(),
            Listed::Enhancives(entry) => entry.blurb.to_owned(),
            Listed::Flare(name) => format!(
                "The {name} flare: its proc rate, spread, statuses and damage; a barrier's, \
                 what it stopped"
            ),
        }
    }

    fn matches(&self, query: &str) -> bool {
        match self {
            Listed::Exp(entry) => entry.matches(query),
            Listed::Combat(entry) => entry.matches(query),
            Listed::Rewards(entry) => entry.matches(query),
            Listed::Silver(entry) => entry.matches(query),
            Listed::Loot(entry) => entry.matches(query),
            Listed::Enhancives(entry) => entry.matches(query),
            Listed::Flare(name) => {
                let text = format!("flare {name}").to_lowercase();
                query
                    .split_whitespace()
                    .all(|word| text.contains(&word.to_lowercase()))
            }
        }
    }

    /// A paged listing: the attacks or the creatures.
    fn paged(&self) -> bool {
        matches!(self, Listed::Combat(entry) if entry.words == "attacks" || entry.words == "creatures")
    }
}

/// A read the window wants done, never on its thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// The characters the ledger holds.
    Characters,
    /// The flares recorded for this character, by name.
    Flares(Who),
    /// A report: the command line, for this character.
    Report(Who, String),
    /// The report shown written to a file: whose, its command, its text.
    Export(Who, String, String),
}

/// What a read answered.
#[derive(Clone, Debug)]
pub(crate) enum Reply {
    /// The characters, or why not.
    Characters(Result<Vec<Who>, String>),
    /// The flares recorded for this character.
    Flares(Who, Vec<String>),
    /// A report's blocks, or what was wrong, for the command asked.
    Report(Who, String, Result<Report, String>),
    /// Where an export went, or what was wrong.
    Exported(Result<std::path::PathBuf, String>),
}

/// Where answers land for the window to take: shared with the read.
pub(crate) type Inbox = Arc<Mutex<Vec<Reply>>>;

/// What the pane shows.
#[derive(Debug)]
struct Shown {
    /// The command it answers.
    command: String,
    /// Its blocks, or what was wrong.
    report: Result<Report, String>,
    /// The page and the pages, when it is a page of a listing.
    pages: Option<(usize, usize)>,
    /// How its tables are sorted, by a click on a header.
    sort: draw::Sort,
}

/// The Reports window's own state, kept while Hydra runs.
#[derive(Debug)]
pub(crate) struct Reports {
    /// Its window is open.
    pub(crate) open: bool,
    /// The characters the ledger holds, as last read.
    characters: Vec<Who>,
    /// Whose reports, once picked.
    who: Option<Who>,
    /// The flares recorded for them, by name.
    flares: Vec<String>,
    /// What is typed to find a report.
    search: String,
    pick: Pick,
    /// How many, for *Last n hunts*.
    count: String,
    /// Which hunt, for *One hunt*.
    hunt: String,
    /// The two ends, for *Between*: hunt ids, or times as `exp report`
    /// takes them.
    from: String,
    to: String,
    /// The name a report may take: a creature's noun.
    name: String,
    /// The listings newest first, and the last so many when said.
    recent: bool,
    recent_n: String,
    /// The combat reports over the character's hunts on every instance.
    both: bool,
    /// What UCS positioning shows: one attack, `combined`, or each.
    ucs_show: Option<&'static str>,
    /// Rows a page of a listing.
    per: String,
    /// The commands run, oldest first, and which the pane shows.
    history: Vec<String>,
    at: usize,
    shown: Option<Shown>,
    /// What the window last had to say: where an export went.
    said: Option<String>,
    /// The hunts closed across every seat, as last seen.
    hunts_closed: u64,
    /// Reads asked and not yet answered.
    waiting: usize,
    asked: Vec<Ask>,
    inbox: Inbox,
}

impl Default for Reports {
    fn default() -> Self {
        Self {
            open: false,
            characters: Vec::new(),
            who: None,
            flares: Vec::new(),
            search: String::new(),
            pick: Pick::default(),
            count: "5".to_owned(),
            hunt: String::new(),
            from: String::new(),
            to: String::new(),
            name: String::new(),
            recent: false,
            recent_n: String::new(),
            both: false,
            ucs_show: None,
            per: hydra_combat_log::PER_PAGE.to_string(),
            history: Vec::new(),
            at: 0,
            shown: None,
            said: None,
            hunts_closed: 0,
            waiting: 0,
            asked: Vec::new(),
            inbox: Inbox::default(),
        }
    }
}

impl Reports {
    /// Open the window, for `who` when one is named; the characters are
    /// read again each time it opens.
    pub(crate) fn open_for(&mut self, who: Option<Who>) {
        self.open = true;
        if who.is_some() {
            self.who = who;
        }
        self.asked.push(Ask::Characters);
        if let Some(who) = &self.who {
            self.asked.push(Ask::Flares(who.clone()));
        }
    }

    /// Whose reports the window shows.
    #[cfg(test)]
    pub(crate) fn who(&self) -> Option<&Who> {
        self.who.as_ref()
    }

    pub(crate) fn inbox(&self) -> Inbox {
        Arc::clone(&self.inbox)
    }

    /// What it wants read, taken: each is counted as waiting.
    pub(crate) fn take_asks(&mut self) -> Vec<Ask> {
        let asked = std::mem::take(&mut self.asked);
        self.waiting += asked.len();
        asked
    }

    /// Take what the reads answered.
    pub(crate) fn take_replies(&mut self) {
        let replies: Vec<Reply> = std::mem::take(&mut *crate::logs::lock(&self.inbox));
        for reply in replies {
            self.waiting = self.waiting.saturating_sub(1);
            match reply {
                Reply::Characters(Ok(characters)) => {
                    if self.who.is_none() {
                        self.who = characters.first().cloned();
                        if let Some(who) = &self.who {
                            self.asked.push(Ask::Flares(who.clone()));
                        }
                    }
                    self.characters = characters;
                }
                Reply::Characters(Err(why)) => {
                    self.shown = Some(Shown {
                        command: String::new(),
                        report: Err(why),
                        pages: None,
                        sort: None,
                    });
                }
                Reply::Flares(who, flares) => {
                    if self.who.as_ref() == Some(&who) {
                        self.flares = flares;
                    }
                }
                Reply::Exported(Ok(path)) => {
                    self.said = Some(format!("Written to {}", path.display()));
                }
                Reply::Exported(Err(why)) => self.said = Some(why),
                Reply::Report(who, command, report) => {
                    // Only the answer to what the pane waits for is shown.
                    if self.who.as_ref() == Some(&who)
                        && self.history.get(self.at) == Some(&command)
                    {
                        let pages = report
                            .as_ref()
                            .ok()
                            .and_then(|report| hydra_combat_log::paged(&report.text()));
                        self.shown = Some(Shown {
                            command,
                            report,
                            pages,
                            sort: None,
                        });
                    }
                }
            }
        }
    }

    /// Run `command` for the character picked: it goes on the history
    /// after what is shown, and the pane waits for it.
    fn run(&mut self, command: String) {
        let Some(who) = self.who.clone() else {
            return;
        };
        if self.history.get(self.at) != Some(&command) {
            self.history.truncate(self.at + 1);
            self.history.push(command.clone());
            self.at = self.history.len() - 1;
        }
        self.asked.push(Ask::Report(who, command));
    }

    /// A hunt closed somewhere (`hunts_closed` the count over every seat):
    /// the report shown is run again.
    pub(crate) fn hunts_closed(&mut self, hunts_closed: u64) {
        if self.hunts_closed != hunts_closed {
            self.hunts_closed = hunts_closed;
            if self.shown.is_some() {
                self.run_at(self.at);
            }
        }
    }

    /// Ask for the report shown written to a file.
    fn export(&mut self) {
        let (Some(who), Some(shown)) = (self.who.clone(), self.shown.as_ref()) else {
            return;
        };
        let Ok(report) = &shown.report else {
            return;
        };
        // The text rendering, its links as their words alone.
        let text: String = hydra_combat_log::linked(&report.text())
            .iter()
            .map(|line| {
                line.iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>()
                    + "\n"
            })
            .collect();
        self.asked
            .push(Ask::Export(who, shown.command.clone(), text));
    }

    /// Run what the history holds at `at` again.
    fn run_at(&mut self, at: usize) {
        if let (Some(who), Some(command)) = (self.who.clone(), self.history.get(at).cloned()) {
            self.at = at;
            self.asked.push(Ask::Report(who, command));
        }
    }

    /// The scope words the strip holds, for a combat report.
    fn scope_words(&self) -> String {
        match self.pick {
            Pick::Latest => String::new(),
            Pick::All => "all".to_owned(),
            Pick::Last => format!("last {}", self.count.trim()),
            Pick::Hunt => self.hunt.trim().to_owned(),
            Pick::Between => format!("between {} {}", self.from.trim(), self.to.trim()),
        }
    }

    /// The report shown, asked again over the scope the strip holds: for a
    /// combat report that takes one. `None` for any other, or when the
    /// scope would not change it.
    fn rescoped(&self) -> Option<String> {
        use hydra_combat_log::Takes;
        let shown = self.history.get(self.at)?;
        let rest = shown.strip_prefix("cstats")?.trim();
        // The entry whose words the shown command starts with, the
        // longest when two would.
        let entry = hydra_combat_log::CATALOG
            .iter()
            .filter(|e| e.takes == Takes::Scope)
            .filter(|e| rest == e.words || rest.starts_with(&format!("{} ", e.words)))
            .max_by_key(|e| e.words.len())?;
        let command = self.command_for(&Listed::Combat(entry));
        (command != *shown).then_some(command)
    }

    /// Ask the report shown again when the scope changed under it.
    fn rescope(&mut self) {
        if let Some(command) = self.rescoped() {
            self.run(command);
        }
    }

    /// The listing words the row holds, at `page`.
    fn listing_words(&self, page: usize) -> String {
        Listing {
            scope: hydra_combat_log::report::Scope::Latest,
            recent: self
                .recent
                .then(|| self.recent_n.trim().parse::<usize>().ok()),
            page,
            per: self
                .per
                .trim()
                .parse()
                .unwrap_or(hydra_combat_log::PER_PAGE),
        }
        .words()
    }

    /// The command `listed` asks for with what the strip holds.
    fn command_for(&self, listed: &Listed) -> String {
        match listed {
            Listed::Exp(entry) => {
                let argument = match entry.takes {
                    hydra_exp::Takes::Nothing => String::new(),
                    hydra_exp::Takes::Span => {
                        format!("\"{}\" \"{}\"", self.from.trim(), self.to.trim())
                    }
                };
                entry.command(&argument)
            }
            Listed::Combat(entry) => {
                use hydra_combat_log::Takes;
                let argument = match entry.takes {
                    Takes::Nothing => String::new(),
                    Takes::Scope => self.scope_words(),
                    Takes::Name => self.name.trim().to_owned(),
                };
                let mut command = entry.command(&argument);
                if listed.paged() {
                    let words = self.listing_words(1);
                    if !words.is_empty() {
                        command.push(' ');
                        command.push_str(&words);
                    }
                }
                if is_ucs(&command) {
                    command = with_ucs_show(&command, self.ucs_show);
                }
                with_both(&command, self.both)
            }
            Listed::Rewards(entry) => entry.command(),
            Listed::Silver(entry) => entry.command(),
            Listed::Loot(entry) => entry.command(),
            Listed::Enhancives(entry) => entry.command(),
            Listed::Flare(name) => with_both(&format!("cstats flare {name}"), self.both),
        }
    }

    /// The attack picker, while UCS positioning is shown: picking asks it
    /// again showing that attack, the four combined, or each.
    fn ucs_box(&mut self, ui: &mut egui::Ui) {
        let Some(shown) = self.history.get(self.at).cloned() else {
            return;
        };
        if !is_ucs(&shown) {
            return;
        }
        let before = self.ucs_show;
        egui::ComboBox::from_id_salt("reports-ucs-show")
            .selected_text(ucs_label(self.ucs_show))
            .show_ui(ui, |ui| {
                for show in UCS_SHOWN {
                    ui.selectable_value(&mut self.ucs_show, show, ucs_label(show));
                }
            })
            .response
            .on_hover_text("Which attacks UCS positioning shows");
        if self.ucs_show != before {
            self.run(with_ucs_show(&shown, self.ucs_show));
        }
    }

    /// The *Both instances* box: on a combat report, ticking or clearing
    /// it asks the report shown again over the character's hunts on every
    /// instance, or on the one picked. Greyed out on the other reports,
    /// which are each instance's own.
    fn both_box(&mut self, ui: &mut egui::Ui) {
        let shown = self.history.get(self.at).cloned();
        let combat = shown
            .as_deref()
            .is_none_or(|c| c.split_whitespace().next() == Some("cstats"));
        let changed = ui
            .add_enabled(
                combat,
                egui::Checkbox::new(&mut self.both, "Both instances"),
            )
            .on_hover_text(
                "Run the combat reports over this character's hunts on Prime and Test together",
            )
            .on_disabled_hover_text("Only the combat reports read across instances")
            .changed();
        if changed && let Some(shown) = shown {
            self.run(with_both(&shown, self.both));
        }
    }

    /// Every report, by family, in the order the list shows them.
    fn families(&self) -> Vec<(&'static str, Vec<Listed>)> {
        vec![
            (
                "Experience",
                hydra_exp::CATALOG.iter().map(Listed::Exp).collect(),
            ),
            (
                "Login rewards",
                hydra_rewards::CATALOG.iter().map(Listed::Rewards).collect(),
            ),
            (
                "Silver and bounty points",
                hydra_silver::CATALOG.iter().map(Listed::Silver).collect(),
            ),
            (
                "Loot",
                hydra_loot::CATALOG.iter().map(Listed::Loot).collect(),
            ),
            (
                "Enhancives",
                hydra_enhancives::CATALOG
                    .iter()
                    .map(Listed::Enhancives)
                    .collect(),
            ),
            (
                "Combat",
                hydra_combat_log::CATALOG
                    .iter()
                    .map(Listed::Combat)
                    .collect(),
            ),
            (
                "Flares",
                self.flares.iter().cloned().map(Listed::Flare).collect(),
            ),
        ]
    }

    /// Draw the window's contents.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        self.take_replies();
        self.strip(ui);
        egui::Panel::left(egui::Id::new("reports-list"))
            .resizable(true)
            .default_size(260.0)
            .show(ui, |ui| self.list(ui));
        egui::CentralPanel::default().show(ui, |ui| self.pane(ui));
    }

    /// The scope's picker and its count, hunt or range: whether the scope
    /// changed or one of them finished being typed.
    fn scope_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let picked = self.pick;
        egui::ComboBox::from_id_salt("reports-scope")
            .selected_text(self.pick.label())
            .show_ui(ui, |ui| {
                for pick in Pick::ALL {
                    ui.selectable_value(&mut self.pick, pick, pick.label());
                }
            });
        // A scope changed, or a count, hunt or range finished being
        // typed: the report shown is asked again over it.
        let mut rescope = self.pick != picked;
        match self.pick {
            Pick::Last => {
                rescope |= ui
                    .add(egui::TextEdit::singleline(&mut self.count).desired_width(40.0))
                    .on_hover_text("How many hunts")
                    .lost_focus();
            }
            Pick::Hunt => {
                rescope |= ui
                    .add(egui::TextEdit::singleline(&mut self.hunt).desired_width(60.0))
                    .on_hover_text("The hunt's id")
                    .lost_focus();
            }
            Pick::Between => {
                let hover = "A hunt id for the combat reports; for the experience \
                             report over a span, 13:05 today, 07-20 13:05 this year, \
                             or 2026-07-20 13:05:52";
                ui.label("from");
                rescope |= ui
                    .add(egui::TextEdit::singleline(&mut self.from).desired_width(120.0))
                    .on_hover_text(hover)
                    .lost_focus();
                ui.label("to");
                rescope |= ui
                    .add(egui::TextEdit::singleline(&mut self.to).desired_width(120.0))
                    .on_hover_text(hover)
                    .lost_focus();
            }
            Pick::Latest | Pick::All => {}
        }
        rescope
    }

    /// The top strip: the character, the scope and the name, and the way
    /// back and forward.
    fn strip(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top(egui::Id::new("reports-strip")).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let chosen = self
                    .who
                    .as_ref()
                    .map_or_else(|| "No character".to_owned(), label);
                egui::ComboBox::from_id_salt("reports-who")
                    .selected_text(chosen)
                    .show_ui(ui, |ui| {
                        for who in self.characters.clone() {
                            let text = label(&who);
                            if ui
                                .selectable_label(self.who.as_ref() == Some(&who), text)
                                .clicked()
                            {
                                self.who = Some(who.clone());
                                self.flares.clear();
                                self.asked.push(Ask::Flares(who));
                                self.run_at(self.at);
                            }
                        }
                    });
                if self.scope_controls(ui) {
                    self.rescope();
                }
                self.both_box(ui);
                self.ucs_box(ui);
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(140.0))
                    .on_hover_text("A creature's noun, for the reports that take one");
                if ui
                    .add_enabled(self.at > 0, egui::Button::new("Back"))
                    .clicked()
                {
                    self.run_at(self.at - 1);
                }
                if ui
                    .add_enabled(
                        self.at + 1 < self.history.len(),
                        egui::Button::new("Forward"),
                    )
                    .clicked()
                {
                    self.run_at(self.at + 1);
                }
                if ui
                    .add_enabled(!self.history.is_empty(), egui::Button::new("Refresh"))
                    .on_hover_text("Run the report shown again")
                    .clicked()
                {
                    self.run_at(self.at);
                }
                let exportable = self
                    .shown
                    .as_ref()
                    .is_some_and(|shown| shown.report.is_ok());
                if ui
                    .add_enabled(exportable, egui::Button::new("Export"))
                    .on_hover_text("Write the report shown to a file in the data folder's reports")
                    .clicked()
                {
                    self.export();
                }
                if self.waiting > 0 {
                    ui.spinner();
                }
                if let Some(said) = &self.said {
                    ui.weak(said);
                }
            });
        });
    }

    /// The left column: the search box, and the reports that fit it, by
    /// family. Enter in the box runs the first that fits.
    fn list(&mut self, ui: &mut egui::Ui) {
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Find a report")
                .desired_width(f32::INFINITY),
        );
        let entered = search.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let query = self.search.trim().to_owned();
        let families: Vec<(&'static str, Vec<Listed>)> = self
            .families()
            .into_iter()
            .map(|(family, listed)| {
                let fits = listed
                    .into_iter()
                    .filter(|listed| query.is_empty() || listed.matches(&query))
                    .collect();
                (family, fits)
            })
            .collect();
        if entered && let Some(first) = families.iter().flat_map(|(_, fits)| fits).next() {
            let command = self.command_for(first);
            self.run(command);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut any = false;
            for (family, fits) in &families {
                if fits.is_empty() {
                    continue;
                }
                any = true;
                egui::CollapsingHeader::new(*family)
                    .default_open(true)
                    .show(ui, |ui| {
                        for listed in fits {
                            let command = self.command_for(listed);
                            let shown = self
                                .shown
                                .as_ref()
                                .is_some_and(|shown| shown.command == command);
                            if ui
                                .selectable_label(shown, listed.name())
                                .on_hover_text(listed.blurb())
                                .clicked()
                            {
                                self.run(command);
                            }
                        }
                    });
            }
            if !any {
                ui.weak("Nothing fits.");
            }
        });
    }

    /// The row above a listing: *Recent* and how many, the rows a page,
    /// and the pages walked. Each change runs the listing again from its
    /// first page; a page walked keeps the rest.
    fn listing_row(&mut self, ui: &mut egui::Ui, base: &str, pages: Option<(usize, usize)>) {
        let mut rerun = None;
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut self.recent, "Recent")
                .on_hover_text("Newest first; with a number, only the last so many")
                .changed()
            {
                rerun = Some(1);
            }
            if ui
                .add_enabled(
                    self.recent,
                    egui::TextEdit::singleline(&mut self.recent_n).desired_width(50.0),
                )
                .on_hover_text("The last so many; empty for every one, paged")
                .lost_focus()
            {
                rerun = Some(1);
            }
            ui.label("Rows a page");
            if ui
                .add(egui::TextEdit::singleline(&mut self.per).desired_width(40.0))
                .lost_focus()
            {
                rerun = Some(1);
            }
            let (page, last) = pages.unwrap_or((1, 1));
            if ui
                .add_enabled(page > 1, egui::Button::new("Prev"))
                .clicked()
            {
                rerun = Some(page - 1);
            }
            ui.label(format!("page {page} of {last}"));
            if ui
                .add_enabled(page < last, egui::Button::new("Next"))
                .clicked()
            {
                rerun = Some(page + 1);
            }
        });
        if let Some(page) = rerun {
            let words = self.listing_words(page);
            let command = if words.is_empty() {
                base.to_owned()
            } else {
                format!("{base} {words}")
            };
            self.run(command);
        }
    }

    /// The pane: the report shown, its links live.
    fn pane(&mut self, ui: &mut egui::Ui) {
        let Some(shown) = &self.shown else {
            ui.weak(if self.who.is_none() {
                "No character has anything recorded yet."
            } else {
                "Pick a report on the left."
            });
            return;
        };
        let mut clicked = None;
        ui.monospace(format!(".{}", shown.command));
        if let Some(base) = listing_base(&shown.command) {
            let pages = shown.pages;
            self.listing_row(ui, &base, pages);
        }
        let Some(shown) = &self.shown else {
            return;
        };
        ui.separator();
        let mut sort = shown.sort;
        egui::ScrollArea::both().show(ui, |ui| match &shown.report {
            Err(why) => {
                ui.colored_label(theme::color(ui.ctx(), Token::Warning), why);
            }
            Ok(report) => {
                clicked = draw::report(ui, report, &mut sort);
            }
        });
        if let Some(shown) = &mut self.shown {
            shown.sort = sort;
        }
        if let Some(command) = clicked {
            self.run(command);
        }
    }
}

/// What UCS positioning's picker offers: each attack (nothing said), one
/// of them, or the four combined.
const UCS_SHOWN: [Option<&str>; 6] = [
    None,
    Some("jab"),
    Some("punch"),
    Some("kick"),
    Some("grapple"),
    Some("combined"),
];

/// The picker's words for what UCS positioning shows.
fn ucs_label(show: Option<&str>) -> &'static str {
    match show {
        None => "Every attack",
        Some("jab") => "Jab",
        Some("punch") => "Punch",
        Some("kick") => "Kick",
        Some("grapple") => "Grapple",
        Some(_) => "Combined",
    }
}

/// Whether `command` is UCS positioning.
fn is_ucs(command: &str) -> bool {
    let mut words = command.split_whitespace();
    words.next() == Some("cstats")
        && words
            .next()
            .is_some_and(|w| w.eq_ignore_ascii_case("ucs") || w.eq_ignore_ascii_case("positioning"))
}

/// UCS positioning's `command` showing `show`: its attack word replaced,
/// or taken out for each attack; `both` kept last.
fn with_ucs_show(command: &str, show: Option<&str>) -> String {
    let mut words: Vec<&str> = command
        .split_whitespace()
        .filter(|w| !hydra_combat_log::ucs::SHOWN.contains(&w.to_ascii_lowercase().as_str()))
        .collect();
    let both = words.iter().any(|w| w.eq_ignore_ascii_case("both"));
    if let Some(show) = show {
        words.push(show);
    }
    with_both(&words.join(" "), both)
}

/// `command` with `both` said once at its end when `on`, and not at all
/// when off.
fn with_both(command: &str, on: bool) -> String {
    let mut words: Vec<&str> = command
        .split_whitespace()
        .filter(|w| !w.eq_ignore_ascii_case("both"))
        .collect();
    if on {
        words.push("both");
    }
    words.join(" ")
}

/// A character as the picker names it: `Nisugi (Prime)`.
fn label(who: &Who) -> String {
    format!("{} ({})", who.character, who.instance)
}

/// A listing's command without its listing words, when `command` is one:
/// `cstats attacks all recent 5 page 2` is `cstats attacks all`.
fn listing_base(command: &str) -> Option<String> {
    let mut words = command.split_whitespace();
    let family = words.next()?;
    let kind = words.next()?;
    if !family.eq_ignore_ascii_case("cstats")
        || !(kind.eq_ignore_ascii_case("attacks") || kind.eq_ignore_ascii_case("creatures"))
    {
        return None;
    }
    let mut base = vec![family, kind];
    let mut words = words.peekable();
    while let Some(word) = words.next() {
        match word.to_ascii_lowercase().as_str() {
            "recent" | "page" | "per" => {
                if words.peek().is_some_and(|w| w.parse::<usize>().is_ok()) {
                    words.next();
                }
            }
            _ => base.push(word),
        }
    }
    Some(base.join(" "))
}

/// Do `ask` against the ledger under `data`. Blocking file I/O: never on
/// the window's thread.
pub(crate) fn run(data: &Path, ask: Ask) -> Reply {
    let ledger = Ledger::open(Ledger::path_in(data)).map_err(|e| e.to_string());
    match ask {
        Ask::Characters => Reply::Characters(ledger.and_then(|ledger| {
            ledger
                .reader()
                .and_then(|reader| reader.characters())
                .map_err(|e| e.to_string())
        })),
        Ask::Flares(who) => {
            let names = ledger
                .and_then(|ledger| ledger.reader().map_err(|e| e.to_string()))
                .and_then(|reader| {
                    hydra_combat_log::flare_names(reader.connection(), &who)
                        .map_err(|e| e.to_string())
                })
                .unwrap_or_default();
            Reply::Flares(who, names)
        }
        Ask::Report(who, command) => {
            let now = i64::try_from(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            )
            .unwrap_or(0);
            let report = ledger.and_then(|ledger| {
                let word = command.split_whitespace().next().unwrap_or("");
                if word.eq_ignore_ascii_case("exp") {
                    hydra_exp::run_report(&ledger, &who, &command, now)
                } else if word.eq_ignore_ascii_case("rewards") {
                    hydra_rewards::run_report(&ledger, &who, &command, now)
                } else if word.eq_ignore_ascii_case("silver") {
                    hydra_silver::run_report(&ledger, &who, &command, now)
                } else if word.eq_ignore_ascii_case("loot") {
                    hydra_loot::run_report(&ledger, &who, &command, now)
                } else if word.eq_ignore_ascii_case("enhancives") {
                    hydra_enhancives::run_report(&ledger, &who, &command, now)
                } else {
                    hydra_combat_log::run_report(&ledger, &who, &command)
                }
            });
            Reply::Report(who, command, report)
        }
        Ask::Export(who, command, text) => Reply::Exported(export(data, &who, &command, &text)),
    }
}

/// Write `text` under the data folder's `reports`, named by the character,
/// the command's words and the moment:
/// `Nisugi-cstats_intercepts_all-20261014T155012.txt`.
fn export(data: &Path, who: &Who, command: &str, text: &str) -> Result<std::path::PathBuf, String> {
    let words: String = command
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let now = hydra_net::eastern::now();
    let (y, m, d) = hydra_net::eastern::date(now);
    let secs = (now + hydra_net::eastern::offset(now)).rem_euclid(hydra_net::eastern::DAY);
    let stamp = format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    );
    let folder = data.join("reports");
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let path = folder.join(format!("{}-{words}-{stamp}.txt", who.character));
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}
