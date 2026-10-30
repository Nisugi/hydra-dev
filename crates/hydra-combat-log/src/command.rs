//! `.cstats` on the command line: what was asked, and its answer from the
//! ledger.

use hydra_ledger::{Ledger, Who};
use hydra_report::Report;

use crate::analytics::Kind;
use crate::listing::Listing;
use crate::report::Scope;

/// What `.cstats help` says.
pub const HELP: &[&str] = &[
    "cstats                      the latest hunt's report",
    "cstats <id>                 that hunt's report; cstats full [<id>], every creature listed",
    "cstats sessions [SCOPE]     the hunts, a line each (the last ten without a scope)",
    "cstats all | last <n>       every hunt added up, or the last n",
    "cstats abilities [SCOPE]    damage by ability, the flares, and the attacks against you",
    "cstats attacks [SCOPE] [recent [<n>]] [page <p>] [per <n>]  every attack name by damage, a page at a time; recent, the newest first",
    "cstats attack [<name> [<n>]]  the nth instance of an attack (the latest by default); attack #<id> by row",
    "cstats creatures [SCOPE] [recent [<n>]] [page <p>] [per <n>]  every creature by damage, a page at a time; recent, the newest first",
    "cstats creature <id>|<noun> [<n>]  a creature's sequences; creature full <id>, its whole tree",
    "cstats tree <id>            a spawn tree by its root attack",
    "cstats flare [<name>]       a flare's proc rate, spread against the eligible, statuses and damage; a barrier's, what it stopped; flare <name> alongside, what fires with it; flare <name> effects, its rate with each effect up and without; flare <name> items, its rate by each item held",
    "cstats def [<noun>]         DS, TD and UDF readings for a creature",
    "cstats hp [<noun>|<id>]     HP estimates for the creatures killed",
    "cstats blind|control|family [SCOPE]  control and photo/bloom coverage",
    "cstats aim [<location>] [SCOPE]      aimed against unaimed; the location is assumed",
    "cstats accuracy|ttk [SCOPE]          hit rate, and kill efficiency",
    "cstats compare [<id> <id>]  two hunts side by side (the latest two by default)",
    "cstats barkskin             each bark cast: its absorbs, what they took, whether it held",
    "cstats intercepts [SCOPE]   every barrier together: of the attacks that would have hit, how many were stopped, by barrier and by attacker",
    "cstats ucs [SCOPE] [ATTACK] unarmed positioning: follow-ups offered and taken, tiers that rose without one, by Bold Brawler rank; ATTACK is jab, punch, kick, grapple or combined",
    "cstats biggest [SCOPE] [top <n>]  the commands that dealt the most: both hands, flares, blink's strikes and echoes, each linked to its attacks",
    "cstats chunk <hunt> <chunk> one command's attacks, one by one",
    "cstats gear [SCOPE]        what the swings were made with: each item held and the flares seen on it, the gauntlets' flares, the items worn",
    "cstats effects [SCOPE]      what was up over the hunts: each spell, buff, debuff and cooldown, for how long; effect <name> [SCOPE], one effect's recorded values",
    "SCOPE: a hunt id, all, last <n>, or between <id> <id>; the latest hunt by default.",
    "Add both to any of them to run it over the character's hunts on every instance, Prime and Test together.",
    "Nothing is ever sent to the game: the hunts are recorded from what the game says.",
];

/// A word after `attacks` or `creatures` that makes it a listing rather
/// than one by name or id.
const LISTING_WORDS: &[&str] = &["all", "last", "between", "recent", "page", "per"];

