//! Interact mode: the room's creatures, objects, players and ways out,
//! stepped through without the mouse.
//!
//! One thing has the focus, in one of the four kinds. A step moves it
//! within its kind, wrapping; a kind step moves it to the next kind that
//! has anything, from its first. The focus is kept by the thing's id (a
//! way out's direction), so the room's list changing does not move it off
//! what it was on. Acting on it asks the game for its menu, as a click on
//! its link does, or walks the way out, which leaves interact mode.
//!
//! A macro's `<target_id>` and `<target_noun>` are the thing in focus.

use hydra_model::GameState;

/// The kinds of thing, in the order a kind step takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The room's creatures.
    Creatures,
    /// The room's objects.
    Objects,
    /// The other players in the room.
    Players,
    /// The room's ways out.
    Exits,
}

impl Kind {
    const ORDER: [Self; 4] = [Self::Creatures, Self::Objects, Self::Players, Self::Exits];

    fn label(self) -> &'static str {
        match self {
            Self::Creatures => "Creatures",
            Self::Objects => "Objects",
            Self::Players => "Players",
            Self::Exits => "Ways out",
        }
    }
}

/// What acting on a thing does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Its menu, asked of the game: by its id and noun.
    Menu {
        /// The game's id for it.
        exist: String,
        /// Its noun.
        noun: String,
    },
    /// This command sent: a way out walked.
    Walk(String),
}

/// One thing that can have the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    /// As it is shown: `a muddy hog`, `north`.
    pub label: String,
    /// What keeps the focus on it: its id, a way out's direction.
    key: String,
    /// What acting on it does.
    pub act: Act,
}

/// The command a compass token walks: `n` is `north`; `up`, `down` and
/// `out` are their own.
fn walk(token: &str) -> &str {
    match token {
        "n" => "north",
        "ne" => "northeast",
        "e" => "east",
        "se" => "southeast",
        "s" => "south",
        "sw" => "southwest",
        "w" => "west",
        "nw" => "northwest",
        other => other,
    }
}

/// The things of `kind` in the room `state` knows, in its order.
fn things(state: &GameState, kind: Kind) -> Vec<Thing> {
    let room = &state.room;
    let items = |items: &[hydra_model::state::room::RoomItem]| {
        items
            .iter()
            .map(|item| Thing {
                label: item.text.clone(),
                key: item.id.clone(),
                act: Act::Menu {
                    exist: item.id.clone(),
                    noun: item.noun.clone(),
                },
            })
            .collect()
    };
    match kind {
        Kind::Creatures => items(&room.creatures),
        Kind::Objects => items(&room.objects),
        Kind::Players => items(&room.players),
        Kind::Exits => room
            .exits
            .iter()
            .flatten()
            .map(|token| Thing {
                label: walk(token).to_owned(),
                key: token.clone(),
                act: Act::Walk(walk(token).to_owned()),
            })
            .collect(),
    }
}

/// Interact mode, on: the kind and the thing with the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interact {
    kind: Kind,
    at: usize,
    key: Option<String>,
}

impl Interact {
    /// Begun on the room `state` knows: on the first thing of the first
    /// kind that has any; none in an empty room.
    #[must_use]
    pub fn begin(state: &GameState) -> Option<Self> {
        let kind = Kind::ORDER
            .into_iter()
            .find(|kind| !things(state, *kind).is_empty())?;
        let mut interact = Self {
            kind,
            at: 0,
            key: None,
        };
        interact.settle(state);
        Some(interact)
    }

    /// The focus found again in the room as it is now: on the thing it was
    /// on, or where it was when that has gone.
    fn settle(&mut self, state: &GameState) -> Vec<Thing> {
        let things = things(state, self.kind);
        if things.is_empty() {
            self.at = 0;
            self.key = None;
            return things;
        }
        if let Some(found) = self
            .key
            .as_deref()
            .and_then(|key| things.iter().position(|thing| thing.key == key))
        {
            self.at = found;
        } else {
            self.at = self.at.min(things.len() - 1);
            self.key = Some(things[self.at].key.clone());
        }
        things
    }

    /// The thing with the focus, its kind, where it is among them and how
    /// many there are.
    pub fn focus(&mut self, state: &GameState) -> Option<(Kind, usize, usize, Thing)> {
        let things = self.settle(state);
        let thing = things.get(self.at)?.clone();
        Some((self.kind, self.at, things.len(), thing))
    }

