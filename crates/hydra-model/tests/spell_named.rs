//! The spell table by name: the index answers as a scan of every spell
//! would, for every name it has, in any case, and for one it has not.

use hydra_model::spells::{all, spell_named};

#[test]
fn every_name_finds_its_spell_as_a_scan_would() {
    let mut names: Vec<&str> = all().map(|spell| spell.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert!(names.len() > 400, "{} names", names.len());
    for name in names {
        let scanned = all()
            .find(|spell| spell.name.eq_ignore_ascii_case(name))
            .map(|spell| spell.number);
        assert_eq!(spell_named(name).map(|s| s.number), scanned, "{name}");
        assert_eq!(
            spell_named(&format!("  {}  ", name.to_uppercase())).map(|s| s.number),
            scanned,
            "{name}, in any case, trimmed"
        );
    }
    assert!(spell_named("a spell no table has").is_none());
}
