//! The widgets of lines, the story and a stream, and how each draws them as
//! its own page says: a time on each line, at its start or its end, with
//! seconds or not, on a 12- or 24-hour clock (`XX:XX`, `XX:XX:XX`,
//! `XX:XX:XX AM/PM`); word wrap; and the story's prompts and what the player
//! typed, each shown or not.
//!
//! A line of the game's right-clicked is kept for the window's menu
//! ([`pointed`]), which offers to send the lines like it to another stream.

use std::borrow::Cow;

use egui::Id;
use hydra_ui::StyledRun;
use serde::{Deserialize, Serialize};

use hydra_ui::story::{Hours, Shown, Stamp, Story};

use super::find::Seek;
use super::{Clicked, Seen};
use crate::text;
use crate::theme::{self, T};

/// Where a line's time goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Stamps {
    /// No time.
    #[default]
    None,
    /// Before the line: `[7:08 PM] You swing ...`.
    Start,
    /// After it: `You swing ... [7:08 PM]`.
    End,
}

/// How a widget of lines draws them: the story's, or a stream's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a page of switches: each on or off on its own, as the player picks"
)]
pub(crate) struct Lines {
    /// Where each line's time goes, if anywhere.
    pub(crate) stamps: Stamps,
    /// A time says its seconds.
    pub(crate) seconds: bool,
    /// The clock a time is said on.
    pub(crate) hours: Hours,
    /// A long line wraps; unwrapped, the widget scrolls sideways.
    pub(crate) wrap: bool,
    /// The story shows the game's prompts.
    pub(crate) prompts: bool,
    /// The story shows what the player typed.
    pub(crate) echo: bool,
    /// The bounty stream's widget says the task in brief
    /// (`hydra_ui::bounty::brief`), not as the game words it.
    pub(crate) summary: bool,
}

impl Default for Lines {
    /// As the story has always drawn: no times, wrapped, prompts and what
    /// was typed shown.
    fn default() -> Self {
        Self {
            stamps: Stamps::None,
            seconds: false,
            hours: Hours::Twelve,
            wrap: true,
            prompts: true,
            echo: true,
            summary: false,
        }
    }
}

impl Lines {
    /// `runs` with the time `at` where this puts it, in the theme's colour
    /// for a line's time.
    fn with_stamp(self, at: Stamp, runs: &[StyledRun]) -> Cow<'_, [StyledRun]> {
        let run = |text: String| StyledRun {
            text,
            preset: Some(hydra_ui::TIMESTAMP.to_owned()),
            ..StyledRun::default()
        };
        let said = || at.said(self.seconds, self.hours);
        match self.stamps {
            Stamps::None => Cow::Borrowed(runs),
            Stamps::Start => {
                let mut all = vec![run(format!("[{}] ", said()))];
                all.extend_from_slice(runs);
                Cow::Owned(all)
            }
            Stamps::End => {
                let mut all = runs.to_vec();
                all.push(run(format!(" [{}]", said())));
                Cow::Owned(all)
            }
        }
    }

    /// `text` with the time `at` where this puts it.
    fn stamped(self, at: Stamp, text: &str) -> String {
        let said = at.said(self.seconds, self.hours);
        match self.stamps {
            Stamps::None => text.to_owned(),
            Stamps::Start => format!("[{said}] {text}"),
            Stamps::End => format!("{text} [{said}]"),
        }
    }

    /// The game's prompt as this draws it, in the theme's prompt colours,
    /// with what was `typed` at it after it, faint: none for a prompt alone.
    fn prompt_row(self, ui: &mut egui::Ui, at: Stamp, prompt: &str, typed: &str) {
        let faint = ui.visuals().weak_text_color();
        let mut runs = vec![StyledRun::prompt(prompt)];
        if !typed.is_empty() {
            runs.push(StyledRun {
                color: Some(format!(
                    "#{:02x}{:02x}{:02x}",
                    faint.r(),
                    faint.g(),
                    faint.b()
                )),
                ..StyledRun::plain(typed)
            });
        }
        let _ = self.label(ui, at, (None, &runs, Sortable::No));
    }

    /// A line of the game's as this draws it: its runs, with the time `at`
    /// where this puts it; kept when the pass's right-click, `clicked`,
    /// was in it, unless it is `sortable` by no rule; the link clicked in
    /// it, if one was.
    fn label(
        self,
        ui: &mut egui::Ui,
        at: Stamp,
        (clicked, runs, sortable): (Option<egui::Pos2>, &[StyledRun], Sortable<'_>),
    ) -> Option<Clicked> {
        let palette = theme::palette(ui.ctx());
        let stamped = self.with_stamp(at, runs);
        // A prompt a character at a time, in the theme's prompt colours.
        let all = hydra_ui::prompt_coloured(&stamped, &palette);
        let mut job = text::job(&all, ui.style(), &palette);
        // A blank line the game sent is its formatting -- between the
        // paragraphs of `exp`, before WEALTH's last line -- and a line tall
        // in the story's font. Holding no text, its job would hold no font,
        // and be drawn no height at all.
        if job.text.is_empty() {
            job = egui::text::LayoutJob::single_section(
                String::new(),
                egui::TextFormat {
                    font_id: theme::story_font(ui.style()),
                    ..egui::TextFormat::default()
                },
            );
        }
        // Every line owns its row, words or none: a selection dragged past
        // a line's end takes it whole and goes on to the next.
        let row = ui.scope(|ui| text::linked_row(ui, job, &all).map(Clicked::from));
        point(ui, row.response.rect, clicked, sortable, runs);
        row.inner
    }
}

