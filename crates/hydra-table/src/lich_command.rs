//! `.lich`: the player's own Lich for a character, switched on and off.
//!
//! `.lich on` starts the character's Lich through the relay (`hydra_lich`)
//! and keeps it on, so it starts again whenever the character does; `.lich
//! off` stops it and keeps it off. Off until asked. Kept in the character's
//! settings file, as its command symbol is. A Lich switched on while the
//! character plays is handed a login built from what the session knows
//! (`hydra_session::lich`), so it knows who and where the character is.
//!
//! Kept on, it starts once the game has let the character in (`Ready`),
//! not before the connection: the character connects as fast as with Lich
//! off, and its window shows the game while Ruby and Lich start. It is
//! handed a login as one switched on in play is.
//!
//! `.lich view lich` or `.lich view game` chooses which text the window
//! shows while it runs (`hydra_ui::story`): what Lich shows, its squelches
//! held, or the game's own text with Lich's own lines beside it. Kept with
//! the switch.
//!
//! Lich is the player's own install: `.lich folder <folder>` says where, the
//! folder with `lich.rbw` in it, once for every character (`lich.json` in
//! Hydra's data folder). It runs on the Ruby Lich's installer put in
//! ([`hydra_lich::find_ruby`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use hydra_lich::{Launch, find_ruby, run};
use hydra_session::claimant::Claimed;
use hydra_session::lich::View;
use hydra_session::{Notice, NoticeKind, Origin, SessionHandle, settings_store};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

/// The character's settings section: whether its Lich is on.
const SECTION: &str = "lich";

/// Where Lich is, for every character, in Hydra's data folder.
const PLACE_FILE: &str = "lich.json";

/// What `.lich help` says.
const HELP: &[&str] = &[
    "lich                 whether this character's own Lich runs, and where Lich is",
    "lich on              start it, and start it whenever this character starts",
    "lich off             stop it, and leave it off",
    "lich folder <folder> where your Lich is: the folder with lich.rbw in it, for every character",
    "lich view lich       while it runs, show what Lich shows: its squelches hold, its scripts' words show",
    "lich view game       while it runs, show the game's own text, and Lich's own lines beside it",
    "With Lich on, a line you type goes to Lich, and one starting with Lich's command symbol (; \
     unless chosen) is Lich's own command; one starting with Hydra's (.) is Hydra's.",
];

/// The character's switch, and which text it shows while Lich runs, in
/// its settings file.
#[derive(Debug, Default, Deserialize, Serialize)]
struct Switch {
    #[serde(default)]
    on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    view: Option<View>,
}

/// Where Lich is, for every character.
#[derive(Debug, Default, Deserialize, Serialize)]
struct Place {
    folder: Option<PathBuf>,
}

/// Every character's Lich that runs, by roster name (`GAME:Name`).
#[derive(Clone, Default)]
pub struct Lichs(Arc<Mutex<BTreeMap<String, Running>>>);

/// One character's Lich: how to stop it, and the relay's task.
struct Running {
    stop: CancellationToken,
    task: tokio::task::JoinHandle<()>,
}

/// One character, as `.lich` acts for it.
#[derive(Clone)]
struct Seat {
    /// Its roster name, `GAME:Name`.
    character: String,
    /// The data folder.
    dir: PathBuf,
}

/// `.lich` on the command line of the character the roster calls
/// `roster_name`, its Lich among `lichs`. Only the player's own typing
/// switches it: a line Lich itself writes is not taken.
#[must_use]
pub fn family(
    handle: SessionHandle,
    roster_name: String,
    lichs: Lichs,
) -> crate::commands::Handler {
    let seat = Seat {
        character: roster_name,
        dir: crate::account::data_dir(),
    };
    Arc::new(move |line: &str, origin: Origin| {
        let mut words = line.split_whitespace();
        if !words.next()?.eq_ignore_ascii_case("lich") || origin != Origin::Player {
            return None;
        }
        let rest: Vec<&str> = words.collect();
        // The folder as typed, its spaces as they are: `words` has collapsed
        // them, and `C:\Lich  5` is not `C:\Lich 5`.
        let after_two = line
            .trim_start()
            .split_once(char::is_whitespace)
            .and_then(|(_, rest)| rest.trim_start().split_once(char::is_whitespace))
            .map_or("", |(_, rest)| rest.trim());
        lichs.answer(&handle, &seat, &rest, after_two);
        Some(Claimed::Done)
    })
}

impl Lichs {
    /// As `character` (`GAME:Name`) starts: its Lich too, if it is kept on,
    /// once the game has let it in (`Ready`). Once a session: a reconnect
    /// keeps the Lich it has.
    pub fn once_ready(&self, handle: &SessionHandle, character: &str) {
        self.once_ready_at(
            handle,
            Seat {
                character: character.to_owned(),
                dir: crate::account::data_dir(),
            },
        );
    }

    fn once_ready_at(&self, handle: &SessionHandle, seat: Seat) {
        let (lichs, handle) = (self.clone(), handle.clone());
        crate::commands::spawn(async move {
            if crate::table::until_ready(&handle).await {
                lichs.kept_on(&handle, &seat);
            }
        });
    }

