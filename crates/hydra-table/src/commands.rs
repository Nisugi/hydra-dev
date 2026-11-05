//! Hydra's own command line: every line that starts with the command symbol,
//! `.` (`hydra_session::claimant`).
//!
//! **Installed when the session is built, before it connects**: the command
//! line is there from the start, not something the player turns on.
//!
//! The symbol decides and the word routes: a line marked as Hydra's goes to
//! the first family that knows its word, and a word nobody knows is answered
//! "I do not know" by the session. It never reaches the game either way.
//!
//! The families so far: `help`, `version`, `history`, `theme`, `targetid`,
//! `sorter`, `alias`, `highlight`, `to` and `all` (`relay`), `lich`, `go2` and `route2`
//! (`travel_command`), `quick`, `timer`, `inventory`, `bestiary`, `exp`, `rewards`, `silver`,
//! `loot`, `enhancives`, `cstats`, `lookout`, `windows`, and `stop`.

use std::sync::Arc;

use hydra_session::claimant::{Claimed, Desk, Runner};
use hydra_session::{Notice, NoticeKind, Origin, SessionHandle};

/// Whether the room survey is offered: `.survey`, in a build with the
/// `survey` feature. Its code is built either way.
pub const SURVEY: bool = cfg!(feature = "survey");

/// The line over `.help`'s groups.
pub const HELP_FIRST: &str = "Hydra's commands start with . and none of them reaches the game. \
                              Click one to see its own help.";

/// `lines`, a family's answer, as a table; in help's two columns when they
/// are its `help`, which they begin with.
#[must_use]
pub(crate) fn table_or_help(lines: Vec<String>, help: &[&str]) -> Notice {
    let is_help = help
        .first()
        .is_some_and(|first| lines.first().map(String::as_str) == Some(*first));
    if is_help {
        Notice::help_table(NoticeKind::Info, &lines)
    } else {
        Notice::table(NoticeKind::Info, lines)
    }
}

