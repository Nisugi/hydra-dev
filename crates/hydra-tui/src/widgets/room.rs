//! The room: as the game describes it, joined -- its name and number, its
//! description with what is here run on after it, who else is here, the
//! ways out -- and each part on its own: its name, its description, its
//! ways out as words and as a compass; who is in it -- the hostile
//! creatures to target, the others, the objects, the players -- and who is
//! fighting in it.
//!
//! Every creature, object and player is a link to it, as in the story;
//! only in the window's own character's widget, whose ids are its to send.

use hydra_model::targetid::Style as Tags;
use hydra_model::{CreatureInstance, GameState, RoomItem};
use hydra_protocol::runs::Runs;
use hydra_ui::RunLink;
use hydra_ui::theme::Token;
use hydra_ui::widget::Widget;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use super::{Row, Seen, bit, line, link, note, word};
use crate::hits::Hits;
use crate::story::runs_line;
use crate::text::{Piece, draw_row};
use crate::theme::Colors;

/// How the character's creatures' tags look while `.targetid` shows them,
/// as its settings say; `None` while they do not.
pub(super) fn tags(seen: &Seen<'_>, looks: &mut hydra_board::looks::Looks) -> Option<Tags> {
    let (seat, data) = seen.seated?;
    let instance = seat.instance.as_deref()?;
    let who = (instance, seat.name.as_str());
    let _ = looks.sorting_now(data, who);
    looks.tags(data, who)
}

/// A link to the room's `item` by its id, as the game's own link to it is.
fn object(item: &RoomItem) -> RunLink {
    RunLink::Object {
        exist: item.id.clone(),
        noun: item.noun.clone(),
        coord: None,
    }
}

/// The room's name without the number the game adds to it when the player
/// has room numbers shown: `Rawknuckle's, Watering Hole - 7503251`.
fn bare(title: &str) -> &str {
    match title.rsplit_once(" - ") {
        Some((name, number))
            if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) =>
        {
            name
        }
        _ => title,
    }
}

/// One of the game's components, drawn as the story draws it: its bold a
/// creature's colour, its links the game's.
fn component(runs: &Runs, colors: &Colors) -> Row {
    super::of_line(runs_line(&hydra_ui::styled(&runs.runs), colors))
}

/// A creature's tag after its name, `.targetid`'s, when shown.
fn tag_of(state: &GameState, id: &str, tags: Option<Tags>) -> Option<String> {
    let style = tags?;
    let creature = state.creatures().get(id.parse().ok()?)?;
    let (mark, health) = hydra_model::targetid::of(creature)?;
    Some(hydra_model::targetid::tag(mark, style, Some(health)))
}

/// `item` in `token`'s colour, a link to it; its tag and what it is doing
/// after it, when the game says (`dead`, `lying down`).
fn item_bits(
    item: &RoomItem,
    token: Token,
    (state, tags): (&GameState, Option<Tags>),
    colors: &Colors,
) -> Row {
    let mut row = vec![link(
        item.text.clone(),
        colors.text(token),
        Some(object(item)),
    )];
    if let Some(tag) = tag_of(state, &item.id, tags) {
        row.push(word(format!(" ({tag})"), colors.muted()));
    }
    if let Some(status) = &item.status {
        row.push(word(format!(" ({status})"), colors.muted()));
    }
    row
}

/// The room as the game describes it: `[name] (number)`, its description
/// with what is here run on after it, who else is here, the ways out.
pub(super) fn room(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Room unknown", colors)];
    };
    let room = &state.room;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let title = room.title.as_deref().map_or("Room unknown", bare);
    let number = room
        .id
        .as_deref()
        .map_or_else(String::new, |id| format!(" ({id})"));
    rows.push(vec![word(
        format!("[{title}]{number}"),
        colors.text(Token::RoomName).add_modifier(Modifier::BOLD),
    )]);
    let mut prose: Row = Vec::new();
    if let Some(description) = &room.description {
        prose.extend(component(description, colors));
    }
    if let Some(here) = room.component("room objs") {
        if !prose.is_empty() {
            prose.push(word("  ", colors.canvas()));
        }
        prose.extend(component(here, colors));
    }
    if !prose.is_empty() {
        rows.push(prose);
    }
    if !room.players.is_empty() {
        let mut players = vec![word("Also here: ", colors.canvas())];
        for (at, player) in room.players.iter().enumerate() {
            if at > 0 {
                players.push(word(", ", colors.canvas()));
            }
            players.push(link(
                player.text.clone(),
                colors.text(Token::Player),
                Some(object(player)),
            ));
        }
        rows.push(players);
    }
    rows.push(ways_out(state, colors));
    rows
}

