//! The story's timing (`crate::perf`): each stage from the session's clock
//! to the window's paint.

use std::time::{Duration, Instant};

use hydra_protocol::Parser;
use hydra_session::lich::{Mark, View};
use hydra_session::{Event, Origin};

use super::Story;

const MS: Duration = Duration::from_millis(1);

/// The game's `wire`, its bytes arriving `at`.
fn game(story: &mut Story, at: Instant, wire: &str) {
    story.hear(&Event::Clock(at));
    for frame in Parser::new().push_bytes(wire.as_bytes()) {
        story.hear(&Event::Frame(Box::new(frame)));
    }
}

/// A command: typed, written 2 ms later, answered 50 ms after that, and
/// painted 10 ms after the answer arrived.
#[test]
fn a_command_is_timed_typed_to_sent_to_reply_to_screen() {
    let mut story = Story::default();
    let typed = Instant::now();
    story.typing(typed);
    story.hear(&Event::Clock(typed + 2 * MS));
    story.hear(&Event::Sent {
        line: "look".to_owned(),
        origin: Origin::Player,
    });
    game(&mut story, typed + 52 * MS, "The room.\n");
    story.painted(typed + 60 * MS, typed + 62 * MS);
    let perf = &story.perf;
    assert_eq!(perf.sent.spread(), Some((2 * MS, 2 * MS)));
    assert_eq!(perf.reply.spread(), Some((50 * MS, 50 * MS)));
    assert_eq!(perf.screen.spread(), Some((10 * MS, 10 * MS)));
    assert_eq!(perf.line.spread(), Some((10 * MS, 10 * MS)));
    assert_eq!(perf.paint.len(), 0, "the window's own to time");
}

/// A line Hydra handles, typed and never written, is not timed, and does
/// not pair the next written line with the wrong keypress.
#[test]
fn a_line_never_written_is_not_timed() {
    let mut story = Story::default();
    let typed = Instant::now();
    story.typing(typed);
    story.hear(&Event::Claimed(".help".to_owned()));
    story.typing(typed + 100 * MS);
    story.hear(&Event::Clock(typed + 101 * MS));
    story.hear(&Event::Sent {
        line: "look".to_owned(),
        origin: Origin::Player,
    });
    assert_eq!(story.perf.sent.spread(), Some((MS, MS)));
}

/// In Lich's view, Lich's copy of a game line is timed from the game's
/// bytes: through Lich, and to the screen.
#[test]
fn lichs_copy_is_timed_from_the_games_bytes() {
    let mut story = Story::default();
    story.hear(&Event::LichBegun { login: false });
    assert_eq!(story.view(), View::Lich);
    let arrived = Instant::now();
    game(&mut story, arrived, "A kobold growls.\n");
    for frame in Parser::new().push_bytes(b"A kobold growls.\n") {
        story.hear(&Event::LichShown {
            frame: Box::new(frame),
            mark: Mark::Game,
        });
    }
    story.painted(arrived + 25 * MS, arrived + 30 * MS);
    assert_eq!(story.perf.lich.len(), 1);
    assert_eq!(story.perf.line.spread(), Some((30 * MS, 30 * MS)));
}