/// What was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The words.
    Help,
    /// A hunt's report: the latest, or by id; `full` lists every creature.
    Session {
        /// Which hunt; the latest when `None`.
        id: Option<i64>,
        /// Every creature instance listed.
        full: bool,
    },
    /// The hunts over a scope, a line each.
    Sessions(Scope),
    /// The numbers over a scope.
    Aggregate(Scope),
    /// Damage by ability over a scope.
    Abilities(Scope),
    /// Every attack name by damage, or the newest attacks, a page.
    Attacks(Listing),
    /// One attack by row id.
    AttackById(i64),
    /// The nth instance of an attack by name, or the names.
    AttackByName(Option<String>, Option<i64>),
    /// Every creature by damage, or the newest, a page.
    Creatures(Listing),
    /// A creature's report.
    Creature {
        /// Its id or noun; the top twenty when `None`.
        arg: Option<String>,
        /// Which instance of the noun.
        idx: Option<i64>,
        /// The whole tree.
        full: bool,
        /// Every sequence, not just the ends.
        all: bool,
    },
    /// A spawn tree by root.
    Tree(i64),
    /// A flare's analytics, or the names.
    Flare(Option<String>),
    /// The flares that fire with one.
    FlareAlongside(String),
    /// A flare's rate with each effect up and without it.
    FlareEffects(String),
    /// A flare's rate by each item held.
    FlareItems(String),
    /// Defensive readings, or the nouns.
    Defense(Option<String>),
    /// HP estimates.
    Hp(Option<String>),
    /// An analytics report over a scope, with an assumed aim location.
    Analytics(Kind, Scope, String),
    /// Two hunts compared.
    Compare(Vec<i64>),
    /// Each bark cast and its absorbs.
    Barkskin,
    /// Every barrier together over a scope.
    Intercepts(Scope),
    /// What the swings were made with, over a scope.
    Gear(Scope),
    /// Unarmed positioning over a scope, and the attack shown: one of
    /// jab, punch, kick and grapple, `combined` for them together, or
    /// `None` for each.
    Ucs(Scope, Option<String>),
    /// The commands that dealt the most over a scope, the top so many.
    Biggest(Scope, usize),
    /// One command's attacks: its hunt, and its chunk in the hunt.
    Chunk(i64, i64),
    /// What was up over the hunts.
    Effects(Scope),
    /// One effect's recorded values over the hunts.
    Effect(String, Scope),
}

/// The trailing scope words taken off `words`: `all`, `last <n>`,
/// `between <id> <id>`, or an id; the latest hunt when none.
fn scope_from(words: &mut Vec<String>) -> Scope {
    let last = words.last().map(|w| w.to_ascii_lowercase());
    if last.as_deref() == Some("all") {
        words.pop();
        return Scope::All;
    }
    if words.len() >= 3
        && words[words.len() - 3].eq_ignore_ascii_case("between")
        && let (Ok(a), Ok(b)) = (
            words[words.len() - 2].parse::<i64>(),
            words[words.len() - 1].parse::<i64>(),
        )
    {
        words.truncate(words.len() - 3);
        return Scope::Between(a, b);
    }
    if words.len() >= 2
        && words[words.len() - 2].eq_ignore_ascii_case("last")
        && let Ok(n) = words[words.len() - 1].parse::<usize>()
    {
        words.truncate(words.len() - 2);
        return Scope::Last(n);
    }
    if let Some(id) = last.as_deref().and_then(|w| w.parse::<i64>().ok()) {
        words.pop();
        return Scope::One(id);
    }
    Scope::Latest
}

