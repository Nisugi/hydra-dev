//! What a player types to travel: `.go2` and `.route2`, after Hydra's command
//! symbol.
//!
//! ```text
//! .go2 bank                 walk to the nearest bank
//! .go2 228   .go2 u7120     ...to a room, by the map's number or the game's
//! .go2 to Ashryn            ...to the room another character running here is in
//! .go2 targets              the places there are to go
//! .go2 list                 the names you have saved
//! .go2 save den             this room is "den", for this character
//! .go2 save den --global    ...for every character
//! .go2 save den=228,current ...and these rooms; the nearest is meant
//! .go2 delete den           forget it (--global: everyone's)
//! .go2 stop                 stop walking
//! .go2 coverage             how much of the map Hydra walks yet
//! .go2 confluence           into the Elemental Confluence, by an instability
//!                           of your element (-hot, -cold: on to that half;
//!                           .go2 instability: to the instability only;
//!                           --instability=<room>: by that one)
//! .route2 bank              show the way, and send nothing; on the minimap too
//! .route2 bank --brief      ...in a line: what a click on the minimap asks
//! .route2 clear             take it off the minimap
//! .sail kraken              make your ship ready and sail it to a port
//! .sail route kraken        the course there on the chart, kept as you sail;
//!                           sends nothing
//! .sail help                the ports, and how far each is
//! .go2 help                 these
//! ```
//!
//! **A command may be shortened**: `.go` is `.go2`, `.ro` is `.route2`, and
//! `.sa` is `.sail`
//! -- any start of the word of two letters or more.
//!
//! A walk is stopped by `.go2 stop`, or by `.stop`, which stops everything.

/// What `.go2 help` says, a line each.
pub const HELP: &[&str] = &[
    "go2 <place>              walk to the nearest one: go2 bank",
    "go2 <room>               ...to a room, by the map's number or the game's: go2 228, go2 u7120",
    "go2 to <character>       ...to the room another character running here is in: go2 to Ashryn",
    "go2 targets              the places there are to go",
    "go2 list                 the names you have saved",
    "go2 save <name>          this room is <name>, for this character; --global for every character",
    "go2 save <name>=228,current   ...these rooms; the nearest one is meant",
    "go2 delete <name>        forget it; --global for everyone's",
    "go2 stop                 stop walking",
    "go2 coverage             how much of the map Hydra walks yet",
    "go2 confluence           into the Elemental Confluence by an instability of your element; confluence-hot, confluence-cold",
    "go2 instability          to an instability of your element; --instability=<room> to use that one",
    "route2 <place>           show the way, and send nothing; on the minimap too; --brief in a line",
    "                         (a click on the minimap shows the way to a room; a click on its goal walks)",
    "route2 clear             take the way off the minimap",
    "sail <port>              make your ship ready and sail it to a port: sail kraken",
    "sail <room>              sail it to a room of the sea and drop anchor: sail 7143382",
    "sail route <port>        show the course there on the chart as you sail, and send nothing",
    "sail help                the ports, and how far each is",
    "portal                   the ways out of this room that are no compass direction; one goes at once",
    "portal <n>|<word>        take that one: portal 2, portal gate",
];

/// One thing asked of travel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// The command list, [`HELP`].
    Help,
    /// Walk there. `to <character>` is where another character running
    /// here stands.
    Go(String),
    /// Say the way there, and draw it on the minimap. Sends nothing.
    Route {
        /// Where, as [`Command::Go`] takes it.
        what: String,
        /// In a line, not the table: a click on the minimap.
        brief: bool,
    },
    /// Take the way off the minimap.
    ClearRoute,
    /// List the places the map names, town by town.
    Places,
    /// List the names the player has saved.
    List,
    /// From now on `name` means these rooms: each a number, `u<uid>`, or
    /// `current`. None given means `current`.
    Save {
        /// The name, as typed (it may hold spaces).
        name: String,
        /// The words after `=`, trimmed and lowercased; empty when none.
        rooms: Vec<String>,
        /// For every character, not just this one.
        global: bool,
    },
    /// Forget a saved name.
    Forget {
        /// The name, as typed.
        name: String,
        /// Everyone's, not this character's.
        global: bool,
    },
    /// Stop the walk under way.
    Stop,
    /// Take a way out of the room that is no compass direction: the one
    /// named by number or by a word of it, or, with none named, the only
    /// one; with several, list them.
    Portal(Option<String>),
    /// How much of the map the walker crosses yet.
    Coverage,
    /// Sail the character's ship to a port, or show the course there.
    Sail {
        /// The port, as typed; `help` for the list of them.
        port: String,
        /// Send nothing: keep the course on the chart while the player
        /// sails.
        route: bool,
    },
}

