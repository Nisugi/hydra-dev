//! Drawing a list of logged lines: *Recent*'s day, the results, and the
//! lines around one. Only the lines in sight are drawn, each one row high,
//! a day's heading above its results, each part of a line as *Show* says.
//!
//! A click on a line selects it, a Shift+click the lines from the first to
//! it; Ctrl+C, or *Copy*, copies them as text, as they are shown. A
//! right-click on one is said back, for its menu.

use std::fmt::Write as _;

use hydra_session::player_log::reader::{self, Entry};

use super::around::{self, Group, Item};
use super::find::{self, Marks};
use super::view::{Rows, Shown};
use super::{Show, class};
use crate::theme::T;
use crate::widget::find::holds;

/// How a list of lines is drawn.
#[derive(Clone, Copy)]
pub(super) struct Drawn<'a> {
    /// The parts of a line shown.
    pub(super) show: Show,
    /// What paints each line, when the highlights are shown.
    pub(super) highlights: Option<&'a hydra_ui::highlight::Matcher>,
    /// The newest kept in view.
    pub(super) follow: bool,
    /// How tall the list may be.
    pub(super) tall: f32,
    /// What Find marks.
    pub(super) marks: Option<&'a Marks>,
    /// A line marked on its own, and whether the list is to be brought to
    /// it: the result picked, the line *Show in day* went to.
    pub(super) spot: Option<(usize, bool)>,
    /// The days the lines span, a heading above each; none for no headings.
    pub(super) groups: &'a [Group],
    /// A line clicked is picked, and said back.
    pub(super) pick: bool,
    /// The lines selected, by their places among their lines, first and
    /// last in either order.
    pub(super) selected: Option<(usize, usize)>,
    /// What tells this list from another drawn beside it.
    pub(super) salt: &'static str,
}

/// What was done in a list: a link clicked, a line picked by a click, and
/// one right-clicked, with where.
#[derive(Default)]
pub(super) struct Acted {
    pub(super) link: Option<hydra_ui::RunLink>,
    pub(super) picked: Option<Picked>,
    pub(super) pointed: Option<(usize, egui::Pos2)>,
}

/// A line clicked: its row, and how.
#[derive(Clone, Copy, Debug)]
pub(super) struct Picked {
    pub(super) row: usize,
    /// A double-click.
    pub(super) twice: bool,
    /// With Shift held: the selection runs to it.
    pub(super) shift: bool,
}

/// The lines, as many as fit drawn: `time [class] [sender] text`, each
/// part as `drawn` says; a day's heading above its lines; a line Find found
/// marked, the current one more; the line marked on its own outlined; the
/// list brought to the current or the marked one when asked. Their links
/// are drawn as the story draws them, when shown.
pub(super) fn lines_area(ui: &mut egui::Ui, lines: Rows<'_>, drawn: Drawn<'_>) -> Acted {
    let mut acted = Acted::default();
    let height = ui.text_style_height(&egui::TextStyle::Monospace) + ui.spacing().item_spacing.y;
    let mut area = egui::ScrollArea::both()
        .id_salt(drawn.salt)
        .auto_shrink(false)
        .stick_to_bottom(drawn.follow)
        .max_height(drawn.tall);
    // Brought to the line Find made current, or to the one marked, in the
    // middle: every row is one height.
    let to = drawn
        .marks
        .and_then(|marks| marks.go.then_some(marks.current).flatten())
        .or_else(|| drawn.spot.and_then(|(row, go)| go.then_some(row)));
    if let Some(row) = to {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a place in a list of lines, far below where f32 loses whole numbers"
        )]
        let top = around::place_of(drawn.groups, row) as f32 * height;
        area = area.vertical_scroll_offset((top - (drawn.tall - height) / 2.0).max(0.0));
    }
    let accent = crate::theme::color(ui.ctx(), T::Accent);
    let ground = accent.gamma_multiply(0.5).to_hex();
    let corner = crate::theme::corner(ui.ctx());
    let chosen = ui.visuals().selection.bg_fill.gamma_multiply(0.45);
    let places = lines.len() + drawn.groups.len();
    area.show_rows(ui, height, places, |ui, range| {
        for place in range {
            let row = match around::item(drawn.groups, place) {
                Item::Day(group) => {
                    ui.label(
                        egui::RichText::new(format!("{} · {} found", group.day, group.count))
                            .monospace()
                            .strong(),
                    );
                    continue;
                }
                Item::Row(row) => row,
            };
            let Some(shown) = lines.get(row) else {
                continue;
            };
            let found = drawn
                .marks
                .filter(|marks| holds(&marks.query, &shown.0.text));
            let line = ui.horizontal(|ui| {
                parts(ui, shown.0, drawn.show);
                let found = found.map(|marks| (marks.query.as_str(), ground.as_str()));
                line_text(ui, shown, (drawn.show, drawn.highlights), found)
            });
            if let Some(link) = line.inner {
                acted.link = Some(link);
            }
            let rect =
                egui::Rect::from_x_y_ranges(ui.clip_rect().x_range(), line.response.rect.y_range());
            if drawn
                .selected
                .is_some_and(|selected| within(selected, lines.index(row)))
            {
                ui.painter().rect_filled(rect, corner, chosen);
            }
            if let Some(marks) = found {
                let strength = if marks.current == Some(row) {
                    0.35
                } else {
                    0.12
                };
                ui.painter()
                    .rect_filled(rect, corner, accent.gamma_multiply(strength));
            }
            if drawn.spot.is_some_and(|(spot, _)| spot == row) {
                ui.painter()
                    .rect_filled(rect, corner, accent.gamma_multiply(0.2));
                ui.painter().rect_stroke(
                    rect,
                    corner,
                    egui::Stroke::new(1.5, accent),
                    egui::StrokeKind::Inside,
                );
            }
            acted.pointed = acted
                .pointed
                .or(right_clicked(ui, rect).map(|at| (row, at)));
            if drawn.pick && ui.rect_contains_pointer(rect) {
                ui.painter()
                    .rect_filled(rect, corner, accent.gamma_multiply(0.06));
                let (once, twice, shift) = ui.input(|input| {
                    (
                        input.pointer.primary_clicked(),
                        input
                            .pointer
                            .button_double_clicked(egui::PointerButton::Primary),
                        input.modifiers.shift,
                    )
                });
                if once || twice {
                    acted.picked = Some(Picked { row, twice, shift });
                }
            }
        }
    });
    acted
}

