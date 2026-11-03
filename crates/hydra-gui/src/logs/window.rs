//! One log window's state: what it shows, and what it asks to read.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_session::player_log::archive::Usage;
use hydra_session::player_log::reader::{Entry, Page, Tail};
use hydra_session::player_log::writer;

use super::around::{self, Context, Spot};
use super::read::{Ask, Days, Hit, Inbox, Reply, Search};
use super::view::View;

/// The window's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    /// A day, whole, newest at the bottom.
    #[default]
    Recent,
    /// Lines holding a text, newest first, a day at a time.
    Search,
    /// Days written to a file.
    Export,
}

/// One character's log window.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a window's own states, each on its own: open, a regex search, the search's \
              field to take the keyboard, today's read out"
)]
pub(crate) struct Logs {
    /// Whose log, as the table named the character.
    pub(crate) character: String,
    /// The key its window's place is kept by, as its character's seat gave
    /// it on opening: by the time the window goes with its character, the
    /// seat that knew its team is gone. Empty until it opens.
    pub(crate) place: String,
    /// Whether it is showing.
    pub(crate) open: bool,
    pub(super) tab: Tab,
    pub(super) days: Days,
    pub(super) usage: Option<Usage>,
    /// The day *Recent* shows, once one is chosen.
    pub(super) day: Option<String>,
    pub(super) lines: Vec<Entry>,
    pub(super) query: String,
    pub(super) regex: bool,
    /// What the search found, and where its next page starts.
    pub(super) found: Option<Page>,
    /// The search last asked: searches run at once, and only its answer is
    /// shown.
    pub(super) searched: Option<Search>,
    /// The days a search looks through, first and last: from the first day
    /// kept, and to the last, when not chosen.
    pub(super) range: (Option<String>, Option<String>),
    /// The lines around the result picked.
    pub(super) context: Option<Context>,
    /// The line *Show in day* went to, marked in *Recent*.
    pub(super) spot: Option<Spot>,
    /// How far *Recent*'s day was read: today's is read on from there as
    /// it is played.
    tail: Option<Tail>,
    /// When today was last read on, in the window's seconds; and whether
    /// that read is still out.
    polled: f64,
    following: bool,
    /// The time typed to go to in *Recent*.
    pub(super) goto: String,
    /// The lines selected in *Recent* and among the results: from the line
    /// clicked first to the last, by their places among their lines.
    pub(super) day_selection: Option<(usize, usize)>,
    pub(super) found_selection: Option<(usize, usize)>,
    /// Bumped whenever the day's lines or what was found change: what the
    /// filtered rows are kept against.
    pub(super) generation: u64,
    /// The day's lines and what was found, as the filters leave them.
    pub(super) day_rows: super::view::Filtered,
    pub(super) found_rows: super::view::Filtered,
    /// The character's highlights as the board has them, and their
    /// generation: what the lines are painted and hidden by, when *Show*
    /// says. None until the app hands them over.
    pub(super) highlights: Option<(u64, Arc<hydra_ui::highlight::Matcher>)>,
    /// What it shows: the classes and senders ticked, the preset, *Dedup*,
    /// the parts of a line.
    pub(crate) view: View,
    /// Its view as last told ([`Self::take_changed_view`]).
    told: View,
    /// The Find bar over *Recent*, while it is open, and what it found.
    pub(super) finding: Option<super::find::Finding>,
    pub(super) matches: super::find::Matches,
    /// The search's field is to take the keyboard.
    pub(super) focus_query: bool,
    pub(super) from: String,
    pub(super) to: String,
    /// What the window last had to say: an error, where an export went.
    pub(super) said: Option<String>,
    /// Lines the character's log could not keep up with and did not record.
    pub(crate) dropped: u64,
    /// Reads asked and not yet answered.
    pub(super) waiting: usize,
    /// Asks made before the window was first drawn: its days.
    pub(super) asked: Vec<Ask>,
    pub(super) inbox: Inbox,
    /// The links clicked in its lines, for the character's play window to
    /// act on.
    pub(super) clicked: Vec<hydra_ui::RunLink>,
    /// The menu of the line right-clicked, while it is open.
    pub(super) line_menu: Option<LineMenu>,
    /// The streams of the player's own, which a line can be sent to too:
    /// the app's to set.
    pub(crate) own_streams: Vec<String>,
    /// A rule made from a line, for the app to bring to the Streams page.
    pub(super) brought: Option<crate::stream_editor::Brought>,
}

