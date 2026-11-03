//! The room as its widgets show it, whatever draws it: its name and
//! number, its description with what is here run on after it, who else is
//! here, the ways out; the creatures to target, the others, and who is
//! fighting.
//!
//! What the game wrote comes as runs, its links kept; each creature, object
//! and player named apart is a link to it by its id, in the colour it is
//! given. Which creatures are targets, what is said of each, and which side
//! each fighter is on are read here off the model, so every front end lists
//! the same.

use hydra_model::targetid::Style as Tags;
use hydra_model::{CreatureInstance, GameState, Room, RoomItem, StatusName};
use hydra_protocol::runs::Runs;

use crate::theme::{Rgb, Token, hex};
use crate::{RunLink, StyledRun};

/// What the ways out say when the room has none.
pub const NO_EXITS: &str = "Obvious exits: none";

/// The room's name without the number the game adds to it when the player
/// has room numbers shown: `Rawknuckle's, Watering Hole - 7503251`.
#[must_use]
pub fn bare(title: &str) -> &str {
    match title.rsplit_once(" - ") {
        Some((name, number))
            if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) =>
        {
            name
        }
        _ => title,
    }
}

/// The room's name as the game's room window heads it, with its number:
/// `[Rawknuckle's, Watering Hole] (7503251)`.
#[must_use]
pub fn heading(room: &Room) -> String {
    let title = room.title.as_deref().map_or("Room unknown", bare);
    let number = room
        .id
        .as_deref()
        .map_or_else(String::new, |id| format!(" ({id})"));
    format!("[{title}]{number}")
}

/// One of the game's components as runs; `creatures`, its bold runs in
/// the creatures' look, as the game's bold marks them.
#[must_use]
pub fn component(runs: &Runs, creatures: bool) -> Vec<StyledRun> {
    runs.runs
        .iter()
        .map(|run| {
            let bold = run.style.bold_depth > 0;
            StyledRun {
                text: run.text.clone(),
                bold,
                monospace: run.style.mono,
                preset: if creatures && bold {
                    Some("monsterbold".to_owned())
                } else {
                    run.style.preset.clone()
                },
                link: run.link.as_ref().and_then(RunLink::of),
                ..StyledRun::default()
            }
        })
        .collect()
}

/// The room's description, when `description`, with what is here run on
/// after it, when `here`, as the game joins them: empty when neither is
/// known.
#[must_use]
pub fn prose(room: &Room, (description, here): (bool, bool)) -> Vec<StyledRun> {
    let mut runs: Vec<StyledRun> = Vec::new();
    if description && let Some(description) = &room.description {
        runs.extend(component(description, false));
    }
    if here && let Some(seen) = room.component("room objs") {
        if !runs.is_empty() {
            runs.push(StyledRun::plain("  "));
        }
        runs.extend(component(seen, true));
    }
    runs
}

/// A link to the room's `item` by its id, as the game's own link to it is.
#[must_use]
pub fn object(item: &RoomItem) -> RunLink {
    RunLink::Object {
        exist: item.id.clone(),
        noun: item.noun.clone(),
        coord: None,
    }
}

/// An object the game named, its `words`, in `color`, a link to it by its
/// `exist` id and `noun`, as the game's own link to it is.
#[must_use]
pub fn object_run(words: &str, (exist, noun): (&str, &str), color: Rgb) -> StyledRun {
    StyledRun {
        text: words.to_owned(),
        color: Some(hex(color)),
        link: Some(RunLink::Object {
            exist: exist.to_owned(),
            noun: noun.to_owned(),
            coord: None,
        }),
        ..StyledRun::default()
    }
}

/// The tag `.targetid` gives the creature `id` in `state`, in the look
/// `tags`, when it shows them and the creature has one.
#[must_use]
pub fn tag(state: &GameState, id: &str, tags: Option<Tags>) -> Option<String> {
    let style = tags?;
    let creature = state.creatures().get(id.parse().ok()?)?;
    let (mark, health) = hydra_model::targetid::of(creature)?;
    Some(hydra_model::targetid::tag(mark, style, Some(health)))
}

/// `runs`, the room's words as the game joins them, with each creature's
/// tag after its name, in the look `tags`.
pub fn tag_prose(runs: &mut Vec<StyledRun>, state: &GameState, tags: Option<Tags>) {
    let mut at = 0;
    while at < runs.len() {
        let marked = match &runs[at].link {
            Some(RunLink::Object { exist, .. }) => tag(state, exist, tags),
            _ => None,
        };
        at += 1;
        if let Some(marked) = marked {
            runs.insert(at, StyledRun::plain(&format!(" ({marked})")));
            at += 1;
        }
    }
}