/// Where `rect`, a line's row, was right-clicked in this pass, if it was.
fn right_clicked(ui: &egui::Ui, rect: egui::Rect) -> Option<egui::Pos2> {
    let at = ui.input(|input| {
        (input.pointer.secondary_clicked())
            .then(|| input.pointer.interact_pos())
            .flatten()
    })?;
    ui.rect_contains_pointer(rect).then_some(at)
}

/// `selection`, a selection of lines, after a click on the `index`th: to
/// it from the first clicked with Shift held, it alone without.
pub(super) fn select(selection: &mut Option<(usize, usize)>, index: usize, shift: bool) {
    *selection = match *selection {
        Some((first, _)) if shift => Some((first, index)),
        _ => Some((index, index)),
    };
}

/// The lines selected, when any are among `rows`: how many, *Copy*, and ×
/// to let them go. Ctrl+C copies them too, and Escape lets them go, while
/// nothing typed has the keyboard. `selection` is `None` once let go.
pub(super) fn selection_bar(
    ui: &mut egui::Ui,
    rows: Rows<'_>,
    selection: &mut Option<(usize, usize)>,
    show: Show,
) {
    let Some(chosen) = *selection else {
        return;
    };
    let count = (0..rows.len())
        .filter(|row| within(chosen, rows.index(*row)))
        .count();
    if count == 0 {
        return;
    }
    let typing = ui.ctx().text_edit_focused();
    let (copy, escape) = ui.input(|input| {
        (
            input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Copy)),
            input.key_pressed(egui::Key::Escape),
        )
    });
    let mut copy = copy && !typing;
    let mut gone = escape && !typing;
    ui.horizontal(|ui| {
        ui.weak(if count == 1 {
            "1 line selected".to_owned()
        } else {
            format!("{count} lines selected")
        });
        copy |= ui
            .small_button("Copy")
            .on_hover_text("Copy them as text, as shown (Ctrl+C)")
            .clicked();
        gone |= ui
            .small_button("×")
            .on_hover_text("Let them go (Escape)")
            .clicked();
    });
    if copy {
        ui.ctx().copy_text(copied(rows, chosen, show));
    }
    if gone {
        *selection = None;
    }
}

/// Whether `index`, a line's place among its lines, is in `selection`.
fn within((first, last): (usize, usize), index: Option<usize>) -> bool {
    index.is_some_and(|index| (first.min(last)..=first.max(last)).contains(&index))
}

