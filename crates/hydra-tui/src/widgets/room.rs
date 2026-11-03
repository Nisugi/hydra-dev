//! The room: as the game describes it, joined -- its name and number, its
//! description with what is here run on after it, who else is here, the
//! ways out -- and each part on its own: its name, its description, its
//! ways out as words and as a compass; who is in it -- the hostile
//! creatures to target, the others, the objects, the players -- and who is
//! fighting in it.
//!
//! Every creature, object and player is a link to it, as in the story;
//! only in the window's own character's widget, whose ids are its to send.

use hydra_model::Room;
use hydra_model::targetid::Style as Tags;
use hydra_ui::room::{self as said, WaysOut};
use hydra_ui::theme::Token;
use hydra_ui::widget::Widget;
use hydra_ui::{RunLink, StyledRun};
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

/// `runs` as a row, drawn as the story draws them: a bold run a
/// creature's colour, a link the game's.
fn runs_row(runs: &[StyledRun], colors: &Colors) -> Row {
    super::of_line(runs_line(runs, colors))
}

/// The room as the game describes it: `[name] (number)`, its description
/// with what is here run on after it, who else is here, the ways out.
pub(super) fn room(seen: &Seen<'_>, tags: Option<Tags>) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Room unknown", colors)];
    };
    let room = &state.room;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    rows.push(vec![word(
        said::heading(room),
        colors.text(Token::RoomName).add_modifier(Modifier::BOLD),
    )]);
    let mut prose = said::prose(room, (true, true));
    said::tag_prose(&mut prose, state, tags);
    if !prose.is_empty() {
        rows.push(runs_row(&prose, colors));
    }
    if !room.players.is_empty() {
        let player = colors.palette().get(Token::Player);
        rows.push(runs_row(&said::players(room, player), colors));
    }
    rows.push(ways_out(Some(room), colors));
    rows
}

/// The ways out as the game gave them, or as the model holds them, each a
/// link that goes there; that they are not known, when they are not.
fn ways_out(room: Option<&Room>, colors: &Colors) -> Row {
    match said::ways_out(room) {
        WaysOut::Runs(runs) => runs_row(&runs, colors),
        WaysOut::None => vec![word(said::NO_EXITS, colors.canvas())],
        WaysOut::Unknown => note("Exits unknown", colors),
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
    row.extend(ways_out(seen.state().map(|state| &state.room), colors));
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

/// A thin bar of a creature's health, eight cells, in the colour its
/// percent reads in.
fn health_bar(percent: u32, colors: &Colors) -> Vec<super::Bit> {
    let mut row = vec![word(" ", colors.canvas())];
    row.extend(
        super::bar_in(8, percent, colors.color(said::health_band(percent)), colors)
            .into_iter()
            .map(bit),
    );
    row
}

/// A link to the creature `id`, its `noun`.
fn creature_link(id: i64, noun: Option<&str>) -> RunLink {
    RunLink::Object {
        exist: id.to_string(),
        noun: noun.unwrap_or_default().to_owned(),
        coord: None,
    }
}

/// The Targets list: the hostile creatures, each a link to it, the one
/// targeted marked `►` in the accent; its tag, its statuses, its health as
/// a percent and a thin bar when the game states it. A dead creature, a
/// decoy and a bare appendage are left out.
pub(super) fn targets(seen: &Seen<'_>, tags: Option<Tags>) -> Vec<Row> {
    let colors = seen.colors;
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let listed = seen
        .state()
        .and_then(|state| said::targets(state, tags, &said::status_word));
    let Some((listed, _)) = listed else {
        rows.push(note("Targets unknown", colors));
        return rows;
    };
    if listed.is_empty() {
        rows.push(note("No targets", colors));
    }
    for target in listed {
        let style = if target.current {
            colors.text(Token::Accent).add_modifier(Modifier::BOLD)
        } else {
            colors.text(Token::Creature)
        };
        let mut row = Vec::new();
        if target.current {
            row.push(word("► ", style));
        }
        row.push(link(
            target.name,
            style,
            Some(creature_link(target.id, target.noun.as_deref())),
        ));
        if let Some(tag) = target.tag {
            row.push(word(format!(" ({tag})"), colors.muted()));
        }
        if !target.statuses.is_empty() {
            row.push(word(
                format!(" {}", target.statuses.join(", ")),
                colors.muted(),
            ));
        }
        if let Some(percent) = target.health {
            row.push(word(format!(" {percent}%"), colors.muted()));
            row.extend(health_bar(percent, colors));
        }
        rows.push(row);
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
    let (items, token) = if *widget == Widget::Objects {
        (state.room.objects.iter().collect(), Token::Object)
    } else {
        (said::npcs(state), Token::Creature)
    };
    if items.is_empty() {
        rows.push(note("none", colors));
        return rows;
    }
    let tags = (*widget == Widget::Npcs).then_some(tags).flatten();
    let palette = colors.palette();
    let mut across = Vec::new();
    for (at, item) in items.into_iter().enumerate() {
        if at > 0 {
            across.push(StyledRun::plain(", "));
        }
        across.extend(said::item_runs(
            item,
            palette.get(token),
            tags.map(|style| (state, style)),
            Some(palette.get(Token::Muted)),
        ));
    }
    rows.push(runs_row(&across, colors));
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
        let style = if said::appears_dead(player) {
            colors.muted()
        } else {
            colors.text(Token::Player)
        };
        let mut row = vec![link(player.text.clone(), style, Some(said::object(player)))];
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
    let (friends, foes): (Vec<said::Fighter>, Vec<said::Fighter>) = said::fighters(state)
        .into_iter()
        .partition(|fighter| fighter.friend);
    rows.push(note("FRIENDLY", colors));
    let mut you = vec![word("You", colors.text(Token::Player))];
    if let Some(stance) = &state.character.stance {
        you.push(word(format!(" {stance}"), colors.muted()));
    }
    rows.push(you);
    for friend in &friends {
        rows.push(fighter(friend, Token::Player, colors));
    }
    rows.push(note("FOES", colors));
    if foes.is_empty() {
        rows.push(note("No foes.", colors));
    }
    for foe in &foes {
        rows.push(fighter(foe, Token::Creature, colors));
    }
    rows
}

/// One fighter, in `token`'s colour.
fn fighter(fighter: &said::Fighter, token: Token, colors: &Colors) -> Row {
    let mut row = vec![link(
        fighter.name.clone(),
        colors.text(token),
        Some(creature_link(fighter.id, fighter.noun.as_deref())),
    )];
    if fighter.dead {
        row.push(word(" dead", colors.muted()));
    }
    if !fighter.statuses.is_empty() {
        row.push(word(
            format!(" {}", fighter.statuses.join(", ")),
            colors.muted(),
        ));
    }
    if let Some(percent) = fighter.health {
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