/// Words said after a name, in `aside` when it is given, plainly otherwise.
fn said_aside(text: String, aside: Option<Rgb>) -> StyledRun {
    StyledRun {
        text,
        color: aside.map(hex),
        ..StyledRun::default()
    }
}

/// A creature or an object in the room, in `color`, a link to it; its tag
/// after it when `tags` (`.targetid`, in the state given), and what it is
/// doing when the game says (`dead`, `lying down`), each in `aside`.
#[must_use]
pub fn item_runs(
    item: &RoomItem,
    color: Rgb,
    tags: Option<(&GameState, Tags)>,
    aside: Option<Rgb>,
) -> Vec<StyledRun> {
    let mut runs = vec![StyledRun {
        text: item.text.clone(),
        color: Some(hex(color)),
        link: Some(object(item)),
        ..StyledRun::default()
    }];
    let marked = tags.and_then(|(state, style)| tag(state, &item.id, Some(style)));
    if let Some(tag) = marked {
        runs.push(said_aside(format!(" ({tag})"), aside));
    }
    if let Some(status) = &item.status {
        runs.push(said_aside(format!(" ({status})"), aside));
    }
    runs
}

/// A player in the room, a link to them, in `color`.
#[must_use]
pub fn player_runs(player: &RoomItem, color: Rgb) -> Vec<StyledRun> {
    vec![StyledRun {
        text: player.text.clone(),
        color: Some(hex(color)),
        link: Some(object(player)),
        ..StyledRun::default()
    }]
}

/// Who else is here, `Also here: ` and each a link to them, in `color`.
#[must_use]
pub fn players(room: &Room, color: Rgb) -> Vec<StyledRun> {
    let mut runs = vec![StyledRun::plain("Also here: ")];
    for (at, player) in room.players.iter().enumerate() {
        if at > 0 {
            runs.push(StyledRun::plain(", "));
        }
        runs.extend(player_runs(player, color));
    }
    runs
}

/// Whether the room says `player` is dead: `who appears dead`.
#[must_use]
pub fn appears_dead(player: &RoomItem) -> bool {
    player
        .status
        .as_ref()
        .is_some_and(|status| status.as_str().contains("dead"))
}

/// The ways out of a room, as a widget shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaysOut {
    /// As the game gave them, or as the model holds them when it sent no
    /// line of them, each a link that goes there.
    Runs(Vec<StyledRun>),
    /// The room has none: [`NO_EXITS`].
    None,
    /// Not known yet.
    Unknown,
}

/// The ways out of `room`, as the game gave them, or as the model holds
/// them.
#[must_use]
pub fn ways_out(room: Option<&Room>) -> WaysOut {
    let Some(room) = room else {
        return WaysOut::Unknown;
    };
    match (room.component("room exits"), &room.exits) {
        (Some(exits), _) => WaysOut::Runs(component(exits, false)),
        (None, Some(exits)) if exits.is_empty() => WaysOut::None,
        (None, Some(exits)) => {
            let mut runs = vec![StyledRun::plain("Obvious exits: ")];
            for (at, exit) in exits.iter().enumerate() {
                if at > 0 {
                    runs.push(StyledRun::plain(", "));
                }
                runs.push(StyledRun {
                    text: exit.clone(),
                    link: Some(RunLink::Command {
                        command: exit.clone(),
                    }),
                    ..StyledRun::default()
                });
            }
            WaysOut::Runs(runs)
        }
        (None, None) => WaysOut::Unknown,
    }
}

/// Whether `item` was hostile when the game first said, whatever it says
/// now: a sympathied creature still is, and is the Targets list's.
#[must_use]
pub fn hostile(state: &GameState, item: &RoomItem) -> bool {
    item.id
        .parse()
        .ok()
        .and_then(|id| state.creatures().get(id))
        .and_then(CreatureInstance::hostile_when_first_seen)
        == Some(true)
}

/// The room's creatures that are no targets: those not hostile when the
/// game first said.
#[must_use]
pub fn npcs(state: &GameState) -> Vec<&RoomItem> {
    state
        .room
        .creatures
        .iter()
        .filter(|item| !hostile(state, item))
        .collect()
}

/// A status's word as the game says it: `natures_decay` as `natures decay`.
#[must_use]
pub fn status_word(status: StatusName) -> String {
    status.as_str().replace('_', " ")
}

/// A creature's health, 0-100, when the game states it.
#[must_use]
pub fn health(creature: &CreatureInstance) -> Option<u32> {
    creature.hp_is_stated().then(|| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "rounded and clamped to 0-100 in the same expression"
        )]
        let percent = creature.hp_percent().clamp(0.0, 100.0).round() as u32;
        percent
    })
}

