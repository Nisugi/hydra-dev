//! What stood beside a sale, and what the cap is figured from.
//!
//! A shop's offer and a sale carry the trading and racial bonus the
//! character sold under, in that town. The ledger keeps the bonus beside
//! the event ([`Context`]), so the base value is one division at report
//! time and never a guess made later from another character's skills. The
//! character's facts ([`Facts`]) are kept as rows of their own, one when
//! any of them changes: the account, since the cap is an account's by who
//! searches, and the level, race, profession and trading figures the
//! bonus is made of.
//!
//! The trading bonus is the influence bonus and the trading skill bonus
//! together, a twelfth of them in percent, at most 28. The racial bonus is
//! 5 percent for a race selling in a town that favours it.

use std::sync::Arc;

use hydra_ledger::{Error, Who};
use hydra_model::GameState;
use hydra_model::state::character::skills::SkillKind;
use hydra_model::state::character::stats::StatKind;
use rusqlite::{Connection, params};

/// The most the trading bonus reaches, in percent.
pub const TRADING_BONUS_MAX: i64 = 28;

/// The racial bonus in a favouring town, in percent.
pub const RACIAL_BONUS: i64 = 5;

/// A town, as the map's location names it, and the races it favours.
const FAVOURED: &[(&str, &[&str])] = &[
    (
        "Wehnimer's Landing",
        &[
            "Giantman",
            "Halfling",
            "Half-Elf",
            "Dark Elf",
            "Forest Gnome",
        ],
    ),
    ("Icemule Trace", &["Halfling", "Sylvankind", "Half-Krolvin"]),
    ("Solhaven", &["Human", "Half-Elf"]),
    ("River's Rest", &["Human", "Half-Krolvin"]),
    ("Ta'Vaalor", &["Elf"]),
    (
        "Ta'Illistim",
        &["Elf", "Sylvankind", "Burghal Gnome", "Erithian", "Aelotoi"],
    ),
    (
        "Cysaegir",
        &["Dark Elf", "Forest Gnome", "Erithian", "Aelotoi"],
    ),
    ("Kharam-Dzu", &["Halfling"]),
    ("Zul Logoth", &["Halfling"]),
];

/// The town a room is in, by the game's room id, as the map names it.
pub type TownOf = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The character's facts, as the state held them at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    /// The account the character is played on.
    pub account: Option<String>,
    /// The level.
    pub level: Option<i64>,
    /// The race, as the game writes it: `Half-Elf`.
    pub race: Option<String>,
    /// The profession.
    pub profession: Option<String>,
    /// The influence bonus, enhanced when the game showed it so.
    pub influence_bonus: Option<i64>,
    /// Trading ranks.
    pub trading_ranks: Option<i64>,
    /// The trading skill bonus.
    pub trading_bonus: Option<i64>,
}

impl Facts {
    /// The facts in `state`, played on `account`.
    #[must_use]
    pub fn of(state: &GameState, account: Option<&str>) -> Self {
        let character = &state.character;
        let influence_bonus = character.stats.get(&StatKind::Influence).and_then(|stat| {
            stat.enhanced
                .or(stat.ascended)
                .or(stat.normal)
                .map(|value| i64::from(value.bonus))
        });
        let trading = character.skills.get(SkillKind::Trading);
        Self {
            account: account.map(str::to_owned),
            level: character
                .experience
                .level
                .as_deref()
                .and_then(|level| level.trim().parse().ok()),
            race: character.identity.race.clone(),
            profession: character.identity.profession.clone(),
            influence_bonus,
            trading_ranks: trading.and_then(|skill| skill.ranks.map(i64::from)),
            trading_bonus: trading.and_then(|skill| skill.bonus.map(i64::from)),
        }
    }

    /// The trading bonus these facts make, in percent: a twelfth of the
    /// influence and trading bonuses together, never below nothing, at
    /// most [`TRADING_BONUS_MAX`].
    #[must_use]
    pub fn trading_percent(&self) -> i64 {
        let sum = self.influence_bonus.unwrap_or(0) + self.trading_bonus.unwrap_or(0);
        (sum / 12).clamp(0, TRADING_BONUS_MAX)
    }

