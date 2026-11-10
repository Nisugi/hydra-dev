//! The login reward claimed for the characters that have not had it: a
//! login made for the reward alone, at the time the player set.
//!
//! The rules are `hydra_rewards::schedule`'s: no set time, no claim; the set
//! time passed; Hydra up when it came, or quiet five minutes since, no one
//! connecting or disconnecting; an account with a character connected
//! through Hydra left alone; a day's reward claimed once. This task looks every half minute, and logs in for one
//! character at a time with a pause between, never two at once on an
//! account. The login is the lightest there is: eAccess, the game's socket,
//! read until the reward is told, closed. It is recorded in the ledger as a
//! reward heard in play is.
//!
//! A day found already given is noted in the ledger too, so a restart does not
//! log that character in again; the real reward replaces the note if it is
//! ever read (an import). The map of settled characters kept here only guards
//! against a ledger that cannot be written.
//!
//! A refused login (a wrong password) is not tried again for hours, since
//! trying again could lock the account; any other failure, in minutes, and
//! a character the game hangs up on before it says is tried `CLOSED_MOST`
//! times a day at most. Each login ends with `quit`, as a player leaves.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hydra_board::Sessions;
use hydra_ledger::{Row, Stamp, Who, Writer};
use hydra_net::{ByteSource, Credentials, PIN_FILENAME, Prefer, eastern};
use hydra_rewards::claim::{self, Outcome};
use hydra_rewards::schedule::{self, Character, Settings};
use hydra_session::State;

use crate::roster;

/// How often the board is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(30);

/// The pause between one character's login and the next.
const GAP: Duration = Duration::from_secs(8);

/// How long before a failed character is tried again.
const RETRY_AFTER: Duration = Duration::from_mins(5);

/// How long before a refused login is tried again.
const REFUSED_FOR: Duration = Duration::from_hours(6);

/// How many times a day a character the game hangs up on is tried.
const CLOSED_MOST: u32 = 3;

/// A character the game hung up on, by its key: the day (Eastern), and how
/// many times that day.
type Closed = HashMap<String, (String, u32)>;

/// Look at `sessions` for as long as the runtime runs, and claim the login
/// reward where the rules allow. `data` is the data folder.
pub async fn run(sessions: Sessions, data: PathBuf) {
    let started = eastern::now();
    // Quiet since: the last time the characters connected changed, by a
    // login or a logout; one playing on the whole while keeps it quiet.
    let (mut were, mut quiet_since) = (connected(&sessions), Instant::now());
    // A character settled for a day, by its key and the day (Eastern).
    let mut settled: HashMap<String, String> = HashMap::new();
    // A character tried and not yet to be tried again.
    let mut waiting: HashMap<String, Instant> = HashMap::new();
    let mut closed = Closed::new();
    let mut told = String::new();
    let mut looks = tokio::time::interval(LOOK_EVERY);
    loop {
        looks.tick().await;
        let now = connected(&sessions);
        if now != were {
            were = now;
            quiet_since = Instant::now();
        }
        let settings = match Settings::read(&data) {
            Ok(Some(settings)) => settings,
            Ok(None) => continue,
            Err(why) => {
                if told != why {
                    eprintln!("[rewards] {why}");
                    told = why;
                }
                continue;
            }
        };
        let quiet = quiet_since.elapsed();
        // No set time: the login reward is off (the store may still be on).
        let Some(set_at) = settings.today_now() else {
            continue;
        };
        if !schedule::may_claim(set_at, eastern::now(), started, quiet) {
            continue;
        }
        claim_all(&data, &sessions, (&mut settled, &mut waiting, &mut closed)).await;
    }
}

/// The characters connected through Hydra: game code and name.
fn connected(sessions: &Sessions) -> Vec<(String, String)> {
    sessions
        .glance(Instant::now())
        .seats
        .iter()
        .filter(|seat| seat.lifecycle() != State::Closed)
        .map(|seat| (seat.game.clone(), seat.name.clone()))
        .collect()
}

/// The accounts with a character connected.
fn busy_accounts(sessions: &Sessions, roster: &[roster::Entry]) -> Vec<String> {
    connected(sessions)
        .iter()
        .filter_map(|(game, name)| {
            roster
                .iter()
                .find(|e| {
                    e.game_code.eq_ignore_ascii_case(game) && e.character.eq_ignore_ascii_case(name)
                })
                .map(|e| e.account.clone())
        })
        .collect()
}

fn key(character: &Character) -> String {
    format!("{}:{}", character.game_code, character.name).to_ascii_lowercase()
}

/// The settings a claim is made by now: `rewards.toml` read again, so the
/// player turning claiming off, or skipping a character, while a run goes
/// on is heeded at the next login. `None` when claiming is off, or the file
/// does not read.
fn current(data: &Path) -> Option<Settings> {
    Settings::read(data)
        .ok()
        .flatten()
        .filter(|settings| settings.minute.is_some())
}