    /// `seat`'s Lich started if it is kept on, and the window told which
    /// text to show while it runs.
    fn kept_on(&self, handle: &SessionHandle, seat: &Seat) {
        match switch(seat) {
            Ok(switch) => {
                handle.set_lich_view(switch.view.unwrap_or_default());
                if switch.on {
                    self.start(handle, seat, false);
                }
            }
            Err(why) => handle.say(Notice::line(
                NoticeKind::Warn,
                format!("Lich: {why} -- Lich stays off."),
            )),
        }
    }

    /// `character` left the table: its Lich stops, by the time this
    /// returns.
    pub async fn close(&self, character: &str) {
        let running = self.lock().remove(character);
        if let Some(running) = running {
            running.stop.cancel();
            let _ = running.task.await;
        }
    }

    /// Hydra is stopping: every Lich.
    pub async fn shutdown(&self) {
        let running = std::mem::take(&mut *self.lock());
        for one in running.values() {
            one.stop.cancel();
        }
        for (_, one) in running {
            let _ = one.task.await;
        }
    }

    /// Answer `.lich` with `words` after it.
    fn answer(&self, handle: &SessionHandle, seat: &Seat, words: &[&str], after_two: &str) {
        let lower: Vec<String> = words.iter().map(|w| w.to_ascii_lowercase()).collect();
        let said = match lower.first().map(String::as_str) {
            None => Ok(status(handle, seat)),
            Some("help") => {
                let lines = HELP.iter().map(|&line| line.to_owned()).collect();
                handle.say(Notice::table(NoticeKind::Info, lines).answering());
                return;
            }
            Some("on") => keep_switch(seat, |switch| switch.on = true).map(|()| {
                self.start(handle, seat, true);
                String::new()
            }),
            Some("off") => keep_switch(seat, |switch| switch.on = false).map(|()| {
                if self.stop(&seat.character) {
                    "Lich is stopping, and stays off for this character.".to_owned()
                } else {
                    "Lich stays off for this character.".to_owned()
                }
            }),
            Some("folder") if words.len() > 1 => keep_folder(&seat.dir, after_two),
            Some("view") => match lower.get(1).map(String::as_str) {
                Some("lich") => keep_view(handle, seat, View::Lich),
                Some("game") => keep_view(handle, seat, View::Game),
                _ => Err("say lich view lich, or lich view game".to_owned()),
            },
            Some(_) => Err(
                "say lich on, lich off, lich folder <folder>, lich view lich|game, or lich help"
                    .to_owned(),
            ),
        };
        match said {
            Ok(said) if said.is_empty() => {}
            Ok(said) => handle.say(Notice::line(NoticeKind::Info, said).answering()),
            Err(why) => {
                handle.say(Notice::line(NoticeKind::Warn, format!("Lich: {why}")).answering());
            }
        }
    }

    /// Start the character's Lich, unless it runs; say why not when it
    /// cannot, `answering` the player's `.lich on` or on Hydra's own as the
    /// character starts. The relay says how it ends.
    fn start(&self, handle: &SessionHandle, seat: &Seat, answering: bool) {
        let say = |notice: Notice| {
            handle.say(if answering {
                notice.answering()
            } else {
                notice
            });
        };
        let mut running = self.lock();
        // One still stopping, from a `.lich off` just before: the new one
        // starts once it has ended, not beside it, and not never.
        let stopping = running
            .get(&seat.character)
            .is_some_and(|one| one.stop.is_cancelled() && !one.task.is_finished());
        if !stopping
            && running
                .get(&seat.character)
                .is_some_and(|one| !one.task.is_finished())
        {
            // Started by the player's `.lich on` before the game let the
            // character in, it runs as Hydra would have started it.
            if answering {
                say(Notice::line(
                    NoticeKind::Info,
                    "Lich already runs for this character.",
                ));
            }
            return;
        }
        let launch = match launch(&seat.dir) {
            Ok(launch) => launch,
            Err(why) => {
                say(Notice::line(
                    NoticeKind::Warn,
                    format!("Lich: {why} -- Lich was not started."),
                ));
                return;
            }
        };
        say(Notice::line(
            NoticeKind::Info,
            format!("Lich is starting, from {}.", launch.lich.display()),
        ));
        let stop = CancellationToken::new();
        let before = running
            .remove(&seat.character)
            .filter(|_| stopping)
            .map(|one| one.task);
        let (door, stopped) = (handle.lich_door(), stop.clone());
        let task = tokio::spawn(hydra_mem::task(hydra_mem::Part::Lich, async move {
            if let Some(before) = before {
                let _ = before.await;
            }
            // Made only now: the relay takes Lich's door as it is made, which
            // the one stopping held until it ended.
            if !stopped.is_cancelled() {
                let _ = run(door, launch, stopped).await;
            }
        }));
        running.insert(seat.character.clone(), Running { stop, task });
    }

