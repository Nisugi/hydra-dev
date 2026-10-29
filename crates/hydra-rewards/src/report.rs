//! `.rewards`: the login reward, from the ledger.

use hydra_ledger::{Ledger, Reward, StoreVisit, Who};
use hydra_net::eastern;

/// What `.rewards help` says.
pub const HELP: &[&str] = &[
    "rewards          this character: is today's login reward in, and the last ten",
    "rewards all      every character's latest login reward, and whether today's is in",
    "rewards store    each account's monthly store SimuCoins: the last claimed, the balance, and when the next is",
    "The game's day turns at midnight Eastern. Nothing is ever sent to the game: the reward is read off the lines it says at login.",
];

/// How many rewards the character's own list shows.
const SHOWN: usize = 10;

/// The words after `rewards`, answered for `who` at `now`.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Vec<String>, String> {
    let word = rest.split_whitespace().next().map(str::to_ascii_lowercase);
    let today = eastern::format(eastern::date(now));
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    match word.as_deref() {
        None => {
            let recent = reader.rewards(who, SHOWN).map_err(|e| e.to_string())?;
            Ok(own(who, &today, &recent))
        }
        Some("all") => {
            let latest = reader.latest_rewards().map_err(|e| e.to_string())?;
            let mut done = Vec::new();
            for reward in &latest {
                done.push(
                    reader
                        .has_reward_on(&reward.who, &today)
                        .map_err(|e| e.to_string())?,
                );
            }
            Ok(everyone(&today, &latest, &done))
        }
        Some("store") => {
            let latest = reader.latest_store_visits().map_err(|e| e.to_string())?;
            let claims = reader.latest_store_claims().map_err(|e| e.to_string())?;
            Ok(store(&latest, &claims))
        }
        Some("help") => Ok(HELP.iter().map(|&line| line.to_owned()).collect()),
        Some(other) => Err(format!(
            "`{other}` is not a rewards word; rewards help lists them."
        )),
    }
}

/// A report asked for on a command line, `rewards ...`, answered for `who`
/// at `now`: what a window that lists the reports runs.
///
/// # Errors
///
/// The line is not a rewards line, or the ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("rewards") {
        return Err(format!("{word} is not a rewards report."));
    }
    answer(ledger, who, rest, now)
}

/// One character's lines: today, then the newest rewards (newest first).
#[must_use]
pub fn own(who: &Who, today: &str, recent: &[Reward]) -> Vec<String> {
    let mut lines = Vec::new();
    match recent.first().filter(|r| r.day == today) {
        Some(r) if r.reward.is_empty() => lines.push(format!(
            "{}: today's login reward ({today}) is in: {GIVEN_BEFORE}.",
            who.character
        )),
        Some(r) => lines.push(format!(
            "{}: today's login reward ({today}) is in, at {} Eastern: {}{}.",
            who.character,
            clock(r.stamp.at),
            r.reward,
            streak(r)
        )),
        None => lines.push(format!(
            "{}: today's login reward ({today}) is not in yet.",
            who.character
        )),
    }
    if recent.is_empty() {
        lines.push("No login reward is on file.".to_owned());
    }
    for r in recent {
        lines.push(format!("{}  {}", r.day, named(r)));
    }
    lines
}

/// Every character's latest reward, `done[i]` saying whether `latest[i]`'s
/// character has today's.
#[must_use]
pub fn everyone(today: &str, latest: &[Reward], done: &[bool]) -> Vec<String> {
    if latest.is_empty() {
        return vec!["No login reward is on file.".to_owned()];
    }
    let mut lines = vec![format!("Login rewards, today is {today}:")];
    for (r, &in_today) in latest.iter().zip(done) {
        // A name on two instances is told apart by the instance.
        let twice = latest
            .iter()
            .filter(|o| o.who.character == r.who.character)
            .count()
            > 1;
        let who = if twice {
            format!("{} ({})", r.who.character, r.who.instance)
        } else {
            r.who.character.clone()
        };
        lines.push(format!(
            "{who:<14} {}  {}  {}",
            r.day,
            named(r),
            if in_today {
                "today: in"
            } else {
                "today: not yet"
            }
        ));
    }
    lines
}

/// Each account's store, from its newest visit and its newest claim.
#[must_use]
pub fn store(latest: &[StoreVisit], claims: &[StoreVisit]) -> Vec<String> {
    if latest.is_empty() {
        return vec!["No store visit is on file.".to_owned()];
    }
    let day = |at: i64| eastern::format(eastern::date(at));
    let mut lines = vec!["Store SimuCoins by account:".to_owned()];
    for v in latest {
        let claimed = claims
            .iter()
            .find(|c| c.account == v.account && c.game == v.game)
            .map_or_else(|| "never seen".to_owned(), |c| day(c.at));
        let next = v.next_at.map_or_else(|| "not told".to_owned(), day);
        let balance = if v.balance.is_empty() {
            "-"
        } else {
            &v.balance
        };
        lines.push(format!(
            "{:<14} {}  balance {balance}  last claimed {claimed}  next {next}",
            v.account, v.game
        ));
    }
    lines
}

