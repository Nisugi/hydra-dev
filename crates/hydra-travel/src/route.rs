//! The route, shown and not walked: the port of `route2.lic`, and where a
//! target is.
//!
//! > *"It's like go2 but instead of sending you on the route, it displays the
//! > route to you."* -- the author, of route2, in Cena. Its own header says
//! > what it is for: **troubleshooting mapDB issues.**
//!
//! Blueprint: Cena's `cena-behavior/src/travel/itinerary.rs`, with each leg
//! saying whether Hydra walks it yet ([`crate::coverage`]).
//!
//! # Where this sees and route2 does not
//!
//! route2 prints `(StringProc)` for a scripted exit and leaves a scripted
//! cost out of its total. Here a crossing is a list of steps and a cost is a
//! question asked of the walker, so both are shown and the total is the real
//! one. And it says **what it did not take**: at each room on the way, every
//! exit shut to *this* walker, with the reason -- a fact the game has not
//! told yet, a fact that says no, or no cost in the map.
//!
//! **Pure**: a map and a walker in, rows out. [`table`] lays them out as
//! text for a notice; the minimap takes the rooms.

use std::collections::BTreeMap;

use cena_map::{
    Cond, Cost, Crossing, Exit, Map, Room, RoomId, Routine, Target, Uid, Walker, priced_for,
};

use crate::coverage::walked;

/// One exit taken.
#[derive(Debug, Clone, PartialEq)]
pub struct Leg {
    /// The room this exit arrives in.
    pub to: RoomId,
    /// What crosses it: a command, or the steps in order.
    pub how: String,
    /// What this walker pays for it, in seconds.
    pub seconds: f64,
    /// And for everything up to and including it.
    pub so_far: f64,
    /// The arrival room's first title in the map.
    pub title: Option<String>,
    /// The arrival room's location name in the map.
    pub location: Option<String>,
    /// Whether Hydra's walker crosses it yet.
    pub walked: bool,
    /// The exits out of the room this leg leaves that are shut to this
    /// walker: what explains a long way round.
    pub shut: Vec<Shut>,
}

/// An exit this walker cannot take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shut {
    /// The room it leads to.
    pub to: RoomId,
    /// What would cross it.
    pub how: String,
    /// Why this walker cannot.
    pub why: ShutWhy,
}

/// Why an exit is shut to this walker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShutWhy {
    /// Its price hangs on a fact nobody has said yet: the question, as the
    /// map asks it.
    NotKnown(String),
    /// Every fact is known, and they say no.
    SaysNo,
    /// A crossing the map's vocabulary does not hold.
    NotBuiltYet,
    /// The map gives it no cost, as upstream's `timeto` of `nil`.
    NoCost,
}

/// How a route is priced for `walker`: every crossing the map knows, at
/// what it costs *them*. The route shown is the route the walker will take.
pub fn pricing(walker: &Walker) -> impl Fn(&Room, &Exit) -> Option<f64> + '_ {
    priced_for(walker)
}

/// The room `state` puts the character in, as the minimap finds it, with
/// the travel file's last room offered to break a tie between rooms that
/// read alike -- a hint, never a fact; `None` when the map cannot tell.
#[must_use]
pub fn here(map: &Map, state: &hydra_model::GameState, last_room: Option<u32>) -> Option<RoomId> {
    let whence = last_room.map_or(cena_map::Origin::Nowhere, |room| {
        cena_map::Origin::Still(RoomId(room))
    });
    hydra_map::room_of(map, state, whence)
}

/// What a player may mean by `what`, standing in `from`: a room, or rooms
/// to choose between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meant {
    /// This room.
    Room(RoomId),
    /// Words that fit several rooms: these. go2 lists them and asks.
    Several(Vec<RoomId>),
    /// Nowhere the map knows, or nowhere this walker can reach.
    Nowhere,
}

