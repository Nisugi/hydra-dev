//! What the map may ask of a character, read from its model: a
//! [`Walker`].
//!
//! **Pure**: a state
//! and the travel settings and memories in, a `Walker` out, so every line is
//! tested without a game.
//!
//! # Unknown stays unknown
//!
//! A fact is `None` until the game has said something, and a question about
//! it then has no answer: an exit priced on it is shut, which is safe and
//! not free. So nothing here defaults: a status never reported is not
//! `false`, and no effect ever listed is "not told", not "nothing is up".
//! The settings are the exception, and not one: an unset setting is not
//! set, which is an answer ([`crate::settings`]).
//!
//! | walker fact | from |
//! |---|---|
//! | `settings` | the Travel page ([`TravelSettings::for_walker`]) |
//! | `memories` | the travel file |
//! | `profession`, `race`, `gender` | `character.identity` |
//! | `level` | the number in `Level 100` |
//! | `posture`; flags `stunned`, `hidden`, `invisible` | `status`, only when reported |
//! | flag `mounted` | no, until the game says otherwise (below) |
//! | flags `premium_account`, `platinum` | the account the game named |
//! | flag `urchin_access` | the urchins' paid-for date, with `use_urchins` on |
//! | `exits`, `sees` | the room |
//! | `encumbrance` | `character.encumbrance.percent` |
//! | `active_spells` | effects still running at the game's clock |
//! | `skills` | the 46 by name, and the circles by theirs (`crate::knows`) |
//! | `known_spells`, `affordable_spells` | the circles' ranks and the gauges (`crate::knows`) |
//! | `society`, `society_rank`, `citizenship` | `character.standing` |
//! | `worn`, `worn_nouns` | what the inventory lists `worn` on the player |
//! | `month` | the game's clock |
//!
//! # Mounted is the one fact taken as no
//!
//! The game has no indicator for a mount and never says a character is on
//! foot, so `mounted` could never be known to be no, and every way that
//! asks for a walker on foot -- the urchin guides are one -- would stay
//! shut for good. It is no here; a walk that is refused for being mounted
//! says yes for the rest of that walk.
//!
//! **Not yet**, and so unknown: `hunting`, `own_disk_here`,
//! `leading_group`, and the day passes held -- each is the walk's to learn.

use std::collections::{BTreeMap, HashMap, HashSet};

use cena_map::Walker;
use hydra_model::{AccountType, GameState, SkillKind};
use hydra_protocol::InventoryItem;

use crate::knows::{affordable_spells, circle_ranks, known_spells, skills_listed};
use crate::settings::TravelSettings;

