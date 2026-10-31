//! A spell laid on a room, read off the wire: Breeze: the character's own evoke
//! is known to end on its level's last beat, and its stop line ends it.

use hydra_model::GameState;
use hydra_protocol::Parser;

/// A level 100's evoke, as the game sent it: the spell prepared, let go,
/// the breeze rising a prompt later.
const EVOKED: &str = concat!(
    "<dialogData id='expr'><label id='yourLvl' value='Level 100' top='0' left='0' align='n' width='160' height='15'/></dialogData>\n",
    "<nav rm='7503201'/>\n",
    "<prompt time=\"1000\">&gt;</prompt>\n",
    "<spell>Breeze</spell>\n",
    "You speak the words for Breeze, beckoning the turbulence and anger of the wind spirits to tear through the dangers before you...\n",
    "Your spell is ready.\n",
    "<prompt time=\"1000\">&gt;</prompt>\n",
    "<spell>None</spell>\n",
    "You gesture.\n",
    "Cast Roundtime 3 Seconds.\n",
    "<prompt time=\"1000\">&gt;</prompt>\n",
    "A strong breeze suddenly picks up and begins to blow around in different directions through the area!\n",
    "<prompt time=\"1000\">&gt;</prompt>\n",
);

fn fed(state: &mut GameState, parser: &mut Parser, wire: &str) {
    for frame in parser.push_bytes(wire.as_bytes()) {
        state.apply(&frame);
    }
}

#[test]
fn the_characters_own_breeze_ends_on_its_last_beat_or_its_stop() {
    let (mut state, mut parser) = (GameState::default(), Parser::new());
    fed(&mut state, &mut parser, EVOKED);
    let blowing = state.room_spell_here("Breeze").expect("a breeze here");
    assert_eq!(blowing.ends_at, Some(1297), "300 seconds cut to 297");
    fed(
        &mut state,
        &mut parser,
        "A strong breeze continues to swirl through the area.\n<prompt time=\"1009\">&gt;</prompt>\n",
    );
    assert_eq!(
        state.room_spell_here("Breeze").map(|b| b.ends_at),
        Some(Some(1297))
    );
    fed(
        &mut state,
        &mut parser,
        "The strong breeze stops as suddenly as it arrived.\n<prompt time=\"1297\">&gt;</prompt>\n",
    );
    assert_eq!(state.room_spell_here("Breeze"), None);
}