/// The palette's colour for a creature's health at `percent`: health
/// above half, warning to a quarter, the wound colour below.
#[must_use]
pub fn health_band(percent: u32) -> Token {
    if percent > 50 {
        Token::Health
    } else if percent > 25 {
        Token::Warning
    } else {
        Token::Wrong
    }
}

/// One creature as the Targets list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Named as the room's line names it, `a kobold`, article and all,
    /// where it does; by its link's words alone otherwise.
    pub name: String,
    /// Its id, which its link is to.
    pub id: i64,
    /// Its noun, when the game named one.
    pub noun: Option<String>,
    /// Its tag (`.targetid`), when shown.
    pub tag: Option<String>,
    /// The one targeted now.
    pub current: bool,
    /// One the bestiary calls a boss.
    pub boss: bool,
    /// What the bestiary says of it, for a hint and its entry: its
    /// template's name, level and hit points.
    pub codex: Option<(String, Option<i32>, Option<String>)>,
    /// Its statuses, each as `shown` said it.
    pub statuses: Vec<String>,
    /// Its health, 0-100, when the game states it.
    pub health: Option<u32>,
}

/// The targets in the room, in the game's order -- the creatures hostile
/// when first seen, less the dead, the decoys and the bare appendages (an
/// arm, a claw, a tentacle) -- and how many appendages were left out; each
/// status said as `shown` says it. `None` until the game has said what is
/// here.
#[must_use]
pub fn targets(
    state: &GameState,
    tags: Option<Tags>,
    shown: &dyn Fn(StatusName) -> String,
) -> Option<(Vec<Target>, usize)> {
    state.room.component("room objs")?;
    let now = state.game_time_now();
    let current = state.targeting.current();
    let mut arms = 0;
    let mut listed = Vec::new();
    for creature in state.creatures().in_room() {
        if creature.hostile_when_first_seen() != Some(true) {
            continue;
        }
        if creature.appendage() {
            arms += 1;
            continue;
        }
        if !creature.valid_target() {
            continue;
        }
        let tag = tags.and_then(|style| {
            let (mark, health) = hydra_model::targetid::of(creature)?;
            Some(hydra_model::targetid::tag(mark, style, Some(health)))
        });
        let said = state
            .room
            .creatures
            .iter()
            .find(|item| item.id.parse::<i64>().ok() == Some(creature.id));
        listed.push(Target {
            name: said.map_or_else(|| creature.name.clone(), |item| item.text.clone()),
            id: creature.id,
            noun: creature.noun.clone(),
            tag,
            current: current == Some(creature.id),
            boss: creature.is_boss(),
            codex: creature.template().map(|template| {
                (
                    template.name.clone(),
                    template.level,
                    template.max_hp.map(|hp| match hp {
                        hydra_model::state::creature::Stat::Exact(hp) => hp.to_string(),
                        hydra_model::state::creature::Stat::Range(low, high) => {
                            format!("{low}-{high}")
                        }
                    }),
                )
            }),
            statuses: creature.statuses(now).into_iter().map(shown).collect(),
            health: health(creature),
        });
    }
    Some((listed, arms))
}

/// One creature as the combat list shows it: read off the model's
/// creature, so the list is drawn from what it says and nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fighter {
    /// Its name.
    pub name: String,
    /// Its id, which its link is to.
    pub id: i64,
    /// Its noun, when the game named one.
    pub noun: Option<String>,
    /// Whether it is on the character's side.
    pub friend: bool,
    /// Whether it is dead.
    pub dead: bool,
    /// Its statuses, in words.
    pub statuses: Vec<String>,
    /// Its health, 0-100, when the server states it.
    pub health: Option<u32>,
}

impl Fighter {
    /// `creature` as the list shows it at `now`. A creature the game has
    /// not said is friendly is a foe.
    #[must_use]
    pub fn of(creature: &CreatureInstance, now: Option<u32>) -> Self {
        Self {
            name: creature.name.clone(),
            id: creature.id,
            noun: creature.noun.clone(),
            friend: creature.hostile() == Some(false),
            dead: creature.dead(),
            statuses: creature
                .statuses(now)
                .into_iter()
                .map(status_word)
                .collect(),
            health: health(creature),
        }
    }
}

