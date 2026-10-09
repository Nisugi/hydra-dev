//! What each verb's reply says, read from its lines. The reply is logged
//! verbatim either way; what is read here fills a room's own fields and
//! decides the survey's next move, nothing more.

/// The verbs asked in every room, in the order they are asked. The cast
/// is added by the walk when the character knows a spell for it, and
/// `sense` only for a Ranger.
pub const SPLASH: &str = "splash";
/// Forage sense: what grows here.
pub const FORAGE_SENSE: &str = "forage sense";
/// A Ranger's sense: climate, terrain, the animals about.
pub const SENSE: &str = "sense";
/// Where the game guesses the character is.
pub const LOCATION: &str = "location";
/// The exits that are not the compass's.
pub const ANAL_ROOM: &str = "anal room";
/// A Ranger's track: the creatures that have been about.
pub const TRACK_AREA: &str = "track area";

/// The one-mana spells tried for the cast, first known first: whether
/// magic works in the room.
pub const CAST_SPELLS: [u32; 2] = [101, 601];

/// What SPLASH said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Splash {
    /// There is water.
    Water,
    /// There is none.
    None,
}

/// What SPLASH said, if it said either.
#[must_use]
pub fn splash(lines: &[String]) -> Option<Splash> {
    lines.iter().find_map(|line| {
        if line.contains("You just splashed yourself!")
            || (line.starts_with("You splash about in the") && line.contains("water"))
        {
            Some(Splash::Water)
        } else if line.contains("How do you plan to do that here?") {
            Some(Splash::None)
        } else {
            None
        }
    })
}

/// What a cast said about magic in the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Magic {
    /// The spell went off.
    Works,
    /// The room stops magic.
    Blocked,
}

/// What the cast said, if it said either. `You gesture` alone says
/// nothing: the fizzle comes after it.
#[must_use]
pub fn magic(lines: &[String]) -> Option<Magic> {
    let blocked = [
        "Your magic fizzles ineffectually",
        "forces the magic words back down your throat",
        "motions for you to stop",
    ];
    if lines
        .iter()
        .any(|line| blocked.iter().any(|said| line.contains(said)))
    {
        return Some(Magic::Blocked);
    }
    if lines
        .iter()
        .any(|line| line.contains("lapse in your concentration"))
    {
        return None;
    }
    lines
        .iter()
        .any(|line| line.starts_with("You gesture") || line.starts_with("You channel"))
        .then_some(Magic::Works)
}

/// What a Ranger's SENSE said about the room.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sensed {
    /// The climate as worded.
    pub climate: Option<String>,
    /// The terrain as worded.
    pub terrain: Option<String>,
    /// The animals whose signs are about.
    pub animals: Vec<String>,
    /// What circles overhead.
    pub overhead: Option<String>,
    /// The exit it tacks on.
    pub exit: Option<String>,
}

/// What SENSE said, when it gave an insight: `None` for the reply that
/// found none, and for anyone who is not a Ranger.
#[must_use]
pub fn sensed(lines: &[String]) -> Option<Sensed> {
    let text = paragraph(lines);
    let indications = text.find("The indications of the ")?;
    let rest = &text[indications + "The indications of the ".len()..];
    let evident = rest.find(" are clearly evident to your seasoned eye.")?;
    let (climate, terrain) = rest[..evident].split_once(" climate and the ").map_or(
        (None, None),
        |(climate, terrain)| {
            (
                Some(climate.trim().to_owned()),
                Some(terrain.trim().to_owned()),
            )
        },
    );
    let animals = between(
        &text,
        "You quickly note the signs of ",
        " having recently been in the area.",
    )
    .map(names)
    .unwrap_or_default();
    let overhead =
        between(&text, "Circling overhead is ", ".").map(|one| article_stripped(one).to_owned());
    let exit = text
        .rfind("You also see ")
        .map(|at| &text[at + "You also see ".len()..])
        .and_then(|rest| rest.split('.').next())
        .map(|one| article_stripped(one).to_owned());
    Some(Sensed {
        climate,
        terrain,
        animals,
        overhead,
        exit,
    })
}

