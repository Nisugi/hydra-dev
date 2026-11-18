//! What must be known before a trip is priced: **a cost never acts**.
//! A cost only reads a fact, and never sends a command while the pathfinder
//! runs, so whatever a fact needs asked is asked once, before the first plan
//! ([`super::drive`]'s pre-flight). **Pure**: the map and the game's
//! answers in, facts out.

use cena_map::{Map, RoomId, Uid};

/// The silver a walk asks for: each room's `silver-cost:<to>:<silver>` tag
/// for the room that follows it. `path` begins where the walker stands. A
/// cost that does not parse costs nothing here rather than a guess
/// (MEASURED: all 88 of the map's parse).
#[must_use]
pub fn silver_for(map: &Map, path: &[RoomId]) -> u64 {
    path.windows(2)
        .filter_map(|pair| {
            let (from, to) = (map.room(*pair.first()?)?, *pair.get(1)?);
            from.tags.iter().find_map(|tag| {
                let (room, silver) = tag.strip_prefix("silver-cost:")?.split_once(':')?;
                (room.parse() == Ok(to.0)).then_some(())?;
                silver.parse::<u64>().ok()
            })
        })
        .sum()
}

/// What to say to a banker for this much: Pinefar's has no `withdraw`, and
/// hands out no less than twenty. Never for nothing: the least asked is one.
#[must_use]
pub fn withdraw_command(room_title: Option<&str>, silver: u64) -> String {
    if room_title.is_some_and(|title| title.contains("Pinefar, Depository")) {
        format!("ask banker for {} silvers", silver.max(20))
    } else {
        format!("withdraw {} silvers", silver.max(1))
    }
}

/// What a player shop's room title ends with, as the game names one: no map
/// holds a player's shop.
const PLAYER_SHOPS: [&str; 7] = [
    "Outfitting",
    "Magic Shoppe",
    "Weaponry",
    "General Store",
    "Armory",
    "Combat Gear",
    "Lockpicks",
];

/// The thousands a player shop's rooms are numbered in.
const PLAYER_SHOP_ROOMS: std::ops::RangeInclusive<u64> = 631..=646;

/// The way out of a player's shop, which no map holds, for a walker standing
/// in `room`, a room the map does not know: `out` -- after a step further
/// in by its first exit, when the room has no `out`. `None` when `room` is
/// no player's shop by its title or its number.
#[must_use]
pub fn out_of_a_shop(room: &hydra_model::state::room::Room) -> Option<Vec<String>> {
    let titled = room
        .title
        .as_deref()
        .is_some_and(|title| PLAYER_SHOPS.iter().any(|shop| title.contains(shop)));
    let numbered = room
        .id
        .as_deref()
        .and_then(|id| id.parse::<u64>().ok())
        .is_some_and(|id| PLAYER_SHOP_ROOMS.contains(&(id / 1000)));
    if !(titled || numbered) {
        return None;
    }
    let exits = room.exits.clone().unwrap_or_default();
    let mut commands = Vec::new();
    if !exits.iter().any(|exit| exit == "out")
        && let Some(first) = exits.first()
    {
        commands.push(first.clone());
    }
    commands.push("out".to_owned());
    Some(commands)
}

/// The Long Snow's encampment and Cairnfang Manor's attic: the two ends of
/// the long way to the Hinterwilds.
const HINTERWILDS_WAYS: [u32; 2] = [29860, 22154];

/// The memory of which side the Hinterwilds were entered from: written going
/// in and kept after leaving, whatever a crossing's steps say.
pub const HINTERWILDS_SIDE: &str = "hinterwilds_location";

/// Sparkfinger's workroom in Cold River, where `order 3` takes a walker
/// out of the Hinterwilds by gigas fragments, and where the teleporters
/// bring one in.
pub const WORKROOM: i64 = 7_503_253;

/// The way by gigas fragments in place of the long way to or from the
/// Hinterwilds: the teleporter walked to, and what is said there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GigasWay {
    /// The room of the teleporter: Ta'Illistim's or the Abbey's, coming;
    /// Sparkfinger's workroom, going.
    pub teleporter: RoomId,
    /// What is said there.
    pub commands: &'static [&'static str],
    /// The side the Hinterwilds are entered from, `EN` or `IM`, remembered
    /// while the walker is there; none, leaving.
    pub side: Option<&'static str>,
    /// Whether it goes into the Hinterwilds.
    pub arriving: bool,
}