/// The ways out as the game gave them, or as the model holds them, each a
/// link that goes there; that they are not known, when they are not.
fn ways_out(state: &GameState, colors: &Colors) -> Row {
    let room = &state.room;
    match (room.component("room exits"), &room.exits) {
        (Some(exits), _) => component(exits, colors),
        (None, Some(exits)) if exits.is_empty() => {
            vec![word("Obvious exits: none", colors.canvas())]
        }
        (None, Some(exits)) => {
            let mut row = vec![word("Obvious exits: ", colors.canvas())];
            for (at, exit) in exits.iter().enumerate() {
                if at > 0 {
                    row.push(word(", ", colors.canvas()));
                }
                row.push(link(
                    exit.clone(),
                    colors.text(Token::Link),
                    Some(RunLink::Command {
                        command: exit.clone(),
                    }),
                ));
            }
            row
        }
        (None, None) => note("Exits unknown", colors),
    }
}

/// The room's name alone.
pub(super) fn title(buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let title = seen
        .state()
        .and_then(|state| state.room.title.as_deref())
        .unwrap_or("Room unknown");
    line(
        buf,
        area,
        &[Piece::new(
            seen.named(title),
            seen.colors
                .text(Token::RoomName)
                .add_modifier(Modifier::BOLD),
        )],
    );
}

/// The room's description alone, as the game gave it.
pub(super) fn description(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    match seen.state().and_then(hydra_ui::room_description) {
        Some(runs) => vec![super::of_line(runs_line(&runs, colors))],
        None => vec![note("Description unknown", colors)],
    }
}