/// The creatures TRACK AREA says have been about, each without its
/// article: the indented lines after its heading. Empty for a room where
/// nothing has been, and for town, where a Ranger cannot track.
#[must_use]
pub fn tracked(lines: &[String]) -> Vec<String> {
    let Some(at) = lines
        .iter()
        .position(|line| line.contains("telltale signs of the following"))
    else {
        return Vec::new();
    };
    lines[at + 1..]
        .iter()
        .take_while(|line| line.starts_with(' ') || line.starts_with('\t'))
        .map(|line| article_stripped(line).to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The name LOCATION guesses, if it guessed one.
#[must_use]
pub fn location(lines: &[String]) -> Option<String> {
    let text = paragraph(lines);
    between(
        &text,
        "guess that your current location is ",
        " or somewhere close to it",
    )
    .map(str::to_owned)
}

/// The things `anal room` lists as exits, each as the game words it
/// without its article. Empty when it sees none.
#[must_use]
pub fn analyzed_exits(lines: &[String]) -> Vec<String> {
    let text = paragraph(lines);
    let Some(list) = text.strip_prefix("You scan for exits and see ") else {
        return Vec::new();
    };
    names(list.trim_end_matches('.'))
}

/// The noun a `go` takes for `thing`, a phrase the game worded: the noun
/// of the room object whose text the phrase holds, else its last word.
#[must_use]
pub fn noun_of<'a>(thing: &str, objects: &[(&'a str, &'a str)]) -> Option<String> {
    objects
        .iter()
        .find(|(text, _)| !text.is_empty() && thing.contains(text))
        .map(|(_, noun)| (*noun).to_owned())
        .or_else(|| thing.split_whitespace().last().map(str::to_owned))
}

/// The `go` commands for the ways out `ways` names, each a thing's words
/// and its noun, in order and without repeats. A noun named once is
/// `go <noun>`; one that names more than one thing is told apart by the
/// word before it (`go fieldstone shop`, `go simple shop`), as the game
/// takes it, and by its place (`go second shop`) when those collide too.
/// Each command with the thing's words, so the thing can be found again
/// in the room and sent by its id.
#[must_use]
pub fn go_commands(ways: &[(String, String)]) -> Vec<(String, String)> {
    let mut commands: Vec<(String, String)> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for (text, noun) in ways {
        if seen.iter().any(|(t, n)| t == text && n == noun) {
            continue;
        }
        seen.push((text.clone(), noun.clone()));
    }
    for (i, (text, noun)) in seen.iter().enumerate() {
        let same: Vec<usize> = seen
            .iter()
            .enumerate()
            .filter(|(_, (_, n))| n == noun)
            .map(|(j, _)| j)
            .collect();
        let command = if same.len() == 1 {
            format!("go {noun}")
        } else {
            let qualified = |t: &str| {
                let words: Vec<&str> = t.split_whitespace().collect();
                let at = words.iter().rposition(|w| w.eq_ignore_ascii_case(noun))?;
                (at > 0).then(|| format!("go {} {noun}", words[at - 1]))
            };
            let mine = qualified(text);
            let alone = mine.as_ref().is_some_and(|mine| {
                same.iter()
                    .filter(|j| **j != i)
                    .all(|j| qualified(&seen[*j].0).as_ref() != Some(mine))
            });
            if let (Some(mine), true) = (mine, alone) {
                mine
            } else {
                let place = same.iter().position(|j| *j == i).unwrap_or(0);
                format!(
                    "go {} {noun}",
                    ORDINALS.get(place).copied().unwrap_or("last")
                )
            }
        };
        if !commands.iter().any(|(c, _)| *c == command) {
            commands.push((command, text.clone()));
        }
    }
    commands
}

/// The game's words for the first, second... thing of a name.
const ORDINALS: [&str; 6] = ["first", "second", "third", "fourth", "fifth", "sixth"];

/// The nouns of a room's objects that are ways out of it: tried with
/// `go`, since `anal room` leaves locked doors unlisted.
pub const PORTAL_NOUNS: [&str; 30] = [
    "door",
    "doors",
    "gate",
    "gates",
    "arch",
    "archway",
    "portal",
    "stair",
    "stairs",
    "stairway",
    "staircase",
    "steps",
    "ladder",
    "trapdoor",
    "hatch",
    "opening",
    "entrance",
    "entry",
    "exit",
    "path",
    "trail",
    "bridge",
    "ramp",
    "curtain",
    "hole",
    "tunnel",
    "passage",
    "crack",
    "gap",
    "window",
];

/// Whether `noun` names a way out.
#[must_use]
pub fn is_portal_noun(noun: &str) -> bool {
    PORTAL_NOUNS.contains(&noun.to_lowercase().as_str())
}

/// The reply as one paragraph: lines joined with a space, the game's
/// wrapped sentences made whole.
fn paragraph(lines: &[String]) -> String {
    let mut text = String::new();
    for line in lines {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(line.trim());
    }
    text
}

/// What lies between `start` and the first `end` after it.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let at = text.find(start)? + start.len();
    let rest = &text[at..];
    let to = rest.find(end)?;
    Some(&rest[..to])
}