/// The gigas fragments the Travel page keeps back: a walk spends them only
/// with at least this many carried. Read from `settings`'s
/// `gigas_min_number`, four until set. One reading, so `.go2` spends and
/// `.route2` says by the same count.
#[must_use]
pub fn gigas_least(settings: &crate::settings::TravelSettings) -> u64 {
    settings
        .0
        .get("gigas_min_number")
        .and_then(|least| least.parse().ok())
        .unwrap_or(4)
}

/// The way by gigas fragments a walk from `here` to `goal` along `path`
/// (from `here`) would take instead, when `path` takes the long way: into
/// the Hinterwilds by the teleporter -- Ta'Illistim's when `path` passes
/// Seethe Naedal, the Abbey's otherwise -- or out by Sparkfinger's workroom.
/// Arriving or leaving is the goal's alone: a goal in the Hinterwilds is
/// arriving, any other leaving, wherever the walk sets out from. A walk from
/// Mist Harbor's bank back through Cold River and out by the caravan starts
/// outside the Hinterwilds, and still leaves by the workroom. A walk with
/// both ends inside takes no fragments. Whether the fragments are there to
/// spend is the caller's to ask.
#[must_use]
pub fn gigas_way(map: &Map, path: &[RoomId], here: RoomId, goal: RoomId) -> Option<GigasWay> {
    if !path.iter().any(|room| HINTERWILDS_WAYS.contains(&room.0)) {
        return None;
    }
    let wild = |room: RoomId| {
        map.room(room).and_then(|room| room.location.as_deref()) == Some("the Hinterwilds")
    };
    let arriving = wild(goal);
    if wild(here) && arriving {
        return None;
    }
    let elven = path.iter().any(|room| {
        map.room(*room).is_some_and(|room| {
            room.title
                .first()
                .is_some_and(|title| title.contains("Seethe Naedal"))
        })
    });
    let (uid, side, commands): (i64, _, &'static [&'static str]) = match (arriving, elven) {
        (true, true) => (13_205_202, Some("EN"), &["go sliver", "go sliver"]),
        (true, false) => (4_132_054, Some("IM"), &["go sliver", "go sliver"]),
        (false, _) => (WORKROOM, None, &["order 3", "order confirm"]),
    };
    let teleporter = map.ids_for_uid(Uid(uid)).first().copied()?;
    Some(GigasWay {
        teleporter,
        commands,
        side,
        arriving,
    })
}

#[cfg(test)]
mod tests {
    use cena_map::Room;

    use super::*;

    /// A player's shop, by its title or its number, is left by `out`, a step
    /// further in first when it has none; any other room is no shop.
    #[test]
    fn a_players_shop_is_left_by_out() {
        let room = |id: &str, title: &str, exits: &[&str]| {
            let mut room = hydra_model::state::room::Room::default();
            room.id = Some(id.to_owned());
            room.title = Some(title.to_owned());
            room.exits = Some(exits.iter().map(|exit| (*exit).to_owned()).collect());
            room
        };
        assert_eq!(
            out_of_a_shop(&room("12", "[Lirdena's Outfitting]", &["out"])),
            Some(vec!["out".to_owned()])
        );
        assert_eq!(
            out_of_a_shop(&room("631005", "[Back Room]", &["w"])),
            Some(vec!["w".to_owned(), "out".to_owned()])
        );
        assert_eq!(out_of_a_shop(&room("12", "[Town Square]", &["n"])), None);
    }

    #[test]
    fn a_walk_costs_what_its_own_exits_ask_and_no_others() {
        let rooms: Vec<Room> = serde_json::from_str(
            r#"[{"id":1,"tags":["bank","silver-cost:2:50","silver-cost:9:7000"]},
                {"id":2,"tags":["silver-cost:3:25"]},{"id":3},{"id":9}]"#,
        )
        .unwrap();
        let map = Map::from_rooms(rooms).unwrap();
        let path = [RoomId(1), RoomId(2), RoomId(3)];
        assert_eq!(silver_for(&map, &path), 75);
        assert_eq!(silver_for(&map, &path[1..]), 25);
        assert_eq!(silver_for(&map, &[RoomId(3)]), 0);
    }

    #[test]
    fn pinefars_banker_is_asked_and_for_no_less_than_twenty() {
        assert_eq!(
            withdraw_command(Some("[Bank, Teller]"), 5),
            "withdraw 5 silvers"
        );
        assert_eq!(
            withdraw_command(Some("[Pinefar, Depository]"), 5),
            "ask banker for 20 silvers"
        );
        assert_eq!(withdraw_command(None, 300), "withdraw 300 silvers");
        assert_eq!(withdraw_command(None, 0), "withdraw 1 silvers");
    }
}
