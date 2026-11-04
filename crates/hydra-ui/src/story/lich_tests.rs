//! The story while the player's Lich runs: Lich's text or the game's, and
//! the highlights' calls on the game's lines in either.

use std::sync::Arc;

use hydra_protocol::{Frame, Parser};
use hydra_session::lich::{Mark, View};
use hydra_session::{Event, Origin};

use super::{Shown, Story};
use crate::highlight::{HighlightFile, Matcher};

/// The game's `wire`, as the session publishes it.
fn game(story: &mut Story, wire: &str) {
    let mut parser = Parser::new();
    for frame in parser.push_bytes(wire.as_bytes()) {
        let prompt = match &frame {
            Frame::Prompt { text, .. } => Some(text.clone()),
            _ => None,
        };
        story.hear(&Event::Frame(Box::new(frame)));
        if let Some(prompt) = prompt {
            story.hear(&Event::Prompt(prompt));
        }
    }
}

/// What Lich showed, `wire`, each line of it marked `mark`.
fn lich(story: &mut Story, wire: &str, mark: Mark) {
    let mut parser = Parser::new();
    for frame in parser.push_bytes(wire.as_bytes()) {
        story.hear(&Event::LichShown {
            frame: Box::new(frame),
            mark,
        });
    }
}

/// The story's lines, as text.
fn shown(story: &Story) -> Vec<String> {
    story
        .lines
        .iter()
        .map(|(_, shown)| match shown {
            Shown::Game(runs) | Shown::From(_, runs) => {
                runs.iter().map(|run| run.text.as_str()).collect()
            }
            Shown::Typed { prompt, line } => format!("{prompt}{line}"),
            Shown::Prompt(prompt) => prompt.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

/// A story that calls for a sound when a kobold growls.
fn with_highlights() -> Story {
    let file =
        HighlightFile::parse("[highlight.kobold]\ntext = \"growls\"\nsound = \"ding\"\n").unwrap();
    let (matcher, _) = Matcher::new(&file, "GS3:Ashryn");
    let mut story = Story::default();
    story.highlight_with(Some(Arc::new(matcher)));
    story
}

const PROMPT: &str = "<prompt time=\"1\">&gt;</prompt>\n";

/// Lich's view: what Lich shows, its squelch held and its script's words
/// shown, and not the game's copy. The highlight calls once, on the game's
/// line, though Lich hid it.
#[test]
fn lichs_view_shows_lichs_text_and_calls_on_the_games() {
    let mut story = with_highlights();
    story.hear(&Event::LichBegun { login: false });
    assert_eq!(story.view(), View::Lich, "the default");
    game(
        &mut story,
        &format!("A kobold growls.\nThe room.\n{PROMPT}"),
    );
    lich(&mut story, "The room.\n", Mark::Game);
    lich(&mut story, "[go2]>north\n", Mark::Lich);
    lich(&mut story, PROMPT, Mark::Game);
    assert_eq!(shown(&story), ["The room.", "[go2]>north", ">"]);
    assert_eq!(story.calls().len(), 1, "the game's line, which Lich hid");
}

/// The game's view: the game's own text, and Lich's own lines beside it;
/// what Lich forwards, marked, is not shown again.
#[test]
fn the_games_view_shows_the_game_and_lichs_own_lines() {
    let mut story = with_highlights();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Game));
    game(&mut story, &format!("A kobold growls.\n{PROMPT}"));
    lich(&mut story, "The room.\n", Mark::Game);
    lich(&mut story, "Hello from Lich.\n", Mark::Lich);
    lich(&mut story, PROMPT, Mark::Game);
    assert_eq!(shown(&story), ["A kobold growls.", ">", "Hello from Lich."]);
    assert_eq!(story.calls().len(), 1, "once, on the game's");
}

/// A Lich that marks nothing: a line the game said lately is its copy, once,
/// and the rest is Lich's own.
#[test]
fn the_games_view_guesses_when_lich_marks_nothing() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Game));
    game(&mut story, &format!("The room.\n{PROMPT}"));
    lich(
        &mut story,
        &format!("The room.\nThe room.\n[go2]>north\n{PROMPT}"),
        Mark::Unsure,
    );
    assert_eq!(
        shown(&story),
        ["The room.", ">", "The room.", "[go2]>north"],
        "the game said it once: its second copy is Lich's"
    );
}