/// The ways out on one line, after the name of the character followed.
pub(super) fn exits(buf: &mut Buffer, area: Rect, (seen, hits): (&Seen<'_>, &mut Hits)) {
    let colors = seen.colors;
    let mut row: Row = seen
        .who
        .map(|who| word(format!("{who} "), colors.canvas()))
        .into_iter()
        .collect();
    match seen.state() {
        Some(state) => row.extend(ways_out(state, colors)),
        None => row.extend(note("Exits unknown", colors)),
    }
    super::draw_bits(buf, (area.x, area.y, area.width), &row, hits, seen.linked());
}

/// The compass: every way out as an arrow, lit and clickable where there is
/// one; another character's only shows.
pub(super) fn compass(buf: &mut Buffer, area: Rect, (seen, hits): (&Seen<'_>, &mut Hits)) {
    let colors = seen.colors;
    let exits: Vec<String> = seen
        .state()
        .and_then(|state| state.room.exits.clone())
        .unwrap_or_default();
    // The game names them short (`n`, `ne`): each said in full first.
    let has = |command: &str| {
        exits
            .iter()
            .any(|exit| hydra_ui::exit_word(exit).eq_ignore_ascii_case(command))
    };
    let rows: [&[(&str, &str, &str)]; 3] = [
        &[
            ("up", "↑", "up"),
            ("nw", "↖", "northwest"),
            ("n", "▲", "north"),
            ("ne", "↗", "northeast"),
        ],
        &[
            ("", " ", ""),
            ("w", "◀", "west"),
            ("out", "o", "out"),
            ("e", "▶", "east"),
        ],
        &[
            ("down", "↓", "down"),
            ("sw", "↙", "southwest"),
            ("s", "▼", "south"),
            ("se", "↘", "southeast"),
        ],
    ];
    let left = area.x + area.width.saturating_sub(8) / 2;
    let top = area.y + area.height.saturating_sub(3) / 2;
    for (y, row) in rows.iter().enumerate() {
        let y = top + u16::try_from(y).unwrap_or(0);
        if y >= area.y + area.height {
            break;
        }
        let pieces: Vec<Piece> = row
            .iter()
            .flat_map(|(dir, glyph, command)| {
                let lit = !dir.is_empty() && has(command);
                let style = if lit {
                    colors.text(Token::Link)
                } else {
                    colors.text(Token::Line)
                };
                let link = lit.then(|| RunLink::Command {
                    command: (*command).to_owned(),
                });
                [
                    Piece::linked(*glyph, style, link),
                    Piece::new(" ", colors.canvas()),
                ]
            })
            .collect();
        draw_row(
            buf,
            (left, y, area.width.min(8)),
            &pieces,
            hits,
            seen.linked(),
        );
    }
}

/// A creature's health, 0-100, when the game states it.
fn health(creature: &CreatureInstance) -> Option<u32> {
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

/// A thin bar of a creature's health, eight cells, in the colour its
/// percent reads in: the health colour above half, the warning colour to a
/// quarter, the wound colour below.
fn health_bar(percent: u32, colors: &Colors) -> Vec<super::Bit> {
    let token = if percent > 50 {
        Token::Health
    } else if percent > 25 {
        Token::Warning
    } else {
        Token::Wrong
    };
    let mut row = vec![word(" ", colors.canvas())];
    row.extend(
        super::bar_in(8, percent, colors.color(token), colors)
            .into_iter()
            .map(bit),
    );
    row
}

/// The Targets list: the hostile creatures, each a link to it, the one
/// targeted marked `►` in the accent; its tag, its statuses, its health as
/// a percent and a thin bar when the game states it. A dead creature, a
/// decoy and a bare appendage are left out.
pub(super) fn targets(seen: &Seen<'_>, tags: Option<Tags>) -> Vec<Row> {
    let colors = seen.colors;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let Some(state) = seen
        .state()
        .filter(|state| state.room.component("room objs").is_some())
    else {
        rows.push(note("Targets unknown", colors));
        return rows;
    };
    let now = state.game_time_now();
    let current = state.targeting.current();
    let before = rows.len();
    for creature in state.creatures().in_room() {
        if creature.hostile_when_first_seen() != Some(true)
            || creature.appendage()
            || !creature.valid_target()
        {
            continue;
        }
        let targeted = current == Some(creature.id);
        let style = if targeted {
            colors.text(Token::Accent).add_modifier(Modifier::BOLD)
        } else {
            colors.text(Token::Creature)
        };
        // Named as the room's line names it, `a kobold`, where it does.
        let said = state
            .room
            .creatures
            .iter()
            .find(|item| item.id.parse::<i64>().ok() == Some(creature.id));
        let name = said.map_or_else(|| creature.name.clone(), |item| item.text.clone());
        let mut row = Vec::new();
        if targeted {
            row.push(word("► ", style));
        }
        row.push(link(
            name,
            style,
            Some(RunLink::Object {
                exist: creature.id.to_string(),
                noun: creature.noun.clone().unwrap_or_default(),
                coord: None,
            }),
        ));
        if let Some(tag) = tag_of(state, &creature.id.to_string(), tags) {
            row.push(word(format!(" ({tag})"), colors.muted()));
        }
        let statuses: Vec<String> = creature
            .statuses(now)
            .into_iter()
            .map(|status| status.as_str().replace('_', " "))
            .collect();
        if !statuses.is_empty() {
            row.push(word(format!(" {}", statuses.join(", ")), colors.muted()));
        }
        if let Some(percent) = health(creature) {
            row.push(word(format!(" {percent}%"), colors.muted()));
            row.extend(health_bar(percent, colors));
        }
        rows.push(row);
    }
    if rows.len() == before {
        rows.push(note("No targets", colors));
    }
    rows
}

/// The room's creatures that were not hostile when first seen, or its
/// objects: across, a comma between each.
pub(super) fn listed(widget: &Widget, seen: &Seen<'_>, tags: Option<Tags>) -> Vec<Row> {
    let colors = seen.colors;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let Some(state) = seen
        .state()
        .filter(|state| state.room.component("room objs").is_some())
    else {
        rows.push(note("unknown", colors));
        return rows;
    };
    // Hostile when the game first said, whatever it says now: a sympathied
    // creature still is, and is the Targets list's.
    let hostile = |item: &RoomItem| {
        item.id
            .parse()
            .ok()
            .and_then(|id| state.creatures().get(id))
            .and_then(CreatureInstance::hostile_when_first_seen)
            == Some(true)
    };
    let (items, token): (Vec<&RoomItem>, Token) = if *widget == Widget::Objects {
        (state.room.objects.iter().collect(), Token::Object)
    } else {
        (
            state
                .room
                .creatures
                .iter()
                .filter(|item| !hostile(item))
                .collect(),
            Token::Creature,
        )
    };
    if items.is_empty() {
        rows.push(note("none", colors));
        return rows;
    }
    let tags = (*widget == Widget::Npcs).then_some(tags).flatten();
    let mut across = Vec::new();
    for (at, item) in items.into_iter().enumerate() {
        if at > 0 {
            across.push(word(", ", colors.canvas()));
        }
        across.extend(item_bits(item, token, (state, tags), colors));
    }
    rows.push(across);
    rows
}

/// The players here, one a line, each a link, what they are doing after
/// it; one the room says is dead drawn faint.
pub(super) fn players(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let Some(state) = seen.state().filter(|state| state.room.saw_players()) else {
        rows.push(note("Players unknown", colors));
        return rows;
    };
    if state.room.players.is_empty() {
        rows.push(note("No players", colors));
    }
    for player in &state.room.players {
        let dead = player
            .status
            .as_ref()
            .is_some_and(|status| status.as_str().contains("dead"));
        let style = if dead {
            colors.muted()
        } else {
            colors.text(Token::Player)
        };
        let mut row = vec![link(player.text.clone(), style, Some(object(player)))];
        if let Some(status) = &player.status {
            row.push(word(format!(" {}", status.as_str()), colors.muted()));
        }
        rows.push(row);
    }
    rows
}

/// Who is fighting here: *FRIENDLY*, the character with its stance and its
/// friends; *FOES*, the rest. Each a link to it, whether it is dead, its
/// statuses, and its health as a thin bar when stated.
pub(super) fn combat(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let Some(state) = seen.state() else {
        rows.push(note("Combat unknown", colors));
        return rows;
    };
    let now = state.game_time_now();
    let (friends, foes): (Vec<&CreatureInstance>, Vec<&CreatureInstance>) = state
        .creatures()
        .in_room()
        .partition(|creature| creature.hostile() == Some(false));
    rows.push(note("FRIENDLY", colors));
    let mut you = vec![word("You", colors.text(Token::Player))];
    if let Some(stance) = &state.character.stance {
        you.push(word(format!(" {stance}"), colors.muted()));
    }
    rows.push(you);
    for creature in friends {
        rows.push(fighter(creature, Token::Player, now, colors));
    }
    rows.push(note("FOES", colors));
    if foes.is_empty() {
        rows.push(note("No foes.", colors));
    }
    for creature in foes {
        rows.push(fighter(creature, Token::Creature, now, colors));
    }
    rows
}

/// One fighter, in `token`'s colour.
fn fighter(creature: &CreatureInstance, token: Token, now: Option<u32>, colors: &Colors) -> Row {
    let mut row = vec![link(
        creature.name.clone(),
        colors.text(token),
        Some(RunLink::Object {
            exist: creature.id.to_string(),
            noun: creature.noun.clone().unwrap_or_default(),
            coord: None,
        }),
    )];
    if creature.dead() {
        row.push(word(" dead", colors.muted()));
    }
    let statuses: Vec<String> = creature
        .statuses(now)
        .into_iter()
        .map(|status| status.as_str().replace('_', " "))
        .collect();
    if !statuses.is_empty() {
        row.push(word(format!(" {}", statuses.join(", ")), colors.muted()));
    }
    if let Some(percent) = health(creature) {
        row.extend(health_bar(percent, colors));
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hits::Target;
    use crate::widgets::tests::{drawn, seen_of};

    /// The fixture's room as the game joins it; its creature a link.
    #[test]
    fn the_room_is_drawn_as_the_game_joins_it() {
        let (story, snapshot) = (hydra_ui::fixture::story(), hydra_ui::fixture::snapshot());
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let (text, hits) = drawn(&Widget::Room, &seen, (40, 6));
        assert_eq!(
            &text[..4],
            [
                "[Rawknuckle's, Watering Hole]",
                "You also see a kobold",
                "Also here: Maravel",
                "Obvious exits: north, out",
            ]
        );
        let kobold = text[1].find("kobold").expect("drawn");
        assert!(matches!(
            hits.at(u16::try_from(kobold).expect("narrow"), 1),
            Some(Target::Link { link: RunLink::Object { exist, .. }, .. }) if exist == "-6"
        ));
        assert_eq!(
            bare("Rawknuckle's, Watering Hole - 7503251"),
            "Rawknuckle's, Watering Hole"
        );
    }

    /// The kobold is a target, hostile when first seen; it is no NPC; the
    /// player is listed with the players; the fighting lists it a foe.
    #[test]
    fn who_is_in_the_room_is_listed_by_kind() {
        let (story, snapshot) = (hydra_ui::fixture::story(), hydra_ui::fixture::snapshot());
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let (text, _) = drawn(&Widget::Creatures, &seen, (40, 3));
        assert_eq!(text[0], "a kobold");
        let (text, _) = drawn(&Widget::Npcs, &seen, (40, 3));
        assert_eq!(text[0], "none");
        let (text, _) = drawn(&Widget::Combat, &seen, (40, 6));
        assert_eq!(text[0], "FRIENDLY");
        assert_eq!(text[2], "FOES");
        assert!(text[3].starts_with("kobold"), "{text:?}");
        let (text, _) = drawn(&Widget::Exits, &seen, (40, 1));
        assert_eq!(text[0], "Obvious exits: north, out");
    }

    /// Another character's room only shows: no link is found.
    #[test]
    fn another_characters_room_only_shows() {
        let (story, snapshot) = (hydra_ui::fixture::story(), hydra_ui::fixture::snapshot());
        let colors = Colors::default();
        let mut seen = seen_of(&story, Some(&snapshot), &colors);
        seen.own = false;
        seen.who = Some("Maravel");
        let (text, hits) = drawn(&Widget::Room, &seen, (40, 6));
        assert_eq!(text[0], "Maravel");
        assert!(
            (0..40).all(|x| (0..6).all(|y| !matches!(hits.at(x, y), Some(Target::Link { .. }))))
        );
    }
}
