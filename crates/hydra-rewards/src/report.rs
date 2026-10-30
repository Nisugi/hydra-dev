//! `.rewards`: the login reward, from the ledger, as blocks: today's
//! standing as a line, the newest rewards as a table; every character's
//! latest as one table; each account's store as one.

use hydra_ledger::{Ledger, Reward, StoreVisit, Who};
use hydra_net::eastern;
use hydra_report::{Block, Cell, Column, Report, Table};

/// What `.rewards help` says.
pub const HELP: &[&str] = &[
    "rewards          this character: is today's login reward in, and the last ten",
    "rewards all      every character's latest login reward, and whether today's is in",
    "rewards store    each account's monthly store SimuCoins: the last claimed, the balance, and when the next is",
    "The game's day turns at midnight Eastern. Nothing is ever sent to the game: the reward is read off the lines it says at login.",
];

/// How many rewards the character's own list shows.
const SHOWN: usize = 10;

/// The words after `rewards`, answered for `who` at `now`, as lines.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Vec<String>, String> {
    answer_report(ledger, who, rest, now).map(|report| report.text())
}

/// The words after `rewards`, answered for `who` at `now`, as blocks.
///
/// # Errors
///
/// A word that is not one of the commands, or the ledger cannot be read.
pub fn answer_report(ledger: &Ledger, who: &Who, rest: &str, now: i64) -> Result<Report, String> {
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
        Some("help") => Ok(Report::from_lines(
            HELP.iter().map(|&line| line.to_owned()).collect(),
        )),
        Some(other) => Err(format!(
            "`{other}` is not a rewards word; rewards help lists them."
        )),
    }
}

/// A report asked for on a command line, `rewards ...`, answered for `who`
/// at `now`, as lines.
///
/// # Errors
///
/// The line is not a rewards line, or the ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Vec<String>, String> {
    run_report(ledger, who, line, now).map(|report| report.text())
}

/// A report asked for on a command line, `rewards ...`, answered for `who`
/// at `now`, as blocks: what a window that draws the reports runs.
///
/// # Errors
///
/// The line is not a rewards line, or the ledger cannot be read.
pub fn run_report(ledger: &Ledger, who: &Who, line: &str, now: i64) -> Result<Report, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("rewards") {
        return Err(format!("{word} is not a rewards report."));
    }
    answer_report(ledger, who, rest, now)
}

/// A reward's row: the day, the reward, its streak day, its bridges.
fn reward_cells(r: &Reward) -> Vec<Cell> {
    vec![
        Cell::Time(r.day.clone(), r.stamp.at),
        Cell::Text(if r.reward.is_empty() {
            GIVEN_BEFORE.to_owned()
        } else {
            r.reward.clone()
        }),
        r.streak.map_or(Cell::Empty, Cell::Number),
        r.bridges.map_or(Cell::Empty, Cell::Number),
    ]
}

/// One character's report: today, then the newest rewards (newest
/// first) as a table.
#[must_use]
pub fn own(who: &Who, today: &str, recent: &[Reward]) -> Report {
    let mut report = Report::default();
    report.heading(match recent.first().filter(|r| r.day == today) {
        Some(r) if r.reward.is_empty() => format!(
            "{}: today's login reward ({today}) is in: {GIVEN_BEFORE}",
            who.character
        ),
        Some(r) => format!(
            "{}: today's login reward ({today}) is in, at {} Eastern: {}{}",
            who.character,
            clock(r.stamp.at),
            r.reward,
            streak(r)
        ),
        None => format!(
            "{}: today's login reward ({today}) is not in yet",
            who.character
        ),
    });
    if recent.is_empty() {
        report.note("No login reward is on file.");
        return report;
    }
    let mut table = Table::new(vec![
        Column::left("day"),
        Column::left("reward"),
        Column::right("streak day"),
        Column::right("bridges"),
    ]);
    table.rows.extend(recent.iter().map(reward_cells));
    report.push(Block::Table(table));
    report
}

/// Every character's latest reward, `done[i]` saying whether `latest[i]`'s
/// character has today's, as one table.
#[must_use]
pub fn everyone(today: &str, latest: &[Reward], done: &[bool]) -> Report {
    let mut report = Report::default();
    if latest.is_empty() {
        report.note("No login reward is on file.");
        return report;
    }
    report.heading(format!("Login rewards, today is {today}"));
    let mut table = Table::new(vec![
        Column::left("character"),
        Column::left("today"),
        Column::left("last day"),
        Column::left("reward"),
        Column::right("streak day"),
        Column::right("bridges"),
    ]);
    table.sortable = true;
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
        let mut row = vec![
            Cell::Text(who),
            Cell::Text(if in_today { "in" } else { "not yet" }.to_owned()),
        ];
        row.extend(reward_cells(r));
        table.rows.push(row);
    }
    report.push(Block::Table(table));
    report
}