    /// Stop the character's Lich: whether one ran. Its entry stays until its
    /// relay has ended, so a `.lich on` meanwhile finds it still running
    /// rather than starting a second beside it, and `close` and `shutdown`
    /// still wait for it.
    fn stop(&self, character: &str) -> bool {
        self.lock().get(character).is_some_and(|one| {
            one.stop.cancel();
            !one.task.is_finished()
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether Lich runs, is kept on, and where it is.
fn status(handle: &SessionHandle, seat: &Seat) -> String {
    let runs = if handle.lich_running() {
        "Lich runs for this character"
    } else {
        "Lich is not running for this character"
    };
    let kept = match switch(seat) {
        Ok(switch) if switch.on => ", and starts with it",
        Ok(_) => ", and is off",
        Err(_) => "",
    };
    let place = match folder(&seat.dir) {
        Ok(Some(folder)) => format!("Lich is at {}.", folder.display()),
        Ok(None) => "Where Lich is has not been said: lich folder <folder>.".to_owned(),
        Err(why) => why,
    };
    format!("{runs}{kept}. {place}")
}

/// Whether the character's Lich is kept on, and which text it shows.
fn switch(seat: &Seat) -> Result<Switch, String> {
    let (instance, name) = crate::pages::who(&seat.character)?;
    settings_store::load(&seat.dir, instance, name)
        .map_err(|e| e.to_string())?
        .section::<Switch>(SECTION)
        .map_err(|e| format!("the {SECTION} section is malformed: {e}"))
}

/// Show `view` while the character's Lich runs, now and from now on.
fn keep_view(handle: &SessionHandle, seat: &Seat, view: View) -> Result<String, String> {
    keep_switch(seat, |switch| switch.view = Some(view))?;
    handle.set_lich_view(view);
    Ok(match view {
        View::Lich => "While Lich runs, this window shows what Lich shows.".to_owned(),
        View::Game => {
            "While Lich runs, this window shows the game's own text, and Lich's own lines \
             beside it."
                .to_owned()
        }
    })
}

/// Change the character's switch as `change` says. A settings file that
/// cannot be read is never overwritten (`settings_store`). Under the file's
/// lock, as every writer of it is (`store::changing`).
fn keep_switch(seat: &Seat, change: impl FnOnce(&mut Switch)) -> Result<(), String> {
    let (instance, name) = crate::pages::who(&seat.character)?;
    let path = settings_store::settings_path(&seat.dir, instance, name)
        .ok_or_else(|| format!("{name} is not a name a file can have."))?;
    hydra_session::store::changing(&path, || {
        let mut file =
            settings_store::load(&seat.dir, instance, name).map_err(|e| e.to_string())?;
        let mut switch: Switch = file
            .section(SECTION)
            .map_err(|e| format!("the {SECTION} section is malformed: {e}"))?;
        change(&mut switch);
        file.set_section(SECTION, &switch)
            .map_err(|e| e.to_string())?;
        settings_store::save(&seat.dir, &file)
            .map(drop)
            .map_err(|e| e.to_string())
    })
}

/// Where Lich is, if that has been said.
fn folder(dir: &Path) -> Result<Option<PathBuf>, String> {
    match std::fs::read_to_string(dir.join(PLACE_FILE)) {
        Ok(text) => serde_json::from_str::<Place>(&text)
            .map(|place| place.folder)
            .map_err(|e| format!("{PLACE_FILE} is malformed: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{PLACE_FILE} could not be read: {e}")),
    }
}

/// Keep `folder` as where Lich is, for every character, once it holds
/// `lich.rbw`.
fn keep_folder(dir: &Path, folder: &str) -> Result<String, String> {
    let folder = PathBuf::from(folder.trim().trim_matches('"'));
    // Kept whole, so it means the same wherever Hydra is started from.
    let folder = std::path::absolute(&folder).unwrap_or(folder);
    if !folder.join("lich.rbw").is_file() {
        return Err(format!("{} has no lich.rbw in it", folder.display()));
    }
    let place = Place {
        folder: Some(folder.clone()),
    };
    let path = dir.join(PLACE_FILE);
    hydra_session::store::save_json(dir, &path, &place).map_err(|e| e.to_string())?;
    Ok(format!(
        "Lich is at {}, for every character.",
        folder.display()
    ))
}

/// How to start the player's Lich: its folder, and Lich's Ruby.
fn launch(dir: &Path) -> Result<Launch, String> {
    let folder = folder(dir)?.ok_or("where Lich is has not been said: lich folder <folder>")?;
    let lich = folder.join("lich.rbw");
    if !lich.is_file() {
        return Err(format!("{} has no lich.rbw in it", folder.display()));
    }
    let ruby = find_ruby().ok_or(
        "Lich needs Ruby, which Lich's installer puts in C:\\Ruby4Lich5; none was found there \
         or on the PATH",
    )?;
    Ok(Launch {
        ruby,
        lich,
        args: Vec::new(),
        env: Vec::new(),
        stop_within: hydra_lich::STOP_DEADLINE,
    })
}

#[cfg(test)]
mod tests;
