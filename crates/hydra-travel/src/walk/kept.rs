//! What the driver reads for the deeds that keep something to give back: the
//! language spoken, the key taken out, and the game's id for a named thing.
//! **Pure**: the model and the game's answer in, a command or a fact out.

use hydra_model::{ChunkLine, GameState};
use hydra_protocol::frame::LinkKind;

/// What the game calls the tongue `speak <this>` selects, where the two
/// differ. A guild door's crossing sends `speak wizard` unless the answer
/// to `speak` was `Guildspeak`.
const TONGUES: [(&str, &str); 1] = [("wizard", "Guildspeak")];

/// Whether `speaking`, as the game names it, is what `speak <language>` sets.
pub(super) fn is_spoken(language: &str, speaking: &str) -> bool {
    let named = TONGUES
        .iter()
        .find(|(word, _)| word.eq_ignore_ascii_case(language))
        .map_or(language, |(_, named)| named);
    named.eq_ignore_ascii_case(speaking)
}

/// The language in `You are currently speaking Common.`
pub(super) fn language_in(answer: &[ChunkLine]) -> Option<String> {
    answer.iter().find_map(|line| {
        let text = line.text();
        let (_, rest) = text.split_once("You are currently speaking ")?;
        let language = rest.trim_end().trim_end_matches('.');
        (!language.is_empty()).then(|| language.to_owned())
    })
}

/// What `get my heavy key` took, and out of what, as the game's ids: the
/// first two things linked in `You remove a heavy iron key from in your
/// cloak.`, as the crossings that borrow a key read it. `None` for
/// `Get what?`.
pub(super) fn taken_from(answer: &[ChunkLine]) -> Option<(String, String)> {
    answer.iter().find_map(|line| {
        let text = line.text();
        (text.starts_with("You remove") || text.contains("detach")).then_some(())?;
        let mut ids = line.objects().filter_map(|link| match &link.kind {
            LinkKind::Exist { id, .. } => Some(id.clone()),
            _ => None,
        });
        Some((ids.next()?, ids.next()?))
    })
}

/// Whether the game's answer says a thing was put away: *"You put a heavy
/// iron key in your cloak."*
pub(super) fn put_back(answer: &[ChunkLine]) -> bool {
    answer
        .iter()
        .any(|line| line.text().starts_with("You put "))
}

/// `#id` for the thing with exactly this name: on the walker first -- the
/// inventory snapshot, then the worn list -- then in
/// the room -- its objects, and what its description links (a building with
/// a long name). Names are as the game links them: no article.
pub(super) fn item_id(state: &GameState, name: &str) -> Option<String> {
    let carried = state.inventory_snapshot.on_person().find_map(|item| {
        let named = format!("{} {}", item.adjective, item.noun);
        (named.trim() == name || item.name == name).then(|| item.id.clone())
    });
    // Worn, by the list the login sends: its whole name, or its end, as
    // the map names a thing by its last adjective and noun.
    let worn = || {
        state.worn.items()?.iter().find_map(|item| {
            (item.text == name || item.text.ends_with(&format!(" {name}"))).then(|| item.id.clone())
        })
    };
    let room = &state.room;
    let shown = || {
        room.objects
            .iter()
            .find(|thing| thing.text == name)
            .map(|thing| thing.id.clone())
    };
    let described = || {
        room.description
            .as_ref()?
            .objects()
            .find_map(|link| match &link.kind {
                LinkKind::Exist { id, .. } if link.text == name => Some(id.clone()),
                _ => None,
            })
    };
    carried.or_else(worn).or_else(shown).or_else(described)
}

/// A command with every `{item:name}` made `#id`. `None` when the walker has
/// no such thing and the room shows none.
pub(super) fn with_items(command: &str, state: &GameState) -> Option<String> {
    let mut out = String::new();
    let mut rest = command;
    while let Some((before, after)) = rest.split_once("{item:") {
        let (name, tail) = after.split_once('}')?;
        out.push_str(before);
        out.push('#');
        out.push_str(&item_id(state, name)?);
        rest = tail;
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A worn thing, named as a crossing names it, is found by the worn
    /// list the login sends: play has no inventory snapshot.
    #[test]
    fn a_worn_thing_is_found_by_the_worn_list() {
        let mut state = GameState::default();
        let mut parser = hydra_protocol::Parser::new();
        let wire = concat!(
            "<clearStream id='inv' ifClosed=''/><pushStream id='inv'/>Your worn items are:
",
            "  a <a exist=\"2376165\" noun=\"key\">heavy iron key</a>
",
            "<popStream/><prompt time=\"1\">&gt;</prompt>
",
        );
        for frame in parser.push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
        assert_eq!(item_id(&state, "iron key").as_deref(), Some("2376165"));
        assert_eq!(
            with_items("turn {item:heavy iron key}", &state).as_deref(),
            Some("turn #2376165")
        );
    }

    #[test]
    fn guildspeak_is_what_speak_wizard_sets() {
        assert!(is_spoken("wizard", "Guildspeak"));
        assert!(!is_spoken("wizard", "Common"));
        assert!(is_spoken("common", "Common"));
    }

    #[test]
    fn the_language_is_read_without_its_full_stop() {
        let answer = [ChunkLine::plain("You are currently speaking Common.")];
        assert_eq!(language_in(&answer).as_deref(), Some("Common"));
        assert_eq!(language_in(&[ChunkLine::plain("Get what?")]), None);
    }

    #[test]
    fn a_command_with_no_item_in_it_is_sent_as_written() {
        let state = GameState::default();
        assert_eq!(with_items("go door", &state).as_deref(), Some("go door"));
        assert_eq!(with_items("remove {item:brass key}", &state), None);
    }
}
