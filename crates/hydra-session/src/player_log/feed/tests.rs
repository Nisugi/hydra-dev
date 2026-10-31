use super::*;
use crate::Origin;

fn feed() -> Feed {
    Feed::new(None, Capture::default(), StreamRules::default())
}

/// A chunk of `lines` in the main window, closed as `chunk` says.
fn chunk(feed: &mut Feed, lines: &[&str], chunk: Chunk) -> Vec<SortedLine> {
    for line in lines {
        feed.line("", line);
    }
    feed.close(chunk, &[]);
    feed.take_sorted()
}

const FIGHT: Chunk = Chunk {
    fighting: true,
    hostile: true,
    looted: false,
    ours: Some(true),
};

fn commands(sorted: &[SortedLine]) -> Vec<(&str, &str)> {
    sorted
        .iter()
        .filter(|line| line.stream.starts_with(COMMANDS))
        .map(|line| (line.text.as_str(), line.to.as_str()))
        .collect()
}

fn cause(feed: &Feed) -> Option<&str> {
    feed.cause().and_then(Cause::command).map(|(text, _)| text)
}

#[test]
fn a_chunk_answers_the_oldest_command_waiting() {
    let mut feed = feed();
    feed.command("look", Origin::Player);
    feed.command("inventory", Origin::Player);
    chunk(&mut feed, &["[Town Square]"], Chunk::default());
    assert_eq!(cause(&feed), Some("look"));
    chunk(&mut feed, &["You are wearing a cloak."], Chunk::default());
    assert_eq!(cause(&feed), Some("inventory"));
    chunk(&mut feed, &["A breeze blows by."], Chunk::default());
    assert_eq!(feed.cause(), Some(&Cause::Game), "nothing left waiting");
}

#[test]
fn a_queued_attack_goes_with_the_fight_that_answers_it() {
    let mut feed = feed();
    // Both sent before the first is answered: the game answers them in
    // turn, each in a chunk of its own.
    feed.command("look", Origin::Lich);
    feed.command("fire #123", Origin::Lich);
    let first = chunk(&mut feed, &["[Town Square]"], Chunk::default());
    assert!(
        commands(&first).is_empty(),
        "the look went nowhere: {first:?}"
    );
    let second = chunk(&mut feed, &["You fire an arrow at a troll!"], FIGHT);
    assert_eq!(commands(&second), [("fire #123", COMBAT)]);
}

#[test]
fn a_creatures_attack_is_the_games_own_and_leaves_the_command_waiting() {
    let mut feed = feed();
    feed.command("fire #123", Origin::Lich);
    let swing = chunk(
        &mut feed,
        &["A troll swings a club at you!"],
        Chunk {
            ours: Some(false),
            ..FIGHT
        },
    );
    assert_eq!(feed.cause(), Some(&Cause::Game));
    assert!(commands(&swing).is_empty(), "{swing:?}");
    let answer = chunk(&mut feed, &["You fire an arrow at a troll!"], FIGHT);
    assert_eq!(commands(&answer), [("fire #123", COMBAT)]);
}

#[test]
fn a_stance_answered_by_a_hostile_takes_its_chunk_and_one_sent_before_does_not() {
    let mut feed = feed();
    feed.command("stance offensive", Origin::Player);
    let hostile = Chunk {
        hostile: true,
        ..Chunk::default()
    };
    let sorted = chunk(&mut feed, &["You are now in an offensive stance."], hostile);
    assert_eq!(commands(&sorted), [("stance offensive", COMBAT)]);
    assert!(
        sorted
            .iter()
            .any(|line| line.text == "You are now in an offensive stance." && line.to == COMBAT),
        "its answer with it: {sorted:?}"
    );
    // A creature's own chunk while nothing waits is not the stance's.
    let game = chunk(&mut feed, &["A troll growls."], hostile);
    assert!(game.is_empty(), "{game:?}");
}

#[test]
fn a_protocol_command_waits_for_no_answer() {
    let mut feed = feed();
    feed.command("_menu #1 123", Origin::Player);
    feed.command("look", Origin::Player);
    chunk(&mut feed, &["[Town Square]"], Chunk::default());
    assert_eq!(cause(&feed), Some("look"));
}

#[test]
fn a_chunk_with_nothing_in_the_main_window_answers_nothing() {
    let mut feed = feed();
    feed.command("look", Origin::Player);
    feed.line("thoughts", "[General] Someone: hello");
    feed.close(Chunk::default(), &[]);
    assert_eq!(feed.cause(), Some(&Cause::Game));
    chunk(&mut feed, &["[Town Square]"], Chunk::default());
    assert_eq!(cause(&feed), Some("look"));
}