/// The menu of a line right-clicked: where it opened, and the line.
#[derive(Debug)]
pub(super) struct LineMenu {
    pub(super) entry: Entry,
    pub(super) at: egui::Pos2,
}

impl Logs {
    /// A window for `character`, open on `view`, asking for its days.
    /// Paint and hide the lines by `highlights`, the character's as the
    /// board has them now: handed over whenever their generation moves.
    pub(crate) fn highlight_with(&mut self, highlights: (u64, Arc<hydra_ui::highlight::Matcher>)) {
        self.highlights = Some(highlights);
    }

    /// The generation of the highlights the window paints by; none yet.
    #[must_use]
    pub(crate) fn highlights_generation(&self) -> Option<u64> {
        self.highlights.as_ref().map(|(generation, _)| *generation)
    }

    /// What the lines are painted and hidden by this frame: the highlights,
    /// when *Show* says and any are set; none, every line plain. Held
    /// apart from the window, which draws and changes while they are used.
    pub(super) fn highlights(&self) -> Option<(u64, Arc<hydra_ui::highlight::Matcher>)> {
        if !self.view.show.highlights {
            return None;
        }
        self.highlights
            .as_ref()
            .filter(|(_, matcher)| !matcher.is_empty())
            .cloned()
    }

    pub(crate) fn new(character: &str, view: View) -> Self {
        Self {
            character: character.to_owned(),
            place: String::new(),
            open: true,
            tab: Tab::Recent,
            days: Vec::new(),
            usage: None,
            day: None,
            lines: Vec::new(),
            query: String::new(),
            regex: false,
            found: None,
            searched: None,
            range: (None, None),
            context: None,
            spot: None,
            tail: None,
            polled: f64::NEG_INFINITY,
            following: false,
            goto: String::new(),
            day_selection: None,
            found_selection: None,
            generation: 0,
            day_rows: super::view::Filtered::default(),
            found_rows: super::view::Filtered::default(),
            highlights: None,
            view: view.clone(),
            told: view,
            finding: None,
            matches: super::find::Matches::default(),
            focus_query: false,
            from: String::new(),
            to: String::new(),
            said: None,
            dropped: 0,
            waiting: 0,
            asked: vec![Ask::Days],
            inbox: Inbox::default(),
            clicked: Vec::new(),
            line_menu: None,
            own_streams: Vec::new(),
            brought: None,
        }
    }

    /// A rule made from one of its lines, to bring to the Streams page:
    /// taken.
    pub(crate) fn take_brought(&mut self) -> Option<crate::stream_editor::Brought> {
        self.brought.take()
    }

    /// Its view, when it changed since last asked: for the app to keep,
    /// so the next window opens on it.
    pub(crate) fn take_changed_view(&mut self) -> Option<View> {
        (self.view != self.told).then(|| {
            self.told = self.view.clone();
            self.view.clone()
        })
    }

    /// Where its reads answer.
    pub(crate) fn inbox(&self) -> Inbox {
        Arc::clone(&self.inbox)
    }

    /// What it wants read, taken: each is counted as waiting.
    pub(crate) fn take_clicks(&mut self) -> Vec<hydra_ui::RunLink> {
        std::mem::take(&mut self.clicked)
    }

    pub(crate) fn take_asks(&mut self) -> Vec<Ask> {
        let asked = std::mem::take(&mut self.asked);
        // Today read on is no wait to show: it is asked every second.
        self.waiting += asked
            .iter()
            .filter(|ask| !matches!(ask, Ask::More(..)))
            .count();
        asked
    }

    /// Today's lines read on as they are written, a second apart, while
    /// *Recent* shows `today`'s: when to look again, `now` being the
    /// window's seconds.
    pub(crate) fn follow_today(&mut self, now: f64, today: &str) -> Option<std::time::Duration> {
        if self.tab != Tab::Recent || self.day.as_deref() != Some(today) || self.following {
            return None;
        }
        let tail = self.tail.clone()?;
        let since = now - self.polled;
        if since < POLL {
            return Some(std::time::Duration::from_secs_f64(POLL - since));
        }
        self.polled = now;
        self.following = true;
        self.asked.push(Ask::More(today.to_owned(), tail));
        Some(std::time::Duration::from_secs_f64(POLL))
    }

