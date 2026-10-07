//! The reading view: a line's class, the presets, and *Dedup*. None of it
//! changes what is read or written.

use std::collections::BTreeMap;

use hydra_session::player_log::reader::Entry;

/// The class of a tag: its last part. `main/combat` is `combat`.
#[must_use]
pub(crate) fn class(tag: &str) -> &str {
    tag.rsplit('/').next().unwrap_or(tag)
}

/// A preset: which classes it ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preset {
    /// Every class.
    Everything,
    /// Only what our definitions called combat.
    Combat,
    /// What people said.
    Social,
    /// Everything but combat and the room's comings and goings.
    Quiet,
}

impl Preset {
    /// Every preset, in the order the window offers them.
    pub(crate) const ALL: [Preset; 4] = [
        Preset::Everything,
        Preset::Combat,
        Preset::Social,
        Preset::Quiet,
    ];

    /// What the button says.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Preset::Everything => "Everything",
            Preset::Combat => "Combat",
            Preset::Social => "Social",
            Preset::Quiet => "Quiet",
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
        }
    }
}

/// One line as the window shows it: the line, and how many times it came in
/// a row when *Dedup* folded it.
pub(crate) type Shown<'a> = (&'a Entry, usize);

/// The lines of `entries` whose class `ticked` ticks (a class it has not
/// heard of is shown), folded when `dedup` says.
/// As the places of those lines in `entries`, and their counts.
fn rows(entries: &[Entry], ticked: &BTreeMap<String, bool>, dedup: bool) -> Vec<(usize, usize)> {
    let mut rows: Vec<(usize, usize)> = Vec::new();
    for (at, entry) in entries.iter().enumerate() {
        if !ticked.get(class(&entry.stream)).copied().unwrap_or(true) {
            continue;
        }
        if dedup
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

/// What [`rows`] keeps of some lines, kept from frame to frame until the
/// lines or the filters change: a whole day is thousands of lines, and
/// sifting them every frame is most of the window's work.
#[derive(Debug, Default)]
pub(crate) struct Filtered {
    /// The lines' generation, the classes ticked and *Dedup*, as sifted.
    key: Option<(u64, BTreeMap<String, bool>, bool)>,
    rows: Vec<(usize, usize)>,
}

impl Filtered {
    /// The lines of `entries` shown, the `generation`th set of them: sifted again
    /// only when that or the filters changed. A view over the rows kept, so
    /// a frame that draws a few of a day's lines copies none of the rest.
    pub(crate) fn of<'a>(
        &'a mut self,
        entries: &'a [Entry],
        generation: u64,
        ticked: &BTreeMap<String, bool>,
        dedup: bool,
    ) -> Rows<'a> {
        let fresh = self
            .key
            .as_ref()
            .is_some_and(|(at, was, then)| *at == generation && was == ticked && *then == dedup);
        if !fresh {
            self.rows = rows(entries, ticked, dedup);
            self.key = Some((generation, ticked.clone(), dedup));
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
