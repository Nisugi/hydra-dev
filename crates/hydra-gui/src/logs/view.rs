//! The reading view: a line's class, the presets, the senders, *Dedup*,
//! and which parts of a line are shown. None of it changes what is read or
//! written.

use std::collections::BTreeMap;

use hydra_session::player_log::reader::{Entry, Parts, Streams};
use hydra_session::player_log::sender;
use serde::{Deserialize, Serialize};

pub(crate) use hydra_session::player_log::class;

/// A preset: which classes it ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Preset {
    /// Every class.
    Everything,
    /// Only what our definitions called combat.
    Combat,
    /// What people said.
    Social,
    /// Everything but combat and the room's comings and goings.
    Quiet,
    /// Only what was sent: every command, whoever sent it.
    Commands,
}

impl Preset {
    /// Every preset, in the order the window offers them.
    pub(crate) const ALL: [Preset; 5] = [
        Preset::Everything,
        Preset::Combat,
        Preset::Social,
        Preset::Quiet,
        Preset::Commands,
    ];

    /// What the button says.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Preset::Everything => "Everything",
            Preset::Combat => "Combat",
            Preset::Social => "Social",
            Preset::Quiet => "Quiet",
            Preset::Commands => "Commands",
        }
    }

    /// Whether this preset ticks `class`.
    pub(crate) fn ticks(self, class: &str) -> bool {
        /// Where people talk: the game's streams for it.
        const SOCIAL: &[&str] = &["thoughts", "speech", "whispers", "talk", "ooc"];
        /// The noise a quiet read leaves out, beside combat.
        const NOISE: &[&str] = &[
            "combat",
            "atmospherics",
            "arrivals",
            "logons",
            "death",
            "deaths",
        ];
        match self {
            Preset::Everything => true,
            Preset::Combat => class == "combat",
            Preset::Social => SOCIAL.contains(&class),
            Preset::Quiet => !NOISE.contains(&class),
            Preset::Commands => class == hydra_session::player_log::COMMANDS,
        }
    }
}

/// Which parts of a line are shown before and in its text, and written
/// before it by an export: each on unless turned off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each part of a line shown or not on its own, as the player ticks it"
)]
pub(crate) struct Show {
    /// When it was written.
    pub(crate) time: bool,
    /// Its class, or its tag in an export.
    pub(crate) class: bool,
    /// Who sent a command.
    pub(crate) sender: bool,
    /// Its links, drawn as the story draws them; plain text when off. An
    /// export never writes them.
    pub(crate) links: bool,
    /// The highlights, as the story paints them: a line coloured as its
    /// rules colour it, and one a rule hides left out. Every line plain
    /// when off. An export never writes them.
    pub(crate) highlights: bool,
}

impl Default for Show {
    fn default() -> Self {
        Self {
            time: true,
            class: true,
            sender: true,
            links: true,
            highlights: true,
        }
    }
}

/// What a log window shows: the classes and senders ticked, the preset
/// last chosen, *Dedup*, and the parts of a line shown. Kept between
/// openings, one for every character's window ([`super::Remembered`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct View {
    /// The classes seen, each ticked or not.
    pub(crate) ticked: BTreeMap<String, bool>,
    /// The senders seen, each ticked or not: a command from one not ticked
    /// is not shown.
    pub(crate) senders: BTreeMap<String, bool>,
    /// The preset last chosen: a class first seen is ticked as it says, and
    /// ticked when none was chosen.
    pub(crate) preset: Option<Preset>,
    pub(crate) dedup: bool,
    pub(crate) show: Show,
}

impl View {
    /// Each class and sender these lines hold that was not seen, ticked as
    /// the preset last chosen says.
    pub(crate) fn learn(&mut self, lines: &[Entry]) {
        let preset = self.preset;
        for entry in lines {
            let class = class(&entry.stream);
            if !self.ticked.contains_key(class) {
                let on = preset.is_none_or(|preset| preset.ticks(class));
                self.ticked.insert(class.to_owned(), on);
            }
            if let Some(sender) = sender(&entry.stream)
                && !self.senders.contains_key(sender)
            {
                self.senders.insert(sender.to_owned(), true);
            }
        }
    }

    /// Tick what `preset` ticks, and nothing else; the classes seen later
    /// are ticked as it says.
    pub(crate) fn preset(&mut self, preset: Preset) {
        for (class, on) in &mut self.ticked {
            *on = preset.ticks(class);
        }
        self.preset = Some(preset);
    }

    /// Whether `entry` is shown: its class ticked, and its sender if it is a
    /// command (a class or sender not seen is).
    pub(crate) fn shows(&self, entry: &Entry) -> bool {
        let ticked =
            |seen: &BTreeMap<String, bool>, name: &str| seen.get(name).copied().unwrap_or(true);
        ticked(&self.ticked, class(&entry.stream))
            && sender(&entry.stream).is_none_or(|sender| ticked(&self.senders, sender))
    }

    /// The tags an export writes: the classes ticked, when any is not, and
    /// no command of a sender not ticked.
    pub(crate) fn export_streams(&self) -> Streams {
        let streams = if self.ticked.values().all(|on| *on) {
            Streams::all()
        } else {
            Streams::classes(
                self.ticked
                    .iter()
                    .filter(|(_, on)| **on)
                    .map(|(class, _)| class.clone()),
            )
        };
        let unticked: Vec<String> = self
            .senders
            .iter()
            .filter(|(_, on)| !**on)
            .map(|(sender, _)| sender.clone())
            .collect();
        if unticked.is_empty() {
            streams
        } else {
            streams.without_senders(unticked)
        }
    }