    /// Ask for a search for `query`, a regular expression when `regex`, of
    /// the days chosen and the classes and senders ticked: the one whose
    /// answer is shown, whatever answers before or after it.
    pub(crate) fn ask_search(&mut self, query: &str, regex: bool) {
        let (mut first, mut last) = (
            self.range.0.clone().unwrap_or_default(),
            self.range
                .1
                .clone()
                .unwrap_or_else(|| "9999-12-31".to_owned()),
        );
        if first > last {
            std::mem::swap(&mut first, &mut last);
        }
        let search = Search {
            query: query.to_owned(),
            regex,
            days: (first, last),
            streams: self.view.export_streams(),
        };
        self.searched = Some(search.clone());
        self.asked.push(Ask::Search(search, None));
    }

    /// Ask for the search's next page, when there is one: once.
    pub(crate) fn load_more(&mut self) {
        let (Some(search), Some(found)) = (&self.searched, &mut self.found) else {
            return;
        };
        if let Some(resume) = found.resume.take() {
            self.asked.push(Ask::Search(search.clone(), Some(resume)));
        }
    }

    /// Pick a result: the lines around it read, for the panel under the
    /// results.
    pub(crate) fn pick(&mut self, hit: Hit) {
        if self
            .context
            .as_ref()
            .is_some_and(|context| context.hit == hit)
        {
            return;
        }
        self.asked.push(Ask::Around(hit.clone(), around::READ));
        self.context = Some(Context::new(hit));
    }

    /// More lines around the result picked, read first when they must be.
    pub(crate) fn widen(&mut self) {
        if let Some(context) = &mut self.context
            && context.widen()
        {
            self.asked
                .push(Ask::Around(context.hit.clone(), context.asked));
        }
    }

    /// *Recent*, at `hit`'s day, brought to it and marking it.
    pub(crate) fn show_in_day(&mut self, hit: Hit) {
        self.tab = Tab::Recent;
        if self.day.as_deref() != Some(hit.day.as_str()) {
            self.choose_day(hit.day.clone());
        }
        self.spot = Some(Spot::new(hit));
    }

    /// *Recent* on `day`, its lines asked for.
    pub(super) fn choose_day(&mut self, day: String) {
        self.asked.push(Ask::Day(day.clone()));
        self.day = Some(day);
        self.lines.clear();
        self.tail = None;
        self.day_selection = None;
        self.spot = None;
        self.generation += 1;
    }

    /// Take what the reads answered.
    pub(crate) fn take_replies(&mut self) {
        let replies = std::mem::take(&mut *crate::logs::lock(&self.inbox));
        for reply in replies {
            if !matches!(reply, Reply::More(..)) {
                self.waiting = self.waiting.saturating_sub(1);
            }
            self.answer(reply);
        }
    }

