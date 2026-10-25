//! A styled line as egui lays it out: each run's colour and font, and a
//! line with links in it drawn so a click on one is the link's.
//!
//! A highlight's paint is laid on
//! the runs before they come here (`hydra_ui::highlight`): its colour as a
//! run's own, its ground as the run's background.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Pos2, TextStyle};
use hydra_ui::theme::{Palette, Token};
use hydra_ui::{RunLink, StyledRun, run_rgb};

use crate::theme::rgb;

/// `runs` as one job, in `style`'s fonts and `palette`'s colours: a run's
/// own colour (a highlight's), else its theme colour ([`run_rgb`]), else
/// the text colour; monospace runs in the monospace font.
pub(crate) fn job(runs: &[StyledRun], style: &egui::Style, palette: &Palette) -> LayoutJob {
    let body = crate::theme::story_font(style);
    let mono = TextStyle::Monospace.resolve(style);
    let mut job = LayoutJob::default();
    for run in runs {
        job.append(
            &run.text,
            0.0,
            TextFormat {
                font_id: if run.monospace {
                    mono.clone()
                } else {
                    body.clone()
                },
                color: run
                    .color
                    .as_deref()
                    .and_then(|hex| Color32::from_hex(hex).ok())
                    .or_else(|| run_rgb(run, palette).map(rgb))
                    .unwrap_or_else(|| style.visuals.text_color()),
                background: run
                    .background
                    .as_deref()
                    .and_then(|hex| Color32::from_hex(hex).ok())
                    .unwrap_or(Color32::TRANSPARENT),
                ..TextFormat::default()
            },
        );
    }
    job
}

/// The links in `job` to the thing a controller's interact mode has in
/// focus on `context`'s window, marked: the job's sections are its runs.
fn mark_focus(context: &egui::Context, job: &mut LayoutJob, runs: &[StyledRun]) {
    let Some(focus) = crate::pad::focus_of(context) else {
        return;
    };
    let accent = crate::theme::color(context, Token::Accent);
    for (section, run) in job.sections.iter_mut().zip(runs) {
        if matches!(&run.link, Some(RunLink::Object { exist, .. }) if *exist == focus) {
            section.format.background = accent.gamma_multiply(0.35);
            section.format.underline = egui::Stroke::new(1.0, accent);
        }
    }
}

/// What a line with links in it was asked this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Acted {
    /// A link clicked, and where.
    Clicked(RunLink, Pos2),
    /// A line to send without an echo: an object carried let go on another,
    /// `_drag #<item> #<onto>` (`carry.rs`).
    Quietly(String),
}

/// A line whose runs have links in it, `job` drawn as a label is: its words
/// selected by a drag, as any line's; a link under the pointer shows the
/// hand, and a click on one is the link's; with the drag key held an
/// object's link is carried from it instead (`carry.rs`), and one carried let
/// go on another object's link goes into it. The runs are the job's, in
/// order, their text its text.
///
/// The line is selectable, so a link in it neither stops the line being
/// selected nor breaks a selection across it. A drag selects; a click,
/// which is no drag, is still the link's.
pub(crate) fn linked(ui: &mut egui::Ui, job: LayoutJob, runs: &[StyledRun]) -> Option<Acted> {
    linked_in(ui, job, runs, false)
}

/// [`linked`] for a line that owns its row: its hit area runs to the
/// right edge of what `ui` has, so a selection dragged past the end of
/// the words still takes the line, and the next line below it. The words
/// are laid out as they are: nothing is added to be selected.
pub(crate) fn linked_row(ui: &mut egui::Ui, job: LayoutJob, runs: &[StyledRun]) -> Option<Acted> {
    linked_in(ui, job, runs, true)
}

