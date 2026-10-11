//! A room of the map in words, for the minimap's Shift+click and Ctrl+click.

use cena_map::{Map, RoomId};

/// A room a find turned up: its number, its title and its area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The room's number on the map.
    pub id: u32,
    /// The room's title.
    pub title: String,
    /// The name of the area the room is in.
    pub area: String,
}

/// The rooms `text` names, at most `limit`: the room of that number; of
/// that game number (`u7120`, or digits of seven or more); whose title
/// holds the words; or that carries the tag. Nothing for nothing typed.
#[must_use]
pub fn found(map: &Map, text: &str, limit: usize) -> Vec<Found> {
    let wanted = text.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    let of = |room: &cena_map::Room| Found {
        id: room.id.0,
        title: room
            .title
            .first()
            .map(|t| t.trim_matches(['[', ']']).to_owned())
            .unwrap_or_default(),
        area: room.area.clone().unwrap_or_default(),
    };
    let digits = wanted.strip_prefix(['u', 'U']).unwrap_or(wanted);
    if let Ok(number) = digits.parse::<i64>() {
        let mut rooms: Vec<Found> = Vec::new();
        if !wanted.starts_with(['u', 'U'])
            && let Ok(id) = u32::try_from(number)
            && let Some(room) = map.room(RoomId(id))
        {
            rooms.push(of(room));
        }
        for id in map.ids_for_uid(cena_map::Uid(number)) {
            if let Some(room) = map.room(*id)
                && !rooms.iter().any(|found| found.id == id.0)
            {
                rooms.push(of(room));
            }
        }
        return rooms;
    }
    let lower = wanted.to_lowercase();
    let mut rooms: Vec<Found> = map
        .rooms()
        .iter()
        .filter(|room| {
            room.tags.iter().any(|tag| tag.to_lowercase() == lower)
                || room
                    .title
                    .iter()
                    .any(|title| title.to_lowercase().contains(&lower))
        })
        .take(limit)
        .map(of)
        .collect();
    rooms.sort_by_key(|found| found.id);
    rooms
}

/// Room `id` in words: its number and uid, its title and
/// where it is, what it looks like, and its ways out, a line each; `brief`,
/// its number and title alone. `None` when the map has no such room.
#[must_use]
pub fn described(map: &Map, id: u32, brief: bool) -> Option<Vec<String>> {
    let room = map.room(RoomId(id))?;
    let title = room.title.last().map_or("", String::as_str);
    if brief {
        return Some(vec![format!("#{id} {title}")]);
    }
    let uid = room
        .uid
        .last()
        .map_or_else(String::new, |uid| format!(" (u{})", uid.0));
    let location = room
        .location
        .as_deref()
        .map_or_else(String::new, |l| format!(" ({l})"));
    let mut lines = vec![format!("#{id}{uid}:"), format!("{title}{location}")];
    lines.extend(room.description.last().cloned());
    lines.extend(room.paths.last().cloned());
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rawknuckle's in the map Hydra ships, said in full.
    #[test]
    fn a_room_is_said_in_full() {
        let map = cena_map::binary::decode(cena_gs_map::GS_MAP).expect("decodes");
        let lines = described(&map, 29877, false).expect("the tavern");
        assert_eq!(lines[0], "#29877 (u7503251):");
        assert!(
            lines[1].starts_with("[Rawknuckle's, Watering Hole]"),
            "{}",
            lines[1]
        );
        assert!(
            lines.iter().any(|l| l.starts_with("Obvious exits")),
            "{lines:?}"
        );
        assert_eq!(
            described(&map, 29877, true).expect("the tavern"),
            ["#29877 [Rawknuckle's, Watering Hole]"]
        );
        assert_eq!(described(&map, u32::MAX, true), None);
    }
}
