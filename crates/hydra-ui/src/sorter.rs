//! The sorter: a container look shown as its contents by item type.
//!
//! A look such as
//!
//! ```text
//! In the mahogany box you see a bright gold ingot, some silver coins, a smooth amber wand, a piece of brown jade, a steel lockpick, a pinch of electrum dust and a tar black tourmaline.
//! ```
//!
//! is shown as
//!
//! ```text
//! In the mahogany box:
//! valuable (1): a bright gold ingot
//! other (1): some silver coins
//! wand (1): a smooth amber wand
//! gem (3): a pinch of electrum dust, a piece of brown jade, a tar black tourmaline
//! lockpick (1): a steel lockpick
//! ```
//!
//! or, given a width, each type's label on a line of its own and its items
//! under it in columns that fit the width.
//!
//! The look carries every item as an `<a exist= noun=>` link, so the line is
//! what is sorted, and each item keeps its link. The look leaves out what
//! the game says after an item's name (`a pair of heavy pewter earrings with
//! a cluster of jasper accents`); the `<inv>` lines the game sends before it
//! have it, and [`Listed`] keeps it for the look that follows.
//!
//! - **What is a look:** a line starting `In the ` or `On the ` with
//!   ` you see `, or `Peering into ` with `you see `, and never one naming
//!   both an `In the` and an `On the` ([`is_container_look`]). The first
//!   object link is the container; the rest are the items.
//! - **Only a whole list is sorted:** after the container ` you see ` and an
//!   article; between items `, ` or ` and ` and an article; after the last a
//!   `.` that ends the line. Any other shape is shown as it came: the herb
//!   kit's look goes on past its list (`The kit contains DOSEs of ...`), and
//!   sorting it would lose the doses. Text after an item's link that is not
//!   a sentence stays with the item: `leather journal embossed with a
//!   peacock feather`.
//! - **The type** is every type the item's noun and name have
//!   ([`classify`]), joined by commas, or `other`. Types join in name order.
//! - **Names:** each item whole, as the `<inv>` lines say it: its article,
//!   its name, and what follows the name; or, with long names off, its name
//!   alone and what the look says after it. An item `containing` something
//!   says it in brackets, `a glass vial (some red liquid)`; a crystalline
//!   flask is named by what it holds.
//! - **Order:** types as first seen; within one, items by the last word of
//!   the whole name; the same item twice is one, with its count.

use std::collections::HashMap;

use hydra_model::state::gameobj::classify;
use hydra_protocol::Frame;
use hydra_protocol::frame::LinkKind;

use crate::{RunLink, StyledRun};

/// The type of an item the data does not type.
const OTHER: &str = "other";

/// Runs a line may have and still be sorted; past it the line is shown as
/// it came. The longest look in a month of play named 108 items, 217 runs.
pub const MAX_SORTED_RUNS: usize = 1024;

/// Spaces between two columns, and kept free at the width's edge.
const GUTTER: usize = 8;

/// The indent of a column's line.
const INDENT: &str = "    ";

/// A character's settings file's `sorter` section (`.sorter`, the General
/// page): whether its looks are sorted, in columns how wide, and with each
/// thing's long name or its short one.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Sorting {
    /// Sorted; off when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// The width columns fit, in characters; none or 0, a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    /// Each thing named long, its article and what follows its name
    /// (`a pair of heavy pewter earrings with a cluster of jasper accents`);
    /// off, short, its name alone (`pair of heavy pewter earrings`). Long
    /// when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_names: Option<bool>,
}

impl Sorting {
    /// The section's name in the settings file.
    pub const SECTION: &str = "sorter";

    /// How looks are sorted; `None` while off.
    #[must_use]
    pub fn sorted(&self) -> Option<Sorted> {
        self.enabled.unwrap_or(false).then_some(Sorted {
            layout: match self.width {
                Some(width) if width > 0 => Layout::Columns(width),
                _ => Layout::List,
            },
            long_names: self.long_names.unwrap_or(true),
        })
    }
}

/// How a look is sorted, while the sorter is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sorted {
    /// As a list, or in columns.
    pub layout: Layout,
    /// Each thing by its long name ([`Sorting::long_names`]).
    pub long_names: bool,
}

/// How a sorted look lays out each type's items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// On the type's line, `, ` between.
    List,
    /// Under the type's label, in columns that fit this many characters.
    Columns(u16),
}