/// `job` laid out as a label and, `to_edge`, the rest of its row claimed beside it:
/// the words' own response, for clicks and drags, and a second over the
/// whole row, for the selection, so a drag past the words' end still
/// extends it. The words wrap or not as `ui` says; nothing is added to
/// them.
fn row_of(
    ui: &mut egui::Ui,
    job: LayoutJob,
    sense: egui::Sense,
    selectable: bool,
    to_edge: bool,
) -> (
    Pos2,
    std::sync::Arc<egui::Galley>,
    egui::Response,
    egui::Response,
) {
    let (at, galley, words) = egui::Label::new(job)
        .sense(sense)
        .selectable(selectable)
        .layout_in_ui(ui);
    if !to_edge {
        let row = words.clone();
        return (at, galley, words, row);
    }
    let rest = egui::Rect::from_min_max(
        egui::pos2(words.rect.right(), words.rect.top()),
        egui::pos2(
            ui.max_rect().right().max(words.rect.right()),
            words.rect.bottom(),
        ),
    );
    let margin = ui.interact(
        rest,
        words.id.with("row-margin"),
        egui::Sense::click_and_drag(),
    );
    let row = words.clone().union(margin);
    (at, galley, words, row)
}

fn linked_in(
    ui: &mut egui::Ui,
    mut job: LayoutJob,
    runs: &[StyledRun],
    to_edge: bool,
) -> Option<Acted> {
    // The link under the pointer last frame is drawn in the `selectedLink`
    // colour: the job's sections are its runs, one each.
    let hovered_id = ui.next_auto_id().with("hovered-link");
    let hovered: Option<usize> = ui.data(|data| data.get_temp(hovered_id)).flatten();
    if let Some(section) = hovered.and_then(|at| job.sections.get_mut(at)) {
        section.format.color = crate::theme::color(ui.ctx(), Token::SelectedLink);
    }
    mark_focus(ui.ctx(), &mut job, runs);
    let carrying = crate::carry::held(ui);
    let sense = if carrying {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::click()
    };
    let (at, galley, response, row) = row_of(ui, job, sense, !carrying, to_edge);
    let enabled = ui.is_enabled();
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, enabled, galley.text()));
    // Out of sight, a row still takes part in a selection being made: egui
    // drops a selection whose either end it did not reach this frame, and
    // the end the drag began at goes out of sight as the pane scrolls under
    // it. It paints there, clipped, only while a selection is made.
    // A row in a pane kept out of a selection -- `selectable_labels` off --
    // paints as one carried does, its words not to be selected.
    let selectable = !carrying && ui.style().interaction.selectable_labels;
    if ui.is_rect_visible(response.rect) || (selectable && selecting(ui)) {
        let color = ui.visuals().text_color();
        if selectable {
            egui::text_selection::LabelSelectionState::label_text_selection(
                ui,
                &row,
                at,
                std::sync::Arc::clone(&galley),
                color,
                egui::Stroke::NONE,
            );
        } else {
            ui.painter()
                .galley(at, std::sync::Arc::clone(&galley), color);
        }
    }
    let run_at = |pointer: Pos2| {
        // Only the words themselves: the row's margin past them is nobody's.
        if !galley.rect.contains((pointer - at).to_pos2()) {
            return None;
        }
        // The nearest boundary between characters, and the character under
        // the pointer the one before it when the pointer is left of it: on
        // the right half of a link's last letter, the boundary is past it.
        let cursor = galley.cursor_from_pos(pointer - at);
        let mut char_at: usize = cursor.index.into();
        if char_at > 0 && (pointer - at).x < galley.pos_from_cursor(cursor).min.x {
            char_at -= 1;
        }
        let byte = galley
            .text()
            .char_indices()
            .nth(char_at)
            .map_or(galley.text().len(), |(byte, _)| byte);
        let mut start = 0;
        runs.iter().position(|run| {
            let span = start..start + run.text.len();
            start = span.end;
            span.contains(&byte)
        })
    };
    let run_at = |pointer: Pos2| run_at(pointer).map(|at| (at, &runs[at]));
    let link_at = |pointer: Pos2| run_at(pointer).and_then(|(_, run)| run.link.clone());
    let now = response
        .hover_pos()
        .and_then(run_at)
        .filter(|(_, run)| run.link.is_some())
        .map(|(at, _)| at);
    if now.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if now != hovered {
        ui.data_mut(|data| data.insert_temp(hovered_id, now));
        ui.ctx().request_repaint();
    }
    if carrying
        && response.drag_started()
        && let Some(origin) = ui.input(|input| input.pointer.press_origin())
        && let Some((_, run)) = run_at(origin)
        && let Some(RunLink::Object { exist, .. }) = &run.link
    {
        response.dnd_set_drag_payload(crate::carry::Carried {
            exist: exist.clone(),
            name: run.text.clone(),
        });
    }
    if let Some(carried) = response.dnd_release_payload::<crate::carry::Carried>() {
        let onto = ui
            .input(|input| input.pointer.interact_pos())
            .and_then(link_at);
        if let Some(RunLink::Object { exist, .. }) = onto {
            // Into another object; onto itself, nothing.
            return (exist != carried.exist)
                .then(|| Acted::Quietly(format!("_drag #{} #{exist}", carried.exist)));
        }
        // Let go on the line's words: the window's own place takes it, the
        // story's floor.
        egui::DragAndDrop::set_payload(ui.ctx(), (*carried).clone());
    }
    if !response.clicked() {
        return None;
    }
    let pointer = response.interact_pointer_pos()?;
    link_at(pointer).map(|link| Acted::Clicked(link, pointer))
}