/// The room a player means by `what`, standing in `from`. **go2's order**
/// (`go2.lic:1855-1880`):
///
/// 1. **A number**: the map's own id, or the game's with a `u` (`u7120`)
///    when it names one room.
/// 2. **A name the player saved** (`targets`): exactly, else the first it
///    begins, neither minding case. Several rooms mean the nearest.
/// 3. **`guild` and `guild shop`** mean this character's: `wizard guild`.
/// 4. **A tag** (`bank`, `town`): the nearest room that has it.
/// 5. **Words from a room's title or description** ([`described`]).
///
/// "Nearest" is by what *this walker* would pay to get there, so a bard's
/// nearest bank may not be a warrior's.
#[must_use]
pub fn destination(
    map: &Map,
    walker: &Walker,
    from: RoomId,
    what: &str,
    targets: &BTreeMap<String, Vec<u32>>,
) -> Meant {
    let what = what.trim();
    let one = |room: Option<RoomId>| room.map_or(Meant::Nowhere, Meant::Room);
    if let Some(uid) = what
        .strip_prefix(['u', 'U'])
        .and_then(|digits| digits.parse().ok())
    {
        return match map.ids_for_uid(Uid(uid)) {
            [room] => Meant::Room(*room),
            [] => Meant::Nowhere,
            several => Meant::Several(several.to_vec()),
        };
    }
    if let Ok(id) = what.parse() {
        return one(map.room(RoomId(id)).map(|room| room.id));
    }
    let nearest = |rooms: &[RoomId]| {
        map.routes(from, Target::Nearest(rooms), pricing(walker))
            .reached()
    };
    let lower = what.to_lowercase();
    let named = targets
        .iter()
        .find(|(name, _)| name.to_lowercase() == lower)
        .or_else(|| {
            targets
                .iter()
                .find(|(name, _)| name.to_lowercase().starts_with(&lower))
        });
    if let Some((_, rooms)) = named {
        // Rooms the map does not have are not somewhere to go.
        let rooms: Vec<RoomId> = rooms
            .iter()
            .filter_map(|id| map.room(RoomId(*id)).map(|room| room.id))
            .collect();
        return one(nearest(&rooms));
    }
    let tag = match (lower.as_str(), walker.profession.as_deref()) {
        ("guild" | "guild shop", Some(profession)) => {
            format!("{} {lower}", profession.to_lowercase())
        }
        _ => lower,
    };
    let tagged: Vec<RoomId> = map
        .rooms()
        .iter()
        .filter(|room| room.tags.iter().any(|has| has.eq_ignore_ascii_case(&tag)))
        .map(|room| room.id)
        .collect();
    if !tagged.is_empty() {
        return one(nearest(&tagged));
    }
    match described(map, what)[..] {
        [] => Meant::Nowhere,
        [only] => Meant::Room(only),
        ref several => Meant::Several(several.to_vec()),
    }
}

/// The rooms a player may mean by words from a title or a description
/// (`go2.lic:2062-2065`): any title or description that holds the text,
/// without regard to case -- or, of a description, any one of the pieces
/// its full stops divide it into, so a description pasted with its `...`
/// still finds its room.
#[must_use]
pub fn described(map: &Map, what: &str) -> Vec<RoomId> {
    let whole = what.trim().to_lowercase();
    if whole.is_empty() {
        return Vec::new();
    }
    let pieces: Vec<&str> = whole
        .trim_end_matches('.')
        .split('.')
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .collect();
    let holds = |texts: &[String], wanted: &str| {
        texts
            .iter()
            .any(|text| text.to_lowercase().contains(wanted))
    };
    map.rooms()
        .iter()
        .filter(|room| {
            holds(&room.title, &whole)
                || holds(&room.description, &whole)
                || pieces.iter().any(|piece| holds(&room.description, piece))
        })
        .map(|room| room.id)
        .collect()
}

/// The route from `from` to `goal` as this walker would walk it now; `None`
/// when there is no way.
#[must_use]
pub fn itinerary(map: &Map, walker: &Walker, from: RoomId, goal: RoomId) -> Option<Vec<Leg>> {
    let price = pricing(walker);
    let routes = map.routes(from, Target::Room(goal), &price);
    let exits = routes.exits_to(goal)?;
    let mut legs = Vec::with_capacity(exits.len());
    let mut so_far = 0.0;
    for (here, index, to) in exits {
        let room = map.room(here)?;
        let exit = room.exits.get(index)?;
        let seconds = price(room, exit)?;
        so_far += seconds;
        let arrived = map.room(to);
        legs.push(Leg {
            to,
            how: how(&exit.crossing),
            seconds,
            so_far,
            title: arrived.and_then(|room| room.title.first().cloned()),
            location: arrived.and_then(|room| room.location.clone()),
            walked: walked(exit),
            shut: shut_from(room, walker, &price),
        });
    }
    Some(legs)
}

fn shut_from(
    room: &Room,
    walker: &Walker,
    price: impl Fn(&Room, &Exit) -> Option<f64>,
) -> Vec<Shut> {
    room.exits
        .iter()
        .filter(|exit| price(room, exit).is_none())
        .map(|exit| Shut {
            to: exit.to,
            how: how(&exit.crossing),
            why: why_shut(exit, walker),
        })
        .collect()
}

