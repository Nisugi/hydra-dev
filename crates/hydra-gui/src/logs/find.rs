//! Find in *Recent*: Ctrl+F opens a bar over the day's lines, as the play
//! window's does, and looks through the lines the filters show as it is
//! typed, whatever the case. Each line holding it is marked, the current one
//! more, and what it found in the line too. The count is from the newest,
//! so the first found is the latest: F3, and Enter in the bar, go back to
//! the one before, Shift+F3 and Shift+Enter forward, the list brought to
//! it. A line the filters leave out is never gone to; the bar says how many
//! of those hold it. Escape in the bar, or its ×, closes it.
//!
//! On a line *Show in day* went to, what is typed is found from there: the
//! current is the latest at or before it.

use egui::{Key, Modifiers};
use hydra_session::player_log::reader::Entry;
use hydra_ui::StyledRun;

use super::view::{Rows, View};
use crate::widget::find::holds;

/// How wide the bar's field is.
const FIELD: f32 = 220.0;

/// The Find bar, while it is open.
#[derive(Debug, Default)]
pub(crate) struct Finding {
    /// What is looked for, as typed.
    pub(crate) query: String,
    /// Which line found is current, from the newest: 0 is the latest.
    pub(crate) current: usize,
    /// The bar's field is to take the keyboard.
    pub(crate) focus: bool,
    /// The list is to be brought to the current line.
    go: bool,
    /// What is looked for changed: the current is found again, from the
    /// line marked when there is one.
    anchored: bool,
}

impl Finding {
    /// A bar just opened, its field taking the keyboard.
    pub(crate) fn opened() -> Self {
        Self {
            focus: true,
            ..Self::default()
        }
    }
}

/// What Find marks in the lines drawn this frame.
#[derive(Clone, Debug)]
pub(crate) struct Marks {
    /// What is looked for, in lower case.
    pub(crate) query: String,
    /// The row of the current line found.
    pub(crate) current: Option<usize>,
    /// The list is to be brought to it.
    pub(crate) go: bool,
}

/// The rows shown that hold what is looked for, and how many lines the
/// filters leave out do: found again only when the query, the lines or the
/// view change, a day being thousands of lines.
#[derive(Debug, Default)]
pub(crate) struct Matches {
    /// What they were found for: the query, the lines' generation, the view.
    key: Option<(String, u64, View)>,
    rows: Vec<usize>,
    hidden: usize,
}