/// One command `.help` lists: as typed, what a click runs when a click
/// only shows something, and what it does in a few words. Its family's own
/// help says the rest.
type Entry = (&'static str, Option<&'static str>, &'static str);

/// `.help`'s groups: a heading, and its commands.
pub const HELP: &[(&str, &[Entry])] = &[
    (
        "Hydra",
        &[
            ("help", None, "this list; ? too"),
            ("version", Some("version"), "which Hydra this is; ver too"),
            ("savelogs", None, "its recording and player log on disk now"),
            ("stop", None, "stop everything on this character"),
        ],
    ),
    (
        "Other characters",
        &[
            ("to <name> <line>", None, "send a line on another character"),
            (
                "all <line>",
                None,
                "send a line on every character, or some",
            ),
            (
                "lich help",
                Some("lich help"),
                "your own Lich for this character",
            ),
        ],
    ),
    (
        "Travel",
        &[
            (
                "go2 help",
                Some("go2 help"),
                "walk anywhere; route2 shows the way",
            ),
            ("portal", None, "the ways out that are no direction"),
            ("map", Some("map"), "the Map Explorer"),
        ],
    ),
    (
        "Doing things for you",
        &[
            ("macro help", Some("macro help"), "your macros"),
            (
                "alias help",
                Some("alias help"),
                "words that stand for longer lines",
            ),
            ("ec help", Some("ec help"), "cast a spell by its number"),
            ("timer help", Some("timer help"), "countdowns of your own"),
            ("every <time> <line>", None, "send a line again and again"),
            ("hotbar <bar> <button>", None, "press a hotbar's button"),
        ],
    ),
    (
        "What you saw and did",
        &[
            (
                "history help",
                Some("history help"),
                "read back what you saw",
            ),
            ("note help", Some("note help"), "your notes"),
            (
                "inventory help",
                Some("inventory help"),
                "everything you carry",
            ),
            ("bestiary help", Some("bestiary help"), "the creature codex"),
            (
                "cstats help",
                Some("cstats help"),
                "combat stats from your hunts",
            ),
            ("exp help", Some("exp help"), "experience tracked"),
            (
                "rewards help",
                Some("rewards help"),
                "the daily login reward",
            ),
            (
                "silver help",
                Some("silver help"),
                "silver banked and bounty points earned",
            ),
            (
                "loot help",
                Some("loot help"),
                "what was found and what it came to",
            ),
            (
                "enhancives help",
                Some("enhancives help"),
                "enhancive charges, their rate and run-out day",
            ),
            (
                "windows here",
                Some("windows help"),
                "every window back on the screen",
            ),
            (
                "lookout help",
                Some("lookout help"),
                "lines never seen before: a script check",
            ),
            (
                "push help",
                Some("push help"),
                "triggers as banners on your phone",
            ),
            (
                "sync help",
                Some("sync help"),
                "teach Hydra your character again",
            ),
            ("survey help", Some("survey help"), "the room survey"),
        ],
    ),
    (
        "This window",
        &[
            ("theme help", Some("theme help"), "colours and accent"),
            (
                "trigger help",
                Some("trigger help"),
                "triggers, and importing them",
            ),
            ("targetid on|off", None, "tell creatures of one name apart"),
            ("sorter on|off", None, "container looks sorted by type"),
            (
                "doll face <deg>",
                None,
                "turn the doll; doll import <folder>",
            ),
            (
                "keys import <file>",
                None,
                "bring in Wrayth's or Vellum's keys",
            ),
            (
                "controller",
                Some("controller"),
                "the controller's settings",
            ),
            ("quick <page>", None, "which page the quick bar shows"),
            ("hotbars", Some("hotbars"), "this character's hotbars"),
            ("savelayout <name>", None, "save this window's layout"),
            (
                "loadlayout",
                Some("loadlayout"),
                "the layouts saved; with a name, load one",
            ),
        ],
    ),
];

/// `.help`'s commands as this build offers them: the survey's only where it
/// is offered.
fn help_entries() -> impl Iterator<Item = (&'static str, &'static Entry)> {
    HELP.iter()
        .flat_map(|(heading, entries)| entries.iter().map(move |entry| (*heading, entry)))
        .filter(|(_, (command, ..))| SURVEY || !command.starts_with("survey "))
}

/// `.help` as it is said: the line over it, then each group under its
/// heading.
#[must_use]
pub fn help_notice() -> Notice {
    use hydra_session::notice::HelpPart;
    let mut parts = vec![HelpPart::Note(HELP_FIRST.to_owned())];
    let mut heading = "";
    for (group, (command, runs, says)) in help_entries() {
        if group != heading {
            heading = group;
            parts.push(HelpPart::Heading(group.to_owned()));
        }
        parts.push(HelpPart::Entry {
            command: (*command).to_owned(),
            runs: runs.map(str::to_owned),
            says: (*says).to_owned(),
        });
    }
    Notice::help(NoticeKind::Info, parts)
}

/// A family of commands: `Some` when the line was its own, `None` when the
/// word is not one it knows.
pub type Handler = Arc<dyn Fn(&str, Origin) -> Option<Claimed> + Send + Sync>;

/// Run a command's work as a task of its own, what it holds counted as the
/// commands' in a build that measures (`hydra_mem`).
pub fn spawn<F>(work: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::spawn(hydra_mem::task(hydra_mem::Part::Commands, work))
}

/// Install the command line on `handle`, for `login`'s character, with the
/// symbol its settings choose; `.to` and `.all` reach the characters
/// `characters` lists, and `.lich` runs its Lich among `lichs`.
pub fn install(
    handle: &SessionHandle,
    login: &crate::account::Login,
    characters: crate::relay::Characters,
    lichs: &crate::lich_command::Lichs,
    rules: hydra_session::stream_rules::StreamRules,
    wake: hydra_board::Wake,
) {
    let roster_name = format!("{}:{}", login.game_code, login.character);
    let (symbol, lich) = crate::pages::symbols(&crate::account::data_dir(), &roster_name);
    let mut families: Vec<Handler> = vec![
        help(handle.clone()),
        version(handle.clone()),
        savelogs(handle.clone(), roster_name.clone()),
        crate::history::family(handle.clone(), roster_name.clone(), rules),
        crate::theme_command::family(handle.clone(), roster_name.clone()),
        crate::targetid_command::family(handle.clone(), roster_name.clone()),
        crate::sorter_command::family(handle.clone(), roster_name.clone()),
        crate::alias_command::family(handle.clone(), roster_name.clone()),
        crate::caster_command::family(handle.clone(), roster_name.clone()),
        crate::highlight_command::family(handle.clone()),
        crate::relay::family(handle.clone(), Arc::clone(&characters)),
        crate::lich_command::family(handle.clone(), roster_name.clone(), lichs.clone()),
        crate::travel_command::family(handle.clone(), roster_name.clone(), characters),
        crate::quick_command::family(handle.clone()),
        crate::hotbar_command::family(),
        crate::note_command::family(handle.clone(), roster_name.clone()),
        crate::macro_command::family(handle.clone(), roster_name.clone()),
        crate::timer_command::family(handle.clone(), roster_name.clone()),
        crate::every_command::family(handle.clone(), roster_name.clone()),
        crate::inventory_command::family(handle.clone()),
        crate::bestiary_command::family(handle.clone()),
        crate::exp_command::family(handle.clone(), roster_name.clone()),
        crate::rewards_command::family(handle.clone(), roster_name.clone()),
        crate::silver_command::family(handle.clone(), roster_name.clone()),
        crate::enhancives_command::family(handle.clone(), roster_name.clone()),
        crate::loot_command::family(handle.clone(), roster_name.clone()),
        crate::sync::family(handle.clone(), crate::account::data_dir()),
        crate::cstats_command::family(handle.clone(), roster_name.clone()),
        crate::lookout_command::family(handle.clone(), roster_name.clone()),
        crate::push_command::family(handle.clone(), roster_name.clone()),
        crate::rtprobe_command::family(handle.clone(), roster_name.clone()),
        crate::windows_command::family(handle.clone(), wake),
        stop(handle.clone(), roster_name.clone()),
    ];
    if SURVEY {
        families.push(crate::survey_command::family(handle.clone(), roster_name));
    }
    let runner: Runner = Arc::new(move |line: &str, origin: Origin| {
        families
            .iter()
            .find_map(|family| family(line, origin))
            .unwrap_or(Claimed::Unknown)
    });
    let desk = Desk::new(Some(symbol), runner).with_words(words());
    desk.set_lich_symbol(lich);
    // Once, as the session is built: nothing else installs one.
    let _ = handle.set_desk(desk);
}

/// Every command's first word, as `.help` lists them, with the words that
/// stand in for one: what the window completes after the symbol.
pub fn words() -> Vec<String> {
    let mut words: Vec<String> = help_entries()
        .filter_map(|(_, (command, ..))| command.split_whitespace().next())
        .map(str::to_owned)
        .collect();
    words.extend(
        ["route2", "sail", "highlight", "ver", "inv", "ecaster"]
            .iter()
            .map(|&word| word.to_owned()),
    );
    words.sort();
    words.dedup();
    words
}

/// `.help` and `.?`: the families, a line each.
fn help(handle: SessionHandle) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        if !(line.eq_ignore_ascii_case("help") || line == "?") {
            return None;
        }
        handle.say(help_notice().answering());
        Some(Claimed::Done)
    })
}