/// The walker's facts, as the model, the Travel page and the travel file's
/// `memories` have them now.
#[must_use]
pub fn walker_from(
    state: &GameState,
    settings: &TravelSettings,
    memories: &BTreeMap<String, String>,
) -> Walker {
    let now = state.game_time_now();
    let identity = &state.character.identity;
    let status = state.status.known();
    let posture = [
        ("standing", status.standing()),
        ("kneeling", status.kneeling()),
        ("sitting", status.sitting()),
        ("prone", status.prone()),
    ]
    .into_iter()
    .find(|(_, reported)| *reported == Some(true))
    .map(|(name, _)| name.to_owned());
    let flags = flags(state, settings, now);
    let effects = &state.effects;
    // Live or not is `Effects::active`'s to say: a timed effect that arrived
    // before the first prompt has no end time yet.
    let active_spells = (!effects.is_empty()).then_some(now).flatten().map(|now| {
        effects
            .iter()
            .filter(|(id, _)| effects.active(id, now) == Some(true))
            .map(|(_, effect)| effect.text.clone())
            .collect()
    });
    let level = state
        .character
        .experience
        .level
        .as_deref()
        .and_then(level_in);
    let listed = &state.character.skills;
    // No skill ever listed is "not told", so an untrained one cannot be zero.
    let skills = skills_listed(state).then(|| {
        SkillKind::ALL
            .into_iter()
            .map(|kind| {
                let ranks = listed.get(kind).and_then(|skill| skill.ranks).unwrap_or(0);
                (kind.display_name().to_lowercase(), u32::from(ranks))
            })
            .chain(circle_ranks(state))
            .collect()
    });
    let known = known_spells(state, level);
    let standing = &state.character.standing;
    // An inventory never sent is not an empty one.
    let inventory = &state.inventory_snapshot;
    let worn: Option<Vec<&InventoryItem>> = (!inventory.is_empty()).then(|| {
        inventory
            .on_person()
            .filter(|item| item.relation == "worn")
            .collect()
    });
    let room = &state.room;
    let sees = room
        .objects
        .iter()
        .chain(&room.creatures)
        .map(|thing| thing.text.clone())
        .collect();
    Walker {
        settings: settings_for(settings, state),
        memories: memories.clone().into_iter().collect(),
        flags,
        profession: identity.profession.clone(),
        race: identity.race.clone(),
        gender: identity.gender.clone(),
        level,
        posture,
        exits: room.exits.clone(),
        // The room's things are known once the room is: an empty list is a
        // room with nothing in it, which is an answer.
        sees: room.id.is_some().then_some(sees),
        encumbrance: state.character.encumbrance.percent,
        active_spells,
        skills,
        affordable_spells: known
            .as_ref()
            .and_then(|known| affordable_spells(state, known)),
        known_spells: known,
        // Told, and in none: the empty name, which no question asks for.
        society: standing
            .society
            .map(|is| is.map_or_else(String::new, |society| society.as_str().to_owned())),
        society_rank: standing.society_rank.map(u32::from),
        citizenship: standing.citizenship.clone().map(Option::unwrap_or_default),
        // The inventory snapshot when there is one; otherwise the worn list
        // the login sends, which is what play has.
        worn: worn.as_ref().map(|worn| names_of(worn)).or_else(|| {
            state.worn.items().map(|items| {
                items
                    .iter()
                    .flat_map(|item| listed_names(&item.text))
                    .collect()
            })
        }),
        worn_nouns: worn
            .as_ref()
            .map(|worn| worn.iter().map(|item| item.noun.clone()).collect())
            .or_else(|| {
                state
                    .worn
                    .items()
                    .map(|items| items.iter().map(|item| item.noun.clone()).collect())
            }),
        month: now.map(month_of),
        ..Walker::default()
    }
}

/// The settings as the map asks for them, with `premium` said by the
/// account the game named rather than by the page: set for a Premium or
/// Platinum account, and not set otherwise or until the game has said.
fn settings_for(settings: &TravelSettings, state: &GameState) -> HashMap<String, String> {
    let mut map = settings.for_walker();
    let premium = state
        .character
        .identity
        .account
        .is_some_and(|account| matches!(account, AccountType::Premium | AccountType::Platinum));
    if premium {
        map.insert("premium".to_owned(), "true".to_owned());
    }
    map
}

/// The yes-or-no facts the model holds: each only once the game has said.
fn flags(state: &GameState, settings: &TravelSettings, now: Option<u32>) -> HashMap<String, bool> {
    let status = state.status.known();
    // The urchins are a fact only for a profile that uses them: with the
    // setting off their exits stay shut, whatever the game once said. Past
    // the date the game gave, it is unknown again.
    let urchins = settings
        .on("use_urchins")
        .then(|| state.character.standing.urchins(now))
        .flatten();
    let account = state.character.identity.account;
    [
        ("stunned", status.stunned()),
        ("hidden", status.hidden()),
        ("invisible", status.invisible()),
        // Never stated either way: no, until a walk is refused for it
        // (module docs).
        ("mounted", Some(false)),
        ("urchin_access", urchins),
        // Platinum counts as Premium: it has everything Premium has.
        (
            "premium_account",
            account.map(|is| matches!(is, AccountType::Premium | AccountType::Platinum)),
        ),
        ("platinum", account.map(|is| is == AccountType::Platinum)),
    ]
    .into_iter()
    .filter_map(|(name, reported)| Some((name.to_owned(), reported?)))
    .collect()
}