/// Whether `typed` is `word`, or a start of it of two letters or more.
fn is(typed: &str, word: &str) -> bool {
    typed.len() >= 2 && word.starts_with(typed)
}

/// The travel command `line` is, **its symbol already gone**. `None`: not
/// travel's. `Some(Err(_))`: travel's, said wrongly.
#[must_use]
pub fn parse(line: &str) -> Option<Result<Command, String>> {
    let mut words = line.split_whitespace();
    let script = words.next()?.to_lowercase();
    let rest: Vec<&str> = words.collect();
    let global = rest.contains(&"--global");
    let brief = rest.contains(&"--brief");
    let rest: Vec<&str> = rest
        .into_iter()
        .filter(|word| *word != "--global" && *word != "--brief")
        .collect();
    let said = rest.join(" ");
    let first = rest.first().map(|word| word.to_lowercase());
    if is(&script, "route2") {
        return Some(match first.as_deref() {
            Some("clear") if rest.len() == 1 => Ok(Command::ClearRoute),
            Some(_) => Ok(Command::Route { what: said, brief }),
            None => Err("route2 where? .route2 bank".to_owned()),
        });
    }
    if is(&script, "sail") {
        return Some(match first.as_deref() {
            Some("route") if rest.len() > 1 => Ok(Command::Sail {
                port: rest[1..].join(" "),
                route: true,
            }),
            Some("route") => Err("the course where? .sail route kraken".to_owned()),
            Some(_) => Ok(Command::Sail {
                port: said,
                route: false,
            }),
            None => Err("sail where? .sail kraken, or .sail help for the ports".to_owned()),
        });
    }
    if is(&script, "portal") {
        return Some(Ok(Command::Portal(
            (!said.trim().is_empty()).then(|| said.trim().to_owned()),
        )));
    }
    if !is(&script, "go2") {
        return None;
    }
    let alone = rest.len() == 1;
    Some(match first.as_deref() {
        None => Err("go2 where? .go2 bank, or .go2 targets for a list".to_owned()),
        Some("targets") if alone => Ok(Command::Places),
        Some("help") if alone => Ok(Command::Help),
        Some("list") if alone => Ok(Command::List),
        Some("stop") if alone => Ok(Command::Stop),
        Some("coverage") if alone => Ok(Command::Coverage),
        Some("save") => named(&rest[1..]).and_then(|(name, rooms)| {
            // `.go2 228` is room 228, and `u7120` a room by its number in the
            // game: a name like that could never be gone to.
            let digits = name.strip_prefix(['u', 'U']).unwrap_or(&name);
            if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                return Err(format!(
                    "{name} is a room, not a name: .go2 {name} goes there. Give it a word: \
                     .go2 save den={name}"
                ));
            }
            Ok(Command::Save {
                name,
                rooms,
                global,
            })
        }),
        Some("delete") => named(&rest[1..]).map(|(name, _)| Command::Forget { name, global }),
        Some(_) => Ok(Command::Go(said)),
    })
}