/// Which Hydra this is: its version, and the commit it was built from when
/// git could say, `+` after it when the build had changes not committed.
#[must_use]
pub fn version_said() -> String {
    let version = crate::VERSION;
    match env!("HYDRA_COMMIT") {
        "" => format!("Hydra {version}"),
        commit => format!("Hydra {version} ({commit})"),
    }
}

/// `.version` and `.ver`: which Hydra this is.
fn version(handle: SessionHandle) -> Handler {
    Arc::new(move |line: &str, _| {
        let line = line.trim();
        if !(line.eq_ignore_ascii_case("version") || line.eq_ignore_ascii_case("ver")) {
            return None;
        }
        handle.say(Notice::line(NoticeKind::Info, version_said()).answering());
        Some(Claimed::Done)
    })
}

/// `.savelogs`: this character's recording and player log are put on disk
/// as of now, rather than at the next five-minute save or the session's end.
/// `.all .savelogs` does every character's.
fn savelogs(handle: SessionHandle, character: String) -> Handler {
    Arc::new(move |line: &str, _| {
        if !line.trim().eq_ignore_ascii_case("savelogs") {
            return None;
        }
        let handle = handle.clone();
        let character = character.clone();
        crate::commands::spawn(async move {
            let recording = handle.save_recording().await;
            let log_flushed = handle.flush_player_log().await;
            let mut lines = Vec::new();
            match recording {
                Some(path) => lines.push(format!("Recording saved: {}", path.display())),
                None => lines.push("Nothing is being recorded".to_owned()),
            }
            let log_dir = hydra_session::player_log::writer::dir(&hydra_net::log_dir(), &character);
            if log_flushed {
                lines.push(format!("Player log saved: {}", log_dir.display()));
            } else {
                lines.push("No player log is kept, or it did not answer in time".to_owned());
            }
            handle.say_unlogged(Notice::table(NoticeKind::Info, lines).answering());
        });
        Some(Claimed::Done)
    })
}