/// Whether text is selected, or being selected, anywhere in the window.
fn selecting(ui: &egui::Ui) -> bool {
    ui.ctx()
        .with_plugin(
            |selection: &mut egui::text_selection::LabelSelectionState| selection.has_selection(),
        )
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> StyledRun {
        StyledRun::plain(text)
    }

    /// A plain run is the text colour, a bold one (a creature) the
    /// creature colour, and a game preset its own.
    #[test]
    fn plain_bold_and_a_preset_each_take_their_colour() {
        let style = egui::Style::default();
        let bold = StyledRun {
            bold: true,
            ..run("a kobold")
        };
        let spoken = StyledRun {
            preset: Some("speech".to_owned()),
            ..run("hi")
        };
        let job = job(&[run("You see "), bold, spoken], &style, &Palette::bare());
        assert_eq!(job.text, "You see a koboldhi");
        let colors: Vec<Color32> = job.sections.iter().map(|s| s.format.color).collect();
        assert_eq!(
            colors,
            [
                style.visuals.text_color(),
                rgb(Palette::bare().get(Token::Creature)),
                Color32::from_rgb(0xf0, 0xee, 0xe8)
            ]
        );
    }

    /// A link takes the link colour; a bold one (a creature) keeps the
    /// creature colour.
    #[test]
    fn a_link_takes_the_link_colour() {
        let style = egui::Style::default();
        let link = Some(hydra_ui::RunLink::Command {
            command: "go north".to_owned(),
        });
        let linked = |bold: bool| StyledRun {
            bold,
            link: link.clone(),
            ..run("north")
        };
        let job = job(&[linked(false), linked(true)], &style, &Palette::bare());
        let colors: Vec<Color32> = job.sections.iter().map(|s| s.format.color).collect();
        assert_eq!(
            colors,
            [
                rgb(Palette::bare().get(Token::Link)),
                rgb(Palette::bare().get(Token::Creature)),
            ]
        );
    }

    /// A link in words the game gave a preset of their own, a room's
    /// description or speech, is still drawn as a link; a creature's keeps
    /// the creature colour.
    #[test]
    fn a_link_in_a_preset_is_still_a_link() {
        let style = egui::Style::default();
        let palette = Palette::bare();
        let object = Some(hydra_ui::RunLink::Object {
            exist: "-483342".to_owned(),
            noun: "smithy".to_owned(),
            coord: None,
        });
        let in_preset = |preset: &str, bold: bool| StyledRun {
            preset: Some(preset.to_owned()),
            bold,
            link: object.clone(),
            ..run("smithy")
        };
        let colors: Vec<Color32> = [
            in_preset("roomDesc", false),
            in_preset("speech", false),
            in_preset("monsterbold", true),
            in_preset("roomDesc", true),
        ]
        .iter()
        .map(|run| {
            job(std::slice::from_ref(run), &style, &palette).sections[0]
                .format
                .color
        })
        .collect();
        assert_eq!(
            colors,
            [
                rgb(palette.get(Token::Link)),
                rgb(palette.get(Token::Link)),
                rgb(palette.get(Token::Creature)),
                rgb(palette.get(Token::Creature)),
            ]
        );
    }
}