fn why_shut(exit: &Exit, walker: &Walker) -> ShutWhy {
    let Some(cost) = &exit.cost else {
        return ShutWhy::NoCost;
    };
    if cost.price(walker).is_some() {
        // Payable, and still shut: a crossing the vocabulary lacks.
        return ShutWhy::NotBuiltYet;
    }
    let asked: Vec<&Cond> = match cost {
        Cost::Gated { when, .. } => vec![when],
        Cost::Ladder { ladder, .. } => ladder.iter().map(|rung| &rung.when).collect(),
        _ => Vec::new(),
    };
    // Only a question with no answer has an unknown part worth naming: one
    // whose answer is no is no, whatever else it would ask.
    let unanswered = asked.into_iter().filter(|cond| cond.ask(walker).is_none());
    match unanswered
        .into_iter()
        .find_map(|cond| not_known(cond, walker))
    {
        Some(question) => ShutWhy::NotKnown(format!("{question:?}")),
        None if matches!(cost, Cost::Table { .. }) => ShutWhy::NotKnown(format!("{cost:?}")),
        None => ShutWhy::SaysNo,
    }
}

/// The first question inside `cond` that has no answer yet.
fn not_known<'c>(cond: &'c Cond, walker: &Walker) -> Option<&'c Cond> {
    match cond {
        Cond::All(parts) | Cond::Any(parts) => {
            parts.iter().find_map(|part| not_known(part, walker))
        }
        Cond::Not(inner) | Cond::Otherwise(inner) => not_known(inner, walker),
        leaf => leaf.ask(walker).is_none().then_some(leaf),
    }
}

fn how(crossing: &Crossing) -> String {
    match crossing {
        Crossing::Command(command) => command.clone(),
        Crossing::Steps(steps) => steps
            .iter()
            .map(|step| format!("{:?}", step.action))
            .collect::<Vec<_>>()
            .join("; "),
        Crossing::Routine(routine) => format!("({})", named(routine)),
        Crossing::PassThrough(_) => "(through the urchins)".to_owned(),
        other => format!("{other:?}"),
    }
}

/// A routine, as a person would say it: `MinotaurMaze` is "minotaur maze".
fn named(routine: &Routine) -> String {
    let name = match routine {
        Routine::Puzzle { puzzle } => format!("{puzzle:?}"),
        Routine::Errand { errand } => format!("{errand:?}"),
        other => format!("{other:?}"),
    };
    let mut said = String::new();
    for letter in name.chars().take_while(char::is_ascii_alphabetic) {
        if letter.is_ascii_uppercase() && !said.is_empty() {
            said.push(' ');
        }
        said.push(letter.to_ascii_lowercase());
    }
    said
}

/// The rows as a table of text, route2's columns: step, trip time, this
/// step's time, the move, the room, its name and where it is. A rule every
/// ten rows, as route2 has it; the shut exits under the row that left them
/// behind; and a `*` on a step Hydra cannot walk yet, unless it walks none.
#[must_use]
pub fn table(map: &Map, from: RoomId, legs: &[Leg]) -> Vec<String> {
    const MOVE_WIDTH: usize = 28;
    let clip = |text: &str| {
        if text.chars().count() > MOVE_WIDTH {
            let kept: String = text.chars().take(MOVE_WIDTH - 3).collect();
            format!("{kept}...")
        } else {
            text.to_owned()
        }
    };
    let starred = legs.iter().any(|leg| leg.walked);
    let row =
        |step: usize, trip: &str, time: &str, how: &str, room: RoomId, name: &str, walked: bool| {
            let star = if starred && !walked { '*' } else { ' ' };
            format!(
                "{step:>4}{star} {trip:>8}  {time:>6}  {:<MOVE_WIDTH$}  {:>6}  {name}",
                clip(how),
                room.0
            )
        };
    let name_of = |title: Option<&String>, location: Option<&String>| match (title, location) {
        (Some(title), Some(location)) => format!("{title} ({location})"),
        (Some(title), None) => title.clone(),
        (None, _) => String::new(),
    };
    let start = map.room(from);
    let mut lines = vec![
        format!(
            "STEP      TRIP    TIME  {:<MOVE_WIDTH$}    ROOM  NAME",
            "MOVE"
        ),
        row(
            0,
            "",
            "",
            "",
            from,
            &name_of(
                start.and_then(|room| room.title.first()),
                start.and_then(|room| room.location.as_ref()),
            ),
            true,
        ),
    ];
    for (index, leg) in legs.iter().enumerate() {
        let step = index + 1;
        if step % 10 == 0 {
            lines.push("-".repeat(72));
        }
        for shut in &leg.shut {
            let why = match &shut.why {
                ShutWhy::NotKnown(question) => format!("not known yet: {question}"),
                ShutWhy::SaysNo => "not for this character".to_owned(),
                ShutWhy::NotBuiltYet => "the map's vocabulary has no such crossing".to_owned(),
                ShutWhy::NoCost => "the map gives it no cost".to_owned(),
            };
            lines.push(format!(
                "      shut: {} -> {}: {why}",
                clip(&shut.how),
                shut.to.0
            ));
        }
        lines.push(row(
            step,
            &format!("{:.1}", leg.so_far),
            &format!("{:.1}", leg.seconds),
            &leg.how,
            leg.to,
            &name_of(leg.title.as_ref(), leg.location.as_ref()),
            leg.walked,
        ));
    }
    let unwalked = legs.iter().filter(|leg| !leg.walked).count();
    if unwalked == legs.len() && !legs.is_empty() {
        lines.push("Hydra walks none of this route yet.".to_owned());
    } else if unwalked > 0 {
        lines.push(format!(
            "* Hydra cannot walk {unwalked} of these steps yet."
        ));
    }
    lines
}