/// The words after `cstats`. `Err` says what was wrong.
///
/// # Errors
///
/// A word that is not one of the commands.
#[allow(clippy::too_many_lines)]
pub fn parse(rest: &str) -> Result<Asked, String> {
    let mut words: Vec<String> = rest.split_whitespace().map(str::to_owned).collect();
    let word = words.first().map(|w| w.to_ascii_lowercase());
    let number = |i: usize| words.get(i).and_then(|w| w.parse::<i64>().ok());
    Ok(match word.as_deref() {
        None => Asked::Session {
            id: None,
            full: false,
        },
        Some("help" | "menu") => Asked::Help,
        Some("full") => Asked::Session {
            id: number(1),
            full: true,
        },
        Some("session" | "report") => Asked::Session {
            id: number(1),
            full: false,
        },
        Some("sessions" | "hunts") => {
            words.remove(0);
            Asked::Sessions(if words.is_empty() {
                Scope::Last(10)
            } else {
                scope_from(&mut words)
            })
        }
        Some("all") => Asked::Aggregate(Scope::All),
        Some("last") => match number(1) {
            Some(n) if n > 0 => Asked::Aggregate(Scope::Last(usize::try_from(n).unwrap_or(1))),
            _ => return Err("say how many: cstats last <n>.".to_owned()),
        },
        Some("abilities" | "ability" | "recount") => {
            words.remove(0);
            Asked::Abilities(scope_from(&mut words))
        }
        Some("attack" | "attacks") => match words.get(1).map(|w| w.to_ascii_lowercase()) {
            None => Asked::Attacks(Listing::from_words(&[], scope_from)),
            Some(w) if LISTING_WORDS.contains(&w.as_str()) => {
                Asked::Attacks(Listing::from_words(&words[1..], scope_from))
            }
            Some(w) if w.starts_with('#') || w.parse::<i64>().is_ok() => {
                match w.trim_start_matches('#').parse::<i64>() {
                    Ok(id) => Asked::AttackById(id),
                    Err(_) => return Err(format!("`{w}` is not an attack id.")),
                }
            }
            Some(_) => Asked::AttackByName(words.get(1).cloned(), number(2)),
        },
        Some("creature" | "creatures") => match words.get(1).map(|w| w.to_ascii_lowercase()) {
            None => Asked::Creatures(Listing::from_words(&[], scope_from)),
            Some(w) if LISTING_WORDS.contains(&w.as_str()) => {
                Asked::Creatures(Listing::from_words(&words[1..], scope_from))
            }
            Some(w) if w == "full" => Asked::Creature {
                arg: words.get(2).cloned(),
                idx: None,
                full: true,
                all: false,
            },
            Some(_) => {
                let all = words.get(2).is_some_and(|w| w.eq_ignore_ascii_case("all"));
                Asked::Creature {
                    arg: words.get(1).cloned(),
                    idx: if all { None } else { number(2) },
                    full: false,
                    all,
                }
            }
        },
        Some("tree") => match number(1) {
            Some(id) => Asked::Tree(id),
            None => return Err("say the root: cstats tree <id>.".to_owned()),
        },
        Some("flare" | "flares") => match (words.get(1), words.get(2)) {
            (Some(name), Some(word)) if word.eq_ignore_ascii_case("alongside") => {
                Asked::FlareAlongside(name.clone())
            }
            (Some(name), Some(word)) if word.eq_ignore_ascii_case("effects") => {
                Asked::FlareEffects(name.clone())
            }
            (Some(name), Some(word)) if word.eq_ignore_ascii_case("items") => {
                Asked::FlareItems(name.clone())
            }
            (name, _) => Asked::Flare(name.cloned()),
        },
        Some("def" | "defense") => Asked::Defense(words.get(1).cloned()),
        Some("hp") => Asked::Hp(words.get(1).cloned()),
        Some("blind" | "control" | "family" | "aim" | "accuracy" | "ttk") => {
            let kind = match word.as_deref() {
                Some("blind") => Kind::Blind,
                Some("control") => Kind::Control,
                Some("family") => Kind::Family,
                Some("aim") => Kind::Aim,
                Some("accuracy") => Kind::Accuracy,
                _ => Kind::Ttk,
            };
            words.remove(0);
            let scope = scope_from(&mut words);
            Asked::Analytics(kind, scope, words.join(" "))
        }
        Some("barkskin" | "bark") => Asked::Barkskin,
        Some("intercepts" | "intercept") => {
            words.remove(0);
            Asked::Intercepts(scope_from(&mut words))
        }
        Some("biggest" | "big") => {
            words.remove(0);
            // `top <n>`, anywhere: a bare number would be a hunt.
            let top = words
                .iter()
                .position(|w| w.eq_ignore_ascii_case("top"))
                .and_then(|i| {
                    let n = words.get(i + 1)?.parse::<usize>().ok()?;
                    words.drain(i..=i + 1);
                    Some(n.max(1))
                });
            Asked::Biggest(scope_from(&mut words), top.unwrap_or(crate::biggest::SHOWN))
        }
        Some("chunk" | "command") => match (number(1), number(2)) {
            (Some(hunt), Some(chunk)) => Asked::Chunk(hunt, chunk),
            _ => return Err("say which: cstats chunk <hunt> <chunk>.".to_owned()),
        },
        Some("ucs" | "positioning") => {
            words.remove(0);
            let show = words
                .iter()
                .position(|w| crate::ucs::SHOWN.contains(&w.to_ascii_lowercase().as_str()))
                .map(|i| words.remove(i).to_ascii_lowercase());
            Asked::Ucs(scope_from(&mut words), show)
        }
        Some("gear" | "equipment") => {
            words.remove(0);
            Asked::Gear(scope_from(&mut words))
        }
        Some("effects" | "effect") => {
            words.remove(0);
            let scope = scope_from(&mut words);
            if words.is_empty() {
                Asked::Effects(scope)
            } else {
                Asked::Effect(words.join(" "), scope)
            }
        }
        Some("compare") => {
            Asked::Compare(words[1..].iter().filter_map(|w| w.parse().ok()).collect())
        }
        Some(n) if n.parse::<i64>().is_ok() => Asked::Session {
            id: n.parse().ok(),
            full: words.get(1).is_some_and(|w| w.eq_ignore_ascii_case("full")),
        },
        Some(other) => {
            return Err(format!(
                "`{other}` is not a cstats word; cstats help lists them."
            ));
        }
    })
}