impl Layout {
    /// The width [`sort`] fits columns to; `None`, a list.
    #[must_use]
    pub const fn width(self) -> Option<u16> {
        match self {
            Self::List => None,
            Self::Columns(width) => Some(width),
        }
    }
}

/// Whether `text`, a story line's plain text, is a container look: a cheap
/// first test, [`sort`] also requires a whole list.
#[must_use]
pub fn is_container_look(text: &str) -> bool {
    let sees = text.contains(" you see ");
    let in_form = text.starts_with("In the ") && sees;
    let on_form = text.starts_with("On the ") && sees;
    let peering = text.starts_with("Peering into ") && text.contains("you see ");
    if !(in_form || on_form || peering) {
        return false;
    }
    !(text.contains("In the ") && text.contains("On the "))
}

/// Items past this many kept are dropped, all of them: a listing that big
/// never came with one look.
const MOST_LISTED: usize = 4096;

/// What the game's `<inv>` lines say around each item's name, by its
/// `exist` id: `a` before `pair of heavy pewter earrings`, `with a cluster
/// of jasper accents` after. A look's container is emptied (`<clearContainer>`)
/// and listed again just before the look, so each emptying starts afresh.
#[derive(Clone, Debug, Default)]
pub struct Listed {
    words: HashMap<String, Around>,
}

/// The prose either side of one item's name, trimmed; `None` when blank.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Around {
    before: Option<String>,
    after: Option<String>,
}

impl Listed {
    /// Take `frame`'s listing, if it is one.
    pub fn hear(&mut self, frame: &Frame) {
        match frame {
            Frame::ClearContainer { .. } => self.words.clear(),
            Frame::ContainerItem { content, .. } => {
                if self.words.len() > MOST_LISTED {
                    self.words.clear();
                }
                let runs = &content.runs;
                for (index, run) in runs.iter().enumerate() {
                    let Some(LinkKind::Exist { id, .. }) = run.link.as_ref().map(|link| &link.kind)
                    else {
                        continue;
                    };
                    let prose = |at: Option<usize>| {
                        let run = runs.get(at?)?;
                        let trimmed = run.text.trim();
                        (run.link.is_none() && !trimmed.is_empty()).then(|| trimmed.to_owned())
                    };
                    self.words.insert(
                        id.clone(),
                        Around {
                            before: prose(index.checked_sub(1)),
                            after: prose(Some(index + 1)),
                        },
                    );
                }
            }
            _ => {}
        }
    }

    fn around(&self, run: &StyledRun) -> Option<&Around> {
        match &run.link {
            Some(RunLink::Object { exist, .. }) => self.words.get(exist),
            _ => None,
        }
    }
}

/// One distinct item of a type.
struct Entry {
    /// Its name and trailing text, lowercased: what makes two the same.
    key: String,
    /// The last word of its name, lowercased: the order within a type.
    last_word: String,
    count: usize,
    /// Its runs as shown, its link kept.
    runs: Vec<StyledRun>,
}

impl Entry {
    /// Its text as shown, without its count.
    fn text(&self) -> String {
        text(&self.runs)
    }
}

/// A type and its items, in first-seen order.
struct Bucket {
    category: String,
    entries: Vec<Entry>,
}

