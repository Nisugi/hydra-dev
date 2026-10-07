//! What a play window shows beside the story, projected from a snapshot.
//!
//! Unknown is never shown as zero or empty: a gauge the game has not
//! reported, a compass not yet seen, a clock before the first prompt are
//! `None`.

use hydra_model::{GameState, RoomItem, Vital};
use hydra_session::State;

use crate::run::{StyledRun, styled};

/// The four gauges, in the order a window shows them: label and wire id.
const GAUGES: [(&str, &str); 4] = [
    ("Health", "health"),
    ("Mana", "mana"),
    ("Stamina", "stamina"),
    ("Spirit", "spirit"),
];

/// One gauge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VitalView {
    /// What the window calls it.
    pub label: &'static str,
    /// What the game reported; `None` until it has.
    pub vital: Option<Vital>,
}

/// The room, as far as it has been seen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomView {
    /// The room's name.
    pub title: Option<String>,
    /// The game's room id.
    pub id: Option<String>,
    /// The description, as the game styled it.
    pub description: Option<Vec<StyledRun>>,
    /// The compass's ways out; `None` before the compass has been seen.
    pub exits: Option<Vec<String>>,
    /// Creatures, by what the room calls them.
    pub creatures: Vec<String>,
    /// Other objects.
    pub objects: Vec<String>,
    /// Other players, each with what it is doing when the room says.
    pub players: Vec<String>,
}

/// What a play window shows beside the story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayView {
    /// How the session is connected.
    pub lifecycle: State,
    /// The room.
    pub room: RoomView,
    /// Health, mana, stamina and spirit.
    pub vitals: [VitalView; 4],
    /// Seconds of roundtime left; `None` before the first prompt sets the
    /// game's clock.
    pub roundtime: Option<u32>,
    /// Seconds of cast roundtime left, as `roundtime`.
    pub casttime: Option<u32>,
}

impl PlayView {
    /// The view of `state`, connected as `lifecycle`, when the game's clock
    /// reads `server_now` (`GameState::game_time_now`; a test states it).
    #[must_use]
    pub fn project(state: &GameState, lifecycle: State, server_now: Option<u32>) -> Self {
        let room = &state.room;
        let left =
            |ends: Option<u32>| server_now.map(|now| ends.map_or(0, |end| end.saturating_sub(now)));
        Self {
            lifecycle,
            room: RoomView {
                title: room.title.clone(),
                id: room.id.clone(),
                description: room.description.as_ref().map(|runs| styled(&runs.runs)),
                exits: room.exits.clone(),
                creatures: names(&room.creatures),
                objects: names(&room.objects),
                players: room
                    .players
                    .iter()
                    .map(|player| match &player.status {
                        Some(status) => format!("{} ({status})", player.text),
                        None => player.text.clone(),
                    })
                    .collect(),
            },
            vitals: GAUGES.map(|(label, id)| VitalView {
                label,
                vital: state.vital(id),
            }),
            roundtime: left(state.roundtime_ends),
            casttime: left(state.cast_time_ends),
        }
    }
}

/// A way out in full, as a compass is labelled and a player types it: the
/// game's compass says `n`, `ne`, `out`. A word it does not shorten is
/// itself.
#[must_use]
pub fn exit_word(exit: &str) -> &str {
    match exit {
        "n" => "north",
        "ne" => "northeast",
        "e" => "east",
        "se" => "southeast",
        "s" => "south",
        "sw" => "southwest",
        "w" => "west",
        "nw" => "northwest",
        "u" => "up",
        "d" => "down",
        other => other,
    }
}

/// The room's description as styled runs, as the game styled it; `None`
/// until one is observed.
#[must_use]
pub fn room_description(state: &GameState) -> Option<Vec<StyledRun>> {
    state
        .room
        .description
        .as_ref()
        .map(|body| styled(&body.runs))
}

fn names(items: &[RoomItem]) -> Vec<String> {
    items.iter().map(|item| item.text.clone()).collect()
}

#[cfg(test)]
mod tests {
    use hydra_protocol::Parser;

    use super::*;

    fn applied(wire: &str) -> GameState {
        let mut state = GameState::default();
        for frame in Parser::new().push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
        state
    }

    /// The compass's short names in full; a word already whole is itself.
    #[test]
    fn a_way_out_is_said_in_full() {
        assert_eq!(exit_word("ne"), "northeast");
        assert_eq!(exit_word("out"), "out");
        assert_eq!(exit_word("north"), "north");
    }

    #[test]
    fn nothing_seen_is_unknown_not_zero() {
        let view = PlayView::project(&GameState::default(), State::Connecting, None);
        assert_eq!(view.room, RoomView::default());
        assert!(view.vitals.iter().all(|gauge| gauge.vital.is_none()));
        assert_eq!((view.roundtime, view.casttime), (None, None));
    }

    #[test]
    fn the_room_vitals_and_clocks_are_the_states() {
        let state = applied(
            "<nav rm='7503251'/>\
             <streamWindow id='room' title='Room' subtitle=\" - [Rawknuckle's, Watering Hole]\" location='center' target='drop' ifClosed='' resident='true'/>\n\
             <component id='room desc'>A cozy <pushBold/>bar<popBold/>.</component>\n\
             <component id='room objs'>You also see <pushBold/><a exist=\"1\" noun=\"kobold\">a kobold</a><popBold/> and <a exist=\"2\" noun=\"stool\">a stool</a>.</component>\n\
             <component id='room players'>Also here: <a exist=\"-3\" noun=\"Bob\">Bob</a> who is hiding.</component>\n\
             <compass><dir value=\"n\"/><dir value=\"out\"/></compass>\n\
             <dialogData id='minivitals'><progressBar id='health' value='87' text='health 174/200' /><progressBar id='mana' value='50' text='mana 10/20' /></dialogData>\n\
             <roundTime value='105'/><castTime value='102'/><prompt time=\"100\">R&gt;</prompt>\n",
        );
        let view = PlayView::project(&state, State::Ready, Some(101));
        assert_eq!(view.room.id.as_deref(), Some("7503251"));
        assert_eq!(
            view.room.title.as_deref(),
            Some("[Rawknuckle's, Watering Hole]")
        );
        let description: String = view
            .room
            .description
            .iter()
            .flatten()
            .map(|run| run.text.as_str())
            .collect();
        assert_eq!(description, "A cozy bar.");
        assert_eq!(
            view.room.exits,
            Some(vec!["n".to_owned(), "out".to_owned()])
        );
        assert_eq!(view.room.creatures, ["a kobold"]);
        assert_eq!(view.room.objects, ["a stool"]);
        assert_eq!(view.room.players, ["Bob (hiding)"]);
        assert_eq!(
            view.vitals[0].vital.and_then(Vital::amount),
            Some((174, 200))
        );
        assert_eq!(view.vitals[1].vital.map(|vital| vital.percent), Some(50));
        assert_eq!(view.vitals[2].vital, None, "stamina not reported");
        assert_eq!((view.roundtime, view.casttime), (Some(4), Some(1)));
        let later = PlayView::project(&state, State::Ready, Some(110));
        assert_eq!((later.roundtime, later.casttime), (Some(0), Some(0)));
    }
}