/// The lines of `rows` in `selection` as text, one a line, each part as
/// `show` says: `12:12:24 [cmd/lich] stand`, a folded run's count after.
pub(super) fn copied(rows: Rows<'_>, selection: (usize, usize), show: Show) -> String {
    let mut text = String::new();
    for row in 0..rows.len() {
        if !within(selection, rows.index(row)) {
            continue;
        }
        let Some((entry, count)) = rows.get(row) else {
            continue;
        };
        // The time as the window shows it; the rest as an export writes
        // it, so the two read alike.
        if show.time {
            text.push_str(entry.at.get(..8).unwrap_or(&entry.at));
            text.push(' ');
        }
        let parts = reader::Parts {
            time: false,
            tag: show.class,
            sender: show.sender,
        };
        text.push_str(&reader::tagged(entry, parts));
        if count > 1 {
            let _ = write!(text, "  ×{count}");
        }
        text.push('\n');
    }
    text
}

/// The parts of `entry`'s line before its text, as `show` says: its time;
/// its class; a command's sender.
fn parts(ui: &mut egui::Ui, entry: &Entry, show: Show) {
    if show.time {
        let at = entry.at.get(..8).unwrap_or(&entry.at);
        ui.label(egui::RichText::new(at).monospace().weak());
    }
    let chip = |ui: &mut egui::Ui, word: &str| {
        ui.label(
            egui::RichText::new(word)
                .small()
                .background_color(ui.visuals().faint_bg_color),
        )
        .on_hover_text(&entry.stream);
    };
    if show.class {
        chip(ui, class(&entry.stream));
    }
    if show.sender
        && let Some(sender) = hydra_session::player_log::sender(&entry.stream)
    {
        chip(ui, sender);
    }
}

/// A line's text, with its count when *Dedup* folded it: its links drawn
/// as the story draws them when `show` says, painted by `highlights` as
/// the story paints it, and each place Find found its query in it on its
/// ground (`found`: the query, in lower case, and the ground). The link
/// clicked, if one was.
fn line_text(
    ui: &mut egui::Ui,
    (entry, count): Shown<'_>,
    (show, highlights): (Show, Option<&hydra_ui::highlight::Matcher>),
    found: Option<(&str, &str)>,
) -> Option<hydra_ui::RunLink> {
    let linked = show.links && !entry.links.is_empty();
    if !linked && found.is_none() && highlights.is_none() {
        let text = if count > 1 {
            format!("{}  ×{count}", entry.text)
        } else {
            entry.text.clone()
        };
        ui.add(egui::Label::new(egui::RichText::new(text).monospace()).extend());
        return None;
    }
    let mut runs = if linked {
        runs(entry)
    } else {
        vec![mono(&entry.text, None)]
    };
    if let Some(matcher) = highlights {
        runs = matcher.respond(&runs).runs;
    }
    if count > 1 {
        runs.push(mono(&format!("  ×{count}"), None));
    }
    if let Some((query, ground)) = found {
        runs = find::marked(runs, query, ground);
    }
    let job = crate::text::job(&runs, ui.style(), &crate::theme::palette(ui.ctx()));
    if !linked {
        ui.add(egui::Label::new(job).extend());
        return None;
    }
    match crate::text::linked(ui, job, &runs) {
        Some(crate::text::Acted::Clicked(link, _)) => Some(link),
        _ => None,
    }
}

/// A logged line as runs, each link its own run.
pub(super) fn runs(entry: &Entry) -> Vec<hydra_ui::StyledRun> {
    use hydra_session::player_log::Does;
    let text = &entry.text;
    let mut runs = Vec::new();
    let mut at = 0;
    for link in &entry.links {
        if link.from > at {
            runs.push(mono(&text[at..link.from], None));
        }
        let does = match &link.does {
            Does::Object { exist, noun, coord } => hydra_ui::RunLink::Object {
                exist: exist.clone(),
                noun: noun.clone(),
                coord: coord.clone(),
            },
            Does::Command { command } => hydra_ui::RunLink::Command {
                command: command.clone(),
            },
            Does::Url { href } => hydra_ui::RunLink::Url { href: href.clone() },
        };
        runs.push(mono(&text[link.from..link.to], Some(does)));
        at = link.to;
    }
    if at < text.len() {
        runs.push(mono(&text[at..], None));
    }
    runs
}

/// `text` in the log's fixed-width face, a link when `link`.
fn mono(text: &str, link: Option<hydra_ui::RunLink>) -> hydra_ui::StyledRun {
    hydra_ui::StyledRun {
        monospace: true,
        link,
        ..hydra_ui::StyledRun::plain(text)
    }
}