    /// The racial bonus in `town`, in percent: [`RACIAL_BONUS`] where the
    /// town favours the race, else nothing.
    #[must_use]
    pub fn racial_percent(&self, town: Option<&str>) -> i64 {
        let (Some(race), Some(town)) = (self.race.as_deref(), town) else {
            return 0;
        };
        FAVOURED
            .iter()
            .find(|(name, _)| town.contains(name))
            .filter(|(_, races)| races.iter().any(|r| r.eq_ignore_ascii_case(race)))
            .map_or(0, |_| RACIAL_BONUS)
    }

    /// Whether the facts the cap is figured from are the same: everything
    /// but the moment.
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        self == other
    }

    /// Written as a row when the last row of `who`'s says something else.
    /// Whether a row was written.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read or written.
    pub fn record(&self, conn: &Connection, who: &Who, at: i64) -> Result<bool, Error> {
        let last = conn
            .query_row(
                "SELECT account, level, race, profession, influence_bonus, trading_ranks,
                        trading_bonus
                 FROM character_facts WHERE instance = ?1 AND character = ?2
                 ORDER BY id DESC LIMIT 1",
                params![who.instance, who.character],
                |row| {
                    Ok(Self {
                        account: row.get(0)?,
                        level: row.get(1)?,
                        race: row.get(2)?,
                        profession: row.get(3)?,
                        influence_bonus: row.get(4)?,
                        trading_ranks: row.get(5)?,
                        trading_bonus: row.get(6)?,
                    })
                },
            )
            .ok();
        if last.as_ref().is_some_and(|last| last.same_as(self)) {
            return Ok(false);
        }
        conn.execute(
            "INSERT INTO character_facts (at, instance, character, account, level, race,
                profession, influence_bonus, trading_ranks, trading_bonus, bonus)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                at,
                who.instance,
                who.character,
                self.account,
                self.level,
                self.race,
                self.profession,
                self.influence_bonus,
                self.trading_ranks,
                self.trading_bonus,
                self.trading_percent(),
            ],
        )?;
        Ok(true)
    }
}

/// What stood beside an event: the room, and for a sale or an appraisal
/// the town and the bonus the character sold under.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Context {
    /// The game's room id, when known.
    pub room: Option<String>,
    /// The town the map puts the room in, when known.
    pub town: Option<String>,
    /// The trading and racial bonus together, in percent, for a sale or an
    /// appraisal; nothing for any other event.
    pub bonus: Option<i64>,
}

impl Context {
    /// The context of a sale or an appraisal in `room`, by `facts`, the
    /// town looked up with `town_of`.
    #[must_use]
    pub fn of_sale(room: Option<&str>, facts: &Facts, town_of: Option<&TownOf>) -> Self {
        let town = room.and_then(|room| town_of.and_then(|town_of| town_of(room)));
        let bonus = facts.trading_percent() + facts.racial_percent(town.as_deref());
        Self {
            room: room.map(str::to_owned),
            town,
            bonus: Some(bonus),
        }
    }

    /// The context of any other event: the room alone.
    #[must_use]
    pub fn in_room(room: Option<&str>) -> Self {
        Self {
            room: room.map(str::to_owned),
            ..Self::default()
        }
    }
}

