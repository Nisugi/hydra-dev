//! The spell table's duration expressions, evaluated.

use hydra_model::spells::expr::{Name, Value, evaluate};
use hydra_model::spells::{Duration, all};

/// A character with 30 ranks in every list, level 60, society rank 10,
/// every spell known and none active.
fn someone(name: &Name) -> Option<Value> {
    match name {
        Name::Path(module, _) if module == "Spells" || module == "Skills" => Some(Value::Int(30)),
        Name::Path(module, method) if module == "Stats" && method == "level" => {
            Some(Value::Int(60))
        }
        Name::Path(module, method) if module == "Society" && method == "rank" => {
            Some(Value::Int(10))
        }
        Name::Spell(_, method) if method == "known?" => Some(Value::Bool(true)),
        Name::Spell(_, method) if method == "active?" => Some(Value::Bool(false)),
        Name::Spell(_, method) if method == "timeleft" => Some(Value::Num(0.0)),
        _ => None,
    }
}

#[test]
fn the_tables_common_shapes() {
    let at = |source: &str| evaluate(source, &someone);
    assert_eq!(
        at("(Spell[401].known? ? 120 : 20) + Spells.minorelemental"),
        Some(150.0)
    );
    assert_eq!(at("20 + Spells.minorspiritual"), Some(50.0));
    assert_eq!(at("1 + Stats.level / 6.0"), Some(11.0));
    assert_eq!(
        at("Society.rank / 6.0").map(|m| (m * 100.0).round()),
        Some(167.0)
    );
    assert_eq!(
        at("if Skills.slreligion >= 40; 480; elsif Skills.slreligion >= 20; 720; else 1440; end"),
        Some(720.0)
    );
    assert_eq!(at("[Skills.emc, 25].max.to_i"), Some(30.0));
    assert_eq!(
        at("if Spell[9010].active?; Spell[9010].timeleft; else; 5; end"),
        Some(5.0)
    );
}

/// An expression nested past what the parse allows is refused, not run
/// until the stack is out; one nested as deep as any the table writes is
/// evaluated.
#[test]
fn nesting_too_deep_is_none() {
    let nested = |depth: usize| format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
    assert_eq!(evaluate(&nested(20), &someone), Some(1.0));
    assert_eq!(evaluate(&nested(10_000), &someone), None);
    assert_eq!(
        evaluate(&format!("{}1", "-".repeat(10_000)), &someone),
        None
    );
    assert_eq!(
        evaluate(&format!("{}1", "1 ? ".repeat(10_000)), &someone),
        None
    );
}

#[test]
fn what_it_does_not_know_is_none_never_a_guess() {
    let at = |source: &str| evaluate(source, &someone);
    assert_eq!(at("Spellsong.timeleft"), None, "a name nobody resolved");
    assert_eq!(
        at("s = Spell['Core Tap']; s.timeleft"),
        None,
        "an assignment"
    );
    assert_eq!(at("history.find { |l| l =~ /x/ }"), None, "a block");
    assert_eq!(at("20 +"), None, "cut short");
    assert_eq!(at("1 / 0"), None);
}

#[test]
fn most_derived_durations_evaluate_and_the_rest_are_named() {
    let derived: Vec<(u16, &str)> = all()
        .flat_map(|s| s.durations.iter().map(move |(_, d)| (s.number, d)))
        .filter_map(|(n, d)| match d {
            Duration::Derived(source) => Some((n, source.as_str())),
            _ => None,
        })
        .collect();
    let evaluated = derived
        .iter()
        .filter(|(_, source)| evaluate(source, &someone).is_some())
        .count();
    // MEASURED: all 120 of the table's derived durations parse
    // and evaluate. The table's extractor had already filed the others --
    // `Spellsong.timeleft`, `CMan`, a scrollback scrape -- as unknown (40),
    // and those stay unevaluated. A drop here is the parser losing a shape.
    assert_eq!(derived.len(), 120);
    assert_eq!(evaluated, 120);
}

/// Whole numbers divide as the expressions mean them to: 55 / 4 is 13, not
/// 13.75; a float on either side keeps the fraction.
#[test]
fn whole_numbers_divide_to_a_whole_number() {
    let at = |source: &str| evaluate(source, &someone);
    assert_eq!(at("55 / 4"), Some(13.0));
    assert_eq!(at("Spells.wizard / 4"), Some(7.0));
    assert_eq!(at("55 / 4.0"), Some(13.75));
    assert_eq!(at("55.to_f / 4"), Some(13.75));
    assert_eq!(at("-7 / 2"), Some(-4.0), "floored, as Ruby does");
    assert_eq!(at("7 / -2"), Some(-4.0));
    assert_eq!(at("6 / -2"), Some(-3.0));
    assert_eq!(at("1 / 0"), None);
    assert_eq!(at("[Spells.wizard, 7].min / 2"), Some(3.0));
    assert_eq!(at("(Spells.wizard / 4.0).floor / 2"), Some(3.0));
}
