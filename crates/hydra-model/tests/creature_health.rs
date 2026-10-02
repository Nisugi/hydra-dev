//! `<crtrStatus health= maxhealth=>`: the game's own answer to a question
//! Cena was inferring.
//!
//! Both attributes fell into `CreatureStatus::unknown` -- the map that means
//! "the game added a flag since this table was cut". Meanwhile the registry
//! estimated the same number from a bestiary template and a damage tally,
//! which is what a combat tracker had to do before the game reported hit
//! points at all.
//!
//! MEASURED over the author's September logs: health appears in 2 files of
//! 127, both 2026-09-19 or later, and in **zero** older ones -- including a
//! session carrying 11,414 `<crtrStatus>` tags and none. The same creature
//! appears 236 times without it and 7 times with, so it is a protocol
//! feature that turned on, not a property of particular creatures.

// `Classification` is deliberately not re-exported from the crate root: it
// collides with `gameobj::Classification` (`lib.rs:49-50`).
use hydra_model::CreatureStatus;
use hydra_model::state::creature::status::{Classification, Status};

/// Real rows, verbatim from the author's 2026-09-19 and 2026-09-20 logs.
mod wire {
    /// A hostile creature at full health.
    pub const HEALTHY: &[(&str, &str)] = &[
        ("health", "360"),
        ("maxhealth", "360"),
        ("hostile", "1"),
        ("ascended", "1"),
    ];
    /// The same shape, nearly dead: `health="30" maxhealth="600"`.
    pub const WOUNDED: &[(&str, &str)] = &[
        ("health", "30"),
        ("maxhealth", "600"),
        ("hostile", "1"),
        ("ascended", "1"),
    ];
    /// A DEAD creature: health goes negative. Verbatim from the log.
    pub const DEAD: &[(&str, &str)] = &[
        ("health", "-10"),
        ("maxhealth", "360"),
        ("hostile", "1"),
        ("dead", "1"),
        ("prone", "1"),
    ];
    /// A non-hostile NPC with no HP model at all.
    pub const NO_MODEL: &[(&str, &str)] = &[("health", "0"), ("maxhealth", "0"), ("flying", "1")];
    /// The jeweler Etaenia: non-hostile, and yet she HAS hit points.
    pub const SHOPKEEPER: &[(&str, &str)] =
        &[("health", "240"), ("maxhealth", "240"), ("inferior", "1")];
}

fn status(attrs: &[(&str, &str)]) -> CreatureStatus {
    CreatureStatus::from_attrs("-285052", attrs.iter().copied())
}

#[test]
fn hit_points_are_typed_rather_than_unknown() {
    // The defect. `health` and `maxhealth` landed in the bag meaning "we do
    // not recognise this flag", which is where a real-time health feed is
    // least likely to be noticed.
    let s = status(wire::WOUNDED);
    assert_eq!(s.health, Some(30));
    assert_eq!(s.max_health, Some(600));
    assert!(
        s.unknown.is_empty(),
        "nothing left in the unrecognised bag: {:?}",
        s.unknown
    );
}

#[test]
fn hit_points_are_absolute_not_a_percentage() {
    let s = status(wire::WOUNDED);
    assert_eq!(s.health_percent(), Some(5), "30 of 600 is 5%");
    assert_eq!(status(wire::HEALTHY).health_percent(), Some(100));
}

#[test]
fn a_health_of_zero_is_a_value_not_an_absent_flag() {
    // The ordering hazard: `<crtrStatus>` treats `x="0"` as "flag off", and
    // applying that rule to `health="0"` would read a dead creature as
    // "the health flag is not set" and drop the number.
    let s = status(wire::NO_MODEL);
    assert_eq!(s.health, Some(0), "stated, and zero");
    assert_eq!(s.max_health, Some(0));
    assert!(s.is(Status::Flying), "flags still parse");
}

#[test]
fn a_dead_creature_has_negative_health() {
    // **The field must be SIGNED.** An unsigned version failed to parse this
    // and silently reported `None`, so a creature flagged `dead` carried no
    // health information at all -- the opposite of what the row states.
    //
    // Found by driving a real log: the unsigned code reported 327 of 331
    // hostile rows carrying health where raw `grep` counted 331. The four it
    // lost were the dead ones.
    let s = status(wire::DEAD);
    assert_eq!(s.health, Some(-10));
    assert_eq!(s.max_health, Some(360));
    assert!(s.unknown.is_empty(), "not dropped: {:?}", s.unknown);
    assert!(s.is_classified(Classification::Dead));
}

#[test]
fn negative_health_reports_zero_percent_rather_than_underflowing() {
    assert_eq!(status(wire::DEAD).health_percent(), Some(0));
}