/// Everyone fighting in the room, in the game's order.
#[must_use]
pub fn fighters(state: &GameState) -> Vec<Fighter> {
    let now = state.game_time_now();
    state
        .creatures()
        .in_room()
        .map(|creature| Fighter::of(creature, now))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(runs: &[StyledRun]) -> String {
        runs.iter().map(|run| run.text.as_str()).collect()
    }

    /// The fixture's room: its name without the number, its number after;
    /// what is here run on; the ways out as the game gave them.
    #[test]
    fn the_room_is_said_as_the_game_joins_it() {
        let state = crate::fixture::snapshot().state;
        assert_eq!(
            bare("Rawknuckle's, Watering Hole - 7503251"),
            "Rawknuckle's, Watering Hole"
        );
        assert_eq!(bare("Town Square - East"), "Town Square - East");
        assert!(heading(&state.room).starts_with("[Rawknuckle's, Watering Hole]"));
        assert_eq!(
            text(&prose(&state.room, (false, true))),
            "You also see a kobold"
        );
        let Some(kobold) = prose(&state.room, (true, true))
            .into_iter()
            .find(|run| run.bold)
        else {
            panic!("the kobold");
        };
        assert_eq!(kobold.preset.as_deref(), Some("monsterbold"));
        match ways_out(Some(&state.room)) {
            WaysOut::Runs(runs) => assert_eq!(text(&runs), "Obvious exits: north, out"),
            other => panic!("{other:?}"),
        }
        assert_eq!(ways_out(None), WaysOut::Unknown);
        assert_eq!(text(&players(&state.room, [1, 2, 3])), "Also here: Maravel");
    }

    /// Words and links mixed: only a creature that has a tag gets one, and
    /// the words around it stay as they were.
    #[test]
    fn a_tag_goes_after_its_creature_among_other_words() {
        let state = crate::fixture::snapshot().state;
        let link = |exist: &str, words: &str| StyledRun {
            text: words.to_owned(),
            link: Some(RunLink::Object {
                exist: exist.to_owned(),
                noun: "thing".to_owned(),
                coord: None,
            }),
            ..StyledRun::default()
        };
        let style = hydra_model::targetid::Style::default();
        let (exist, marked) = state
            .creatures()
            .in_room()
            .find_map(|creature| {
                let exist = creature.id.to_string();
                tag(&state, &exist, Some(style)).map(|marked| (exist, marked))
            })
            .expect("a creature with a tag");
        let mut runs = vec![
            StyledRun::plain("You see "),
            link(&exist, "a kobold"),
            StyledRun::plain(" and "),
            link("999", "a chest"),
            StyledRun::plain("."),
        ];
        let before = runs.clone();
        tag_prose(&mut runs, &state, None);
        assert_eq!(runs, before, "tags off");
        tag_prose(&mut runs, &state, Some(style));
        assert_eq!(
            text(&runs),
            format!("You see a kobold ({marked}) and a chest.")
        );
    }

    /// Ways out the model holds with no line of the game's are links; none
    /// says so.
    #[test]
    fn ways_out_the_model_holds_are_links() {
        let mut room = Room::default();
        room.exits = Some(vec!["north".to_owned(), "out".to_owned()]);
        let WaysOut::Runs(runs) = ways_out(Some(&room)) else {
            panic!("runs");
        };
        assert_eq!(text(&runs), "Obvious exits: north, out");
        assert_eq!(
            runs[3].link,
            Some(RunLink::Command {
                command: "out".to_owned()
            })
        );
        room.exits = Some(Vec::new());
        assert_eq!(ways_out(Some(&room)), WaysOut::None);
    }

    /// The kobold is a target, hostile when first seen; it is no NPC; the
    /// fighting lists it a foe.
    #[test]
    fn who_is_in_the_room_is_listed_by_kind() {
        let state = crate::fixture::snapshot().state;
        let (listed, arms) = targets(&state, None, &status_word).expect("listed");
        assert_eq!(arms, 0);
        assert_eq!(
            listed
                .iter()
                .map(|target| target.name.as_str())
                .collect::<Vec<_>>(),
            ["a kobold"]
        );
        assert!(npcs(&state).is_empty());
        let fighters = fighters(&state);
        assert!(
            fighters
                .iter()
                .any(|fighter| fighter.name == "kobold" && !fighter.friend)
        );
        assert_eq!(
            targets(&GameState::default(), None, &status_word),
            None,
            "nothing said of the room yet"
        );
    }

    /// A creature's health reads in its band's colour.
    #[test]
    fn health_reads_in_its_band() {
        assert_eq!(health_band(80), Token::Health);
        assert_eq!(health_band(40), Token::Warning);
        assert_eq!(health_band(10), Token::Wrong);
    }

    /// An item is a link in its colour, what it is doing after it in the
    /// colour asked.
    #[test]
    fn an_item_is_a_link_in_its_colour() {
        let state = crate::fixture::snapshot().state;
        let kobold = &state.room.creatures[0];
        let runs = item_runs(kobold, [0x10, 0x20, 0x30], None, Some([1, 1, 1]));
        assert_eq!(runs[0].color.as_deref(), Some("#102030"));
        assert_eq!(runs[0].link, Some(object(kobold)));
    }
}
