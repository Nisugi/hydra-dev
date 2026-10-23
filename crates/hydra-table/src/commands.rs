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
//! (`travel_command`), `quick`, `timer`, `inventory`, `bestiary`, `exp`, `rewards`, `cstats`, and `stop`.

use std::sync::Arc;

use hydra_session::claimant::{Claimed, Desk, Runner};
use hydra_session::{Notice, NoticeKind, Origin, SessionHandle};

/// Whether the room survey is offered: `.survey`, in a build with the
/// `survey` feature. Its code is built either way.
pub const SURVEY: bool = cfg!(feature = "survey");

/// `.help`'s lines as this build offers them: [`HELP`]'s, the survey's only
/// where it is offered.
pub fn help_lines() -> impl Iterator<Item = &'static str> {
    HELP.iter()
        .copied()
        .filter(|line| SURVEY || !line.starts_with("survey "))
}

/// What `.help` says: a line for each family, its word first. A table: the
/// words make one column and what they do another, so it is said in fixed
/// width, as every list of Hydra's with columns is.
pub const HELP: &[&str] = &[
    "Hydra's commands start with . and none of them reaches the game.",
    "help                   this list; ? too",
    "version                which Hydra this is: its version and the commit it was built from; ver too",
    "history help           read back what you saw: history tail, history last 15m, history search <text>",
    "theme help             this window's theme and accent, and importing Wrayth's colours",
    "trigger help           triggers: importing Wrayth's or Vellum's highlights, listing and switching them; highlight too",
    "to <name> <line>       send a line on another character, as if typed there (its Lich sees it too)",
    "all <line>             on every character; all -A,B <line> on all but A and B; all +A,B <line> on A and B",
    "targetid [on|off]      a short tag after each creature's name in the room, to tell them apart",
    "sorter [on|off]        container looks shown by item type; sorter width=<n> for columns, width=nil for a list; sorter long|short for names",
    "alias help             aliases: alias add <trigger> = <target> (--global for everyone's), alias remove, alias list",
    "ec help                typed spells cast: ec on, then 901 or 901 kobold; aliases, verbs, stances and hiding per spell; ecaster too",
    "doll face <deg>        turn this window's doll; doll import <folder>, a folder of doll pictures into Hydra's",
    "keys import <file>     Wrayth's macros or Vellum's keybinds into this character's keys; keys import global <file>, into everyone's; a .vellum-fe folder, every character's",
    "controller [global]    the Controller settings page, this character's or everyone's; controller reload reads its files again",
    "lich help              your own Lich for this character: lich on, lich off, lich folder <folder>, lich view",
    "go2 help               travel: route2 <place> shows the way; go2 targets, go2 save <name>, go2 coverage",
    "portal [<n>|<word>]    a way out that is no compass direction: alone, the only one, or a list; a number or word takes one",
    "quick <page>           the quick bar shows that page: the game's main, combat or information, a script's bar, or your own",
    "hotbar <bar> <button>  press a hotbar's button by its id or nickname, as a click would",
    "hotbars [reload]       Settings at this character's hotbars; reload reads the hotbars files again",
    "savelayout <name>      this window's whole layout, every window sized and placed as it is, saved for any character",
    "loadlayout [<name>]    a layout so saved becomes this window's; alone, lists the layouts saved",
    "macro help             your macros: macro <name> runs one; macro lists them; macro show, macro alias <name> <word>",
    "note help              your notes: note, note <name>, note write <name> <text>, note add, note clip <name>, note forget, note find <word>; n too",
    "timer help             countdowns of your own: timer <name> 90, 5m or 1m30s; timer <name> off; timer lists them",
    "every <time> <line>    a line sent at once and again every <time>, as if typed; every off stops it",
    "inventory help         the whole inventory for the Inventory panel, and an item's detail; inv too",
    "bestiary help          the creature codex: bestiary <name>, here, level <n>, area, family, undead, search",
    "cstats help            combat recorded as hunts: cstats, cstats <id>, sessions, all, abilities, attacks, creatures, creature, attack, flare, def, hp, aim, accuracy, ttk, compare, barkskin, intercepts; Menu > Reports shows them in a window",
    "sync help              the reports that teach the character's facts, sent again: sync, sync <group>, sync reset",
    "exp help               experience tracked: exp session, today, hour, daily, last, instant, timing, level, favor, resource, report <from> <to>",
    "rewards help           the daily login reward: rewards, rewards all",
    "survey help            the room survey: survey start, resume, status, stop",
    "map [<room>|<creature>] the Map Explorer: any area, a room found, where everyone stands; a creature's grounds tinted",
    "stop                   stop everything on this character: its Lich's scripts, commands waiting to be sent, a walk, a survey, an every",
];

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
) {
    let roster_name = format!("{}:{}", login.game_code, login.character);
    let (symbol, lich) = crate::pages::symbols(&crate::account::data_dir(), &roster_name);
    let mut families: Vec<Handler> = vec![
        help(handle.clone()),
        version(handle.clone()),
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
        crate::sync::family(handle.clone(), crate::account::data_dir()),
        crate::cstats_command::family(handle.clone(), roster_name.clone()),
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
    let mut words: Vec<String> = help_lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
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
        let lines = help_lines().map(str::to_owned).collect();
        handle.say(Notice::table(NoticeKind::Info, lines).answering());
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
        let surveying = crate::survey_command::stop_survey(&roster_name);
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
                " The line sent again and again is stopped."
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
                HELP[0],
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