#[test]
fn a_creature_with_no_hp_model_has_no_percentage() {
    // 42 such rows in the author's logs, every one non-hostile. Reporting
    // 0% for a shopkeeper would read as "nearly dead" to a target-picker,
    // and dividing by zero would be worse.
    assert_eq!(status(wire::NO_MODEL).health_percent(), None);
}

#[test]
fn a_maxhealth_of_zero_does_not_mean_not_hostile() {
    // The author's reading holds one way -- all 42 zero-max rows are
    // non-hostile -- but it does NOT invert. The jeweler Etaenia is not
    // hostile and carries a real 240/240, so "no HP model" and "not a
    // combatant" are different facts and only the first is what 0 states.
    let jeweler = status(wire::SHOPKEEPER);
    assert!(!jeweler.is_classified(Classification::Hostile));
    assert_eq!(jeweler.health_percent(), Some(100));
}

#[test]
fn unstated_hit_points_stay_none() {
    // §5.2: most of the corpus predates this feature entirely, so "the
    // server did not say" has to survive as its own answer.
    let s = status(&[("hostile", "1"), ("stunned", "1")]);
    assert_eq!((s.health, s.max_health), (None, None));
    assert_eq!(s.health_percent(), None);
}

/// The registry: the server's number outranks the estimate, and the tally we
/// keep becomes a check on the combat parser instead.
mod registry {
    use super::*;
    use hydra_model::CreatureInstance;

    fn creature() -> CreatureInstance {
        CreatureInstance::new(-285_052, None, "an ashen orc", None)
    }

    #[test]
    fn stated_hit_points_outrank_the_bestiary_estimate() {
        let mut c = creature();
        let inferred_max = c.max_hp();
        c.sync_crtr_status(&status(wire::WOUNDED), None);
        assert_eq!(c.max_hp(), 600, "the server's number, not the template's");
        assert_eq!(c.current_hp(), 30);
        assert!(c.hp_is_stated());
        assert_ne!(
            inferred_max, 600,
            "guard: the template disagreed, so this proves the override"
        );
    }

    #[test]
    fn an_unreported_creature_still_uses_the_tally() {
        // The inference is not removed -- it is right for every creature the
        // server says nothing about, which is most of them before 2026-09-19.
        let mut c = creature();
        c.add_damage(50);
        assert!(!c.hp_is_stated());
        assert_eq!(c.current_hp(), c.max_hp() - 50);
    }

    /// A creature the bestiary does not know and the game states no health
    /// for has a guessed maximum: damage counted past the guess is not its
    /// death. One the bestiary knows still dies by the tally.
    #[test]
    fn a_guessed_maximum_never_reads_a_creature_dead() {
        let mut unknown = CreatureInstance::new(-1, None, "a thing nobody has listed", None);
        assert!(!unknown.has_template(), "guard: the bestiary lacks it");
        unknown.add_damage(100_000);
        assert_eq!(unknown.current_hp(), 0, "the tally is what it is");
        assert!(!unknown.dead(), "and no verdict on a guess");
        assert!(unknown.valid_target(), "it is still fought");
        assert!(!unknown.corpse(), "and not looted");

        let mut known = CreatureInstance::new(-2, Some("troll"), "cave troll", None);
        assert!(known.has_template(), "guard: the bestiary has the troll");
        known.add_damage(100_000);
        assert!(known.dead());
        assert!(!known.valid_target());
    }

    #[test]
    fn a_creature_with_no_hp_model_falls_back_to_the_template() {
        // `maxhealth="0"` is not an answer, so it must not become the max --
        // dividing by it, or reporting a shopkeeper at 0 HP, are both wrong.
        let mut c = creature();
        c.sync_crtr_status(&status(wire::NO_MODEL), None);
        assert!(c.max_hp() > 0, "0 is not a usable maximum");
        assert!(!c.hp_is_stated());
    }

    #[test]
    fn hit_points_persist_across_a_frame_that_omits_them() {
        // Unlike the flags, which the tag re-sends in full every time, an
        // omitted `health=` says nothing rather than "zero".
        let mut c = creature();
        c.sync_crtr_status(&status(wire::WOUNDED), None);
        c.sync_crtr_status(&status(&[("hostile", "1")]), None);
        assert_eq!(c.stated_health(), Some(30), "the last statement stands");
        assert_eq!(c.current_hp(), 30);
    }

    #[test]
    fn agreement_between_our_tally_and_the_server_is_zero() {
        // The author's design: the tally stops being the HP source and
        // becomes a check on the combat parser.
        let mut c = creature();
        c.sync_crtr_status(&status(wire::WOUNDED), None);
        c.add_damage(570); // 600 - 30
        assert_eq!(c.damage_discrepancy(), Some(0));
    }