/// A list the game words as `a X, a Y and a Z`, each name without its
/// article: what SENSE tacks on after "You also see" can be several
/// things.
#[must_use]
pub fn listed(list: &str) -> Vec<String> {
    names(list)
}

/// A list the game words as `a X, a Y and a Z`, each name without its
/// article.
fn names(list: &str) -> Vec<String> {
    list.split(", ")
        .flat_map(|part| part.split(" and "))
        .map(|part| article_stripped(part.trim()).to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// `name` without a leading `a`, `an`, `some` or `the`.
fn article_stripped(name: &str) -> &str {
    let name = name.trim();
    for article in ["a ", "an ", "some ", "the "] {
        if let Some(rest) = name.strip_prefix(article) {
            return rest.trim();
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn splash_says_water_or_none() {
        assert_eq!(
            splash(&lines("You just splashed yourself!")),
            Some(Splash::Water)
        );
        assert_eq!(
            splash(&lines("You splash about in the warm water!")),
            Some(Splash::Water)
        );
        assert_eq!(
            splash(&lines("How do you plan to do that here?")),
            Some(Splash::None)
        );
        assert_eq!(splash(&lines("Splash who?")), None);
    }

    #[test]
    fn the_cast_is_read_after_the_gesture() {
        let works = lines(
            "Ephemeral twists of silver-hazed mist wreathe your forearms as you murmur a serene phrase for \nSpirit Warding I...\nYour spell is ready.\nYou gesture.\nA light blue glow surrounds you.\nCast Roundtime 1 Second.",
        );
        assert_eq!(magic(&works), Some(Magic::Works));
        let blocked = lines(
            "Your spell is ready.\nYou gesture.\nYour magic fizzles ineffectually.\nCast Roundtime 1 Second.",
        );
        assert_eq!(magic(&blocked), Some(Magic::Blocked));
        let lapse = lines(
            "You gesture.\nThere is a lapse in your concentration, causing your spell to fail.",
        );
        assert_eq!(magic(&lapse), None);
        assert_eq!(magic(&lines("Your spell is ready.")), None);
    }

    #[test]
    fn a_rangers_sense_is_read_whole() {
        let reply = lines(
            "You scan your surroundings, considering the various flora and fauna found here (and noting those \nwhich are absent).  The indications of the temperate climate and the deciduous forest are clearly \nevident to your seasoned eye.  You quickly note the signs of a lop-eared sable tigrina, a \nsharp-nosed forest tanuki and a crop-tailed tufted capybara having recently been in the area.  \nCircling overhead is a black-billed dappled fairy prion.  You also see a vine-obscured footpath.\n\nYou are replete with Nature's Grace, possessed of a brimming abundance sufficient to permanently \nimbue a magical item with elemental resistance for the fifth and final time.",
        );
        let sensed = sensed(&reply).expect("an insight");
        assert_eq!(sensed.climate.as_deref(), Some("temperate"));
        assert_eq!(sensed.terrain.as_deref(), Some("deciduous forest"));
        assert_eq!(
            sensed.animals,
            [
                "lop-eared sable tigrina",
                "sharp-nosed forest tanuki",
                "crop-tailed tufted capybara"
            ]
        );
        assert_eq!(
            sensed.overhead.as_deref(),
            Some("black-billed dappled fairy prion")
        );
        assert_eq!(sensed.exit.as_deref(), Some("vine-obscured footpath"));
        assert_eq!(
            listed("large two-story brick building and a thick iron gate"),
            ["large two-story brick building", "thick iron gate"]
        );
        let none = lines(
            "You carefully assess your surroundings, but find no new insight to the terrain and climate of the \narea.",
        );
        assert_eq!(super::sensed(&none), None);
    }

    #[test]
    fn track_area_lists_the_creatures_about() {
        let reply = lines(
            "With a careful glance around, you notice telltale signs of the following having been present in the area:
 a triton brawler
 a spectral triton protector",
        );
        assert_eq!(
            tracked(&reply),
            ["triton brawler", "spectral triton protector"]
        );
        assert!(tracked(&lines("You don't know how to track creatures within town.")).is_empty());
    }

    #[test]
    fn location_is_the_guessed_name() {
        let reply = lines(
            "You carefully survey your surroundings and guess that your current location is Kraken's Fall or \nsomewhere close to it.",
        );
        assert_eq!(location(&reply).as_deref(), Some("Kraken's Fall"));
    }

    #[test]
    fn a_noun_named_twice_is_told_apart() {
        let ways = [
            ("moss-draped fieldstone shop".to_owned(), "shop".to_owned()),
            ("simple shop".to_owned(), "shop".to_owned()),
            ("charming white granite shop".to_owned(), "shop".to_owned()),
            ("iron gate".to_owned(), "gate".to_owned()),
            ("simple shop".to_owned(), "shop".to_owned()),
        ];
        let made = go_commands(&ways);
        let commands: Vec<&str> = made.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(
            commands,
            [
                "go fieldstone shop",
                "go simple shop",
                "go granite shop",
                "go gate"
            ]
        );
        assert_eq!(made[2].1, "charming white granite shop");
        let twins = [
            ("wooden door".to_owned(), "door".to_owned()),
            ("wooden door".to_owned(), "door".to_owned()),
            ("door".to_owned(), "door".to_owned()),
        ];
        let commands: Vec<String> = go_commands(&twins).into_iter().map(|(c, _)| c).collect();
        assert_eq!(commands, ["go wooden door", "go second door"]);
    }

    #[test]
    fn analyzed_exits_are_the_things_seen_and_their_nouns_found() {
        let seen = analyzed_exits(&lines(
            "You scan for exits and see a stone-framed wooden door covered in vandalized scrawl and a door.",
        ));
        assert_eq!(
            seen,
            [
                "stone-framed wooden door covered in vandalized scrawl",
                "door"
            ]
        );
        let objects = [
            (
                "stone-framed wooden door covered in vandalized scrawl",
                "door",
            ),
            ("ancient sandbox tree", "tree"),
        ];
        assert_eq!(noun_of(&seen[0], &objects).as_deref(), Some("door"));
        assert_eq!(noun_of(&seen[1], &objects).as_deref(), Some("door"));
        assert_eq!(noun_of("iron gate", &objects).as_deref(), Some("gate"));
        assert_eq!(
            analyzed_exits(&lines(
                "You scan for exits and see a stone-framed wooden door covered in vandalized scrawl"
            )),
            ["stone-framed wooden door covered in vandalized scrawl"]
        );
        assert!(
            analyzed_exits(&lines(
                "You don't see any exits leading away from the area."
            ))
            .is_empty()
        );
        assert!(is_portal_noun("Door"));
        assert!(!is_portal_noun("tree"));
    }
}