/// What a list says of a day whose reward was given before Hydra's login
/// came: nothing of it was seen.
const GIVEN_BEFORE: &str = "given before Hydra saw it";

/// A reward as a list says it: the reward and its streak, or that it was
/// given before Hydra saw it.
fn named(r: &Reward) -> String {
    if r.reward.is_empty() {
        GIVEN_BEFORE.to_owned()
    } else {
        format!("{}{}", r.reward, streak(r))
    }
}

/// `, day 5`, or `, day 5, 1 bridge` when the game covered a missed day.
fn streak(r: &Reward) -> String {
    let day = r.streak.map(|days| format!(", day {days}"));
    let bridge = r.bridges.map(|n| {
        let s = if n == 1 { "" } else { "s" };
        format!(", {n} bridge{s}")
    });
    [day, bridge].into_iter().flatten().collect()
}

/// The Eastern time of day at Unix time `at`, as `13:05`.
fn clock(at: i64) -> String {
    let seconds = (at + eastern::offset(at)).rem_euclid(eastern::DAY);
    format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_ledger::Stamp;

    fn reward(day: &str, at: i64, text: &str, streak: Option<i64>) -> Reward {
        Reward {
            who: Who::new("prime", "Nerten"),
            stamp: Stamp {
                at,
                game_time: None,
            },
            day: day.to_owned(),
            streak,
            bridges: None,
            reward: text.to_owned(),
            thanks: String::new(),
            line: String::new(),
        }
    }

    #[test]
    fn a_claimed_day_says_when_and_what() {
        let at = eastern::midnight((2026, 10, 13)) + 13 * 3600 + 21 * 60;
        let recent = [reward(
            "2026-10-13",
            at,
            "1 Random Magical Crystal",
            Some(2),
        )];
        let lines = own(&Who::new("prime", "Nerten"), "2026-10-13", &recent);
        assert_eq!(
            lines[0],
            "Nerten: today's login reward (2026-10-13) is in, at 13:21 Eastern: 1 Random Magical Crystal, day 2."
        );
        assert_eq!(lines[1], "2026-10-13  1 Random Magical Crystal, day 2");
    }

    #[test]
    fn an_unclaimed_day_is_not_in_yet() {
        let recent = [reward("2026-10-12", 0, "500 fame", None)];
        let lines = own(&Who::new("prime", "Nerten"), "2026-10-13", &recent);
        assert_eq!(
            lines[0],
            "Nerten: today's login reward (2026-10-13) is not in yet."
        );
        assert_eq!(lines[1], "2026-10-12  500 fame");
    }

    #[test]
    fn a_day_given_before_is_said_so() {
        let recent = [reward("2026-10-13", 0, "", None)];
        let lines = own(&Who::new("prime", "Nerten"), "2026-10-13", &recent);
        assert_eq!(
            lines[0],
            "Nerten: today's login reward (2026-10-13) is in: given before Hydra saw it."
        );
        assert_eq!(lines[1], "2026-10-13  given before Hydra saw it");
        let latest = everyone("2026-10-13", &recent, &[true]);
        assert!(latest[1].contains("given before Hydra saw it"));
    }

    #[test]
    fn the_store_is_said_by_account() {
        let visit = |at: i64, claimed: bool, next_at: Option<i64>| StoreVisit {
            account: "nisugi".to_owned(),
            game: "GS".to_owned(),
            at,
            claimed,
            message: String::new(),
            balance: "1,250".to_owned(),
            next_at,
        };
        let claimed = eastern::midnight((2026, 10, 2)) + 3600;
        let next = eastern::midnight((2026, 11, 2));
        let seen = eastern::midnight((2026, 10, 20)) + 3600;
        let lines = store(
            &[visit(seen, false, Some(next))],
            &[visit(claimed, true, Some(next))],
        );
        assert_eq!(
            lines[1],
            "nisugi         GS  balance 1,250  last claimed 2026-10-02  next 2026-11-02"
        );
        let untold = store(&[visit(seen, false, None)], &[]);
        assert!(untold[1].ends_with("last claimed never seen  next not told"));
        assert_eq!(store(&[], &[]), ["No store visit is on file."]);
    }

    #[test]
    fn nothing_on_file_is_said() {
        let lines = own(&Who::new("prime", "Nerten"), "2026-10-13", &[]);
        assert_eq!(lines[1], "No login reward is on file.");
        assert_eq!(
            everyone("2026-10-13", &[], &[]),
            ["No login reward is on file."]
        );
    }
}