    #[test]
    fn missed_damage_shows_up_as_a_negative_discrepancy() {
        // The case worth surfacing: the creature lost health we never saw,
        // so the combat parser missed a line -- or another hunter landed one.
        let mut c = creature();
        c.sync_crtr_status(&status(wire::WOUNDED), None);
        c.add_damage(100);
        assert_eq!(
            c.damage_discrepancy(),
            Some(-470),
            "it lost 570 and we counted 100"
        );
    }

    #[test]
    fn a_dead_creature_reconciles_past_zero() {
        // It took 370 to bring a 360-HP creature to -10, and the check has
        // to agree: an unsigned subtraction would saturate at 360 and report
        // a phantom 10 points of overcounting on every kill.
        let mut c = creature();
        c.sync_crtr_status(&status(wire::DEAD), None);
        c.add_damage(370);
        assert_eq!(c.damage_discrepancy(), Some(0));
        assert_eq!(c.stated_health(), Some(-10), "the sign survives");
        assert_eq!(c.current_hp(), 0, "but it has no hit points left");
    }

    #[test]
    fn overcounted_damage_shows_up_as_a_positive_discrepancy() {
        let mut c = creature();
        c.sync_crtr_status(&status(wire::HEALTHY), None);
        c.add_damage(25);
        assert_eq!(
            c.damage_discrepancy(),
            Some(25),
            "we counted 25 against a creature at full health"
        );
    }

    #[test]
    fn there_is_nothing_to_reconcile_without_a_stated_hp() {
        let mut c = creature();
        c.add_damage(100);
        assert_eq!(c.damage_discrepancy(), None, "no server number to check");

        c.sync_crtr_status(&status(wire::NO_MODEL), None);
        assert_eq!(c.damage_discrepancy(), None, "and 0 max is not a number");
    }
}

/// **The feed owns the fact; combat tracking owns the detail.**
///
/// `<crtrStatus>` is a binary switch: it says a creature *is* stunned and
/// never says for how long. The duration comes from elsewhere -- the crit
/// table knows a stun's rounds, some statuses have fixed durations
/// (`StatusName::duration`), and others are message-driven.
///
/// > **AUTHOR, 2026-09-20:** *"while crtrStatus gives us status now, Combat
/// > Tracking can give us more detail about that status."*
///
/// The ordering that matters, and the one these tests pin:
///
/// > **AUTHOR, 2026-09-20:** *"if they had stun and then we get a crtrStatus
/// > without stun, then they are no longer stunned regardless of any timer."*
///
/// An estimate can never outlive the fact. The server is the authority on
/// *whether*, so a tag that omits the flag retires the estimate however much
/// time it had left -- a creature that shook off a stun early is a creature
/// that will act, and a stale timer would say otherwise.
mod estimates_never_outlive_the_feed {
    use super::*;
    use hydra_model::StatusName;
    use hydra_model::state::creatures::CreatureInstance;

    /// A stunned creature, as the tag states it.
    const STUNNED: &[(&str, &str)] = &[("hostile", "1"), ("stunned", "1")];
    /// The same creature, one tag later, no longer stunned.
    const NOT_STUNNED: &[(&str, &str)] = &[("hostile", "1")];

    fn stunned_with_estimate(rounds: u16, at: u32) -> CreatureInstance {
        let mut c = CreatureInstance::new(-285_052, None, "an ashen orc", Some(at));
        c.sync_crtr_status(&status(STUNNED), Some(at));
        c.add_stun_estimate(rounds, Some(at));
        c
    }

    #[test]
    fn the_crit_supplies_a_duration_the_tag_never_carries() {
        // 4 rounds at STUN_ROUND_SECONDS=5 is 20 seconds from the blow.
        let c = stunned_with_estimate(4, 100);
        assert!(c.has_status(StatusName::Stunned, Some(100)));
        assert_eq!(c.stun_rounds(Some(100)), Some(4));
        assert_eq!(c.stunned_for(Some(110)), 10, "ten seconds still to run");
    }

    #[test]
    fn a_tag_without_the_flag_retires_an_unexpired_estimate() {
        // THE RULE. The estimate said ten more seconds; the server says the
        // creature is not stunned. The server wins.
        let mut c = stunned_with_estimate(4, 100);
        assert_eq!(c.stunned_for(Some(110)), 10, "guard: still running");

        c.sync_crtr_status(&status(NOT_STUNNED), Some(110));

        assert!(!c.has_status(StatusName::Stunned, Some(110)));
        assert_eq!(c.stun_rounds(Some(110)), None, "the estimate retired");
        assert_eq!(c.stunned_for(Some(110)), 0);
    }