/// Each account's store, from its newest visit and its newest claim, as
/// one table.
#[must_use]
pub fn store(latest: &[StoreVisit], claims: &[StoreVisit]) -> Report {
    let mut report = Report::default();
    if latest.is_empty() {
        report.note("No store visit is on file.");
        return report;
    }
    let day = |at: i64| eastern::format(eastern::date(at));
    report.heading("Store SimuCoins by account");
    let mut table = Table::new(vec![
        Column::left("account"),
        Column::left("game"),
        Column::right("balance"),
        Column::left("last claimed"),
        Column::left("next"),
    ]);
    for v in latest {
        let claimed = claims
            .iter()
            .find(|c| c.account == v.account && c.game == v.game)
            .map_or_else(
                || Cell::Text("never seen".to_owned()),
                |c| Cell::Time(day(c.at), c.at),
            );
        let next = v.next_at.map_or_else(
            || Cell::Text("not told".to_owned()),
            |at| Cell::Time(day(at), at),
        );
        table.rows.push(vec![
            Cell::Text(v.account.clone()),
            Cell::Text(v.game.clone()),
            if v.balance.is_empty() {
                Cell::Empty
            } else {
                Cell::Text(v.balance.clone())
            },
            claimed,
            next,
        ]);
    }
    report.push(Block::Table(table));
    report
}

/// What a list says of a day whose reward was given before Hydra's login
/// came: nothing of it was seen.
const GIVEN_BEFORE: &str = "given before Hydra saw it";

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

    /// The table a report holds.
    fn table(report: &Report) -> &Table {
        report
            .blocks
            .iter()
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("a table")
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
        let report = own(&Who::new("prime", "Nerten"), "2026-10-13", &recent);
        let text = report.text();
        assert_eq!(
            text[0],
            "Nerten: today's login reward (2026-10-13) is in, at 13:21 Eastern: 1 Random Magical Crystal, day 2:"
        );
        let table = table(&report);
        assert_eq!(table.rows[0][0].words(), "2026-10-13");
        assert_eq!(table.rows[0][1].words(), "1 Random Magical Crystal");
        assert_eq!(table.rows[0][2], Cell::Number(2));
    }

    #[test]
    fn an_unclaimed_day_is_not_in_yet() {
        let recent = [reward("2026-10-12", 0, "500 fame", None)];
        let report = own(&Who::new("prime", "Nerten"), "2026-10-13", &recent);
        assert_eq!(
            report.text()[0],
            "Nerten: today's login reward (2026-10-13) is not in yet:"
        );
        assert_eq!(table(&report).rows[0][1].words(), "500 fame");
    }

    #[test]
    fn a_day_given_before_is_said_so() {
        let recent = [reward("2026-10-13", 0, "", None)];
        let report = own(&Who::new("prime", "Nerten"), "2026-10-13", &recent);
        assert_eq!(
            report.text()[0],
            "Nerten: today's login reward (2026-10-13) is in: given before Hydra saw it:"
        );
        assert_eq!(
            table(&report).rows[0][1].words(),
            "given before Hydra saw it"
        );
        let latest = everyone("2026-10-13", &recent, &[true]);
        let row = &table(&latest).rows[0];
        assert_eq!(row[1].words(), "in");
        assert_eq!(row[3].words(), "given before Hydra saw it");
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
        let report = store(
            &[visit(seen, false, Some(next))],
            &[visit(claimed, true, Some(next))],
        );
        let row = &table(&report).rows[0];
        assert_eq!(row[0].words(), "nisugi");
        assert_eq!(row[2].words(), "1,250");
        assert_eq!(row[3].words(), "2026-10-02");
        assert_eq!(row[4].words(), "2026-11-02");
        let untold = store(&[visit(seen, false, None)], &[]);
        let row = &table(&untold).rows[0];
        assert_eq!(row[3].words(), "never seen");
        assert_eq!(row[4].words(), "not told");
        assert_eq!(store(&[], &[]).text(), ["No store visit is on file."]);
    }

    #[test]
    fn nothing_on_file_is_said() {
        let report = own(&Who::new("prime", "Nerten"), "2026-10-13", &[]);
        assert_eq!(report.text()[1], "No login reward is on file.");
        assert_eq!(
            everyone("2026-10-13", &[], &[]).text(),
            ["No login reward is on file."]
        );
    }
}