/// Whether a line drawn can be sent to another stream by a rule made from
/// it, and what is known of the stream the game sent it to.
#[derive(Clone, Copy)]
enum Sortable<'a> {
    /// A listing's, written whole each time the game sends it: no rule's.
    No,
    /// One of the story's own: the game sent it to the main stream.
    Main,
    /// One shown as this stream's: the game's, or one a rule put there.
    Shown(&'a str),
}

/// A line of the game's right-clicked in a widget of lines, kept for its
/// window's menu (*Send lines like this to*), with the pass it was clicked
/// in.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pointed {
    pass: u64,
    /// The stream it was shown as.
    pub(crate) shown: String,
    /// The stream the game sent it to, when that is known.
    pub(crate) from: Option<String>,
    /// The line.
    pub(crate) runs: Vec<StyledRun>,
}

impl Pointed {
    /// A rule sending the lines like it to `to`, to be looked over and
    /// saved on the Streams page.
    pub(crate) fn brought(&self, to: &str) -> crate::stream_editor::Brought {
        crate::stream_editor::Brought::of(self.from.as_deref(), &self.runs, to)
    }
}

/// Where the line right-clicked in a window's pass is kept.
fn pointed_id(ctx: &egui::Context) -> Id {
    Id::new(("line-pointed", ctx.viewport_id()))
}

/// Where the pointer right-clicked in this pass, if it did: asked once a
/// widget, not once a line, since the input is locked to ask.
fn right_clicked(ctx: &egui::Context) -> Option<egui::Pos2> {
    ctx.input(|input| {
        input
            .pointer
            .secondary_clicked()
            .then(|| input.pointer.interact_pos())
            .flatten()
    })
}

/// `runs`, a line drawn over `rect`, kept as the one right-clicked when
/// the right-click of this pass, `clicked`, was in it, on the layer the
/// pointer is over, unless no rule can sort it.
fn point(
    ui: &egui::Ui,
    rect: egui::Rect,
    clicked: Option<egui::Pos2>,
    sortable: Sortable<'_>,
    runs: &[StyledRun],
) {
    let main = hydra_session::player_log::MAIN;
    let (shown, from) = match sortable {
        Sortable::No => return,
        Sortable::Main => (main, Some(main)),
        Sortable::Shown(stream) => (stream, None),
    };
    let ctx = ui.ctx();
    let Some(at) = clicked else {
        return;
    };
    if !rect.contains(at)
        || !ui.clip_rect().contains(at)
        || ctx.layer_id_at(at) != Some(ui.layer_id())
    {
        return;
    }
    let pointed = Pointed {
        pass: ctx.cumulative_pass_nr(),
        shown: shown.to_owned(),
        from: from.map(str::to_owned),
        runs: runs.to_vec(),
    };
    let id = pointed_id(ctx);
    ctx.data_mut(|data| data.insert_temp(id, pointed));
}

/// The line of the game's right-clicked in this pass of the window, if one
/// was: taken.
pub(crate) fn pointed(ctx: &egui::Context) -> Option<Pointed> {
    let id = pointed_id(ctx);
    let pointed = ctx.data_mut(|data| data.remove_temp::<Pointed>(id))?;
    (pointed.pass == ctx.cumulative_pass_nr()).then_some(pointed)
}