    pub(super) fn answer(&mut self, reply: Reply) {
        match reply {
            Reply::Days(Ok((days, usage))) => {
                // Opened on the newest day, and kept on the one chosen.
                let newest = days.first().map(|(day, _)| day.clone());
                if self.day.is_none()
                    && let Some(day) = newest.clone()
                {
                    self.asked.push(Ask::Day(day.clone()));
                    self.day = Some(day);
                }
                if self.from.is_empty() {
                    self.from = newest.clone().unwrap_or_default();
                    self.to = newest.unwrap_or_default();
                }
                self.days = days;
                self.usage = Some(usage);
            }
            Reply::Day(day, Ok((lines, tail))) => {
                if self.day.as_deref() == Some(day.as_str()) {
                    self.view.learn(&lines);
                    self.lines = lines;
                    self.tail = Some(tail);
                    self.day_selection = None;
                    self.generation += 1;
                }
            }
            Reply::More(day, from, read) => {
                self.following = false;
                let ours =
                    self.day.as_deref() == Some(day.as_str()) && self.tail.as_ref() == Some(&from);
                match read {
                    Ok((lines, tail)) if ours => {
                        if !lines.is_empty() {
                            self.view.learn(&lines);
                            self.lines.extend(lines);
                            self.generation += 1;
                        }
                        self.tail = Some(tail);
                    }
                    Err(why) if ours => self.said = Some(why),
                    // Read from before the day was read again, or another day.
                    _ => {}
                }
            }
            // A search asked before the last one, answering late.
            Reply::Found(search, _, _) if self.searched.as_ref() != Some(&search) => {}
            Reply::Found(_, further, Ok(page)) => {
                self.view.learn(&page.entries);
                match &mut self.found {
                    Some(found) if further => {
                        found.entries.extend(page.entries);
                        found.resume = page.resume;
                    }
                    _ => {
                        self.found = Some(page);
                        self.context = None;
                        self.found_selection = None;
                    }
                }
                self.generation += 1;
            }
            // Lines around a result no longer picked.
            Reply::Around(hit, _)
                if self
                    .context
                    .as_ref()
                    .is_none_or(|context| context.hit != hit) => {}
            Reply::Around(_, Ok(Some((lines, at)))) => {
                if let Some(context) = &mut self.context {
                    context.heard(lines, at);
                }
            }
            Reply::Around(hit, Ok(None)) => {
                self.said = Some(format!("That line is no longer in {}'s log.", hit.day));
            }
            Reply::Exported(Ok(done)) => {
                self.said = Some(format!(
                    "{} lines from {} days written to {}",
                    done.lines,
                    done.days,
                    done.path.display()
                ));
            }
            Reply::Days(Err(why))
            | Reply::Day(_, Err(why))
            | Reply::Found(_, _, Err(why))
            | Reply::Around(_, Err(why))
            | Reply::Exported(Err(why)) => self.said = Some(why),
        }
    }

    /// Closed: what it read is let go, a day of lines can be tens of
    /// megabytes, and nothing is asked until it opens again ([`Self::reopen`]):
    /// a read answered while it is closed would wait in its inbox, unseen,
    /// as big as the day it read.
    pub(crate) fn close(&mut self) {
        self.open = false;
        self.lines = Vec::new();
        self.found = None;
        self.searched = None;
        self.context = None;
        self.tail = None;
        self.following = false;
        self.day_selection = None;
        self.found_selection = None;
        self.day_rows = super::view::Filtered::default();
        self.found_rows = super::view::Filtered::default();
        self.matches = super::find::Matches::default();
        self.generation += 1;
    }

    /// Opened again: its days and the day it showed, read again.
    pub(crate) fn reopen(&mut self) {
        if self.open {
            return;
        }
        self.open = true;
        self.asked.push(Ask::Days);
        if let Some(day) = self.day.clone() {
            self.asked.push(Ask::Day(day));
        }
    }

    /// The folder this character's log is in.
    pub(crate) fn folder(&self) -> PathBuf {
        writer::dir(&writer::root(), &self.character)
    }
}

/// Seconds between reads of today as it is played.
const POLL: f64 = 1.0;

/// Open `folder` in the system's file browser. What it cannot is said.
pub(crate) fn open_folder(folder: &Path) -> Result<(), String> {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    std::process::Command::new(program)
        .arg(folder)
        .spawn()
        .map(drop)
        .map_err(|e| format!("{program} could not open {}: {e}", folder.display()))
}

/// The menu of the line right-clicked in a list, `pointed` among `rows`,
/// when it is a line of the game's a rule can sort.
pub(super) fn menu_for(
    rows: super::view::Rows<'_>,
    pointed: Option<(usize, egui::Pos2)>,
) -> Option<LineMenu> {
    let (row, at) = pointed?;
    let (entry, _) = rows.get(row)?;
    sortable(&entry.stream)?;
    Some(LineMenu {
        entry: entry.clone(),
        at,
    })
}

/// The stream the game sent a line tagged `tag` to, when it is one a rule
/// can sort: not a command, Hydra's own word or a readout.
pub(super) fn sortable(tag: &str) -> Option<&str> {
    use hydra_session::player_log::{COMMANDS, NOTICES, READOUTS};
    let source = tag.split('/').next().unwrap_or(tag);
    (source != COMMANDS && source != NOTICES && !READOUTS.contains(&source)).then_some(source)
}
