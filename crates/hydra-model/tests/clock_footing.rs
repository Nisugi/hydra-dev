//! The game clock keeps its footing across prompts: a prompt that agrees
//! with the count to the second does not start the second over, so a clock
//! read between prompts neither skips nor repeats a step; one that
//! disagrees moves the count to the server's.

use std::time::Duration;

use hydra_model::GameState;
use hydra_protocol::Frame;

fn prompt(state: &mut GameState, time: &str) {
    state.apply(&Frame::Prompt {
        time: time.to_owned(),
        text: ">".to_owned(),
    });
}

#[test]
fn a_prompt_that_agrees_keeps_the_count_and_one_that_differs_moves_it() {
    let mut state = GameState::default();
    prompt(&mut state, "1000");
    let first = state.until_next_second().expect("a clock");
    std::thread::sleep(Duration::from_millis(300));
    prompt(&mut state, "1000");
    let kept = state.until_next_second().expect("a clock");
    assert!(
        kept + Duration::from_millis(250) < first,
        "the second is not started over: {kept:?} against {first:?}"
    );
    assert_eq!(state.game_time_now(), Some(1000));
    prompt(&mut state, "1005");
    let moved = state.until_next_second().expect("a clock");
    assert!(
        moved > Duration::from_millis(950),
        "the server's clock moved: the count starts afresh ({moved:?})"
    );
    assert_eq!(state.game_time_now(), Some(1005));
}

/// A prompt a second later that agrees with the count moves the count's
/// start with it: the time between the two is counted once, not twice.
#[test]
fn a_later_prompt_that_agrees_does_not_count_the_gap_twice() {
    let mut state = GameState::default();
    prompt(&mut state, "1000");
    std::thread::sleep(Duration::from_millis(1050));
    assert_eq!(state.game_time_now(), Some(1001));
    prompt(&mut state, "1001");
    assert_eq!(state.game_time_now(), Some(1001));
}