/// The lines a container look is shown as when sorted: a header, then each
/// type's items, as a list or, given `width` in characters, in columns.
/// Given `listing`, each item is named long, as it says, or as the look
/// does where it says nothing; without, short, its name and the look's own
/// text after it. `None` when `line` is not a look, or not a whole list.
#[must_use]
pub fn sort(
    line: &[StyledRun],
    width: Option<u16>,
    listing: Option<&Listed>,
) -> Option<Vec<Vec<StyledRun>>> {
    if line.len() > MAX_SORTED_RUNS || !is_container_look(&text(line)) {
        return None;
    }
    let (gaps, objects) = cut(line);
    let (container, items) = objects.split_first()?;
    if items.is_empty() {
        return None;
    }
    let opening = text(&gaps[1]);
    if !matches!(strip_article(&opening), " you see " | ", you see ") {
        return None;
    }
    let mut buckets: Vec<Bucket> = Vec::new();
    // What the look says after its list -- a kit's doses and tinctures --
    // kept, to stand on its own line after the sorted one, as the game's
    // own sorted view puts it.
    let mut after_list: Vec<StyledRun> = Vec::new();
    // The list's last item: the first whose words after it end the
    // sentence. A specialized container -- a survivalist's kit -- goes on
    // past it about what it holds in its own way, its herbs linked, and
    // those links are not items of the list.
    let last = (0..items.len())
        .find(|&index| index + 1 == items.len() || text(&gaps[index + 2]).contains('.'))?;
    for (index, item) in items.iter().enumerate().take(last + 1) {
        // The gap after this item: another item follows it, or the list ends.
        let after = &gaps[index + 2];
        let after_text = text(after);
        let tail_len = if index < last {
            tail_before_separator(&after_text)?
        } else {
            let end = after_text.find('.')?;
            after_list = trailing(after, end + 1);
            for (more, (_, run)) in items.iter().enumerate().skip(last + 1) {
                after_list.push((*run).clone());
                after_list.extend(gaps[more + 2].iter().cloned());
            }
            if after_list.iter().all(|run| run.text.trim().is_empty()) {
                after_list.clear();
            }
            end
        };
        if after_text[..tail_len].contains('.') {
            return None;
        }
        let around = listing.and_then(|listing| listing.around(item.1));
        let before = listing.and_then(|_| {
            around
                .and_then(|around| around.before.clone())
                .or_else(|| article(&text(&gaps[index + 1])).map(str::to_owned))
        });
        let tail = match around.and_then(|around| around.after.as_ref()) {
            Some(said) => vec![StyledRun::plain(&format!(" {said}"))],
            None => leading(after, tail_len),
        };
        file(&mut buckets, *item, before.as_deref(), tail);
    }
    let mut header = gaps[0].clone();
    header.push(container.1.clone());
    header.push(StyledRun::plain(":"));
    let mut lines = vec![header];
    for bucket in &mut buckets {
        bucket.entries.sort_by(|a, b| a.last_word.cmp(&b.last_word));
    }
    match width {
        Some(width) => columns(&mut lines, buckets, usize::from(width)),
        None => listed(&mut lines, buckets),
    }
    if !after_list.is_empty() {
        // Set in by two, as the game sets it.
        let mut line = vec![StyledRun::plain("  ")];
        if let Some(first) = after_list.first_mut() {
            first.text = first.text.trim_start().to_owned();
        }
        line.extend(after_list.into_iter().filter(|run| !run.text.is_empty()));
        lines.push(line);
    }
    Some(lines)
}

/// The noun of the object `run` links to, if it links to one.
fn noun(run: &StyledRun) -> Option<&str> {
    match &run.link {
        Some(RunLink::Object { noun, .. }) => Some(noun.as_str()),
        _ => None,
    }
}

/// `runs` cut at their objects: `gaps[k]` is the text before `objects[k]`,
/// the last gap the text after the last object, so there is one more gap
/// than objects. One run is one object.
fn cut(runs: &[StyledRun]) -> (Vec<Vec<StyledRun>>, Vec<(&str, &StyledRun)>) {
    let mut gaps: Vec<Vec<StyledRun>> = vec![Vec::new()];
    let mut objects = Vec::new();
    for run in runs {
        if let Some(noun) = noun(run) {
            objects.push((noun, run));
            gaps.push(Vec::new());
        } else if let Some(gap) = gaps.last_mut() {
            gap.push(run.clone());
        }
    }
    (gaps, objects)
}

/// File one item, with its article and its own trailing text, under its
/// type.
fn file(
    buckets: &mut Vec<Bucket>,
    (noun, run): (&str, &StyledRun),
    before: Option<&str>,
    tail: Vec<StyledRun>,
) {
    let name = run.text.trim();
    let types = classify(noun, name).types;
    let category = if types.is_empty() {
        OTHER.to_owned()
    } else {
        types.into_iter().collect::<Vec<_>>().join(",")
    };
    let runs = named(before, run, tail);
    let whole = text(&runs);
    let key = whole.to_lowercase();
    let index = if let Some(found) = buckets.iter().position(|b| b.category == category) {
        found
    } else {
        buckets.push(Bucket {
            category,
            entries: Vec::new(),
        });
        buckets.len() - 1
    };
    let entries = &mut buckets[index].entries;
    if let Some(entry) = entries.iter_mut().find(|entry| entry.key == key) {
        entry.count += 1;
        return;
    }
    entries.push(Entry {
        key,
        last_word: whole
            .trim_end()
            .rsplit(' ')
            .next()
            .unwrap_or_default()
            .to_lowercase(),
        count: 1,
        runs,
    });
}