/// The story, a stream's lines left out while a widget of it is `open`
/// and Hydra's messages while a Hydra widget is (`hydra`), split when the player scrolls back (`split.rs`); the link clicked in it,
/// if one was.
///
/// A prompt is drawn only when a line was drawn since the last one drawn, or
/// when it changed (`R>` to `>`). It is kept here, where what is left out is
/// known, because a thought whose Thoughts widget is open is not drawn, and
/// the prompt after it would be: a lone `>` in the story for every line
/// another widget showed.
pub(super) fn story(
    ui: &mut egui::Ui,
    story: &Story,
    (open, hydra): (&[String], bool),
    (id, options): (Id, Lines),
) -> Option<Clicked> {
    let mut clicked = None;
    let first = (story.dropped, options.wrap);
    let scroll = super::split::asked(ui, id);
    let mut finder = Seek::of(
        ui,
        id,
        story
            .lines
            .iter()
            .filter_map(|(_, shown)| said(shown, (open, hydra), options)),
    );
    let pictures = crate::story_picture::rules(ui.ctx()).shown;
    let right_click = right_clicked(ui.ctx());
    super::split::scrolled(ui, id.with("story"), first, scroll, |ui, tops| {
        tops.look(&options);
        let mut prompts = hydra_ui::story::Prompts::default();
        if let Some(finder) = &mut finder {
            finder.start();
        }
        for (index, (at, shown)) in story.lines.iter().enumerate() {
            tops.mark(ui);
            // Whether the line draws anything, decided -- and the prompts'
            // count kept -- before it is drawn, since a line out of sight is
            // not; and a line that draws nothing takes no room.
            let draws = match shown {
                Shown::Game(runs) => {
                    prompts.line(runs);
                    true
                }
                Shown::From(stream, runs) => {
                    let draws = !open.contains(stream);
                    if draws {
                        prompts.line(runs);
                    }
                    draws
                }
                Shown::Typed { .. } => options.echo,
                Shown::Prompt(prompt) => prompts.draws(prompt) && options.prompts,
                Shown::Gap => true,
                Shown::Hydra(_) => {
                    if !hydra {
                        prompts.said();
                    }
                    !hydra
                }
                Shown::Said(_) => {
                    prompts.said();
                    true
                }
                // Switched off on Hydra's General page, a picture takes no
                // room.
                Shown::Picture(_) => pictures,
                // A line the story leaves out takes none.
                Shown::Left(_) => false,
            };
            if !draws {
                continue;
            }
            let text = finder
                .as_ref()
                .and_then(|_| said(shown, (open, hydra), options));
            let line = |ui: &mut egui::Ui| match shown {
                Shown::Game(runs) => {
                    clicked = clicked.take().or(options.label(
                        ui,
                        *at,
                        (right_click, runs, Sortable::Main),
                    ));
                }
                Shown::From(stream, runs) => {
                    let sortable = Sortable::Shown(stream);
                    clicked =
                        clicked
                            .take()
                            .or(options.label(ui, *at, (right_click, runs, sortable)));
                }
                Shown::Typed { prompt, line } => options.prompt_row(ui, *at, prompt, line),
                Shown::Prompt(prompt) => options.prompt_row(ui, *at, prompt, ""),
                Shown::Gap => {
                    let wrong = theme::color(ui.ctx(), T::Wrong);
                    plain_row(ui, "Some lines were missed here.", wrong, false);
                }
                Shown::Hydra(text) => {
                    weak_row(ui, &options.stamped(*at, &format!("[Hydra] {text}")));
                }
                Shown::Said(notice) => {
                    clicked = clicked.take().or(notice_lines(ui, notice));
                }
                Shown::Picture(picture) => crate::story_picture::draw(ui, picture),
                Shown::Left(_) => {}
            };
            // Each line by its own number, never its place: a selection is
            // kept by the ids of the lines it runs between, and a place's
            // line changes as old ones go, and text coming in must not change
            // which lines are selected.
            let number = story.dropped + u64::try_from(index).unwrap_or(u64::MAX);
            // Explicit, by the line's number: a child by salt still takes its
            // parent's count of children before it, which is the line's place
            // again. The same in the one pane and the top, so a selection goes
            // on as the widget splits; another in the bottom (`Tops::line_id`).
            let own = tops.line_id(number);
            let draw = |ui: &mut egui::Ui| {
                ui.scope_builder(egui::UiBuilder::new().id(own), line);
            };
            // While Find is open every line is drawn: it scrolls to what
            // it finds, which must be there to scroll to.
            match (&mut finder, text) {
                (Some(finder), Some(text)) => finder.line(ui, (&text, tops.player()), draw),
                _ => tops.line(ui, number, finder.is_none(), draw),
            }
        }
    });
    // Its blank space is the floor: an object carried and let go there, on
    // no other object, is dropped.
    clicked
        .or_else(|| crate::carry::target(ui, id.with("story"), "drop", None).map(Clicked::Quietly))
}