/// A whole line answered, `cstats` and its words, as a link's click or a
/// window asks: the lines, or what was wrong.
///
/// # Errors
///
/// The line is not `cstats`, a word is not one of the commands, or the
/// ledger cannot be read.
pub fn run(ledger: &Ledger, who: &Who, line: &str) -> Result<Vec<String>, String> {
    run_report(ledger, who, line).map(|report| report.text())
}

/// A whole line answered as blocks, for a window that draws them.
///
/// # Errors
///
/// The line is not `cstats`, a word is not one of the reports, or the
/// ledger cannot be read.
pub fn run_report(ledger: &Ledger, who: &Who, line: &str) -> Result<Report, String> {
    let line = line.trim().trim_start_matches(['.', ';']);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !word.eq_ignore_ascii_case("cstats") {
        return Err(format!("{word} is not a combat report."));
    }
    let (rest, who) = on_both(rest, who);
    answer_report(ledger, &who, &parse(&rest)?)
}

/// The words after `cstats` with `both` taken out, and whose hunts they
/// are over: `who`'s, or `who`'s on every instance when `both` was said.
#[must_use]
pub fn on_both(rest: &str, who: &Who) -> (String, Who) {
    let (both, kept): (Vec<&str>, Vec<&str>) = rest
        .split_whitespace()
        .partition(|w| w.eq_ignore_ascii_case("both"));
    let who = if both.is_empty() {
        who.clone()
    } else {
        crate::report::on_every_instance(who)
    };
    (kept.join(" "), who)
}

/// Answer `asked` for `who` out of `ledger`. Lines, in fixed width.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn answer(ledger: &Ledger, who: &Who, asked: &Asked) -> Result<Vec<String>, String> {
    answer_report(ledger, who, asked).map(|report| report.text())
}

