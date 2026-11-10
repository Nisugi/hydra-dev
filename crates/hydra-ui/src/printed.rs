//! The game state's print: everything the model holds for a character, as
//! `GameState`'s `{:#?}` prints it, read as a tree, and one value found in
//! it by its path.
//!
//! So no field is left off, and a field added to the model shows with no
//! change here. A field is found by its path through the print: each step a
//! field's name, or an item's place in a list, `[2]`. The print has no
//! names of its own to keep a choice by: a field the model renames is "not
//! found" until it is picked again.
//!
//! What is said of a value is the value alone, as plainly as the print
//! allows: `Some(42)` is `42`, `None` is `—`, a quoted string its words; a
//! list or a record says how many it holds.
//!
//! The committed fixtures, folded together, print about 600 KB: 15,676
//! lines, formatted in 6 ms in a debug build. So a print is taken at most
//! once each [`EVERY`], not every frame, and kept for whatever reads it
//! ([`Prints`]): every widget and card field drawing one character shares
//! its print.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_model::GameState;

/// How often a print is taken again: often enough to watch, rarely enough
/// to cost nothing.
pub const EVERY: Duration = Duration::from_millis(500);

/// A print of the game state, as text and as a tree, and when it was taken.
#[derive(Debug)]
pub struct Printed {
    /// When it was taken.
    pub at: Instant,
    /// The print, as `{:#?}` writes it: what a report copies.
    pub text: String,
    /// The print read as a tree ([`tree`]).
    pub tree: Vec<Line>,
}

impl Printed {
    /// `state` printed at `at`.
    #[must_use]
    pub fn of(state: &GameState, at: Instant) -> Self {
        let text = format!("{state:#?}");
        Self {
            at,
            tree: tree(&text),
            text,
        }
    }

    /// Whether it still serves at `now`: taken less than [`EVERY`] ago.
    #[must_use]
    pub fn fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) < EVERY
    }
}

/// Prints kept by whatever names a character (`K`), each taken again once
/// it is no longer [`Printed::fresh`].
#[derive(Debug)]
pub struct Prints<K> {
    kept: HashMap<K, Arc<Printed>>,
}

impl<K> Default for Prints<K> {
    fn default() -> Self {
        Self {
            kept: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> Prints<K> {
    /// The print of `state`, the character `key`'s, as kept or taken now.
    pub fn print(&mut self, key: K, state: &GameState, now: Instant) -> Arc<Printed> {
        let kept = self
            .kept
            .entry(key)
            .or_insert_with(|| Arc::new(Printed::of(state, now)));
        if !kept.fresh(now) {
            *kept = Arc::new(Printed::of(state, now));
        }
        Arc::clone(kept)
    }

    /// Only the prints `keep` keeps: the others' characters have left.
    pub fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        self.kept.retain(|key, _| keep(key));
    }

    /// How many characters' prints are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.kept.len()
    }

    /// Whether none is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}

/// One line of the print: a value, or a branch that opens onto its lines.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    /// A value, as printed.
    Leaf(String),
    /// A struct, list or wrapper, by the line that opens it.
    Branch(String, Vec<Line>),
}

/// The fields of the print's one top branch, `GameState { .. }`: the tree's
/// top as a reader sees it.
#[must_use]
pub fn top(tree: &[Line]) -> &[Line] {
    match tree {
        [Line::Branch(_, fields)] => fields.as_slice(),
        all => all,
    }
}

/// `{:#?}`'s print as a tree. A line ending `{`, `[` or `(` opens a
/// branch, and one starting `}`, `]` or `)` closes it. A branch holding one
/// value is that value on one line: `id: Some("8213304")`, not three lines.
#[must_use]
pub fn tree(text: &str) -> Vec<Line> {
    // The open branches: each's label, its bracket, and its lines so far.
    let mut open: Vec<(String, char, Vec<Line>)> = vec![(String::new(), ' ', Vec::new())];
    for line in text.lines().map(str::trim) {
        if line.starts_with(['}', ']', ')']) {
            // A map keyed by a tuple or a struct closes the key and opens
            // its value on one line, `): RoomSpell {`: both are done.
            let rest = line[1..].trim();
            let opens = rest.chars().last().filter(|c| matches!(c, '{' | '[' | '('));
            close(&mut open, opens.is_none() && line.ends_with(','));
            if let Some(bracket) = opens {
                let label = rest[..rest.len() - 1].trim_end().to_owned();
                open.push((label, bracket, Vec::new()));
            }
        } else if let Some(bracket) = line.chars().last().filter(|c| matches!(c, '{' | '[' | '(')) {
            let label = line[..line.len() - 1].trim_end().to_owned();
            open.push((label, bracket, Vec::new()));
        } else if let Some((_, _, lines)) = open.last_mut() {
            lines.push(Line::Leaf(line.to_owned()));
        }
    }
    // A print cut short leaves branches open; they close where it stops.
    while open.len() > 1 {
        close(&mut open, false);
    }
    open.pop().map(|(_, _, lines)| lines).unwrap_or_default()
}

/// Close the innermost open branch into its parent.
fn close(open: &mut Vec<(String, char, Vec<Line>)>, comma: bool) {
    if open.len() < 2 {
        return;
    }
    let Some((label, bracket, mut lines)) = open.pop() else {
        return;
    };
    let line = match (lines.len(), lines.first()) {
        (1, Some(Line::Leaf(only))) => {
            let closing = match bracket {
                '{' => '}',
                '[' => ']',
                _ => ')',
            };
            let only = only.trim_end_matches(',');
            let comma = if comma { "," } else { "" };
            let text = if bracket == '{' {
                format!("{label} {{ {only} }}{comma}")
            } else {
                format!("{label}{bracket}{only}{closing}{comma}")
            };
            lines.clear();
            Line::Leaf(text)
        }
        _ => Line::Branch(label, lines),
    };
    if let Some((_, _, parent)) = open.last_mut() {
        parent.push(line);
    }
}

/// A line's name among its siblings, `at` being its place: what its print
/// says before `:` -- a field's name, or a map's quoted key -- or its place,
/// `[2]`, when it says none, as a list's items do. One step of a path.
#[must_use]
pub fn step(text: &str, at: usize) -> String {
    named(text).map_or_else(|| format!("[{at}]"), str::to_owned)
}

/// The name a line's print gives it before `:`, if it gives one.
fn named(text: &str) -> Option<&str> {
    let text = text.trim();
    let end = if text.starts_with('"') {
        // A map's key: a quoted string, kept with its quotes.
        let mut escaped = false;
        let mut end = None;
        for (at, c) in text.char_indices().skip(1) {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                end = Some(at + 1);
                break;
            }
        }
        end?
    } else {
        text.find(|c: char| !(c.is_alphanumeric() || c == '_'))?
    };
    (end > 0 && text[end..].starts_with(':')).then(|| &text[..end])
}