/// `.stop`: everything on this character stops: its scripts are killed and
/// its queue cleared. Its Lich is handed its own kill-all,
/// `ka`, which spares the scripts Lich protects; the commands still waiting
/// to be sent are dropped, and a walk under way stops. The one already
/// written waits for its answer.
fn stop(handle: SessionHandle, roster_name: String) -> Handler {
    Arc::new(move |line: &str, _| {
        if !line.trim().eq_ignore_ascii_case("stop") {
            return None;
        }
        let walking = crate::travel_command::stop_walk(&roster_name);
        let surveying = crate::survey_command::stop_survey(&roster_name)
            | crate::rtprobe_command::stop_probe(&roster_name);
        let repeating = crate::every_command::stop_every(&roster_name);
        let kill = format!("{}ka", handle.lich_symbol());
        let killed = handle.to_lich(&kill);
        let handle = handle.clone();
        crate::commands::spawn(async move {
            let dropped = handle.clear_queue().await;
            let lich = if killed {
                format!("Lich's scripts are stopped ({kill})")
            } else if handle.lich_running() {
                // It runs, and has not read what was typed for it: the
                // kill-all could not be handed, and its scripts run on.
                format!(
                    "Lich is not reading what is typed for it, so its scripts could not be \
                     stopped ({kill} not handed; .lich off stops Lich itself)"
                )
            } else {
                "No Lich runs".to_owned()
            };
            let waiting = match dropped {
                0 => "nothing was waiting to be sent".to_owned(),
                1 => "1 command waiting to be sent is dropped".to_owned(),
                n => format!("{n} commands waiting to be sent are dropped"),
            };
            let walk = if walking {
                " The walk under way is stopped."
            } else {
                ""
            };
            let survey = if surveying {
                " The survey is stopped."
            } else {
                ""
            };
            let every = if repeating {
                " The lines sent again and again (every) are stopped."
            } else {
                ""
            };
            handle.say(
                Notice::line(
                    NoticeKind::Info,
                    format!("Stopped. {lich}; {waiting}.{walk}{survey}{every}"),
                )
                .answering(),
            );
        });
        Some(Claimed::Done)
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hydra_net::ReplaySource;
    use hydra_session::{Event, Outcome, Session};

    use super::*;

    /// `.help` stays short: each command in a few words, its family's own
    /// help saying the rest; a click runs only a help or something that
    /// only shows.
    #[test]
    fn help_is_short_and_its_links_only_show() {
        const SHOWS: &[&str] = &["version", "map", "controller", "hotbars", "loadlayout"];
        for (_, (command, runs, says)) in help_entries() {
            assert!(says.chars().count() <= 48, "{command}: {says}");
            if let Some(runs) = runs {
                assert!(
                    runs.ends_with(" help") || SHOWS.contains(runs),
                    "{command} runs {runs}, which may act"
                );
            }
        }
        let lines = help_notice().lines().to_vec();
        println!("{}", lines.join("\n"));
        assert_eq!(lines[0], HELP_FIRST);
    }

    /// A command typed is echoed and answered, and never written to the
    /// game; a word nobody knows is answered too; a line without the symbol
    /// is the game's.
    #[tokio::test(start_paused = true)]
    async fn the_symbol_keeps_a_line_from_the_game() {
        let session = Session::new(ReplaySource::from_bytes(b""));
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Ashryn".to_owned(),
            account: "a".to_owned(),
            game_code: "GSX".to_owned(),
        };
        let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
        install(
            &handle,
            &login,
            alone,
            &crate::lich_command::Lichs::default(),
            hydra_session::stream_rules::StreamRules::default(),
            hydra_board::Wake::default(),
        );
        let mut events = handle.subscribe();
        let deadline = Duration::from_secs(1);
        assert_eq!(
            handle.send(".help", Origin::Player, deadline).await,
            Outcome::Claimed
        );
        assert_eq!(
            handle.send(".hepl", Origin::Player, deadline).await,
            Outcome::Claimed
        );
        assert_eq!(
            handle.send(".ver", Origin::Player, deadline).await,
            Outcome::Claimed
        );
        let heard: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
            .map(|event| match event {
                Event::Claimed(line) => format!("typed {line}"),
                Event::Notice(notice) => notice.lines()[0].clone(),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            heard,
            [
                "typed .help",
                HELP_FIRST,
                "typed .hepl",
                "I do not know .hepl. .help lists Hydra's commands.",
                "typed .ver",
                &version_said(),
            ]
        );
        drop(session);
        assert_eq!(
            handle.send("look", Origin::Player, deadline).await,
            Outcome::Dead,
            "a line without the symbol goes to the session as ever"
        );
    }
}

#[cfg(test)]
mod stop_tests {
    use std::time::Duration;

    use hydra_net::AnsweringSource;
    use hydra_session::{Event, Outcome, Session};

    use super::*;

    /// `.stop` hands the character's Lich its kill-all and drops what waits
    /// to be sent; the command already written still has its answer.
    #[tokio::test(start_paused = true)]
    async fn stop_kills_lichs_scripts_and_drops_what_waits() {
        let (source, game) = AnsweringSource::new(b"<prompt time=\"1\">&gt;</prompt>\n");
        game.hold_replies();
        let session = Session::new(source);
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Ashryn".to_owned(),
            account: "a".to_owned(),
            game_code: "GSX".to_owned(),
        };
        let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
        install(
            &handle,
            &login,
            alone,
            &crate::lich_command::Lichs::default(),
            hydra_session::stream_rules::StreamRules::default(),
            hydra_board::Wake::default(),
        );
        let mut lich = handle.lich_door().attach().expect("a Lich");
        let mut events = handle.subscribe();
        tokio::spawn(session.run());

        let wait = Duration::from_secs(30);
        let sent: Vec<_> = ["look", "north", "south"]
            .into_iter()
            .map(|line| {
                let handle = handle.clone();
                tokio::spawn(async move { handle.send(line, Origin::Player, wait).await })
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(game.lines(), ["look"], "one at a time");

        handle.send(".stop", Origin::Player, wait).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(lich.typing.next().await.as_deref(), Some(";ka"));
        let mut outcomes = Vec::new();
        game.release_replies();
        for one in sent {
            outcomes.push(one.await.unwrap());
        }
        assert!(
            matches!(outcomes[0], Outcome::Confirmed(_) | Outcome::Timeout),
            "{outcomes:?}"
        );
        assert_eq!(outcomes[1..], [Outcome::Stopped, Outcome::Stopped]);
        assert_eq!(game.lines(), ["look"], "never sent");
        let said: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match event {
                Event::Notice(notice) => Some(notice.lines().join(" ")),
                _ => None,
            })
            .collect();
        assert!(
            said.iter().any(|said| said
                == "Stopped. Lich's scripts are stopped (;ka); 2 commands waiting to be sent are dropped."),
            "{said:?}"
        );
    }

    /// A Lich that reads nothing typed for it cannot be handed its
    /// kill-all: `.stop` says so, not that no Lich runs.
    #[tokio::test(start_paused = true)]
    async fn stop_says_when_lich_will_not_take_its_kill_all() {
        let (source, _game) = AnsweringSource::new(b"<prompt time=\"1\">&gt;</prompt>\n");
        let session = Session::new(source);
        let handle = session.handle();
        let login = crate::account::Login {
            character: "Ashryn".to_owned(),
            account: "a".to_owned(),
            game_code: "GSX".to_owned(),
        };
        let alone = crate::relay::alone(&handle, &login.game_code, &login.character);
        install(
            &handle,
            &login,
            alone,
            &crate::lich_command::Lichs::default(),
            hydra_session::stream_rules::StreamRules::default(),
            hydra_board::Wake::default(),
        );
        let _lich = handle.lich_door().attach().expect("a Lich");
        // Typed for it until it holds no more, none of it read.
        while handle.to_lich("look") {}
        let mut events = handle.subscribe();
        tokio::spawn(session.run());

        handle
            .send(".stop", Origin::Player, Duration::from_secs(30))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        let said: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match event {
                Event::Notice(notice) => Some(notice.lines().join(" ")),
                _ => None,
            })
            .collect();
        assert!(
            said.iter()
                .any(|said| said.contains("Lich is not reading what is typed for it")),
            "{said:?}"
        );
        assert!(
            !said.iter().any(|said| said.contains("No Lich runs")),
            "{said:?}"
        );
    }
}

#[cfg(test)]
mod version_tests {
    /// `.version` names the version, and the commit built from: a short
    /// hash, `+` after it for changes not committed.
    #[test]
    fn the_version_names_the_build() {
        let said = super::version_said();
        let rest = said
            .strip_prefix(&format!("Hydra {}", crate::VERSION))
            .expect("the version first");
        if let Some(commit) = rest.strip_prefix(" (").and_then(|r| r.strip_suffix(')')) {
            let hash = commit.strip_suffix('+').unwrap_or(commit);
            assert!(hash.len() >= 7, "{said}");
            assert!(hash.chars().all(|c| c.is_ascii_hexdigit()), "{said}");
        } else {
            assert_eq!(rest, "", "{said}");
        }
    }
}