/// A Lich started late shows the login it was handed again: left out, up to
/// and with its prompt.
#[test]
fn a_late_lichs_login_is_not_shown_twice() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: true });
    lich(
        &mut story,
        &format!("Your worn items are:\n{PROMPT}"),
        Mark::Game,
    );
    lich(&mut story, "Hello from Lich.\n", Mark::Lich);
    assert_eq!(shown(&story), ["Hello from Lich."]);
}

/// A script's command is shown by Lich, as `[go2]>north`: not echoed again.
/// The player's own typing, passed on by Lich, is.
#[test]
fn lichs_commands_are_not_echoed_twice() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::Sent {
        line: "north".to_owned(),
        origin: Origin::Lich,
    });
    story.hear(&Event::Sent {
        line: "look".to_owned(),
        origin: Origin::Player,
    });
    assert_eq!(shown(&story), [">look"]);
}

/// Once Lich has gone, the game's text is shown again; what Lich passed on
/// while it ran is shown once, as Lich's.
#[test]
fn once_lich_is_gone_the_games_text_is_shown() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    game(&mut story, "Passed on.\n");
    lich(&mut story, "Passed on.\n", Mark::Game);
    story.hear(&Event::LichEnded);
    game(&mut story, &format!("The room.\n{PROMPT}"));
    assert_eq!(shown(&story), ["Passed on.", "The room.", ">"]);
}

/// What a Lich that has ended last wrote, arriving after its end, does not
/// bring Lich's view back: the game's text is still shown.
#[test]
fn a_lichs_last_words_after_it_ended_do_not_hide_the_game() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichEnded);
    lich(&mut story, "Lich's last words.\n", Mark::Unsure);
    game(&mut story, &format!("The room.\n{PROMPT}"));
    assert_eq!(shown(&story), ["The room.", ">"]);
}

/// A Lich that failed part-way: what the game said after Lich last passed
/// anything on is shown once Lich has ended, not lost.
#[test]
fn what_lich_never_passed_on_is_shown_when_it_ends() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Lich));
    game(&mut story, "Passed on.\n");
    lich(&mut story, "Passed on.\n", Mark::Game);
    game(&mut story, "Never passed on.\nNor this.\n");
    story.hear(&Event::LichEnded);
    assert_eq!(
        shown(&story),
        ["Passed on.", "Never passed on.", "Nor this."]
    );
}

/// A window the game declared while Lich's text was shown is known when the
/// game's is shown again: its stream is not printed in the story as well.
#[test]
fn a_window_declared_in_lichs_view_is_known_after() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Lich));
    game(
        &mut story,
        "<streamWindow id='speech' title='Speech' ifClosed='' resident='true'/>\n",
    );
    story.hear(&Event::LichEnded);
    game(
        &mut story,
        &format!("<pushStream id='speech'/>You say, \"Hi.\"\n<popStream/>{PROMPT}"),
    );
    assert!(
        !shown(&story).iter().any(|line| line.contains("You say")),
        "{:?}",
        shown(&story)
    );
}

/// What Lich never passed on, shown as it ends, goes where the game's line
/// would have: a stream with no window of its own is not printed in the
/// story.
#[test]
fn what_lich_never_passed_on_is_routed_as_the_games() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Lich));
    game(
        &mut story,
        "<streamWindow id='speech' title='Speech' ifClosed='' resident='true'/>\n",
    );
    game(
        &mut story,
        "<pushStream id='speech'/>You say, \"Hi.\"\n<popStream/>Never passed on.\n",
    );
    story.hear(&Event::LichEnded);
    let shown = shown(&story);
    assert!(
        !shown.iter().any(|line| line.contains("You say")),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|line| line == "Never passed on."),
        "{shown:?}"
    );
}

/// A line shown while the game's view was on is not shown again when Lich
/// ends in Lich's view.
#[test]
fn a_line_shown_in_the_games_view_is_not_shown_again() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Game));
    game(&mut story, "Seen once.\n");
    story.hear(&Event::LichView(View::Lich));
    story.hear(&Event::LichEnded);
    let shown = shown(&story);
    assert_eq!(
        shown.iter().filter(|line| *line == "Seen once.").count(),
        1,
        "{shown:?}"
    );
}