impl Matches {
    /// The rows of `shown`, among `entries`, the `generation`th lines, that
    /// hold `query`, in lower case, and how many lines `view` leaves out do.
    fn of(
        &mut self,
        query: &str,
        (entries, shown): (&[Entry], Rows<'_>),
        generation: u64,
        view: &View,
    ) -> (&[usize], usize) {
        let fresh = self
            .key
            .as_ref()
            .is_some_and(|(was, at, then)| was == query && *at == generation && then == view);
        if !fresh {
            self.rows.clear();
            self.hidden = 0;
            if !query.is_empty() {
                self.rows = (0..shown.len())
                    .filter(|row| {
                        shown
                            .get(*row)
                            .is_some_and(|(entry, _)| holds(query, &entry.text))
                    })
                    .collect();
                self.hidden = entries
                    .iter()
                    .filter(|entry| !view.shows(entry) && holds(query, &entry.text))
                    .count();
            }
            self.key = Some((query.to_owned(), generation, view.clone()));
        }
        (&self.rows, self.hidden)
    }
}

/// The bar, above the lines, while `finding` is open: what is looked for,
/// which found is current and how many, how many more the filters leave
/// out, the steps and ×. What it marks in the lines `shown` this frame,
/// among `entries`, the `generation`th; `None` when it marks nothing.
/// `anchor` is the row of the line marked, which a new query is found from.
pub(crate) fn bar(
    ui: &mut egui::Ui,
    (finding, matches): (&mut Option<Finding>, &mut Matches),
    (entries, shown, generation): (&[Entry], Rows<'_>, u64),
    view: &View,
    anchor: Option<usize>,
) -> Option<Marks> {
    let bar = finding.as_mut()?;
    let query = bar.query.trim().to_lowercase();
    let (rows, hidden) = matches.of(&query, (entries, shown), generation, view);
    let found = rows.len();
    // Counted from the newest: as many as are newer than the line marked.
    if std::mem::take(&mut bar.anchored) {
        bar.current = anchor.map_or(0, |anchor| rows.iter().filter(|row| **row > anchor).count());
        bar.go = true;
    }
    // F3 and Shift+F3, wherever the keyboard is; Shift first, as F3 alone
    // would take it too.
    let mut stepped = ui.input_mut(|input| {
        if input.consume_key(Modifiers::SHIFT, Key::F3) {
            Some(false)
        } else if input.consume_key(Modifiers::NONE, Key::F3) {
            Some(true)
        } else {
            None
        }
    });
    let mut closed = false;
    ui.horizontal(|ui| {
        let label = ui.label("Find");
        let field = ui
            .add(egui::TextEdit::singleline(&mut bar.query).desired_width(FIELD))
            .labelled_by(label.id);
        if std::mem::take(&mut bar.focus) {
            field.request_focus();
        }
        if field.changed() {
            bar.current = 0;
            bar.anchored = true;
            bar.go = true;
        }
        let (enter, escape, shift) = ui.input(|input| {
            (
                input.key_pressed(Key::Enter),
                input.key_pressed(Key::Escape),
                input.modifiers.shift,
            )
        });
        if field.lost_focus() && enter {
            stepped = Some(!shift);
            field.request_focus();
        }
        closed |= field.lost_focus() && escape;
        if !query.is_empty() {
            if found == 0 {
                ui.weak("none");
            } else {
                ui.weak(format!("{} of {found}", bar.current.min(found - 1) + 1));
            }
        }
        if hidden > 0 {
            ui.weak(format!("{hidden} more not shown"))
                .on_hover_text("Lines holding it in the classes or senders not ticked.");
        }
        if ui
            .small_button("⬆")
            .on_hover_text("Found before (F3)")
            .clicked()
        {
            stepped = Some(true);
        }
        if ui
            .small_button("⬇")
            .on_hover_text("Found after (Shift+F3)")
            .clicked()
        {
            stepped = Some(false);
        }
        closed |= ui
            .small_button("×")
            .on_hover_text("Close (Escape)")
            .clicked();
    });
    if let Some(older) = stepped {
        bar.current = if older {
            bar.current + 1
        } else {
            bar.current.saturating_sub(1)
        };
        bar.go = true;
    }
    bar.current = bar.current.min(found.saturating_sub(1));
    let go = std::mem::take(&mut bar.go);
    let current = found
        .checked_sub(1 + bar.current)
        .and_then(|at| rows.get(at).copied());
    if closed {
        *finding = None;
        return None;
    }
    (found > 0).then_some(Marks { query, current, go })
}

/// `runs`, a line's, with each place it holds `query` (in lower case) on
/// `ground`: a run is split where a find starts or ends. A line whose lower
/// case is not as long as it is, which no game line is, is left as it was:
/// its finds could not be placed.
pub(crate) fn marked(runs: Vec<StyledRun>, query: &str, ground: &str) -> Vec<StyledRun> {
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let lower = text.to_lowercase();
    if query.is_empty() || lower.len() != text.len() {
        return runs;
    }
    let found: Vec<(usize, usize)> = lower
        .match_indices(query)
        .map(|(at, _)| (at, at + query.len()))
        .filter(|(from, to)| text.is_char_boundary(*from) && text.is_char_boundary(*to))
        .collect();
    if found.is_empty() {
        return runs;
    }
    let mut out = Vec::with_capacity(runs.len() + 2 * found.len());
    let mut start = 0;
    for run in runs {
        let end = start + run.text.len();
        let mut cuts: Vec<usize> = found
            .iter()
            .flat_map(|(from, to)| [*from, *to])
            .filter(|cut| *cut > start && *cut < end)
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        let mut from = start;
        for to in cuts.into_iter().chain(std::iter::once(end)) {
            let inside = found
                .iter()
                .any(|(a, b)| *a <= from && to <= *b && from < to);
            out.push(StyledRun {
                text: run.text[from - start..to - start].to_owned(),
                background: if inside {
                    Some(ground.to_owned())
                } else {
                    run.background.clone()
                },
                ..run.clone()
            });
            from = to;
        }
        start = end;
    }
    out
}