/// The text of a line of the story that Find looks through: one drawn --
/// the game's, an echo, Hydra's own while the story shows them -- never a
/// prompt.
fn said<'a>(
    shown: &'a Shown,
    (open, hydra): (&[String], bool),
    options: Lines,
) -> Option<Cow<'a, str>> {
    match shown {
        Shown::Game(runs) => Some(plain(runs)),
        Shown::From(stream, runs) if !open.contains(stream) => Some(plain(runs)),
        Shown::Hydra(text) if !hydra => Some(Cow::Owned(format!("[Hydra] {text}"))),
        Shown::Said(notice) => Some(Cow::Owned(notice.lines().join("\n"))),
        Shown::Typed { prompt, line } if options.echo => {
            Some(Cow::Owned(format!("{prompt}{line}")))
        }
        _ => None,
    }
}

/// Hydra's answer, coloured by what it is about, a table in fixed width;
/// a linked table drawn as a line with links is, so a click on one is the
/// link's: one of Hydra's own commands, the game's, or a web page.
pub(super) fn notice_lines(ui: &mut egui::Ui, notice: &hydra_session::Notice) -> Option<Clicked> {
    use hydra_session::NoticeKind;
    use hydra_session::notice::{Body, NoticeLink};
    use hydra_ui::RunLink;
    let color = match notice.kind {
        NoticeKind::Error => theme::color(ui.ctx(), T::Wrong),
        NoticeKind::Warn => theme::color(ui.ctx(), T::Warning),
        NoticeKind::Info | NoticeKind::Debug => theme::color(ui.ctx(), T::Hydra),
    };
    let mut clicked = None;
    match &notice.body {
        Body::Help { parts, .. } => clicked = help_drawn(ui, parts),
        Body::Lines(lines) => {
            for line in lines {
                plain_row(ui, line, color, false);
            }
        }
        Body::Mono(lines) => {
            for line in lines {
                plain_row(ui, line, color, true);
            }
        }
        Body::Linked { spans, .. } => {
            let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
            for line in spans {
                // Hydra's own command goes with its symbol before it; the
                // game's as the game's own link; a page as a page.
                let runs: Vec<StyledRun> = line
                    .iter()
                    .map(|span| StyledRun {
                        text: span.text.clone(),
                        monospace: true,
                        color: Some(hex.clone()),
                        link: span.link.as_ref().map(|link| match link {
                            NoticeLink::Hydra(command) | NoticeLink::Game(command) => {
                                RunLink::Command {
                                    command: command.clone(),
                                }
                            }
                            NoticeLink::Url(href) => RunLink::Url { href: href.clone() },
                        }),
                        ..StyledRun::default()
                    })
                    .collect();
                let job = text::job(&runs, ui.style(), &theme::palette(ui.ctx()));
                let acted = ui.scope(|ui| text::linked_row(ui, job, &runs)).inner;
                let Some(text::Acted::Clicked(RunLink::Command { command }, _)) = &acted else {
                    clicked = clicked.or(acted.map(Clicked::from));
                    continue;
                };
                let hydras = line.iter().any(
                    |span| matches!(&span.link, Some(NoticeLink::Hydra(own)) if own == command),
                );
                clicked = Some(if hydras {
                    Clicked::Command(command.clone())
                } else {
                    Clicked::FromGame(command.clone())
                });
            }
        }
    }
    clicked
}

/// Help, drawn in two columns: each command in the accent colour and the
/// fixed-width font, a link where a click only shows something; what it
/// does in the text colour, wrapping within its own column. A heading
/// stands over its commands, a note runs across both. The command clicked,
/// if one was.
fn help_drawn(ui: &mut egui::Ui, parts: &[hydra_session::notice::HelpPart]) -> Option<Clicked> {
    use hydra_session::notice::HelpPart;
    let ctx = ui.ctx().clone();
    let (accent, text) = (theme::color(&ctx, T::Accent), theme::color(&ctx, T::Text));
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    // As wide as the widest command, and no more than half the width.
    let widest = parts
        .iter()
        .filter_map(|part| match part {
            HelpPart::Entry { command, .. } => Some(
                ui.painter()
                    .layout_no_wrap(command.clone(), mono.clone(), accent)
                    .size()
                    .x,
            ),
            _ => None,
        })
        .fold(0.0_f32, f32::max);
    let column = (widest + 16.0).min(ui.available_width() * 0.5);
    let mut clicked = None;
    for (at, part) in parts.iter().enumerate() {
        match part {
            HelpPart::Heading(heading) => {
                if at > 0 {
                    ui.add_space(6.0);
                }
                // Larger and strong, in the text colour: it reads as a heading
                // whatever the theme's Hydra colour.
                let size = egui::TextStyle::Body.resolve(ui.style()).size + 2.0;
                ui.label(egui::RichText::new(heading).strong().size(size).color(text));
            }
            HelpPart::Note(note) if note.is_empty() => {
                ui.add_space(4.0);
            }
            HelpPart::Note(note) => {
                ui.add(egui::Label::new(egui::RichText::new(note).color(text)).wrap());
            }
            HelpPart::Entry {
                command,
                runs,
                says,
            } => {
                ui.horizontal_top(|ui| {
                    let mut words = egui::RichText::new(command).monospace().color(accent);
                    if runs.is_some() {
                        words = words.underline();
                    }
                    let sense = if runs.is_some() {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    };
                    // Its own column, set in a little, the command at its left.
                    let height = ui.text_style_height(&egui::TextStyle::Monospace);
                    let shown = ui
                        .allocate_ui_with_layout(
                            egui::vec2(column, height),
                            egui::Layout::left_to_right(egui::Align::TOP),
                            |ui| {
                                // A command longer than its column wraps in it.
                                ui.set_min_width(column);
                                ui.set_max_width(column);
                                ui.add_space(8.0);
                                ui.add(egui::Label::new(words).sense(sense).wrap())
                            },
                        )
                        .inner;
                    if let Some(runs) = runs {
                        let shown = shown.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if shown.clicked() {
                            clicked = Some(Clicked::Command(runs.clone()));
                        }
                    }
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(egui::RichText::new(says).color(text)).wrap());
                    });
                });
            }
        }
    }
    clicked
}