/// Names as the map asks for them: adjective and noun, no article.
fn names_of(worn: &[&InventoryItem]) -> HashSet<String> {
    worn.iter()
        .map(|item| {
            format!("{} {}", item.adjective, item.noun)
                .trim()
                .to_owned()
        })
        .collect()
}

/// The names a worn list's item answers to, as the map asks for them: its
/// whole name, and its last adjective with its noun (`silver locket` for
/// `tarnished silver locket`).
fn listed_names(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut names = vec![words.join(" ")];
    if words.len() > 2 {
        names.push(words[words.len() - 2..].join(" "));
    }
    names
}

/// The number in `Level 100`, which the model keeps verbatim.
fn level_in(label: &str) -> Option<u32> {
    label.rsplit(' ').next()?.parse().ok()
}

/// The calendar month, 1 to 12, of `seconds` since 1970 (UTC): the days to
/// a civil date, Howard Hinnant's `civil_from_days`. The map asks the
/// month for Ebon Gate's October; the game's clock is the real-world
/// calendar, and a replay reads it the same.
fn month_of(seconds: u32) -> u32 {
    let days = i64::from(seconds / 86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    u32::try_from(month).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use cena_map::Cond;
    use hydra_model::spells::spell;
    use hydra_model::{SkillLine, Society, Vital};

    use super::*;

    fn walker(state: &GameState) -> Walker {
        walker_from(state, &TravelSettings::default(), &BTreeMap::new())
    }

    #[test]
    fn a_fresh_state_knows_nothing_and_says_so() {
        let walker = walker(&GameState::default());
        assert_eq!(
            Walker {
                settings: HashMap::default(),
                flags: HashMap::default(),
                ..walker.clone()
            },
            Walker::default()
        );
        // The one fact taken as no (module docs).
        assert_eq!(walker.flags, HashMap::from([("mounted".to_owned(), false)]));
        assert_eq!(Cond::Flag("stunned".into()).ask(&walker), None);
        assert_eq!(Cond::Sees("door".into()).ask(&walker), None);
        assert_eq!(Cond::Month(10).ask(&walker), None);
    }

    #[test]
    fn a_status_the_game_reported_is_a_fact_either_way() {
        let mut state = GameState::default();
        state.status.set("stunned", false);
        state.status.set("kneeling", true);
        let walker = walker(&state);
        assert_eq!(walker.flags.get("stunned"), Some(&false));
        assert_eq!(walker.flags.get("hidden"), None, "never reported");
        assert_eq!(walker.flags.get("invisible"), None, "never reported");
        state.status.set("invisible", false);
        let walker = super::tests::walker(&state);
        assert_eq!(walker.flags.get("invisible"), Some(&false));
        assert_eq!(walker.flags.get("mounted"), Some(&false));
        assert_eq!(walker.posture.as_deref(), Some("kneeling"));
    }

    #[test]
    fn the_level_is_the_number_in_the_label() {
        let mut state = GameState::default();
        state.character.experience.level = Some("Level 100".into());
        state.character.identity.profession = Some("Bard".into());
        let walker = walker(&state);
        assert!(Cond::LevelAtLeast(100).holds(&walker));
        assert!(Cond::Profession("Bard".into()).holds(&walker));
        assert_eq!(level_in("Level"), None);
    }

    #[test]
    fn premium_is_the_account_and_platinum_counts() {
        let mut state = GameState::default();
        state.character.identity.account = Some(AccountType::Platinum);
        let walker = walker(&state);
        assert!(Cond::Flag("premium_account".into()).holds(&walker));
        assert!(Cond::Flag("platinum".into()).holds(&walker));
        // The map's own `premium` setting is the account too, not the page.
        assert!(Cond::SettingIsSet("premium".into()).holds(&walker));
        state.character.identity.account = Some(AccountType::Normal);
        let walker = super::tests::walker(&state);
        assert_eq!(
            Cond::Flag("premium_account".into()).ask(&walker),
            Some(false)
        );
        assert_eq!(
            Cond::SettingIsSet("premium".into()).ask(&walker),
            Some(false)
        );
        let unsaid = super::tests::walker(&GameState::default());
        assert_eq!(
            Cond::SettingIsSet("premium".into()).ask(&unsaid),
            Some(false)
        );
    }

    #[test]
    fn the_travel_settings_and_the_memories() {
        let mut settings = TravelSettings::default();
        settings.set("ice_mode", Some("wait")).expect("a choice");
        let memories = BTreeMap::from([("duskruin_origin".to_owned(), "228".to_owned())]);
        let walker = walker_from(&GameState::default(), &settings, &memories);
        assert!(Cond::Setting("ice_mode".into(), "wait".into()).holds(&walker));
        assert!(Cond::Remembered("duskruin_origin".into(), "228".into()).holds(&walker));
    }

    #[test]
    fn skills_and_circles_are_asked_for_by_the_names_the_map_uses() {
        let mut state = GameState::default();
        assert_eq!(
            Cond::SkillUnder("climbing".into(), 10).ask(&walker(&state)),
            None
        );
        for line in [
            "  Climbing...........................|     120      30",
            "  Major Elemental....................|              25",
        ] {
            let line = SkillLine::classify(line).expect("a skill line");
            state.character.skills.apply(&line, false);
        }
        let walker = walker(&state);
        let skills = walker.skills.as_ref().expect("listed");
        assert_eq!(skills.get("climbing"), Some(&30));
        assert_eq!(skills.get("major elemental"), Some(&25));
        // Listed, and not in the list: untrained, which is an answer.
        assert_eq!(skills.get("swimming"), Some(&0));
    }

    #[test]
    fn a_spell_is_known_by_ranks_capped_at_level_and_a_sigil_by_society() {
        let mut state = GameState::default();
        state.character.experience.level = Some("Level 10".into());
        let line = SkillLine::classify("  Major Elemental....................|              25");
        state
            .character
            .skills
            .apply(&line.expect("a skill line"), false);
        state.character.standing.society = Some(Some(Society::GuardiansOfSunfist));
        state.character.standing.society_rank = Some(4);

        let known = walker(&state).known_spells.expect("known");
        let name = |number| spell(number).expect("a spell").name.clone();
        // 504 and 511: 25 ranks, but level 10 caps them at ten.
        assert!(known.contains(&name(504)));
        assert!(!known.contains(&name(511)));
        // 9704 at rank 4; 9705 a rank away; 9802 within rank 4 and another
        // society's.
        assert!(known.contains("Sigil of Resolve"));
        assert!(!known.contains(&name(9705)));
        assert!(!known.contains(&name(9802)));
    }

    fn gauge(current: i32) -> Vital {
        Vital {
            percent: 0,
            current: Some(current),
            max: Some(100),
        }
    }

    #[test]
    fn a_known_spell_is_affordable_only_with_the_mana() {
        let mut state = GameState::default();
        state.character.experience.level = Some("Level 50".into());
        let line = SkillLine::classify("  Major Elemental....................|              25");
        state
            .character
            .skills
            .apply(&line.expect("a skill line"), false);
        let disk = spell(511).expect("a spell");
        let unpaid = walker(&state);
        assert!(unpaid.known_spells.expect("known").contains(&disk.name));
        assert_eq!(unpaid.affordable_spells, None, "no gauge seen yet");

        for id in ["stamina", "spirit"] {
            state.vitals.insert(id.into(), gauge(100));
        }
        state.vitals.insert("mana".into(), gauge(1));
        assert!(
            !walker(&state)
                .affordable_spells
                .expect("seen")
                .contains(&disk.name)
        );
        state.vitals.insert("mana".into(), gauge(100));
        assert!(
            walker(&state)
                .affordable_spells
                .expect("seen")
                .contains(&disk.name)
        );
    }

    /// Spirit must be left with one to spare: the last spirit kills.
    #[test]
    fn the_last_spirit_is_not_spent() {
        let mut state = GameState::default();
        state.character.experience.level = Some("Level 50".into());
        let line = SkillLine::classify("  Climbing...........................|     120      30");
        state
            .character
            .skills
            .apply(&line.expect("a skill line"), false);
        state.character.standing.society = Some(Some(Society::CouncilOfLight));
        state.character.standing.society_rank = Some(20);
        let healing = spell(9915).expect("a spell");
        assert_eq!(healing.spirit, Some(2), "the fixture: Sign of Healing");
        for id in ["mana", "stamina"] {
            state.vitals.insert(id.into(), gauge(100));
        }
        state.vitals.insert("spirit".into(), gauge(2));
        assert!(
            !walker(&state)
                .affordable_spells
                .expect("seen")
                .contains(&healing.name)
        );
        state.vitals.insert("spirit".into(), gauge(3));
        assert!(
            walker(&state)
                .affordable_spells
                .expect("seen")
                .contains(&healing.name)
        );
    }

    #[test]
    fn in_no_society_is_an_answer_and_not_told_is_not() {
        let mut state = GameState::default();
        let asked = Cond::Society("Order of Voln".into());
        assert_eq!(asked.ask(&walker(&state)), None);
        state.character.standing.society = Some(None);
        state.character.standing.citizenship = Some(Some("Wehnimer's Landing".into()));
        let walker = walker(&state);
        assert_eq!(asked.ask(&walker), Some(false));
        assert!(Cond::Citizenship("Wehnimer's Landing".into()).holds(&walker));
    }

    /// In play the inventory snapshot is never asked for; what is worn comes
    /// from the `inv` list the login sends.
    #[test]
    fn worn_is_read_from_the_worn_list_without_a_snapshot() {
        let mut state = GameState::default();
        let mut parser = hydra_protocol::Parser::new();
        let wire = concat!(
            "<clearStream id='inv' ifClosed=''/><pushStream id='inv'/>Your worn items are:\n",
            "  a <a exist=\"2376165\" noun=\"keyring\">brass keyring</a>\n",
            "  a <a exist=\"2376163\" noun=\"locket\">tarnished silver locket</a>\n",
            "<popStream/><prompt time=\"1\">&gt;</prompt>\n",
        );
        for frame in parser.push_bytes(wire.as_bytes()) {
            state.apply(&frame);
        }
        let walker = walker(&state);
        assert!(Cond::WearingNoun("keyring".into()).holds(&walker));
        assert!(Cond::Wearing("brass keyring".into()).holds(&walker));
        assert!(
            Cond::Wearing("silver locket".into()).holds(&walker),
            "{:?}",
            walker.worn
        );
        assert_eq!(Cond::WearingNoun("cloak".into()).ask(&walker), Some(false));
    }

    #[test]
    fn worn_is_what_is_worn_on_the_player_and_nothing_else() {
        let mut state = GameState::default();
        let asked = Cond::WearingNoun("keyring".into());
        assert_eq!(asked.ask(&walker(&state)), None, "no inventory yet");
        let item =
            |id: &str, relation: &str, parent: &str, adjective: &str, noun: &str| InventoryItem {
                id: id.into(),
                relation: relation.into(),
                parent: parent.into(),
                article: "a".into(),
                adjective: adjective.into(),
                noun: noun.into(),
                ..InventoryItem::default()
            };
        let items = [
            item("1", "worn", "player", "brass", "keyring"),
            item("2", "worn", "player", "dark", "cloak"),
            // A key in the cloak is carried, and is not worn...
            item("3", "in", "2", "iron", "key"),
            // ...and neither is what is on the player some other way.
            item("4", "in", "player", "plain", "gift"),
        ];
        state
            .inventory_snapshot
            .apply_snapshot("7", &items, &[], None);
        let walker = walker(&state);
        assert!(asked.holds(&walker));
        assert!(Cond::Wearing("brass keyring".into()).holds(&walker));
        assert_eq!(Cond::WearingNoun("key".into()).ask(&walker), Some(false));
        assert_eq!(Cond::WearingNoun("gift".into()).ask(&walker), Some(false));
    }

    #[test]
    fn a_month_from_the_clock() {
        // 2026-10-03 12:00 UTC, the last second of September, New Year's Day.
        assert_eq!(month_of(1_791_028_800), 10);
        assert_eq!(month_of(1_790_812_799), 9);
        assert_eq!(month_of(1_767_225_600), 1);
        assert_eq!(month_of(0), 1);
    }
}