/// An item's runs as shown: its article, its link, then its own text, with
/// what it holds in brackets, or, for a crystalline flask, what it holds as
/// its name and no article.
fn named(before: Option<&str>, run: &StyledRun, mut tail: Vec<StyledRun>) -> Vec<StyledRun> {
    const FLASK: &str = "crystalline flask";
    let mut link = run.clone();
    let mut flask = false;
    let tail_text = text(&tail);
    if let Some(held) = tail_text.strip_prefix(" containing ") {
        if link.text.trim_end().ends_with(FLASK) {
            held.clone_into(&mut link.text);
            tail.clear();
            flask = true;
        } else {
            tail = vec![StyledRun::plain(&format!(" ({held})"))];
        }
    } else if let Some((name, held)) = link.text.split_once(" containing ") {
        flask = name.ends_with(FLASK);
        link.text = if flask {
            held.to_owned()
        } else {
            format!("{name} ({held})")
        };
    }
    let mut runs = Vec::new();
    if let Some(before) = before.filter(|_| !flask) {
        runs.push(StyledRun::plain(&format!("{before} ")));
    }
    runs.push(link);
    runs.extend(tail);
    runs
}

/// The bold label of a type: `gem (3):`.
fn label(bucket: &Bucket) -> StyledRun {
    let total: usize = bucket.entries.iter().map(|entry| entry.count).sum();
    StyledRun {
        text: format!("{} ({total}):", bucket.category),
        bold: true,
        ..StyledRun::default()
    }
}

/// An entry's count, after a duplicate: ` (2)`.
fn counted(entry: &Entry) -> String {
    if entry.count > 1 {
        format!(" ({})", entry.count)
    } else {
        String::new()
    }
}

/// Each type on a line: its label, then its items, `, ` between, `.` after.
fn listed(lines: &mut Vec<Vec<StyledRun>>, buckets: Vec<Bucket>) {
    for bucket in buckets {
        let mut line = vec![label(&bucket), StyledRun::plain(" ")];
        for (index, entry) in bucket.entries.iter().enumerate() {
            if index > 0 {
                line.push(StyledRun::plain(", "));
            }
            line.extend(entry.runs.iter().cloned());
            let count = counted(entry);
            if !count.is_empty() {
                line.push(StyledRun::plain(&count));
            }
        }
        line.push(StyledRun::plain("."));
        lines.push(line);
    }
}

/// Each type's label on a line, its items under it in as many columns as
/// fit `width` characters, down each column first, then a blank line.
fn columns(lines: &mut Vec<Vec<StyledRun>>, buckets: Vec<Bucket>, width: usize) {
    for bucket in buckets {
        lines.push(vec![label(&bucket)]);
        let names: Vec<usize> = bucket
            .entries
            .iter()
            .map(|entry| entry.text().chars().count())
            .collect();
        let count = column_count(&names, width);
        let rows = bucket.entries.len().div_ceil(count);
        let columns: Vec<&[Entry]> = bucket.entries.chunks(rows.max(1)).collect();
        let widths: Vec<usize> = columns
            .iter()
            .map(|column| {
                column
                    .iter()
                    .map(|entry| entry.text().chars().count())
                    .max()
                    .unwrap_or_default()
            })
            .collect();
        for row in 0..rows {
            let mut line = vec![mono(INDENT.to_owned())];
            let cells: Vec<(&Entry, usize)> = columns
                .iter()
                .zip(&widths)
                .filter_map(|(column, width)| column.get(row).map(|entry| (entry, *width)))
                .collect();
            for (at, (entry, width)) in cells.iter().enumerate() {
                line.extend(entry.runs.iter().cloned().map(|mut run| {
                    run.monospace = true;
                    run
                }));
                let count = counted(entry);
                let shown = entry.text().chars().count() + count.chars().count();
                let pad = if at + 1 < cells.len() {
                    (width + GUTTER).saturating_sub(shown)
                } else {
                    0
                };
                let after = format!("{count}{}", " ".repeat(pad));
                if !after.is_empty() {
                    line.push(mono(after));
                }
            }
            lines.push(line);
        }
        lines.push(vec![StyledRun::plain("")]);
    }
}