/// What a line says after its name, if it has one.
fn said(text: &str) -> &str {
    let text = text.trim();
    match named(text) {
        Some(name) => text[name.len() + 1..].trim(),
        None => text,
    }
}

/// The value at `path` in `lines`, said plainly; `None` when nothing is
/// there.
#[must_use]
pub fn value(lines: &[Line], path: &[String]) -> Option<String> {
    let (first, rest) = path.split_first()?;
    let line = lines.iter().enumerate().find_map(|(at, line)| {
        let text = match line {
            Line::Leaf(text) | Line::Branch(text, _) => text,
        };
        (step(text, at) == *first).then_some(line)
    })?;
    match (line, rest) {
        (Line::Leaf(text), []) => Some(plain(said(text))),
        (Line::Branch(label, inside), []) => {
            let kind = said(label);
            Some(if kind.is_empty() {
                inside.len().to_string()
            } else {
                format!("{kind} ({})", inside.len())
            })
        }
        (Line::Branch(_, inside), rest) => value(inside, rest),
        (Line::Leaf(_), _) => None,
    }
}

/// A value as plainly as the print allows: `Some(42)` is `42`, `None` is
/// `—`, a quoted string its words.
fn plain(value: &str) -> String {
    let mut value = value.trim().trim_end_matches(',').trim();
    while let Some(inner) = value
        .strip_prefix("Some(")
        .and_then(|inner| inner.strip_suffix(')'))
    {
        value = inner.trim();
    }
    if value == "None" {
        return "—".to_owned();
    }
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        value = &value[1..value.len() - 1];
    }
    value.to_owned()
}

/// Every line under `lines` whose print, in lower case, holds `needle`, at
/// most `most`: each with its path, which [`value`] finds it by, and what
/// it says, plainly. `needle` is in lower case already.
#[must_use]
pub fn found(lines: &[Line], needle: &str, most: usize) -> Vec<(Vec<String>, String)> {
    let mut found = Vec::new();
    finding(lines, (needle, most), &mut Vec::new(), &mut found);
    found
}

/// [`found`]'s walk, `path` the steps down to `lines`.
fn finding(
    lines: &[Line],
    (needle, most): (&str, usize),
    path: &mut Vec<String>,
    found: &mut Vec<(Vec<String>, String)>,
) {
    for (at, line) in lines.iter().enumerate() {
        if found.len() >= most {
            return;
        }
        let (text, inside) = match line {
            Line::Leaf(text) => (text, None),
            Line::Branch(label, inside) => (label, Some(inside)),
        };
        path.push(step(text, at));
        if text.to_lowercase().contains(needle) {
            found.push((path.clone(), plain(said(text))));
        }
        if let Some(inside) = inside {
            finding(inside, (needle, most), path, found);
        }
        path.pop();
    }
}

#[cfg(test)]
mod tests;