/// `den`, or `den=228,current`: the name, and the rooms if any were given.
fn named(words: &[&str]) -> Result<(String, Vec<String>), String> {
    let said = words.join(" ");
    let (name, rooms) = said.split_once('=').unwrap_or((&said, ""));
    let name = name.trim();
    if name.is_empty() {
        return Err("it needs a name: .go2 save den".to_owned());
    }
    let rooms = rooms
        .split(',')
        .map(str::trim)
        .filter(|room| !room.is_empty())
        .map(str::to_lowercase)
        .collect();
    Ok((name.to_owned(), rooms))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(line: &str) -> Command {
        parse(line).unwrap().unwrap()
    }

    fn route(what: &str, brief: bool) -> Command {
        Command::Route {
            what: what.into(),
            brief,
        }
    }

    /// `.portal` alone takes the only way or lists them; a number or word
    /// names one.
    #[test]
    fn portal_names_a_way_or_none() {
        assert_eq!(ok("portal"), Command::Portal(None));
        assert_eq!(ok("portal 2"), Command::Portal(Some("2".into())));
        assert_eq!(
            ok("portal iron gate"),
            Command::Portal(Some("iron gate".into()))
        );
    }

    #[test]
    fn sail_names_a_port_and_route_only_shows_the_course() {
        let sail = |port: &str, route: bool| Command::Sail {
            port: port.into(),
            route,
        };
        assert_eq!(ok("sail kraken"), sail("kraken", false));
        assert_eq!(ok("sa Kraken's Fall"), sail("Kraken's Fall", false));
        assert_eq!(ok("sail route kraken"), sail("kraken", true));
        assert_eq!(ok("sail route Kraken's Fall"), sail("Kraken's Fall", true));
        assert_eq!(ok("sail help"), sail("help", false));
        assert!(parse("sail").unwrap().is_err());
        assert!(parse("sail route").unwrap().is_err());
        assert_eq!(parse("s kraken"), None);
    }

    /// The minimap's click asks for the way in a line; a companion is
    /// named after `to`, and left for the binary, which knows who runs.
    #[test]
    fn brief_and_to_are_said_on() {
        assert_eq!(ok("route2 228 --brief"), route("228", true));
        assert_eq!(ok("go2 to Ashryn"), Command::Go("to Ashryn".into()));
        assert_eq!(ok("route2 to Ashryn"), route("to Ashryn", false));
    }

    #[test]
    fn what_travel_does_not_know_is_not_travels() {
        for line in [
            "hunt",
            "g bank",
            "go22 bank",
            "r bank",
            "routes bank",
            "",
            "  ",
        ] {
            assert_eq!(parse(line), None, "{line:?}");
        }
    }

    /// Any start of the word of two letters or more is the word.
    #[test]
    fn a_start_of_the_word_is_the_word() {
        for line in ["go bank", "GO2 bank", "go2 bank"] {
            assert_eq!(ok(line), Command::Go("bank".into()), "{line}");
        }
        for line in ["ro bank", "route bank", "route2 bank"] {
            assert_eq!(ok(line), route("bank", false), "{line}");
        }
    }

    #[test]
    fn a_place_is_everything_after_the_word() {
        assert_eq!(
            ok("  GO2  general store "),
            Command::Go("general store".into())
        );
        assert_eq!(ok("go2 u7120"), Command::Go("u7120".into()));
        // A place may be called what one of `.go2`'s words is, if it has more to it.
        assert_eq!(ok("go2 list of kings"), Command::Go("list of kings".into()));
    }

    #[test]
    fn go2s_own_words_are_its_own() {
        assert_eq!(ok("go2 targets"), Command::Places);
        assert_eq!(ok("go help"), Command::Help);
        assert_eq!(ok("go2 list"), Command::List);
        assert_eq!(ok("go2 stop"), Command::Stop);
        assert_eq!(ok("go2 coverage"), Command::Coverage);
        assert_eq!(ok("route2 clear"), Command::ClearRoute);
        assert_eq!(ok("route2 clear lake"), route("clear lake", false));
    }

    #[test]
    fn a_name_is_saved_for_the_character_unless_told_global() {
        let saved = |rooms: &[&str], global| Command::Save {
            name: "my den".into(),
            rooms: rooms.iter().map(|room| (*room).to_owned()).collect(),
            global,
        };
        assert_eq!(ok("go2 save my den"), saved(&[], false));
        assert_eq!(ok("go2 save my den --global"), saved(&[], true));
        assert_eq!(ok("go2 save --global my den"), saved(&[], true));
        assert_eq!(
            ok("go2 save my den=228, Current,u7120"),
            saved(&["228", "current", "u7120"], false)
        );
        assert_eq!(
            ok("go2 delete my den --global"),
            Command::Forget {
                name: "my den".into(),
                global: true
            }
        );
    }

    /// A name that is a room's number could never be gone to: refused,
    /// and how to say it instead. Deleting one stays possible.
    #[test]
    fn a_rooms_number_is_not_a_name_to_save() {
        for line in ["go2 save 228", "go2 save u7120", "go2 save 228=229"] {
            assert!(matches!(parse(line), Some(Err(_))), "{line}");
        }
        assert!(matches!(ok("go2 save den228"), Command::Save { .. }));
        assert!(matches!(ok("go2 delete 228"), Command::Forget { .. }));
    }

    #[test]
    fn a_command_said_wrongly_is_travels_to_answer() {
        for line in ["go2", "route2", "go2 save", "go2 delete --global"] {
            assert!(matches!(parse(line), Some(Err(_))), "{line}");
        }
    }
}