    /// The focus moved `by` things within its kind, wrapping.
    pub fn step(&mut self, state: &GameState, by: isize) {
        let things = self.settle(state);
        if things.is_empty() {
            return;
        }
        #[expect(
            clippy::cast_possible_wrap,
            reason = "a room lists far fewer things than that"
        )]
        let at = (self.at as isize + by).rem_euclid(things.len() as isize) as usize;
        self.at = at;
        self.key = Some(things[at].key.clone());
    }

    /// The focus moved to the next kind `by` that has anything, wrapping,
    /// on its first thing.
    pub fn step_kind(&mut self, state: &GameState, by: isize) {
        let start = Kind::ORDER
            .iter()
            .position(|kind| *kind == self.kind)
            .unwrap_or(0);
        #[expect(clippy::cast_possible_wrap, reason = "four kinds")]
        let next = (1..=4isize)
            .map(|step| Kind::ORDER[(start as isize + by * step).rem_euclid(4) as usize])
            .find(|kind| *kind != self.kind && !things(state, *kind).is_empty());
        if let Some(kind) = next {
            self.kind = kind;
            self.at = 0;
            self.key = None;
            self.settle(state);
        }
    }

    /// The id of the thing with the focus, for its link to be marked; none
    /// for a way out.
    pub fn exist(&mut self, state: &GameState) -> Option<String> {
        match self.focus(state)?.3.act {
            Act::Menu { exist, .. } => Some(exist),
            Act::Walk(_) => None,
        }
    }

    /// The line the overlay shows: `Creatures 2/5: a muddy hog`.
    pub fn line(&mut self, state: &GameState) -> String {
        self.focus(state).map_or_else(
            || "Nothing here.".to_owned(),
            |(kind, at, of, thing)| format!("{} {}/{of}: {}", kind.label(), at + 1, thing.label),
        )
    }
}

/// `text` with `<target_id>` and `<target_noun>` made the thing in focus;
/// unchanged with neither. None when it names them and no thing with an id
/// has the focus.
#[must_use]
pub fn placed(text: &str, focus: Option<&Thing>) -> Option<String> {
    if !text.contains("<target_id>") && !text.contains("<target_noun>") {
        return Some(text.to_owned());
    }
    let Act::Menu { exist, noun } = &focus?.act else {
        return None;
    };
    Some(
        text.replace("<target_id>", exist)
            .replace("<target_noun>", noun),
    )
}

#[cfg(test)]
mod tests {
    use hydra_model::state::room::RoomItem;

    use super::*;

    fn item(id: &str, noun: &str, text: &str) -> RoomItem {
        RoomItem {
            id: id.to_owned(),
            noun: noun.to_owned(),
            text: text.to_owned(),
            before: None,
            after: None,
            status: None,
        }
    }

    fn room() -> GameState {
        let mut state = GameState::default();
        state.room.creatures = vec![
            item("111", "hog", "muddy hog"),
            item("222", "kobold", "kobold"),
        ];
        state.room.objects = vec![item("333", "ring", "silver ring")];
        state.room.exits = Some(vec!["n".to_owned(), "out".to_owned()]);
        state
    }

    /// Begun on the first kind with anything; none in an empty room.
    #[test]
    fn interact_begins_on_the_first_thing() {
        let mut state = room();
        let mut interact = Interact::begin(&state).expect("begun");
        assert_eq!(interact.line(&state), "Creatures 1/2: muddy hog");
        state.room.creatures.clear();
        let mut interact = Interact::begin(&state).expect("begun");
        assert_eq!(interact.line(&state), "Objects 1/1: silver ring");
        assert_eq!(Interact::begin(&GameState::default()), None);
    }

    /// Steps wrap within a kind; kind steps skip the empty ones; the focus
    /// stays on its thing as the list changes.
    #[test]
    fn the_focus_steps_and_stays_on_its_thing() {
        let mut state = room();
        let mut interact = Interact::begin(&state).expect("begun");
        interact.step(&state, 1);
        assert_eq!(interact.exist(&state).as_deref(), Some("222"));
        interact.step(&state, 1);
        assert_eq!(interact.exist(&state).as_deref(), Some("111"), "wrapped");
        interact.step(&state, -1);
        state.room.creatures.insert(0, item("999", "rat", "rat"));
        assert_eq!(interact.exist(&state).as_deref(), Some("222"), "kept");
        interact.step_kind(&state, 1);
        assert_eq!(interact.line(&state), "Objects 1/1: silver ring");
        interact.step_kind(&state, 1);
        assert_eq!(interact.line(&state), "Ways out 1/2: north", "no players");
        assert_eq!(interact.exist(&state), None);
        let (.., thing) = interact.focus(&state).expect("a way out");
        assert_eq!(thing.act, Act::Walk("north".to_owned()));
        interact.step_kind(&state, -1);
        assert_eq!(interact.line(&state), "Objects 1/1: silver ring");
    }

    /// A macro's placeholders are the thing in focus; one naming them with
    /// no thing in focus is none.
    #[test]
    fn a_macro_names_the_thing_in_focus() {
        let state = room();
        let mut interact = Interact::begin(&state).expect("begun");
        let focus = interact.focus(&state).map(|(.., thing)| thing);
        assert_eq!(
            placed("target #<target_id>\rattack <target_noun>", focus.as_ref()).as_deref(),
            Some("target #111\rattack hog")
        );
        assert_eq!(placed("look", None).as_deref(), Some("look"));
        assert_eq!(placed("look at <target_noun>", None), None);
    }
}
