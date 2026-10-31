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

/// A second's instant is the tick the prompts place, whole seconds on from
/// it: the clock's own second is where its count started, a later one that
/// many seconds after, an earlier one before; no clock, no instant.
#[test]
fn a_seconds_instant_is_counted_from_the_tick() {
    let mut state = GameState::default();
    assert_eq!(state.instant_of(1000), None);
    prompt(&mut state, "1000");
    let tick = state.instant_of(1000).expect("a clock");
    assert_eq!(
        state.instant_of(1003).expect("later"),
        tick + Duration::from_secs(3)
    );
    assert_eq!(
        state.instant_of(998).expect("earlier"),
        tick.checked_sub(Duration::from_secs(2))
            .expect("an earlier instant")
    );
}

/// The wait out of roundtime runs to the tick of the later end, the cast
/// roundtime's counted unless only the roundtime is asked for; nothing
/// running is no wait; no clock, no answer.
#[test]
fn the_wait_out_of_roundtime_runs_to_the_tick() {
    let mut state = GameState::default();
    assert_eq!(state.until_out_of_roundtime(), None);
    prompt(&mut state, "1000");
    assert_eq!(state.until_out_of_roundtime(), Some(Duration::ZERO));
    state.apply(&Frame::RoundTime { value: 1002 });
    state.apply(&Frame::CastTime { value: 1003 });
    let both = state.until_out_of_roundtime().expect("a clock");
    let hard = state.until_roundtime_over().expect("a clock");
    assert!(
        both > Duration::from_millis(2900) && both <= Duration::from_secs(3),
        "{both:?}"
    );
    assert!(
        hard > Duration::from_millis(1900) && hard <= Duration::from_secs(2),
        "{hard:?}"
    );
    state.apply(&Frame::RoundTime { value: 999 });
    state.apply(&Frame::CastTime { value: 1000 });
    assert_eq!(state.until_out_of_roundtime(), Some(Duration::ZERO));
}