/// A fear that made the character flee, as the game told it: the attack,
/// the flight and the room fled to in one chunk.
const FLED: [(&str, Option<RoomPart>); 9] = [
    (
        "An eyeless black valravn turns to look at you, the empty pits where its eyes should be \
         swelling into lightless pools that hungrily drink the surrounding light.",
        None,
    ),
    (
        "  CS: +493 - TD: +439 + CvA: +5 + d92: +62 - -5 == +126",
        None,
    ),
    ("  Warding failed!", None),
    (
        "Visions swirl through the darkness, searing themselves into your mind.",
        None,
    ),
    ("You flee northwest, insensate with terror!", None),
    (
        "[Angargreft, Sanguine Grove - 30036] (u7503421)",
        Some(RoomPart::Name),
    ),
    (
        "Pits and pocks mar the sloping face of the fane.",
        Some(RoomPart::Desc),
    ),
    ("Obvious paths: southeast", None),
    ("You are stunned!", None),
];

#[test]
fn a_room_fled_to_in_a_fight_is_copied_and_the_fight_moved() {
    let mut rules = crate::stream_rules::Rules::default();
    rules.keep_combat(false).expect("a rule takes fights");
    let mut feed = Feed::new(None, Capture::default(), StreamRules::new(&rules).0);
    for (text, room) in FLED {
        feed.linked("", text, Vec::new(), room);
    }
    feed.close(
        Chunk {
            ours: Some(false),
            ..FIGHT
        },
        &[],
    );
    let sorted = feed.take_sorted();
    let copied: Vec<(&str, bool)> = sorted
        .iter()
        .map(|line| (line.text.as_str(), line.copy))
        .collect();
    assert!(sorted.iter().all(|line| line.to == COMBAT), "{sorted:?}");
    let room = |text: &str| {
        text.starts_with('[') || text.starts_with("Pits") || text.starts_with("Obvious")
    };
    for (text, copy) in copied {
        assert_eq!(copy, room(text), "{text}");
    }
}

#[test]
fn a_chunk_no_reader_knew_is_sorted_by_what_its_sentences_have_been() {
    const BRIAR: &str = "A thorny briar lashes out at the troll!";
    let mut rules = crate::stream_rules::Rules::default();
    rules.keep_combat(false).expect("a rule takes fights");
    let mut feed = Feed::new(None, Capture::default(), StreamRules::new(&rules).0);
    feed.learn_into(std::sync::Arc::new(std::sync::Mutex::new(
        chunk_kinds::Table::default(),
    )));
    let alone = |feed: &mut Feed| {
        let sorted = chunk(feed, &[BRIAR], Chunk::default());
        sorted
            .iter()
            .find(|line| line.text == BRIAR)
            .map(|line| (line.to.clone(), line.copy))
    };
    assert_eq!(alone(&mut feed), None, "nothing known of it yet");
    for _ in 0..chunk_kinds::LOOSE_SEEN {
        chunk(&mut feed, &[BRIAR, "You swing a sword at a troll!"], FIGHT);
    }
    assert_eq!(
        alone(&mut feed),
        Some((COMBAT.to_owned(), true)),
        "likely a fight's: copied"
    );
    for _ in chunk_kinds::LOOSE_SEEN..chunk_kinds::STRICT_SEEN {
        chunk(&mut feed, &[BRIAR, "You swing a sword at a troll!"], FIGHT);
    }
    assert_eq!(
        alone(&mut feed),
        Some((COMBAT.to_owned(), false)),
        "surely a fight's: moved"
    );
}

#[test]
fn a_creature_arriving_before_an_attacks_answer_leaves_it_waiting() {
    let mut feed = feed();
    feed.command("fire #123", Origin::Lich);
    chunk(&mut feed, &["A troll lumbers in!"], Chunk::default());
    assert_eq!(feed.cause(), Some(&Cause::Game), "the game's own");
    let answer = chunk(&mut feed, &["You fire an arrow at a troll!"], FIGHT);
    assert_eq!(commands(&answer), [("fire #123", COMBAT)]);
}

#[test]
fn an_attack_answered_with_why_not_is_answered() {
    let mut feed = feed();
    feed.command("fire #123", Origin::Lich);
    feed.command("look", Origin::Lich);
    chunk(
        &mut feed,
        &["You do not have a weapon ready."],
        Chunk::default(),
    );
    assert_eq!(cause(&feed), Some("fire #123"));
    chunk(&mut feed, &["[Town Square]"], Chunk::default());
    assert_eq!(cause(&feed), Some("look"));
}