/// The tags go2 lists as places to go (`go2.lic:1013`, `gs_interesting_tags`),
/// in its order.
pub const PLACES: [&str; 45] = [
    "advguard",
    "advguard2",
    "advguild",
    "advpickup",
    "alchemist",
    "armorshop",
    "bakery",
    "bank",
    "bardguild",
    "boutique",
    "chronomage",
    "clericguild",
    "clericshop",
    "cobbling",
    "collectibles",
    "consignment",
    "empathguild",
    "exchange",
    "fletcher",
    "forge",
    "furrier",
    "gemshop",
    "general store",
    "grocer",
    "herbalist",
    "inn",
    "locksmith pool",
    "locksmith",
    "mail",
    "movers",
    "npccleric",
    "npchealer",
    "pawnshop",
    "portmaster",
    "postoffice",
    "rangerguild",
    "smokeshop",
    "sorcererguild",
    "sunfist",
    "treasuremaster",
    "town",
    "voln",
    "warriorguild",
    "weaponshop",
    "wizardguild",
];

/// go2's `targets` (`go2.lic:1010-1046`): town by town, the places the map
/// names near each -- **which are targets already**, with nothing saved.
/// Under each town, one line for each of [`PLACES`] that has a room whose
/// nearest town it is. Then the names the player chose (`named`).
///
/// "Nearest" is by what this walker would pay. A town tagged `closed` is
/// not listed, as upstream has it.
#[must_use]
pub fn places(map: &Map, walker: &Walker, named: &BTreeMap<String, Vec<u32>>) -> Vec<String> {
    let has = |room: &Room, tag: &str| room.tags.iter().any(|is| is == tag);
    let towns: Vec<&Room> = map
        .rooms()
        .iter()
        .filter(|room| has(room, "town") && !has(room, "closed"))
        .collect();
    let town_ids: Vec<RoomId> = towns.iter().map(|town| town.id).collect();
    let mut near: BTreeMap<RoomId, BTreeMap<&str, String>> = BTreeMap::new();
    for tag in PLACES {
        for room in map.rooms().iter().filter(|room| has(room, tag)) {
            let nearest = map
                .routes(room.id, Target::Nearest(&town_ids), pricing(walker))
                .reached();
            let Some(town) = nearest else { continue };
            // The first room of a kind stands for it, as upstream has it.
            near.entry(town).or_default().entry(tag).or_insert_with(|| {
                let title = room.title.first().map_or("", String::as_str);
                let title = title.trim_start_matches('[').trim_end_matches(']');
                format!(" - {tag:<17} {title:<34} - {:>5}", room.id.0)
            });
        }
    }
    let rule = "-".repeat(63);
    let mut lines = Vec::new();
    for town in towns {
        // `the free port of Solhaven` is Solhaven.
        let at = town.location.as_deref().unwrap_or("");
        let at = at.find(char::is_uppercase).map_or(at, |from| &at[from..]);
        lines.push(rule.clone());
        lines.push(format!(" - {:<17} {at:<34} - {:>5}", "town", town.id.0));
        lines.push(rule.clone());
        lines.extend(
            near.remove(&town.id)
                .into_iter()
                .flat_map(BTreeMap::into_values),
        );
        lines.push(String::new());
    }
    if !named.is_empty() {
        lines.push("names you chose:".to_owned());
        lines.extend(
            named
                .iter()
                .map(|(name, rooms)| format!("   {name:<15} = {rooms:?}")),
        );
    }
    lines
}