    /// The parts of each line an export writes, as the window shows them.
    pub(crate) const fn parts(&self) -> Parts {
        Parts {
            time: self.show.time,
            tag: self.show.class,
            sender: self.show.sender,
        }
    }
}

/// One line as the window shows it: the line, and how many times it came in
/// a row when *Dedup* folded it.
pub(crate) type Shown<'a> = (&'a Entry, usize);

/// The highlights a window paints and hides by: the character's, as the
/// board has them now, and the generation they are.
pub(crate) type Highlights<'a> = Option<(u64, &'a hydra_ui::highlight::Matcher)>;

/// Whether a highlight hides `entry`, as the story would hide it: by its
/// words alone, no condition acting.
fn hidden(entry: &Entry, highlights: Highlights<'_>) -> bool {
    highlights.is_some_and(|(_, matcher)| {
        matcher
            .respond(&[hydra_ui::StyledRun::plain(&entry.text)])
            .squelched
    })
}

/// The lines of `entries` that `view` shows, folded when it says, and none
/// `highlights` hides. As the places of those lines in `entries`, and
/// their counts.
fn rows(entries: &[Entry], view: &View, highlights: Highlights<'_>) -> Vec<(usize, usize)> {
    let mut rows: Vec<(usize, usize)> = Vec::new();
    for (at, entry) in entries.iter().enumerate() {
        if !view.shows(entry) || hidden(entry, highlights) {
            continue;
        }
        // A blank line is the game's spacing, never a repeat.
        if view.dedup
            && !entry.text.is_empty()
            && let Some((last, count)) = rows.last_mut()
            && entries[*last].stream == entry.stream
            && entries[*last].text == entry.text
        {
            *count += 1;
            continue;
        }
        rows.push((at, 1));
    }
    rows
}

/// What sifts the lines: the classes and senders ticked, *Dedup*, and the
/// generation of the highlights hiding lines, when they do.
type Sift = (
    BTreeMap<String, bool>,
    BTreeMap<String, bool>,
    bool,
    Option<u64>,
);

/// What [`rows`] keeps of some lines, kept from frame to frame until the
/// lines or the filters change: a whole day is thousands of lines, and
/// sifting them every frame is most of the window's work.
#[derive(Debug, Default)]
pub(crate) struct Filtered {
    /// The lines' generation, and what sifted them.
    key: Option<(u64, Sift)>,
    rows: Vec<(usize, usize)>,
}

impl Filtered {
    /// The lines of `entries` shown, the `generation`th set of them, none
    /// `highlights` hides: sifted again only when that, the filters or the
    /// highlights changed. A view over the rows kept, so a frame that draws
    /// a few of a day's lines copies none of the rest.
    pub(crate) fn of<'a>(
        &'a mut self,
        entries: &'a [Entry],
        generation: u64,
        view: &View,
        highlights: Highlights<'_>,
    ) -> Rows<'a> {
        let hiding = highlights.map(|(generation, _)| generation);
        let fresh = self
            .key
            .as_ref()
            .is_some_and(|(at, (ticked, senders, dedup, by))| {
                *at == generation
                    && *ticked == view.ticked
                    && *senders == view.senders
                    && *dedup == view.dedup
                    && *by == hiding
            });
        if !fresh {
            self.rows = rows(entries, view, highlights);
            self.key = Some((
                generation,
                (
                    view.ticked.clone(),
                    view.senders.clone(),
                    view.dedup,
                    hiding,
                ),
            ));
        }
        Rows {
            entries,
            rows: &self.rows,
        }
    }
}

/// The lines shown, as [`Filtered::of`] kept them: each an entry and the
/// times it came in a row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rows<'a> {
    entries: &'a [Entry],
    rows: &'a [(usize, usize)],
}

impl<'a> Rows<'a> {
    /// `rows` of `entries`: each a place among them and how many it holds.
    pub(crate) const fn new(entries: &'a [Entry], rows: &'a [(usize, usize)]) -> Self {
        Self { entries, rows }
    }

    /// The row the `index`th of the entries is shown in: its own, or the one
    /// *Dedup* folded it into; `None` when the filters leave it out.
    pub(crate) fn row_of(&self, index: usize) -> Option<usize> {
        let row = self
            .rows
            .partition_point(|(at, _)| *at <= index)
            .checked_sub(1)?;
        let (at, count) = *self.rows.get(row)?;
        let (shown, one) = (self.entries.get(at)?, self.entries.get(index)?);
        let folded = count > 1 && shown.stream == one.stream && shown.text == one.text;
        (at == index || folded).then_some(row)
    }

    /// The place among the entries of the `row`th line shown.
    pub(crate) fn index(&self, row: usize) -> Option<usize> {
        self.rows.get(row).map(|(at, _)| *at)
    }

    /// How many lines are shown.
    pub(crate) const fn len(&self) -> usize {
        self.rows.len()
    }

    /// The `index`th line shown.
    pub(crate) fn get(&self, index: usize) -> Option<Shown<'a>> {
        let &(at, count) = self.rows.get(index)?;
        Some((self.entries.get(at)?, count))
    }
}
