//! A result looked at closer. Picked, the lines around it are shown in a
//! panel under the results as they were written, every class: what was
//! around it is what happened, whatever the filters show. *More* shows more
//! each side. *Show in day* takes *Recent* to its day and to the line
//! itself, marked, and Find there carries on from it.
//!
//! The results are grouped by day, a heading above each day's.

use hydra_session::player_log::reader::Entry;

use super::read::Hit;
use super::view::Rows;

/// Lines a click on *More* shows, each side; and how many show at first.
pub(crate) const STEP: usize = 5;

/// Lines read each side of a result at a time: *More* reads again only
/// past them.
pub(crate) const READ: usize = 50;

/// The panel under the results: the lines around the one picked.
#[derive(Debug)]
pub(crate) struct Context {
    pub(crate) hit: Hit,
    /// Lines shown each side of it.
    radius: usize,
    /// Lines asked for each side of it.
    pub(crate) asked: usize,
    /// The lines read around it, and where it is among them; `None` until
    /// read.
    read: Option<(Vec<Entry>, usize)>,
    /// Each line read, one row each: the panel filters none.
    rows: Vec<(usize, usize)>,
    /// The panel is to be brought to it.
    pub(crate) go: bool,
}

impl Context {
    /// The panel for `hit`, its lines asked for.
    pub(crate) const fn new(hit: Hit) -> Self {
        Self {
            hit,
            radius: STEP,
            asked: READ,
            read: None,
            rows: Vec::new(),
            go: false,
        }
    }

    /// The lines read around it, and where it is among them.
    pub(crate) fn heard(&mut self, lines: Vec<Entry>, at: usize) {
        self.rows = (0..lines.len()).map(|row| (row, 1)).collect();
        self.read = Some((lines, at));
        self.go = true;
    }

    /// The lines shown, as many each side of it as asked and its day
    /// holds, and its row among them; `None` until they are read.
    pub(crate) fn shown(&self) -> Option<(Rows<'_>, usize)> {
        let (lines, at) = self.read.as_ref()?;
        let first = at.saturating_sub(self.radius);
        let last = at
            .saturating_add(self.radius)
            .min(lines.len().checked_sub(1)?);
        let window = lines.get(first..=last)?;
        let rows = self.rows.get(..window.len())?;
        Some((Rows::new(window, rows), at - first))
    }

    /// [`STEP`] more lines each side: whether they must be read first, its
    /// day holding more than was read.
    pub(crate) fn widen(&mut self) -> bool {
        self.radius += STEP;
        let whole_day = self
            .read
            .as_ref()
            .is_some_and(|(lines, at)| *at < self.asked && lines.len() - at <= self.asked);
        if self.radius > self.asked && !whole_day {
            self.asked = self.radius + READ;
            return true;
        }
        false
    }
}

/// The line *Show in day* went to, marked in *Recent*.
#[derive(Debug)]
pub(crate) struct Spot {
    pub(crate) hit: Hit,
    /// Where it is among the day's lines, as found in their `generation`th
    /// set: `None` when they do not hold it.
    place: Option<(u64, Option<usize>)>,
    /// The list is to be brought to it.
    go: bool,
}

impl Spot {
    /// The line `hit`, the list to be brought to it.
    pub(crate) const fn new(hit: Hit) -> Self {
        Self {
            hit,
            place: None,
            go: true,
        }
    }

    /// Its row among `rows`, those shown of `entries`, the `generation`th
    /// lines; and whether the list is to be brought to it, said once.
    /// `None` until its day is read, or when the filters leave it out.
    pub(crate) fn row(
        &mut self,
        entries: &[Entry],
        rows: Rows<'_>,
        generation: u64,
    ) -> Option<(usize, bool)> {
        if self.place.is_none_or(|(at, _)| at != generation) {
            let index = entries.iter().position(|entry| self.hit.is(entry));
            self.place = Some((generation, index));
        }
        let index = self.place.and_then(|(_, index)| index)?;
        let row = rows.row_of(index)?;
        Some((row, std::mem::take(&mut self.go)))
    }

    /// Whether its day holds it and the filters leave it out: with no row.
    pub(crate) fn left_out(&self, row: Option<(usize, bool)>) -> bool {
        row.is_none() && self.place.is_some_and(|(_, index)| index.is_some())
    }
}

/// One day's results: a heading above them.
#[derive(Debug)]
pub(crate) struct Group {
    pub(crate) day: String,
    /// Its heading's place in the list.
    start: usize,
    /// Its first row.
    row: usize,
    /// How many rows it has.
    pub(crate) count: usize,
}

/// The days `rows` span, in their order, each with its rows.
pub(crate) fn groups(rows: Rows<'_>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for row in 0..rows.len() {
        let Some((entry, _)) = rows.get(row) else {
            continue;
        };
        match groups.last_mut() {
            Some(group) if group.day == entry.day => group.count += 1,
            _ => {
                let start = row + groups.len();
                groups.push(Group {
                    day: entry.day.clone(),
                    start,
                    row,
                    count: 1,
                });
            }
        }
    }
    groups
}

/// What a place in a list holds: a day's heading, or a row.
pub(crate) enum Item<'a> {
    Day(&'a Group),
    Row(usize),
}

/// What the list's `place`th place holds, a heading above each of `groups`
/// (none, and every place is a row).
pub(crate) fn item(groups: &[Group], place: usize) -> Item<'_> {
    let Some(at) = groups
        .partition_point(|group| group.start <= place)
        .checked_sub(1)
    else {
        return Item::Row(place);
    };
    let group = &groups[at];
    if place == group.start {
        Item::Day(group)
    } else {
        Item::Row(group.row + place - group.start - 1)
    }
}

/// The place in the list of `row`, a heading above each of `groups`.
pub(crate) fn place_of(groups: &[Group], row: usize) -> usize {
    row + groups.partition_point(|group| group.row <= row)
}