/// A line of Hydra's own, or the game's prompt and what was typed at it,
/// drawn faint, owning its row like a line of the game's.
fn weak_row(ui: &mut egui::Ui, text: &str) {
    let weak = ui.visuals().weak_text_color();
    plain_row(ui, text, weak, false);
}

/// One line of plain words in `color`, owning its row like a line of the
/// game's: a selection dragged past its end takes it and goes on.
fn plain_row(ui: &mut egui::Ui, text: &str, color: egui::Color32, monospace: bool) {
    let run = StyledRun {
        text: text.to_owned(),
        monospace,
        color: Some(format!(
            "#{:02x}{:02x}{:02x}",
            color.r(),
            color.g(),
            color.b()
        )),
        ..StyledRun::default()
    };
    let runs = [run];
    let job = text::job(&runs, ui.style(), &theme::palette(ui.ctx()));
    ui.scope(|ui| text::linked_row(ui, job, &runs));
}

/// A line's runs as the text they say.
fn plain(runs: &[StyledRun]) -> Cow<'_, str> {
    match runs {
        [one] => Cow::Borrowed(one.text.as_str()),
        _ => Cow::Owned(runs.iter().map(|run| run.text.as_str()).collect()),
    }
}

/// One of the game's streams, split when the player scrolls back; the link
/// clicked in it, if one was.
pub(super) fn stream(
    ui: &mut egui::Ui,
    seen: &Seen<'_>,
    stream: &str,
    (id, options): (Id, Lines),
) -> Option<Clicked> {
    let kept = seen.story.streams.get(stream);
    let right_click = right_clicked(ui.ctx());
    // The bounty in brief, when its page asks and what the stream says is
    // a task: read from its own words, so it is never another's.
    if options.summary
        && stream == hydra_model::state::bounty::STREAM
        && let Some(task) = kept.and_then(|kept| {
            let said: Vec<_> = kept.lines.iter().map(|(_, runs)| plain(runs)).collect();
            hydra_model::state::bounty::classify(&said.join(" "))
        })
    {
        for line in hydra_ui::bounty::brief(&task) {
            ui.label(line);
        }
        return None;
    }
    let mut clicked = None;
    // A listing stream -- the worn items, the spells, the bounty, the
    // society, the reserve -- is cleared and written whole each time the
    // game sends it: a list that scrolls, never a story that splits.
    if super::kind::PANEL_STREAMS
        .iter()
        .any(|(panel, _)| *panel == stream)
    {
        let scroll = super::split::asked(ui, id);
        egui::ScrollArea::vertical()
            .min_scrolled_height(0.0)
            .id_salt(id.with("panel"))
            .auto_shrink(false)
            .show(ui, |ui| {
                super::split::keyed(ui, scroll, |ui| {
                    let Some(kept) = kept else {
                        ui.weak("Nothing yet");
                        return;
                    };
                    for (at, runs) in &kept.lines {
                        let line = (right_click, runs.as_slice(), Sortable::No);
                        clicked = clicked.take().or(options.label(ui, *at, line));
                    }
                });
            });
        return clicked;
    }
    // Its first kept line's number: what it heard, less what it keeps.
    let first = kept.map_or(0, |kept| {
        kept.heard
            .saturating_sub(u64::try_from(kept.lines.len()).unwrap_or(u64::MAX))
    });
    let scroll = super::split::asked(ui, id);
    let lines = kept.into_iter().flat_map(|kept| kept.lines.iter());
    let mut finder = Seek::of(ui, id, lines.map(|(_, runs)| plain(runs)));
    super::split::scrolled(
        ui,
        id.with("stream"),
        (first, options.wrap),
        scroll,
        |ui, tops| match kept {
            Some(kept) => {
                tops.look(&options);
                if let Some(finder) = &mut finder {
                    finder.start();
                }
                for (index, (at, runs)) in kept.lines.iter().enumerate() {
                    tops.mark(ui);
                    // Each line by its own number, as the story's are: a
                    // selection is kept by the ids of the lines it runs
                    // between, and a stream that drops old lines as new
                    // ones come must not move it onto other text.
                    let number = first + u64::try_from(index).unwrap_or(u64::MAX);
                    let own = tops.line_id(number);
                    let draw = |ui: &mut egui::Ui| {
                        ui.scope_builder(egui::UiBuilder::new().id(own), |ui| {
                            let line = (right_click, runs.as_slice(), Sortable::Shown(stream));
                            clicked = clicked.take().or(options.label(ui, *at, line));
                        });
                    };
                    if let Some(finder) = &mut finder {
                        finder.line(ui, (&plain(runs), tops.player()), draw);
                    } else {
                        tops.line(ui, number, true, draw);
                    }
                }
            }
            None => {
                ui.weak("Nothing yet.");
            }
        },
    );
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{said, typed};
    use crate::widget::{Chosen, Drawn as _, Widget};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_session::Event;

    /// Help is drawn in two columns, a heading over its commands: a click
    /// on a linked command runs it, one with no link runs nothing.
    #[test]
    fn help_is_two_columns_and_its_links_run() {
        use hydra_session::notice::HelpPart;
        let notice = hydra_session::Notice::help(
            hydra_session::NoticeKind::Info,
            vec![
                HelpPart::Note("Hydra's commands start with .".to_owned()),
                HelpPart::Heading("Travel".to_owned()),
                HelpPart::Entry {
                    command: "go2 help".to_owned(),
                    runs: Some("go2 help".to_owned()),
                    says: "walk anywhere; route2 shows the way, and this is long \
                           enough to wrap within its own column"
                        .to_owned(),
                },
                HelpPart::Entry {
                    command: "portal".to_owned(),
                    runs: None,
                    says: "the ways out that are no direction".to_owned(),
                },
                HelpPart::Entry {
                    command: "cstats attacks [SCOPE] [recent [<n>]] [page <p>] [per <n>]"
                        .to_owned(),
                    runs: None,
                    says: "every attack, a page at a time".to_owned(),
                },
                HelpPart::Entry {
                    command: "map".to_owned(),
                    runs: None,
                    says: "the Map Explorer".to_owned(),
                },
            ],
        );
        let mut harness = Harness::builder().with_size((420.0, 220.0)).build_ui_state(
            move |ui, clicked: &mut Option<Clicked>| {
                if let Some(now) = notice_lines(ui, &notice) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        assert!(harness.query_by_label("Travel").is_some(), "the heading");
        harness.get_by_label("portal").click();
        harness.run();
        assert!(harness.state().is_none(), "no link, nothing run");
        harness.get_by_label("go2 help").click();
        harness.run();
        assert!(
            matches!(harness.state(), Some(Clicked::Command(command)) if command == "go2 help"),
            "{:?}",
            harness.state()
        );
        if let Some(folder) = std::env::var_os("HYDRA_LOOK_AT") {
            let image = harness.render().expect("drawn");
            image
                .save(std::path::Path::new(&folder).join("help.png"))
                .expect("written");
        }
    }

    /// A story that heard a swing, its prompt, and a thought, and the player
    /// typing `look`: every line at 7:08:05 in the evening.
    fn evening() -> Story {
        let mut story = Story::default();
        said(&mut story, "", "You swing.");
        story.hear(&Event::Prompt(">".to_owned()));
        said(&mut story, "thoughts", "[General] hello");
        typed(&mut story, "look");
        for (at, _) in &mut story.lines {
            *at = Stamp::at(19, 8, 5);
        }
        story.streams.stamp_all("thoughts", Stamp::at(19, 8, 5));
        story
    }

    /// `widget` drawn with `lines`, over the evening's story.
    fn drawn(widget: Widget, lines: Lines) -> Harness<'static, ()> {
        let story = evening();
        let mut harness = Harness::builder()
            .with_size((420.0, 200.0))
            .build_ui(move |ui| {
                let seen = Seen {
                    snapshot: None,
                    story: &story,
                    who: None,
                    open: &[],
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let chosen = Chosen {
                    lines: Some(lines),
                    ..Chosen::default()
                };
                let _ = widget.draw_with(ui, &seen, Id::new("lines"), &chosen);
            });
        harness.run();
        harness
    }

    /// A time goes where the page says, said as it says, on the game's
    /// lines, the prompt and what was typed alike; none, as always.
    #[test]
    fn each_line_says_its_time_as_the_page_says() {
        let with = |stamps, seconds, hours| Lines {
            stamps,
            seconds,
            hours,
            ..Lines::default()
        };
        for (lines, says) in [
            (Lines::default(), ["You swing.", ">", ">look"]),
            (
                with(Stamps::Start, false, Hours::Twelve),
                ["[7:08 PM] You swing.", "[7:08 PM] >", "[7:08 PM] >look"],
            ),
            (
                with(Stamps::End, true, Hours::TwentyFour),
                ["You swing. [19:08:05]", "> [19:08:05]", ">look [19:08:05]"],
            ),
        ] {
            let harness = drawn(Widget::Story, lines);
            for said in says {
                assert!(harness.query_by_label(said).is_some(), "{said}");
            }
        }
        let thoughts = drawn(
            Widget::Stream("thoughts".to_owned()),
            with(Stamps::Start, true, Hours::Twelve),
        );
        assert!(
            thoughts
                .query_by_label("[7:08:05 PM] [General] hello")
                .is_some(),
            "a stream's lines too"
        );
    }

    /// A line's time is drawn in the theme's colour for it, the line's own
    /// words as they were.
    #[test]
    fn a_lines_time_takes_the_timestamp_colour() {
        let lines = Lines {
            stamps: Stamps::Start,
            ..Lines::default()
        };
        let runs = [StyledRun::plain("You swing.")];
        let all = lines.with_stamp(Stamp::at(19, 8, 5), &runs);
        assert_eq!(all.len(), 2);
        assert_eq!(
            hydra_ui::run_token(&all[0]),
            Some(hydra_ui::theme::Token::Timestamp)
        );
        assert_eq!(all[1], runs[0]);
    }

    /// A long line wraps in a narrow widget, or with word wrap off stays one
    /// line, the widget scrolling sideways instead.
    #[test]
    fn a_long_line_wraps_unless_the_page_says_not() {
        let long = "You swing a steel broadsword at a kobold, which ducks, rolls, and comes up behind you snarling!";
        let height = |wrap: bool| {
            let mut story = Story::default();
            said(&mut story, "", long);
            let mut harness = Harness::builder()
                .with_size((160.0, 300.0))
                .build_ui(move |ui| {
                    let seen = Seen {
                        snapshot: None,
                        story: &story,
                        who: None,
                        open: &[],
                        tags: None,
                        minimap: None,
                        travel: None,
                        notes: None,
                        trainer: None,
                        hydra: true,
                    };
                    let chosen = Chosen {
                        lines: Some(Lines {
                            wrap,
                            ..Lines::default()
                        }),
                        ..Chosen::default()
                    };
                    let _ = Widget::Story.draw_with(ui, &seen, Id::new("wrap"), &chosen);
                });
            harness.run();
            harness.get_by_label(long).rect().height()
        };
        let (wrapped, one) = (height(true), height(false));
        assert!(wrapped > one * 2.0, "{wrapped} against {one}");
    }

    /// The story leaves out its prompts, or what was typed, when the page
    /// says so, and nothing else.
    #[test]
    fn the_story_leaves_out_prompts_or_what_was_typed() {
        let quiet = drawn(
            Widget::Story,
            Lines {
                prompts: false,
                echo: false,
                ..Lines::default()
            },
        );
        assert!(quiet.query_by_label(">").is_none(), "no prompt");
        assert!(quiet.query_by_label(">look").is_none(), "no echo");
        assert!(quiet.query_by_label("You swing.").is_some());
        let prompts = drawn(
            Widget::Story,
            Lines {
                echo: false,
                ..Lines::default()
            },
        );
        assert!(prompts.query_by_label(">").is_some());
        assert!(prompts.query_by_label(">look").is_none());
    }

    /// A prompt after a line another widget shows is not drawn: with the
    /// Thoughts widget open, a thought leaves no lone `>` in the story; a
    /// prompt that changed still is, and with no Thoughts widget every
    /// prompt after a thought is.
    #[test]
    fn a_prompt_after_a_line_shown_elsewhere_is_not_drawn() {
        let prompt = |text: &str| Event::Prompt(text.to_owned());
        let heard_all = move || {
            let mut story = Story::default();
            said(&mut story, "", "You swing.");
            story.hear(&prompt(">"));
            for _ in 0..2 {
                said(&mut story, "thoughts", "[General] hello");
                story.hear(&prompt(">"));
            }
            said(&mut story, "thoughts", "[General] again");
            story.hear(&prompt("R>"));
            story
        };
        let prompts = |open: Vec<String>| {
            let story = heard_all();
            let mut harness = Harness::builder()
                .with_size((420.0, 400.0))
                .build_ui(move |ui| {
                    let seen = Seen {
                        snapshot: None,
                        story: &story,
                        who: None,
                        open: &open,
                        tags: None,
                        minimap: None,
                        travel: None,
                        notes: None,
                        trainer: None,
                        hydra: true,
                    };
                    let _ = Widget::Story.draw_with(ui, &seen, Id::new("p"), &Chosen::default());
                });
            harness.run();
            (
                harness.query_all_by_label(">").count(),
                harness.query_all_by_label("R>").count(),
            )
        };
        assert_eq!(prompts(vec!["thoughts".to_owned()]), (1, 1), "open");
        assert_eq!(prompts(Vec::new()), (3, 1), "no Thoughts widget");
    }

    /// A blank line drawn earns no prompt after it: nothing was said.
    #[test]
    fn a_prompt_after_a_blank_line_is_not_drawn() {
        let mut story = Story::default();
        for shown in [
            Shown::Game(vec![StyledRun::plain("You swing.")]),
            Shown::Prompt(">".to_owned()),
            Shown::Game(vec![StyledRun::plain("  ")]),
            Shown::Prompt(">".to_owned()),
        ] {
            story.lines.push_back((Stamp::now(), shown));
        }
        let mut harness = Harness::builder()
            .with_size((420.0, 400.0))
            .build_ui(move |ui| {
                let seen = Seen {
                    snapshot: None,
                    story: &story,
                    who: None,
                    open: &[],
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let _ = Widget::Story.draw_with(ui, &seen, Id::new("b"), &Chosen::default());
            });
        harness.run();
        assert_eq!(harness.query_all_by_label(">").count(), 1);
    }

    /// A long story draws only the lines near the view: the oldest, far out
    /// of sight above it, are kept as room and not laid out; the newest are
    /// drawn, and the pane still ends on them.
    #[test]
    fn only_the_lines_near_the_view_are_drawn() {
        let mut story = Story::default();
        for n in 0..400 {
            said(&mut story, "", &format!("Line {n} of the long story."));
        }
        let mut harness = Harness::builder()
            .with_size((420.0, 200.0))
            .build_ui(move |ui| {
                let seen = Seen {
                    snapshot: None,
                    story: &story,
                    who: None,
                    open: &[],
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let _ = Widget::Story.draw_with(ui, &seen, Id::new("long"), &Chosen::default());
            });
        // The first frame lays every line out once, to learn its height.
        harness.run();
        harness.run();
        assert!(
            harness
                .query_by_label("Line 399 of the long story.")
                .is_some(),
            "the newest is drawn"
        );
        assert!(
            harness
                .query_by_label("Line 0 of the long story.")
                .is_none(),
            "the oldest is not"
        );
    }

    /// A blank line the game sent takes a line's room, as a line of text
    /// does: the gap it leaves between the lines either side is two lines.
    #[test]
    fn a_blank_line_from_the_game_is_a_line_tall() {
        let mut story = Story::default();
        said(&mut story, "", "First.");
        // As the story keeps one: no runs at all.
        story.push(hydra_ui::story::Shown::Game(Vec::new()));
        said(&mut story, "", "Second.");
        said(&mut story, "", "Third.");
        let mut harness = Harness::builder()
            .with_size((420.0, 300.0))
            .build_ui(move |ui| {
                let seen = Seen {
                    snapshot: None,
                    story: &story,
                    who: None,
                    open: &[],
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let _ = Widget::Story.draw_with(ui, &seen, Id::new("blank"), &Chosen::default());
            });
        harness.run();
        let top = |text: &str| harness.get_by_label(text).rect().top();
        let line = top("Third.") - top("Second.");
        let gap = top("Second.") - top("First.");
        assert!(
            (gap - 2.0 * line).abs() < 1.0,
            "a blank line between: {gap} against a line's {line}"
        );
    }

    /// Lines the story does not draw -- a hundred thoughts whose own window
    /// is open -- take no room: the game's line after them is at the top,
    /// not under a blank band.
    #[test]
    fn lines_not_drawn_take_no_room() {
        let mut story = Story::default();
        for n in 0..100 {
            said(&mut story, "thoughts", &format!("[General] thought {n}"));
        }
        said(&mut story, "", "The game speaks.");
        let open = vec!["thoughts".to_owned()];
        let mut harness = Harness::builder()
            .with_size((420.0, 2000.0))
            .build_ui(move |ui| {
                let seen = Seen {
                    snapshot: None,
                    story: &story,
                    who: None,
                    open: &open,
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let _ = Widget::Story.draw_with(ui, &seen, Id::new("hidden"), &Chosen::default());
            });
        harness.run();
        let top = harness.get_by_label("The game speaks.").rect().top();
        assert!(top < 40.0, "the line is {top} points down");
    }
}