    #[test]
    fn the_estimate_does_not_revive_when_the_flag_returns() {
        // A fresh stun needs a fresh crit. Without one there is no duration
        // to report -- the flag is true and the rounds are unknown, which is
        // the honest answer rather than the retired estimate's leftovers.
        let mut c = stunned_with_estimate(4, 100);
        c.sync_crtr_status(&status(NOT_STUNNED), Some(110));
        c.sync_crtr_status(&status(STUNNED), Some(111));

        assert!(c.has_status(StatusName::Stunned, Some(111)));
        assert_eq!(
            c.stun_rounds(Some(111)),
            None,
            "stunned again, and we do not know for how long"
        );
    }

    #[test]
    fn an_estimate_is_inert_while_the_feed_says_not_stunned() {
        // The guard runs the other way too: an estimate recorded against a
        // creature the tag says is fine reports nothing, rather than
        // asserting a stun the server never confirmed.
        let mut c = CreatureInstance::new(-285_052, None, "an ashen orc", Some(100));
        c.sync_crtr_status(&status(NOT_STUNNED), Some(100));
        c.add_stun_estimate(4, Some(100));
        assert_eq!(c.stun_rounds(Some(101)), None);
        assert_eq!(c.stunned_for(Some(101)), 0);
    }

    /// The crate review of 2026-10-01, MO-D-1: the crit table's 999 means
    /// "stunned, for how long unsaid", and was applied as 999 rounds:
    /// `stunned_for` said about 83 minutes. Stunned, with no estimate.
    #[test]
    fn a_stun_of_unknown_length_is_stunned_with_no_estimate() {
        let c = stunned_with_estimate(hydra_model::crit::STUN_UNKNOWN, 100);
        assert!(c.has_status(StatusName::Stunned, Some(100)));
        assert_eq!(c.stun_rounds(Some(100)), None, "for how long is unknown");
        assert_eq!(c.stunned_for(Some(110)), 0);
    }

    #[test]
    fn a_second_crit_extends_a_stun_but_never_shortens_it() {
        // Two blows land; the longer estimate stands. Shortening on the
        // second would predict the creature acting while it is still stunned.
        let mut c = stunned_with_estimate(4, 100); // until 120
        c.add_stun_estimate(1, Some(100)); // would be until 105
        assert_eq!(c.stun_rounds(Some(100)), Some(4), "the longer one holds");
        c.add_stun_estimate(6, Some(100)); // until 130
        assert_eq!(c.stun_rounds(Some(100)), Some(6), "a longer one replaces");
    }

    #[test]
    fn a_stun_break_message_retires_the_estimate_too() {
        // The same rule from the other side. Durations are an estimate and
        // things shorten them -- resistances, and creatures with stun breaks.
        //
        // > **AUTHOR, 2026-09-20:** *"There are things that reduce stun
        // > durations, creatures have stun breaks, etc. but a stun break
        // > would be caught by the combat tracker if we have the def for
        // > it."*
        //
        // We have 11 of them: `combat_effects.tsv:263-273`, `status stunned
        // remove`, covering "shakes off the stun", "regains its composure",
        // "is no longer stunned" and the rest. They route through
        // `remove_status`, which is the same door the tag uses -- so a break
        // retires the crit's estimate exactly as a tag omitting the flag
        // does, and neither path can leave a timer running past the fact.
        let mut c = stunned_with_estimate(4, 100);
        assert_eq!(c.stunned_for(Some(105)), 15, "guard: fifteen left");

        c.remove_status(StatusName::Stunned);

        assert!(!c.has_status(StatusName::Stunned, Some(105)));
        assert_eq!(c.stun_rounds(Some(105)), None);
        assert_eq!(c.stunned_for(Some(105)), 0);
    }

    #[test]
    fn the_tag_only_reconciles_the_flags_it_can_carry() {
        // `<crtrStatus>` is a full snapshot of ITS OWN vocabulary and silent
        // on everything else. Blind, poisoned and the other message-driven
        // effects never appear in it, so a tag omitting them says nothing --
        // clearing them here would wipe a real status on every tag.
        let mut c = CreatureInstance::new(-285_052, None, "an ashen orc", Some(100));
        c.add_status(StatusName::Blind, Some(100), None);
        c.sync_crtr_status(&status(NOT_STUNNED), Some(101));
        assert!(
            c.has_status(StatusName::Blind, Some(101)),
            "a message-driven status survives a tag that cannot mention it"
        );
    }
}