/// How many columns of `names`, each this many characters, fit `width`:
/// the most whose widest names and gutters stay inside it, at least one.
fn column_count(names: &[usize], width: usize) -> usize {
    let mut count = 1;
    loop {
        let per = names.len().div_ceil(count).max(1);
        let total: usize = names
            .chunks(per)
            .map(|column| column.iter().copied().max().unwrap_or_default())
            .sum::<usize>()
            + (count - 1) * GUTTER;
        if total > width.saturating_sub(GUTTER) {
            count -= 1;
            break;
        }
        if count >= names.len() {
            break;
        }
        count += 1;
    }
    count.max(1)
}

/// Plain text in the fixed-width font.
fn mono(text: String) -> StyledRun {
    StyledRun {
        text,
        monospace: true,
        ..StyledRun::default()
    }
}

fn text(runs: &[StyledRun]) -> String {
    runs.iter().map(|run| run.text.as_str()).collect()
}

/// `gap` less a closing article: each item comes after `a `, `an ` or
/// `some `, or with none when the link's text carries its own (`some
/// silver coins`).
fn strip_article(gap: &str) -> &str {
    for article in ["a ", "an ", "some "] {
        if let Some(rest) = gap.strip_suffix(article)
            && (rest.is_empty() || rest.ends_with(' '))
        {
            return rest;
        }
    }
    gap
}

/// The article closing `gap`, the text before an item: `a`, `an` or `some`.
fn article(gap: &str) -> Option<&str> {
    let rest = strip_article(gap);
    (rest.len() < gap.len()).then(|| gap[rest.len()..].trim_end())
}

/// How much of the gap between two items is the first one's own text: the
/// gap must end as a list's does, `, ` or ` and ` then an article.
fn tail_before_separator(gap: &str) -> Option<usize> {
    let rest = strip_article(gap);
    rest.strip_suffix(", ")
        .or_else(|| rest.strip_suffix(" and "))
        .map(str::len)
}

/// The first `len` bytes of `runs`, styles kept; `len` is a character
/// boundary of their text together.
fn leading(runs: &[StyledRun], len: usize) -> Vec<StyledRun> {
    let mut left = len;
    let mut out = Vec::new();
    for run in runs {
        if left == 0 {
            break;
        }
        let take = left.min(run.text.len());
        out.push(StyledRun {
            text: run.text[..take].to_owned(),
            ..run.clone()
        });
        left -= take;
    }
    out
}

/// `runs` from byte `from` of their joined text on, each run's look kept.
fn trailing(runs: &[StyledRun], from: usize) -> Vec<StyledRun> {
    let mut skip = from;
    let mut out = Vec::new();
    for run in runs {
        if skip >= run.text.len() {
            skip -= run.text.len();
            continue;
        }
        out.push(StyledRun {
            text: run.text[skip..].to_owned(),
            ..run.clone()
        });
        skip = 0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fit_the_width() {
        // Ten names of ten: four fit 80 (4 x 10 + 3 x 8 = 64 <= 72); five
        // do not (5 x 10 + 4 x 8 = 82).
        assert_eq!(column_count(&[10; 10], 80), 4);
        assert_eq!(column_count(&[10; 10], 10), 1);
        assert_eq!(column_count(&[5], 80), 1);
    }

    #[test]
    fn what_an_item_holds_is_bracketed_and_a_flask_named_by_it() {
        let link = |text: &str| StyledRun {
            text: text.to_owned(),
            link: Some(RunLink::Object {
                exist: "1".to_owned(),
                noun: "vial".to_owned(),
                coord: None,
            }),
            ..StyledRun::default()
        };
        let shown = |runs: Vec<StyledRun>| text(&runs);
        let tail = vec![StyledRun::plain(" containing some red liquid")];
        assert_eq!(
            shown(named(Some("a"), &link("glass vial"), tail.clone())),
            "a glass vial (some red liquid)"
        );
        assert_eq!(
            shown(named(Some("a"), &link("crystalline flask"), tail)),
            "some red liquid"
        );
        assert_eq!(
            shown(named(None, &link("glass vial containing ale"), Vec::new())),
            "glass vial (ale)"
        );
    }
}