/// The kind of shop a line named: `gem` for a jeweler or gem dealer,
/// `furrier`, `pawn` for a pawnbroker and for a shopkeeper named bare (the
/// pawnshop's line names its keeper by name alone), else `other`.
#[must_use]
pub fn shop_kind(shop: &str) -> &'static str {
    let shop = shop.to_ascii_lowercase();
    if shop.contains("jeweler") || shop.contains("gem") {
        "gem"
    } else if shop.contains("furrier") {
        "furrier"
    } else if shop.contains("pawn") {
        "pawn"
    } else if shop.contains("consign") {
        "consignment"
    } else if shop.split_whitespace().count() == 1 && shop != "he" && shop != "she" {
        "pawn"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trading_bonus_is_a_twelfth_capped() {
        let mut facts = Facts {
            influence_bonus: Some(30),
            trading_bonus: Some(150),
            ..Facts::default()
        };
        assert_eq!(facts.trading_percent(), 15);
        facts.trading_bonus = Some(400);
        assert_eq!(facts.trading_percent(), TRADING_BONUS_MAX);
        facts.influence_bonus = Some(-20);
        facts.trading_bonus = None;
        assert_eq!(facts.trading_percent(), 0);
    }

    #[test]
    fn a_town_favours_a_race_by_the_map_s_name() {
        let facts = Facts {
            race: Some("Half-Elf".to_owned()),
            ..Facts::default()
        };
        assert_eq!(
            facts.racial_percent(Some("the town of Wehnimer's Landing")),
            RACIAL_BONUS
        );
        assert_eq!(facts.racial_percent(Some("Solhaven")), RACIAL_BONUS);
        assert_eq!(facts.racial_percent(Some("Ta'Vaalor")), 0);
        assert_eq!(facts.racial_percent(None), 0);
        let elf = Facts {
            race: Some("Elf".to_owned()),
            ..Facts::default()
        };
        assert_eq!(elf.racial_percent(Some("Ta'Illistim")), RACIAL_BONUS);
        assert_eq!(elf.racial_percent(Some("Icemule Trace")), 0);
    }

    #[test]
    fn a_sale_s_context_adds_both_bonuses() {
        let facts = Facts {
            race: Some("Halfling".to_owned()),
            influence_bonus: Some(24),
            trading_bonus: Some(120),
            ..Facts::default()
        };
        let town_of: TownOf =
            Arc::new(|room: &str| (room == "7120").then(|| "the town of Icemule Trace".to_owned()));
        let context = Context::of_sale(Some("7120"), &facts, Some(&town_of));
        assert_eq!(context.bonus, Some(12 + 5));
        assert_eq!(context.town.as_deref(), Some("the town of Icemule Trace"));
        let elsewhere = Context::of_sale(Some("1"), &facts, Some(&town_of));
        assert_eq!(elsewhere.bonus, Some(12));
        assert_eq!(elsewhere.town, None);
        assert_eq!(Context::in_room(Some("1")).bonus, None);
    }

    #[test]
    fn a_shop_is_known_by_its_line() {
        assert_eq!(shop_kind("The jeweler Etaenia"), "gem");
        assert_eq!(shop_kind("the gem dealer"), "gem");
        assert_eq!(shop_kind("The pawnbroker"), "pawn");
        assert_eq!(shop_kind("Cendadric"), "pawn");
        assert_eq!(shop_kind("the furrier Pudgy"), "furrier");
        assert_eq!(shop_kind("He"), "other");
    }

    #[test]
    fn facts_are_written_once_until_they_change() {
        let dir = std::env::temp_dir().join(format!("hydra-loot-facts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ledger =
            hydra_ledger::Ledger::open(dir.join("hydra.db")).unwrap_or_else(|e| panic!("{e}"));
        let conn = ledger.writing().unwrap_or_else(|e| panic!("{e}"));
        let who = Who::new("prime", "Nisugi");
        let mut facts = Facts {
            account: Some("nisugi".to_owned()),
            level: Some(100),
            race: Some("Half-Elf".to_owned()),
            profession: Some("Ranger".to_owned()),
            influence_bonus: Some(30),
            trading_ranks: Some(50),
            trading_bonus: Some(150),
        };
        assert!(
            facts
                .record(&conn, &who, 1)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        assert!(
            !facts
                .record(&conn, &who, 2)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        facts.trading_ranks = Some(51);
        facts.trading_bonus = Some(152);
        assert!(
            facts
                .record(&conn, &who, 3)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        let rows: Vec<(i64, i64)> = conn
            .prepare("SELECT at, bonus FROM character_facts ORDER BY id")
            .unwrap_or_else(|e| panic!("{e}"))
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap_or_else(|e| panic!("{e}"))
            .collect::<Result<_, _>>()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(rows, [(1, 15), (3, 15)]);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
