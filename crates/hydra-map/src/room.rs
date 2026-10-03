//! A room of the map in words, for the minimap's Shift+click and Ctrl+click,
//! as Lich's `;map` says one (`Room#to_s`, `lib/common/map/map_gs.rb`).
//!
//! Blueprint: Cena's `crates/cena/src/atlas/room.rs`.

use cena_map::{Map, RoomId};

/// Room `id` as `Room#to_s` gives it: its number and uid, its title and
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

    /// Rawknuckle's in the map Hydra ships, said as Lich says a room.
    #[test]
    fn a_room_is_said_as_lich_says_it() {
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
