//! What the GUI's tests draw: Ashryn mid-hunt, as a snapshot and a story.
//!
//! A story here hears what the session publishes: frames, as the parser
//! makes them from the wire, and prompts and sent lines.

use hydra_model::{ChunkLine, GameState, RoomItem};
use hydra_protocol::frame::{Amount, Link, LinkKind, ProgressBar, Style, TextFrame};
use hydra_protocol::runs::Run;
use hydra_protocol::{Frame, Parser};
use hydra_session::{Event, Generation, Origin, Snapshot, State};
use hydra_ui::Story;

fn bar(id: &str, percent: u32, current: i32, max: i32) -> Frame {
    Frame::ProgressBar(ProgressBar {
        id: id.to_owned(),
        dialog: Some("minivitals".to_owned()),
        percent,
        text: format!("{id} {current}/{max}"),
        amount: Some(Amount { current, max }),
        time_remaining_secs: None,
        attrs: Vec::new(),
    })
}

fn item(noun: &str, text: &str) -> RoomItem {
    RoomItem {
        id: format!("-{}", noun.len()),
        noun: noun.to_owned(),
        text: text.to_owned(),
        before: None,
        after: None,
        status: None,
    }
}

/// Ashryn mid-hunt: hurt, holding a sword, a kobold and a player in the
/// room, in roundtime.
pub(crate) fn snapshot() -> Snapshot {
    let mut state = GameState::default();
    state.apply(&bar("health", 87, 348, 400));
    state.apply(&bar("mana", 40, 48, 120));
    state.apply(&Frame::LeftHand {
        item: "a steel broadsword".to_owned(),
        link: None,
    });
    state.apply(&Frame::RightHand {
        item: "Empty".to_owned(),
        link: None,
    });
    state.apply(&Frame::Prompt {
        time: "1000".to_owned(),
        text: ">".to_owned(),
    });
    state.roundtime_ends = Some(1_030);
    // A kobold, hostile as the game first says: its status, then the room's
    // bold link that registers it, a target (`widget/draw.rs`).
    state.apply(&Frame::CreatureStatus {
        id: "-6".to_owned(),
        attrs: vec![
            ("exist".to_owned(), "-6".to_owned()),
            ("hostile".to_owned(), "1".to_owned()),
        ],
    });
    let kobold = Run {
        text: "kobold".to_owned(),
        style: Style {
            bold_depth: 1,
            ..Style::default()
        },
        link: Some(Link {
            kind: LinkKind::Exist {
                id: "-6".to_owned(),
                noun: "kobold".to_owned(),
            },
            text: "kobold".to_owned(),
            coord: None,
        }),
        inner_link: None,
    };
    let mut seen = ChunkLine::plain("You also see a ").runs;
    seen.runs.push(kobold);
    state.apply(&Frame::Component {
        id: "room objs".to_owned(),
        body: seen,
    });
    state.apply(&Frame::Component {
        id: "room players".to_owned(),
        body: ChunkLine::plain("").runs,
    });
    // As the model keeps it: the subtitle less its leading ` - `, with no
    // brackets.
    state.room.title = Some("Rawknuckle's, Watering Hole".to_owned());
    state.room.exits = Some(vec!["north".to_owned(), "out".to_owned()]);
    state.room.creatures = vec![item("kobold", "a kobold")];

    state.room.players = vec![item("Maravel", "Maravel")];
    Snapshot {
        state,
        lifecycle: State::Ready,
        generation: Generation::FIRST,
    }
}

/// `wire` heard by `story`, as the session publishes it: each frame the
/// parser makes of it, and each prompt also as a prompt.
pub(crate) fn heard(story: &mut Story, wire: &str) {
    let mut parser = Parser::new();
    for frame in parser.push_bytes(wire.as_bytes()) {
        if let Frame::Prompt { text, .. } = &frame {
            story.hear(&Event::Prompt(text.clone()));
        }
        story.hear(&Event::Frame(Box::new(frame)));
    }
}

/// `text`, a line said on `stream` (`""` for the main window), heard by
/// `story`.
pub(crate) fn said(story: &mut Story, stream: &str, text: &str) {
    let wire = if stream.is_empty() {
        format!("{text}\n")
    } else {
        format!("<pushStream id=\"{stream}\"/>{text}\n<popStream/>")
    };
    heard(story, &wire);
}

/// A line of `runs` on `stream`, heard by `story`: a text frame for each
/// run, the last ending the line, as the parser makes them.
pub(crate) fn line(story: &mut Story, stream: &str, runs: &[Run]) {
    let last = runs.len().saturating_sub(1);
    for (at, run) in runs.iter().enumerate() {
        story.hear(&Event::Frame(Box::new(Frame::Text(TextFrame {
            content: run.text.clone(),
            stream: stream.to_owned(),
            style: run.style.clone(),
            link: run.link.clone(),
            inner_link: run.inner_link.clone(),
            ends_line: at == last,
        }))));
    }
}

/// `line` sent on the character, as the player typed it.
pub(crate) fn typed(story: &mut Story, line: &str) {
    story.hear(&Event::Sent {
        line: line.to_owned(),
        origin: Origin::Player,
    });
}

/// What Hydra says in the fixture's story.
pub(crate) const TOLD: &str = "Hydra is watching.";

/// Ashryn's story: a swing, its prompt, `look` typed after it, and a word
/// from Hydra.
pub(crate) fn story() -> Story {
    let mut story = Story::default();
    said(&mut story, "", "You swing a steel broadsword at a kobold!");
    story.hear(&Event::Prompt(">".to_owned()));
    typed(&mut story, "look");
    story.tell(TOLD);
    story
}

/// Keep every text cursor drawn steady from the next frame on: a cursor's
/// blink follows the test's clock, which runs on while pictures load, so a
/// slower machine would catch it dark in a picture.
pub(crate) fn steady_cursor(ctx: &egui::Context) {
    let blinks = [egui::Theme::Dark, egui::Theme::Light]
        .into_iter()
        .any(|theme| ctx.style_of(theme).visuals.text_cursor.blink);
    if blinks {
        ctx.all_styles_mut(|style| style.visuals.text_cursor.blink = false);
    }
}

/// The turn to draw: one picture at a time across the tests, since each
/// makes a GPU device to draw it, and several made at once crash the
/// process on some Windows drivers.
pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Take `harness`'s picture as `name`, compared with the snapshot kept, as
/// closely as [`leeway`] says.
pub(crate) fn picture<State>(harness: &mut egui_kittest::Harness<'_, State>, name: &str) {
    let _turn = one_at_a_time();
    let size = harness.ctx.content_rect().size() * harness.ctx.pixels_per_point();
    let mut options = egui_kittest::SnapshotOptions::default();
    options.failed_pixel_count_threshold = options.failed_pixel_count_threshold.max(leeway(size));
    harness.snapshot_options(name, &options);
}

/// How many of a picture's pixels may differ from the snapshot kept, `size`
/// being the picture's in pixels: none on the machine the snapshots are
/// drawn on (`kittest.toml` says how close each system is held); in CI,
/// twice a row and a column's worth.
///
/// CI draws on other machines, whose rasterizers shade the edge of a shape
/// that falls between two pixels the other way: a line of pixels along the
/// edge, not a change to what is drawn. A real change that small passes CI,
/// and is caught where the snapshots are drawn.
pub(crate) fn leeway(size: egui::Vec2) -> usize {
    if std::env::var_os("CI").is_none() {
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a picture's sides: whole, and some hundreds of pixels"
    )]
    let edges = (size.x + size.y).round() as usize;
    2 * edges
}
