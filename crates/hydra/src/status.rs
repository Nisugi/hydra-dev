//! `;status`: one line of what the game state holds right now.
//!
//! ```text
//! [status] Rawknuckle's, Watering Hole (7503251) | HP 190/190 | MP 208/208 | RT 0 | L empty | R plain gift
//! ```

use std::fmt::Write as _;

use hydra_model::{GameState, Hand, Vital};

/// The status line, `elapsed` whole seconds after the last prompt.
pub fn line(state: &GameState, elapsed: u32) -> String {
    let room = match (&state.room.title, &state.room.id) {
        (Some(title), Some(id)) => format!("{title} ({id})"),
        (Some(title), None) => title.clone(),
        (None, Some(id)) => format!("room {id}"),
        (None, None) => "room ?".to_owned(),
    };
    let mut out = format!(
        "[status] {room} | HP {} | MP {} | RT {}",
        gauge(state.health()),
        gauge(state.mana()),
        seconds(state.roundtime_remaining_after(elapsed)),
    );
    if let Some(cast) = state.casttime_remaining_after(elapsed)
        && cast > 0
    {
        let _ = write!(out, " | CT {cast}");
    }
    let _ = write!(
        out,
        " | L {} | R {}",
        hand(&state.left_hand),
        hand(&state.right_hand)
    );
    out
}

/// `190/190`, or the percent when the bar gave no amount; `?` when not told.
fn gauge(vital: Option<Vital>) -> String {
    match vital {
        Some(vital) => vital.amount().map_or_else(
            || format!("{}%", vital.percent),
            |(current, max)| format!("{current}/{max}"),
        ),
        None => "?".to_owned(),
    }
}

/// Seconds, or `?` before the first prompt has set the clock.
fn seconds(left: Option<u32>) -> String {
    left.map_or_else(|| "?".to_owned(), |left| left.to_string())
}

fn hand(hand: &Hand) -> &str {
    match hand {
        Hand::Unknown => "?",
        Hand::Empty => "empty",
        Hand::Holding { name, .. } => name,
    }
}

#[cfg(test)]
mod tests {
    use hydra_model::GameState;
    use hydra_protocol::Parser;

    fn fixture(name: &str) -> GameState {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../hydra-protocol/tests/fixtures")
            .join(name);
        let wire = std::fs::read_to_string(path).unwrap_or_default();
        let mut parser = Parser::new();
        let mut state = GameState::default();
        for frame in parser.push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
        state
    }

    #[test]
    fn nothing_told_is_question_marks() {
        assert_eq!(
            super::line(&GameState::default(), 0),
            "[status] room ? | HP ? | MP ? | RT ? | L ? | R ?"
        );
    }

    #[test]
    fn a_real_capture_reads_as_a_line() {
        let line = super::line(&fixture("m2_model.xml"), 0);
        assert!(
            line.starts_with(
                "[status] Rawknuckle's, Watering Hole (7503251) | HP 190/190 | MP 208/208"
            ),
            "{line}"
        );
    }

    #[test]
    fn roundtime_counts_down_from_the_prompt() {
        // `<roundTime value='1788293730'/>`, then `<prompt time="1788293729">`.
        let state = fixture("combat_exchange.xml");
        assert!(super::line(&state, 0).contains("| RT 1 |"));
        assert!(super::line(&state, 1).contains("| RT 0 |"));
    }
}
