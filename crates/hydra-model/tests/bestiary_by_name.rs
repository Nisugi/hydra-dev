//! The bestiary by display name: the index answers as a scan of every
//! creature would, for every name it has and for one it has not.

use hydra_model::state::creature::{by_name, creatures};

#[test]
fn every_name_finds_its_creatures_as_a_scan_would() {
    let mut names: Vec<&str> = creatures().map(|c| c.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert!(names.len() > 500, "{} names", names.len());
    for name in names {
        let scanned: Vec<&str> = creatures()
            .filter(|c| c.name.eq_ignore_ascii_case(name))
            .map(|c| c.id.as_str())
            .collect();
        let found: Vec<&str> = by_name(name).iter().map(|c| c.id.as_str()).collect();
        assert_eq!(found, scanned, "{name}");
        let shouted: Vec<&str> = by_name(&name.to_uppercase())
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(shouted, scanned, "{name}, in any case");
    }
    assert!(by_name("a creature no bestiary has").is_empty());
}
