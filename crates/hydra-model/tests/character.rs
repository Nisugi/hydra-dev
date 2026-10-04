//! Stats, skills and known spells: the commands that reveal them, as real
//! captures, through the parser into the model; then the rules.
//!
//! Fixtures from `hydra-protocol/tests/fixtures` (provenance in its
//! `FIXTURES.md`): `character_info.xml` (`info`), `character_skills.xml`
//! (`skills full`), `spells_known.xml` (the login's `Spells` list).

use hydra_model::{GameState, SkillKind, StatKind, StatValue};
use hydra_protocol::Parser;

fn fold(wire: &str) -> GameState {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    for line in wire.lines() {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    state
}

#[expect(
    clippy::expect_used,
    reason = "a file that cannot be read must fail the test, not parse as nothing"
)]
fn fixture(name: &str) -> GameState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures")
        .join(name);
    fold(&std::fs::read_to_string(path).expect("the file is read"))
}

#[allow(clippy::unnecessary_wraps)] // compared against the model's `Option` columns
const fn value(value: i16, bonus: i16) -> Option<StatValue> {
    Some(StatValue { value, bonus })
}

mod golden {
    use super::*;

    #[test]
    fn info_gives_all_ten_stats() {
        let character = fixture("character_info.xml").character;
        assert_eq!(character.stats.len(), 10);
        let strength = character.stats[&StatKind::Strength];
        assert_eq!(strength.ascended, value(115, 32));
        assert_eq!(strength.enhanced, value(115, 32));
        assert_eq!(strength.normal, None, "`info` has no normal column");
        assert!(!strength.enhanced_is_bolded);
    }

    #[test]
    fn a_bolded_stat_is_enhanced() {
        let character = fixture("character_info.xml").character;
        let intuition = character.stats[&StatKind::Intuition];
        assert_eq!(intuition.ascended, value(98, 24));
        assert_eq!(intuition.enhanced, value(106, 28));
        assert!(intuition.enhanced_is_bolded, "the wire bolded 106 (28)");
        assert_eq!(intuition.effective(), value(106, 28));
    }

    #[test]
    fn info_says_who_the_character_is() {
        let identity = fixture("character_info.xml").character.identity;
        assert_eq!(identity.race.as_deref(), Some("Half-Elf"));
        assert_eq!(identity.profession.as_deref(), Some("Ranger"), "not `Hero`");
        assert_eq!(identity.gender.as_deref(), Some("Male"));
        assert_eq!(identity.age, Some(36));
    }

    #[test]
    fn skills_gives_ranks_bonus_and_enhancement() {
        let skills = fixture("character_skills.xml").character.skills;
        let survival = skills.get(SkillKind::Survival).copied().unwrap_or_default();
        assert_eq!((survival.bonus, survival.ranks), (Some(403), Some(303)));
        assert!(!survival.enhanced);
        let summoning = skills
            .get(SkillKind::SpiritualLoreSummoning)
            .copied()
            .unwrap_or_default();
        assert_eq!((summoning.bonus, summoning.ranks), (Some(10), Some(2)));
        assert!(summoning.enhanced);
        assert_eq!(skills.ranks(SkillKind::ArmorUse), Some(0), "listed at 0");
    }

    #[test]
    fn skills_gives_the_spell_circles() {
        let skills = fixture("character_skills.xml").character.skills;
        assert_eq!(skills.circle("Minor Spiritual"), Some(40));
        assert_eq!(skills.circle("Ranger"), Some(162));
        assert_eq!(skills.known_count(), 46);
    }

    #[test]
    fn the_spells_list_by_number_and_circle() {
        let spells = fixture("spells_known.xml").known_spells;
        let warding = spells.get(101).cloned();
        assert_eq!(
            warding.as_ref().map(|s| s.name.as_str()),
            Some("Spirit Warding I")
        );
        assert_eq!(
            warding.and_then(|s| s.circle).as_deref(),
            Some("Minor Spiritual")
        );
        assert_eq!(spells.knows(101), Some(true));
        assert_eq!(spells.knows(1), Some(false), "the list was sent");
    }
}

const INFO: &str = "Name: <a exist=\"-1\" noun=\"Ashryn\">Ashryn</a> Race: Half-Elf  Profession: Ranger\n\
Gender: Male    Age: 36    Expr: 43,904,921    Level:  100\n\
    Strength (STR):   110 (30)    ...  115 (32)    ...  115 (32)\n\
<prompt time=\"1\">&gt;</prompt>";

#[test]
fn info_full_gives_the_normal_column() {
    let strength = fold(INFO).character.stats[&StatKind::Strength];
    assert_eq!(strength.normal, value(110, 30));
}

#[test]
fn info_after_info_full_keeps_the_normal_column() {
    let state = fold(&format!(
        "{INFO}\nName: Ashryn Race: Half-Elf  Profession: Ranger\n\
    Strength (STR):   116 (33)    ...  116 (33)\n\
<prompt time=\"2\">&gt;</prompt>"
    ));
    let strength = state.character.stats[&StatKind::Strength];
    assert_eq!(strength.normal, value(110, 30), "not forgotten");
    assert_eq!(strength.ascended, value(116, 33));
}

#[test]
fn a_report_is_read_only_when_its_prompt_closes_it() {
    let open = INFO.rsplit_once('\n').map_or(INFO, |(before, _)| before);
    assert!(fold(open).character.stats.is_empty());
}

#[test]
fn a_stat_line_without_the_header_is_no_report() {
    let state = fold("    Strength (STR):   1 (1)    ...  1 (1)\n<prompt time=\"1\">&gt;</prompt>");
    assert!(state.character.stats.is_empty());
}

#[test]
fn a_name_that_disagrees_with_its_code_is_no_stat() {
    let state = fold(
        "Name: A Race: Human  Profession: Rogue\n\
    Strength (INT):   1 (1)    ...  1 (1)\n<prompt time=\"1\">&gt;</prompt>",
    );
    assert!(state.character.stats.is_empty());
}

#[test]
fn a_skills_table_cut_off_is_not_read() {
    let state = fold(
        "<a exist=\"-1\" noun=\"A\">Ashryn</a> (at level 100), your current skill bonuses and ranks (including all modifiers) are:\n\
  Survival...........................|     403     303\n<prompt time=\"1\">&gt;</prompt>",
    );
    assert_eq!(state.character.skills.get(SkillKind::Survival), None);
}

#[test]
fn spells_are_unknown_until_the_list_comes() {
    assert_eq!(GameState::default().known_spells.knows(101), None);
}