/// Claim for every character the rules allow, one after another, until none
/// is left to claim for now, or the player turns claiming off.
async fn claim_all(
    data: &Path,
    sessions: &Sessions,
    (settled, waiting, closed): (
        &mut HashMap<String, String>,
        &mut HashMap<String, Instant>,
        &mut Closed,
    ),
) {
    let Some((ledger, writer)) = crate::ledger::open() else {
        return;
    };
    let Ok(entries) = roster::all(data) else {
        return;
    };
    let characters: Vec<Character> = entries
        .iter()
        .filter(|e| crate::account::kept(&e.account).is_some())
        .filter(|e| hydra_net::instance(&e.game_code).is_some())
        .map(|e| Character {
            game_code: e.game_code.clone(),
            name: e.character.clone(),
            account: e.account.clone(),
        })
        .collect();
    loop {
        let Some(settings) = current(data) else {
            return;
        };
        let day = eastern::format(eastern::date(eastern::now()));
        let busy = busy_accounts(sessions, &entries);
        let Ok(reader) = ledger.reader() else {
            return;
        };
        let chosen = schedule::next(&characters, &settings, &busy, |c| {
            let Some(instance) = hydra_net::instance(&c.game_code) else {
                return true;
            };
            settled.get(&key(c)) == Some(&day)
                || waiting
                    .get(&key(c))
                    .is_some_and(|until| *until > Instant::now())
                || reader
                    .has_reward_on(&Who::new(instance, &c.name), &day)
                    .unwrap_or(true)
        })
        .cloned();
        drop(reader);
        let Some(character) = chosen else {
            return;
        };
        let Some(password) = crate::account::kept(&character.account) else {
            waiting.insert(key(&character), Instant::now() + REFUSED_FOR);
            continue;
        };
        let name = &character.name;
        match claim_one(&character, &password, data, &writer).await {
            Ok(Outcome::Claimed(heard)) => {
                eprintln!("[rewards] {name}: {}", heard.reward);
                settled.insert(key(&character), day);
            }
            Ok(Outcome::AlreadyIn) => {
                eprintln!("[rewards] {name}: today's reward was given before");
                settled.insert(key(&character), day);
            }
            Ok(Outcome::Closed) => {
                let tries = closed
                    .entry(key(&character))
                    .or_insert_with(|| (day.clone(), 0));
                if tries.0 != day {
                    *tries = (day.clone(), 0);
                }
                tries.1 += 1;
                if tries.1 >= CLOSED_MOST {
                    eprintln!(
                        "[rewards] {name}: the game closed the connection {CLOSED_MOST} times today;                          not tried again until tomorrow"
                    );
                    settled.insert(key(&character), day);
                } else {
                    eprintln!("[rewards] {name}: the game closed the connection");
                    waiting.insert(key(&character), Instant::now() + RETRY_AFTER);
                }
            }
            Err((why, refused)) => {
                eprintln!("[rewards] {name}: {why}");
                if refused {
                    // The account's password, not the character's: every
                    // character on it waits, or each would try it again in
                    // turn and the account could be locked.
                    let until = Instant::now() + REFUSED_FOR;
                    for other in characters
                        .iter()
                        .filter(|c| c.account.eq_ignore_ascii_case(&character.account))
                    {
                        waiting.insert(key(other), until);
                    }
                } else {
                    waiting.insert(key(&character), Instant::now() + RETRY_AFTER);
                }
            }
        }
        tokio::time::sleep(GAP).await;
    }
}

/// One login for the reward. On failure, why, and whether the login was
/// refused.
async fn claim_one(
    character: &Character,
    password: &str,
    data: &Path,
    writer: &Writer,
) -> Result<Outcome, (String, bool)> {
    let credentials = Credentials {
        account: &character.account,
        password,
        character: &character.name,
        game_code: &character.game_code,
    };
    let (payload, _) = hydra_net::authenticate_via(
        credentials,
        Prefer::Eaccess,
        &data.join(PIN_FILENAME),
        |_| {},
    )
    .await
    .map_err(|e| (format!("{}: {}", e.stage, e.detail), e.fatal))?;
    let mut game = hydra_net::connect_game(&payload)
        .await
        .map_err(|e| (format!("{}: {}", e.stage, e.detail), false))?;
    let outcome = claim::read(&mut game, claim::GRACE, claim::DEADLINE).await;
    if !matches!(outcome, Ok(Outcome::Closed)) {
        claim::quit(&mut game, claim::QUIT_WAIT).await;
    }
    let _ = game.shutdown().await;
    let outcome = outcome.map_err(|e| (e.to_string(), false))?;
    if let Some(instance) = hydra_net::instance(&character.game_code) {
        let who = Who::new(instance, &character.name);
        let row = match &outcome {
            Outcome::Claimed(heard) => Some(heard.clone().at(&who, Stamp::now(None))),
            Outcome::AlreadyIn => Some(hydra_rewards::given_before(&who, Stamp::now(None))),
            Outcome::Closed => None,
        };
        if let Some(row) = row {
            let _ = writer.record(Row::Reward(row)).await;
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each login reads the settings again: claiming turned off stops the
    /// run, and a character skipped since it began is skipped.
    #[test]
    fn each_login_heeds_the_settings_as_they_are_now() {
        let data = std::env::temp_dir().join(format!("hydra-claim-current-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("the folder");
        let file = data.join(hydra_rewards::schedule::FILE);
        assert!(current(&data).is_none(), "no file, no claim");
        std::fs::write(&file, "time = \"19:05\"\n").expect("written");
        assert!(current(&data).is_some_and(|settings| settings.skip.is_empty()));
        std::fs::write(&file, "time = \"19:05\"\nskip = [\"Nerten\"]\n").expect("written");
        assert_eq!(
            current(&data).map(|settings| settings.skip),
            Some(vec!["Nerten".to_owned()])
        );
        std::fs::write(&file, "store = true\n").expect("written");
        assert!(current(&data).is_none(), "the login reward turned off");
        std::fs::write(&file, "time = [").expect("written");
        assert!(current(&data).is_none(), "a file that does not read");
        let _ = std::fs::remove_dir_all(&data);
    }
}
