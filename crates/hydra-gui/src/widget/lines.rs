//! The widgets of lines, the story and a stream, drawn as each one's own
//! page says (`hydra_ui::lines`): a time on each line, at its start or its
//! end, with seconds or not, on a 12- or 24-hour clock; word wrap; and the
//! story's prompts and what the player typed, each shown or not.

use egui::Id;
use hydra_ui::StyledRun;
use hydra_ui::lines::{Lines, Prompts, find_text, plain};
use hydra_ui::story::{Shown, Stamp, Story};

use super::find::Seek;
use super::{Clicked, Seen};
use crate::text;
use crate::theme::{self, T};

/// A line of the game's as `options` draw it: its runs, with the time `at`
/// where they put it; the link clicked in it, if one was.
fn label(options: Lines, ui: &mut egui::Ui, at: Stamp, runs: &[StyledRun]) -> Option<Clicked> {
    let all = options.stamped_runs(at, runs);
    let job = text::job(&all, ui.style(), &theme::palette(ui.ctx()));
    let drawn = ui.scope(|ui| {
        if all.iter().any(|run| run.link.is_some()) {
            return text::linked(ui, job, &all).map(Clicked::from);
        }
        ui.label(job);
        None
    });
    drawn.inner
}

/// The story, a stream's lines left out while a widget of it is `open`
/// and Hydra's messages while a Hydra widget is (`hydra`), split when the player scrolls back (`split.rs`); the link clicked in it,
/// if one was. Which lines and prompts are drawn is [`Prompts`]'s to say.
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
            .filter_map(|(_, shown)| find_text(shown, (open, hydra), options)),
    );
    super::split::scrolled(ui, id.with("story"), first, scroll, |ui, tops| {
        tops.look(&options);
        let mut prompts = Prompts::default();
        if let Some(finder) = &mut finder {
            finder.start();
        }
        for (index, (at, shown)) in story.lines.iter().enumerate() {
            tops.mark(ui);
            // Whether the line draws anything, decided -- and the prompts'
            // count kept -- before it is drawn, since a line out of sight is
            // not; and a line that draws nothing takes no room.
            if !prompts.shows(shown, (open, hydra), options) {
                continue;
            }
            let text = finder
                .as_ref()
                .and_then(|_| find_text(shown, (open, hydra), options));
            let line = |ui: &mut egui::Ui| match shown {
                Shown::Game(runs) | Shown::From(_, runs) => {
                    clicked = clicked.take().or(label(options, ui, *at, runs));
                }
                Shown::Typed { prompt, line } => {
                    ui.weak(options.stamped(*at, &format!("{prompt}{line}")));
                }
                Shown::Prompt(prompt) => {
                    ui.weak(options.stamped(*at, prompt));
                }
                Shown::Gap => {
                    ui.colored_label(
                        theme::color(ui.ctx(), T::Wrong),
                        "Some lines were missed here.",
                    );
                }
                Shown::Hydra(text) => {
                    ui.weak(options.stamped(*at, &format!("[Hydra] {text}")));
                }
                Shown::Said(notice) => {
                    clicked = clicked.take().or(notice_lines(ui, notice));
                }
            };
            // Each line by its own number, never its place: a selection is
            // kept by the ids of the lines it runs between, and a place's
            // line changes as old ones go, and text coming in must not change
            // which lines are selected.
            let number = story.dropped + u64::try_from(index).unwrap_or(u64::MAX);
            // Explicit, under the pane's own id: a child by salt still takes
            // its parent's count of children before it, which is the line's
            // place again, and `Ui::id` is the same for both panes.
            let draw = |ui: &mut egui::Ui| {
                let own = egui::UiBuilder::new().id(ui.unique_id().with(number));
                ui.scope_builder(own, line);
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

/// Hydra's answer, coloured by what it is about, a table in fixed width;
/// a linked table drawn as a line with links is, so a click on one is the
/// link's: one of Hydra's own commands, the game's, or a web page.
pub(super) fn notice_lines(ui: &mut egui::Ui, notice: &hydra_session::Notice) -> Option<Clicked> {
    use hydra_session::notice::Body;
    use hydra_ui::RunLink;
    let color = theme::color(ui.ctx(), hydra_ui::lines::notice_token(notice.kind));
    let mut clicked = None;
    match &notice.body {
        Body::Lines(lines) => {
            for line in lines {
                ui.colored_label(color, line);
            }
        }
        Body::Mono(lines) => {
            for line in lines {
                ui.label(egui::RichText::new(line).monospace().color(color));
            }
        }
        Body::Linked { spans, .. } => {
            let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
            for line in spans {
                // Hydra's own command goes with its symbol before it; the
                // game's as the game's own link; a page as a page.
                let runs = hydra_ui::lines::notice_runs(line, &hex);
                let job = text::job(&runs, ui.style(), &theme::palette(ui.ctx()));
                let acted = ui.scope(|ui| text::linked(ui, job, &runs)).inner;
                let Some(text::Acted::Clicked(RunLink::Command { command }, _)) = &acted else {
                    clicked = clicked.or(acted.map(Clicked::from));
                    continue;
                };
                clicked = Some(if hydra_ui::lines::hydras_command(line, command) {
                    Clicked::Command(command.clone())
                } else {
                    Clicked::FromGame(command.clone())
                });
            }
        }
    }
    clicked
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
                        clicked = clicked.take().or(label(options, ui, *at, runs));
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
                    let draw = |ui: &mut egui::Ui| {
                        clicked = clicked.take().or(label(options, ui, *at, runs));
                    };
                    if let Some(finder) = &mut finder {
                        finder.line(ui, (&plain(runs), tops.player()), draw);
                    } else {
                        let number = first + u64::try_from(index).unwrap_or(u64::MAX);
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
    use crate::widget::{Chosen, Drawn, Widget};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use hydra_session::Event;
    use hydra_ui::lines::Stamps;
    use hydra_ui::story::Hours;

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