/// A line not shown in Lich's view is shown when Lich ends, though the
/// game's view was switched to before.
#[test]
fn a_line_never_shown_is_shown_whichever_view_is_on_at_the_end() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Lich));
    game(&mut story, "Never passed on.\n");
    story.hear(&Event::LichView(View::Game));
    story.hear(&Event::LichEnded);
    let shown = shown(&story);
    assert!(
        shown.iter().any(|line| line == "Never passed on."),
        "{shown:?}"
    );
}

/// A picture a script placed: in Lich's view, Lich's copy is shown and the
/// game's is not; in the game's, Lich's own is shown beside the game's.
#[test]
fn a_scripts_picture_is_shown_once_in_either_view() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    game(&mut story, "<sagaImage src=\"game.png\"/>\n");
    lich(&mut story, "<sagaImage src=\"lich.png\"/>\n", Mark::Lich);
    let pictures = |story: &Story| -> Vec<String> {
        story
            .lines
            .iter()
            .filter_map(|(_, shown)| match shown {
                Shown::Picture(picture) => Some(picture.src.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(pictures(&story), ["lich.png"], "Lich's view");

    story.hear(&Event::LichView(View::Game));
    lich(&mut story, "<sagaImage src=\"own.png\"/>\n", Mark::Lich);
    lich(&mut story, "<sagaImage src=\"copy.png\"/>\n", Mark::Game);
    assert_eq!(
        pictures(&story),
        ["lich.png", "own.png"],
        "the game's view: Lich's own, not its copy of the game's"
    );
}

/// In Lich's view the combat reader's marks come before Lich's copy of
/// their chunk: each waits for its line and is given it as it comes. A
/// flare said again in the next chunk is coloured again, not taken for the
/// line before; a mark whose line Lich hid is let go once a later mark's
/// line comes.
#[test]
fn lichs_copy_takes_the_marks_that_came_before_it() {
    use hydra_model::state::combat::{LineMark, MarkKind};
    let mark = |line, text: &str, kind| LineMark {
        line,
        text: text.to_owned(),
        kind,
    };
    let flare = || mark(0, FLARE, MarkKind::Flare("acid".to_owned()));
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });

    game(
        &mut story,
        &format!("{FLARE}\n{STUN}\nA kobold swings at you.\n{PROMPT}"),
    );
    story.hear(&Event::Marked(vec![
        flare(),
        mark(1, STUN, MarkKind::StatusYou("stunned")),
    ]));
    lich(
        &mut story,
        &format!("{FLARE}\n{STUN}\nA kobold swings at you.\n{PROMPT}"),
        Mark::Game,
    );

    game(&mut story, &format!("{FLARE}\n{PROMPT}"));
    story.hear(&Event::Marked(vec![flare()]));
    lich(&mut story, &format!("{FLARE}\n{PROMPT}"), Mark::Game);

    game(&mut story, &format!("{STUN}\n{FALLS}\n{PROMPT}"));
    story.hear(&Event::Marked(vec![
        mark(0, STUN, MarkKind::StatusYou("stunned")),
        mark(1, FALLS, MarkKind::Fatal),
    ]));
    lich(&mut story, &format!("{FALLS}\n{PROMPT}"), Mark::Game);
    lich(&mut story, &format!("{STUN}\n"), Mark::Lich);

    let presets: Vec<(String, Option<String>)> = story
        .lines
        .iter()
        .filter_map(|(_, shown)| match shown {
            Shown::Game(runs) => Some((
                runs.iter().map(|run| run.text.as_str()).collect(),
                runs.first()?.preset.clone(),
            )),
            _ => None,
        })
        .collect();
    let line = |text: &str, preset: Option<&str>| (text.to_owned(), preset.map(str::to_owned));
    assert_eq!(
        presets,
        [
            line(FLARE, Some("flare:acid")),
            line(STUN, Some("status_you:stunned")),
            line("A kobold swings at you.", None),
            line(FLARE, Some("flare:acid")),
            // Marked a killing blow: the fatal crit's colour, not a death's.
            line(FALLS, Some(crate::combat_line::FATAL)),
            line(STUN, None),
        ],
        "the stun Lich hid was let go when the kobold fell"
    );
    assert!(story.awaited.is_empty());
}

/// In Lich's view the stream rules' word comes before Lich's copy of the
/// chunk: each line waits, and is put in its stream as Lich shows it.
#[test]
fn lichs_copy_takes_the_stream_rules_word_that_came_before_it() {
    use hydra_session::stream_rules::SortedLine;
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    game(&mut story, &format!("A warg howls.\nThe room.\n{PROMPT}"));
    story.hear(&Event::Sorted(vec![SortedLine {
        stream: "main".to_owned(),
        text: "A warg howls.".to_owned(),
        to: "ambients".to_owned(),
        copy: false,
        kept: false,
    }]));
    assert!(story.streams.get("ambients").is_none(), "not shown yet");
    lich(
        &mut story,
        &format!("A warg howls.\nThe room.\n{PROMPT}"),
        Mark::Game,
    );
    let moved: Vec<(String, String)> = story
        .lines
        .iter()
        .filter_map(|(_, shown)| match shown {
            Shown::From(stream, runs) => Some((
                stream.clone(),
                runs.iter().map(|run| run.text.as_str()).collect(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(moved, [("ambients".to_owned(), "A warg howls.".to_owned())]);
    assert_eq!(
        story.streams.get("ambients").map(|kept| kept.lines.len()),
        Some(1)
    );
    assert!(shown(&story).contains(&"The room.".to_owned()));
}

/// In Lich's view a chunk is held until Lich's prompt ends its copy, not
/// until the game's word is done: moved to combat, its prompt goes too.
#[test]
fn lichs_copy_is_held_until_its_prompt_and_moved_whole() {
    use hydra_session::stream_rules::{COMBAT, SortedLine};
    let mut story = Story::default();
    story.hold_chunks(true);
    story.hear(&Event::LichBegun { login: false });
    let chunk = format!(
        "You swing at a kobold.

A kobold dies.
{PROMPT}"
    );
    game(&mut story, &chunk);
    let moved = |text: &str| SortedLine {
        stream: "main".to_owned(),
        text: text.to_owned(),
        to: COMBAT.to_owned(),
        copy: false,
        kept: false,
    };
    story.hear(&Event::Sorted(vec![
        moved("You swing at a kobold."),
        moved("A kobold dies."),
    ]));
    story.hear(&Event::ChunkDone);
    assert!(story.lines.is_empty(), "Lich has shown nothing yet");
    lich(&mut story, &chunk, Mark::Game);
    assert!(!story.holding(), "Lich's prompt ends the chunk");
    assert!(
        story
            .lines
            .iter()
            .all(|(_, shown)| matches!(shown, Shown::From(stream, _) if stream == COMBAT)),
        "{:?}",
        story.lines
    );
    let combat: Vec<String> = story
        .streams
        .get(COMBAT)
        .expect("combat")
        .lines
        .iter()
        .map(|(_, runs)| runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    assert_eq!(
        combat,
        ["You swing at a kobold.", "", "A kobold dies.", ">"]
    );
}

const FLARE: &str = "** Your bow flares with acid! **";
const STUN: &str = "You are stunned for 5 rounds!";
const FALLS: &str = "The kobold falls to the ground and dies.";

/// In Lich's view the lookout's word comes before Lich's copy of the chunk:
/// each line waits, and is copied into the lookout's stream, and marked
/// when asked, as Lich shows it; a line both a stream rule and the lookout
/// spoke of is put in both streams.
#[test]
fn lichs_copy_takes_the_lookouts_word_that_came_before_it() {
    use hydra_session::player_log::feed::Noticed;
    use hydra_session::stream_rules::SortedLine;
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    game(
        &mut story,
        &format!("A hooded figure waves.\nThe room.\n{PROMPT}"),
    );
    story.hear(&Event::Sorted(vec![SortedLine {
        stream: "main".to_owned(),
        text: "A hooded figure waves.".to_owned(),
        to: "ambients".to_owned(),
        copy: true,
        kept: false,
    }]));
    story.hear(&Event::Lookout {
        lines: vec![Noticed {
            stream: "main".to_owned(),
            text: "A hooded figure waves.".to_owned(),
            stat: false,
        }],
        mark: true,
    });
    assert!(story.streams.get("lookout").is_none(), "not shown yet");
    lich(
        &mut story,
        &format!("A hooded figure waves.\nThe room.\n{PROMPT}"),
        Mark::Game,
    );
    let count = |stream: &str| story.streams.get(stream).map_or(0, |kept| kept.lines.len());
    assert_eq!((count("lookout"), count("ambients")), (1, 1));
    let marked = story.lines.iter().any(|(_, shown)| match shown {
        Shown::Game(runs) => {
            runs.iter().map(|run| run.text.as_str()).collect::<String>() == "A hooded figure waves."
                && runs
                    .iter()
                    .all(|run| run.preset.as_deref() == Some(crate::lookout_line::PRESET))
        }
        _ => false,
    });
    assert!(marked, "marked in the story, as asked");
}

/// In Lich's view a quiet answer's lines come again as Lich's copy, after
/// the answer is over: left out as they come, and Lich's other lines shown.
#[test]
fn lichs_copy_of_a_quiet_answer_is_left_out() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::Quiet(true));
    game(&mut story, &format!("You own a sloop.\n{PROMPT}"));
    story.hear(&Event::Quiet(false));
    game(&mut story, &format!("A gull cries.\n{PROMPT}"));
    lich(
        &mut story,
        &format!("You own a sloop.\n{PROMPT}A gull cries.\n{PROMPT}"),
        Mark::Game,
    );
    let shown = shown(&story);
    assert!(shown.contains(&"A gull cries.".to_owned()), "{shown:?}");
    assert!(
        !shown.iter().any(|line| line.contains("sloop")),
        "{shown:?}"
    );
}

/// The combat stream's lines, as text.
fn combat_text(story: &Story) -> Vec<String> {
    story
        .streams
        .get(hydra_session::stream_rules::COMBAT)
        .map(|stream| {
            stream
                .lines
                .iter()
                .map(|(_, runs)| runs.iter().map(|run| run.text.as_str()).collect())
                .collect()
        })
        .unwrap_or_default()
}

/// In Lich's view a script's attack, echoed by Lich before the game's
/// answer, goes to combat with its fight, ahead of it; one the stream rules
/// did not sort stays in the story.
#[test]
fn a_scripts_attack_goes_with_its_fight() {
    use hydra_session::stream_rules::{COMBAT, SortedLine};
    let mut story = Story::default();
    story.hold_chunks(true);
    story.hear(&Event::LichBegun { login: false });
    let moved = |stream: &str, text: &str| SortedLine {
        stream: stream.to_owned(),
        text: text.to_owned(),
        to: COMBAT.to_owned(),
        copy: false,
        kept: false,
    };
    lich(&mut story, "[bigshot]>stance offensive\n", Mark::Lich);
    lich(&mut story, "[bigshot]>fire #1160177756\n", Mark::Lich);
    let chunk = format!("You fire a faewood arrow at a triton.\nRoundtime: 4 sec.\n{PROMPT}");
    game(&mut story, &chunk);
    story.hear(&Event::Sorted(vec![
        moved("cmd/lich", "fire #1160177756"),
        moved("main", "You fire a faewood arrow at a triton."),
        moved("main", "Roundtime: 4 sec."),
    ]));
    story.hear(&Event::ChunkDone);
    lich(&mut story, &chunk, Mark::Game);
    assert_eq!(
        combat_text(&story),
        [
            "[bigshot]>fire #1160177756",
            "You fire a faewood arrow at a triton.",
            "Roundtime: 4 sec.",
            ">"
        ]
    );
    let story_lines: Vec<&Shown> = story
        .lines
        .iter()
        .map(|(_, shown)| shown)
        .filter(|shown| !matches!(shown, Shown::From(stream, _) if stream == COMBAT))
        .collect();
    assert_eq!(story_lines.len(), 1, "{story_lines:?}");
    assert!(
        matches!(story_lines[0], Shown::Game(runs) if runs[0].text == "[bigshot]>stance offensive"),
        "{story_lines:?}"
    );
}

/// A stance typed with a creature by goes to combat with its answer, the
/// prompt it was typed on with it; a line typed that no rule sorted stays.
#[test]
fn a_stance_typed_in_a_fight_goes_with_its_answer() {
    use hydra_session::stream_rules::{COMBAT, SortedLine};
    let mut story = Story::default();
    story.hold_chunks(true);
    let sent = |line: &str| Event::Sent {
        line: line.to_owned(),
        origin: Origin::Player,
    };
    story.hear(&sent("look"));
    story.hear(&sent("stance offensive"));
    game(
        &mut story,
        &format!("You are now in an offensive stance.\n{PROMPT}"),
    );
    story.hear(&Event::Sorted(vec![
        SortedLine {
            stream: "cmd/player".to_owned(),
            text: "stance offensive".to_owned(),
            to: COMBAT.to_owned(),
            copy: false,
            kept: false,
        },
        SortedLine {
            stream: "main".to_owned(),
            text: "You are now in an offensive stance.".to_owned(),
            to: COMBAT.to_owned(),
            copy: false,
            kept: false,
        },
    ]));
    story.hear(&Event::ChunkDone);
    assert_eq!(
        combat_text(&story),
        [
            ">stance offensive",
            "You are now in an offensive stance.",
            ">"
        ]
    );
    assert!(
        matches!(&story.lines[0].1, Shown::Typed { line, .. } if line == "look"),
        "{:?}",
        story.lines
    );
}

/// A search, and eloot's command for it, are copied to loot whole, the
/// creature fading and the prompt with them; the story keeps every line.
#[test]
fn a_search_is_copied_to_loot_whole() {
    use hydra_session::stream_rules::{LOOT, SortedLine};
    let mut story = Story::default();
    story.hold_chunks(true);
    story.hear(&Event::LichBegun { login: false });
    let copied = |stream: &str, text: &str| SortedLine {
        stream: stream.to_owned(),
        text: text.to_owned(),
        to: LOOT.to_owned(),
        copy: true,
        kept: false,
    };
    lich(&mut story, "[eloot]>loot #1160646007\n", Mark::Lich);
    let chunk = format!(
        "You search the triton psionicist.\nShe had nothing of interest.\nThe triton psionicist fades into transparency.\n{PROMPT}"
    );
    game(&mut story, &chunk);
    story.hear(&Event::Sorted(vec![
        copied("cmd/lich", "loot #1160646007"),
        copied("main", "You search the triton psionicist."),
        copied("main", "She had nothing of interest."),
        copied("main", "The triton psionicist fades into transparency."),
    ]));
    story.hear(&Event::ChunkDone);
    lich(&mut story, &chunk, Mark::Game);
    let loot: Vec<String> = story
        .streams
        .get(LOOT)
        .expect("loot")
        .lines
        .iter()
        .map(|(_, runs)| runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    assert_eq!(
        loot,
        [
            "[eloot]>loot #1160646007",
            "You search the triton psionicist.",
            "She had nothing of interest.",
            "The triton psionicist fades into transparency.",
            ">"
        ]
    );
    assert!(
        story
            .lines
            .iter()
            .all(|(_, shown)| matches!(shown, Shown::Game(_) | Shown::Prompt(_))),
        "{:?}",
        story.lines
    );
}

/// Two shots word for word alike, each sorted before Lich shows it: the
/// second's sort waits for its own lines, never the first's, and both go
/// to combat whole.
#[test]
fn a_shot_like_the_last_is_moved_too() {
    use hydra_session::stream_rules::{COMBAT, SortedLine};
    let mut story = Story::default();
    story.hold_chunks(true);
    story.hear(&Event::LichBegun { login: false });
    let moved = |text: &str| SortedLine {
        stream: "main".to_owned(),
        text: text.to_owned(),
        to: COMBAT.to_owned(),
        copy: false,
        kept: false,
    };
    let chunk = format!("You fire a faewood arrow at a triton.\nRoundtime: 4 sec.\n{PROMPT}");
    for _ in 0..2 {
        game(&mut story, &chunk);
        story.hear(&Event::Sorted(vec![
            moved("You fire a faewood arrow at a triton."),
            moved("Roundtime: 4 sec."),
        ]));
        story.hear(&Event::ChunkDone);
        lich(&mut story, &chunk, Mark::Game);
    }
    assert!(
        story
            .lines
            .iter()
            .all(|(_, shown)| matches!(shown, Shown::From(stream, _) if stream == COMBAT)),
        "{:?}",
        story.lines
    );
    assert_eq!(combat_text(&story).len(), 6, "{:?}", combat_text(&story));
}

/// A script's echo names it, its folder too.
#[test]
fn an_echo_names_its_script() {
    assert_eq!(
        super::script_echo("[custom/volley]>weapon volley"),
        Some("weapon volley")
    );
    assert_eq!(super::script_echo("[bigshot]>fire #1"), Some("fire #1"));
    assert_eq!(super::script_echo("[LNet]: hi"), None);
}

/// The lines of `stream`, as text.
fn streamed(story: &Story, stream: &str) -> Vec<String> {
    story
        .streams
        .get(stream)
        .map(|kept| {
            kept.lines
                .iter()
                .map(|(_, runs)| runs.iter().map(|run| run.text.as_str()).collect())
                .collect()
        })
        .unwrap_or_default()
}

/// A story whose Lich lines are sorted by `rules`, a rules file.
fn sorting_lich(rules: &str) -> Story {
    let rules = hydra_session::stream_rules::Rules::parse(rules).expect("rules");
    let (rules, left_out) = hydra_session::stream_rules::StreamRules::new(&rules);
    assert!(left_out.is_empty(), "{left_out:?}");
    let mut story = Story::default();
    story.sort_lich_by(Some(rules));
    story
}

const SCRIPT_RULE: &str =
    "[[rule]]\nname = \"Scripts\"\nregex = '^\\[\\w+\\]: '\nto = \"scripts\"\n";

/// A line of Lich's own a rule finds is moved into the rule's stream, as a
/// game line would be, and leaves the story as the stream's own; one no
/// rule finds stays.
#[test]
fn lichs_own_lines_are_sorted_by_the_stream_rules() {
    let mut story = sorting_lich(SCRIPT_RULE);
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Game));
    game(&mut story, &format!("The room.\n{PROMPT}"));
    lich(
        &mut story,
        "[bigshot]: resting now\nHello from Lich.\n",
        Mark::Lich,
    );
    assert_eq!(streamed(&story, "scripts"), ["[bigshot]: resting now"]);
    assert!(
        story.lines.iter().any(|(_, shown)| matches!(
            shown,
            Shown::From(stream, runs) if stream == "scripts" && runs[0].text == "[bigshot]: resting now"
        )),
        "moved: in the story as the stream's own"
    );
    assert_eq!(
        shown(&story),
        [
            "The room.",
            ">",
            "[bigshot]: resting now",
            "Hello from Lich."
        ]
    );
}

/// A copy rule keeps the line in the story as well.
#[test]
fn a_copy_rule_keeps_lichs_line_in_the_story() {
    let mut story = sorting_lich(
        "[[rule]]\nname = \"Scripts\"\nregex = '^\\[\\w+\\]: '\nto = \"scripts\"\ncopy = true\n",
    );
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Game));
    lich(&mut story, "[bigshot]: resting now\n", Mark::Lich);
    assert_eq!(streamed(&story, "scripts"), ["[bigshot]: resting now"]);
    assert!(
        story
            .lines
            .iter()
            .any(|(_, shown)| matches!(shown, Shown::Game(_))),
        "copied: still the story's own"
    );
}

/// In Lich's view too, its own lines are sorted; its copy of the game's
/// waits for the session's word, as before.
#[test]
fn lichs_view_sorts_lichs_own_lines_only() {
    let mut story = sorting_lich(SCRIPT_RULE);
    story.hear(&Event::LichBegun { login: false });
    game(&mut story, &format!("[kobold]: growls\n{PROMPT}"));
    lich(&mut story, "[kobold]: growls\n", Mark::Game);
    lich(&mut story, "[bigshot]: resting now\n", Mark::Lich);
    lich(&mut story, PROMPT, Mark::Game);
    assert_eq!(streamed(&story, "scripts"), ["[bigshot]: resting now"]);
}

/// A rule that asks for fighting cannot be tried on a script's line, which
/// comes in no chunk: passed over.
#[test]
fn a_rule_asking_for_fighting_passes_over_lichs_lines() {
    let mut story = sorting_lich(
        "[[rule]]\nname = \"Fights\"\nregex = '^\\[\\w+\\]: '\nfighting = true\nto = \"combat\"\n",
    );
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Game));
    lich(&mut story, "[bigshot]: resting now\n", Mark::Lich);
    assert!(streamed(&story, "combat").is_empty());
    assert_eq!(shown(&story), ["[bigshot]: resting now"]);
}

/// With no rules given, Lich's lines stay where they came.
#[test]
fn without_rules_lichs_lines_stay() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    story.hear(&Event::LichView(View::Game));
    lich(&mut story, "[bigshot]: resting now\n", Mark::Lich);
    assert!(streamed(&story, "scripts").is_empty());
    assert_eq!(shown(&story), ["[bigshot]: resting now"]);
}