/// Answer `asked` for `who` out of `ledger`, as blocks: the flare and
/// creature reports say tables and facts; the rest are lines, their grids
/// read back as tables.
///
/// # Errors
///
/// The ledger cannot be read.
pub fn answer_report(ledger: &Ledger, who: &Who, asked: &Asked) -> Result<Report, String> {
    let reader = ledger.reader().map_err(|e| e.to_string())?;
    let conn = reader.connection();
    let lines = |said: Result<Vec<String>, crate::report::Error>| {
        said.map(|l| crate::out::Out::from_text(&l))
    };
    let said = match asked {
        Asked::Help => {
            let mut help: Vec<String> = HELP.iter().map(|&l| l.to_owned()).collect();
            help.extend(crate::report::quick_actions(None));
            Ok(Report::from_lines(help))
        }
        Asked::Session { id, full } => lines(crate::report::session(conn, who, *id, *full)),
        Asked::Sessions(scope) => lines(crate::report::sessions(conn, who, scope)),
        Asked::Aggregate(scope) => lines(crate::report::aggregate(conn, who, scope)),
        Asked::Abilities(scope) => lines(crate::report::abilities(conn, who, scope)),
        Asked::Attacks(listing) => lines(crate::listing::attacks(conn, who, listing)),
        Asked::AttackById(id) => lines(crate::detail::attack_detail(conn, *id, None)),
        Asked::AttackByName(name, idx) => lines(crate::detail::attack_by_name(
            conn,
            who,
            name.as_deref(),
            *idx,
        )),
        Asked::Creatures(listing) => lines(crate::listing::creatures(conn, who, listing)),
        Asked::Creature {
            arg,
            idx,
            full,
            all,
        } => crate::detail::creature(conn, who, arg.as_deref(), *idx, *full, *all),
        Asked::Tree(root) => lines(crate::detail::tree(conn, *root)),
        Asked::Flare(name) => crate::analytics::flare(conn, who, name.as_deref()),
        Asked::FlareAlongside(name) => lines(crate::analytics::alongside(conn, who, name)),
        Asked::FlareEffects(name) => crate::analytics::flare_effects(conn, who, name),
        Asked::FlareItems(name) => crate::analytics::flare_items(conn, who, name),
        Asked::Defense(noun) => lines(crate::analytics::defense(conn, who, noun.as_deref())),
        Asked::Hp(arg) => lines(crate::analytics::hp(conn, who, arg.as_deref())),
        Asked::Analytics(kind, scope, location) => lines(crate::analytics::analytics(
            conn, who, *kind, scope, location,
        )),
        Asked::Compare(ids) => lines(crate::analytics::compare(conn, who, ids)),
        Asked::Barkskin => lines(crate::analytics::barkskin(conn, who)),
        Asked::Intercepts(scope) => lines(crate::analytics::intercepts(conn, who, scope)),
        Asked::Gear(scope) => lines(crate::analytics::gear(conn, who, scope)),
        Asked::Ucs(scope, show) => crate::ucs::ucs(conn, who, scope, show.as_deref()),
        Asked::Biggest(scope, top) => crate::biggest::biggest(conn, who, scope, *top),
        Asked::Chunk(hunt, chunk) => crate::biggest::chunk(conn, *hunt, *chunk),
        Asked::Effects(scope) => lines(crate::analytics::effects(conn, who, scope)),
        Asked::Effect(name, scope) => lines(crate::analytics::effect(conn, who, name, scope)),
    };
    said.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_read() {
        assert_eq!(
            parse(""),
            Ok(Asked::Session {
                id: None,
                full: false
            })
        );
        assert_eq!(
            parse("7 full"),
            Ok(Asked::Session {
                id: Some(7),
                full: true
            })
        );
        assert_eq!(parse("last 3"), Ok(Asked::Aggregate(Scope::Last(3))));
        assert_eq!(parse("abilities all"), Ok(Asked::Abilities(Scope::All)));
        assert_eq!(
            parse("abilities last 2"),
            Ok(Asked::Abilities(Scope::Last(2)))
        );
        assert_eq!(parse("attack #12"), Ok(Asked::AttackById(12)));
        assert_eq!(
            parse("attack fire 3"),
            Ok(Asked::AttackByName(Some("fire".into()), Some(3)))
        );
        assert_eq!(
            parse("creature kobold all"),
            Ok(Asked::Creature {
                arg: Some("kobold".into()),
                idx: None,
                full: false,
                all: true
            })
        );
        assert_eq!(
            parse("aim left eye 4"),
            Ok(Asked::Analytics(
                Kind::Aim,
                Scope::One(4),
                "left eye".into()
            ))
        );
        assert_eq!(parse("compare 3 5"), Ok(Asked::Compare(vec![3, 5])));
        assert!(parse("bogus").is_err());
        assert_eq!(
            parse("ucs all Jab"),
            Ok(Asked::Ucs(Scope::All, Some("jab".into())))
        );
        assert_eq!(
            parse("ucs combined last 2"),
            Ok(Asked::Ucs(Scope::Last(2), Some("combined".into())))
        );
        assert_eq!(parse("ucs"), Ok(Asked::Ucs(Scope::Latest, None)));
        assert_eq!(parse("biggest all"), Ok(Asked::Biggest(Scope::All, 20)));
        assert_eq!(
            parse("biggest top 5 last 3"),
            Ok(Asked::Biggest(Scope::Last(3), 5))
        );
        assert_eq!(parse("biggest 12"), Ok(Asked::Biggest(Scope::One(12), 20)));
        assert_eq!(parse("chunk 3052 5185"), Ok(Asked::Chunk(3052, 5185)));
        assert!(parse("chunk 3052").is_err());
        let nisugi = Who::new("Prime", "Nisugi");
        let (rest, who) = on_both("ucs all BOTH", &nisugi);
        assert_eq!(rest, "ucs all");
        assert_eq!(who, Who::new("*", "Nisugi"));
        assert_eq!(
            on_both("flare briar", &nisugi),
            ("flare briar".to_owned(), nisugi)
        );
    }
}
