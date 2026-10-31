//! The creatures whose searches count toward ascension gemstones and dust,
//! from the list kept in `data/ascension.txt`: the grounds' own, and the
//! Onslaught's invaders apart, since whether those count is not settled.

/// The list as the crate carries it.
const LIST: &str = include_str!("../data/ascension.txt");

/// Where a listed creature belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    /// One of the ascension hunting grounds' own.
    Grounds,
    /// An Empyrean Onslaught invader.
    Onslaught,
}

/// Whether a creature named `name` in a search line is on the list, and
/// where it belongs. The listed words must appear whole in the name.
#[must_use]
pub fn listed(name: &str) -> Option<Listing> {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let mut section = Listing::Grounds;
    for line in LIST.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line {
            "[grounds]" => section = Listing::Grounds,
            "[onslaught]" => section = Listing::Onslaught,
            entry => {
                let entry: Vec<&str> = entry.split(' ').collect();
                if words
                    .windows(entry.len())
                    .any(|window| window.iter().zip(&entry).all(|(a, b)| a == b))
                {
                    return Some(section);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_matched_whole_word_without_the_adjective() {
        assert_eq!(listed("gigas berserker"), Some(Listing::Grounds));
        assert_eq!(
            listed("a brawny gigas shield-maiden"),
            Some(Listing::Grounds)
        );
        assert_eq!(listed("hapless charmed corsair"), Some(Listing::Grounds));
        assert_eq!(listed("sanguine ooze"), Some(Listing::Grounds));
        assert_eq!(listed("sanguine oozeling"), None, "whole words only");
        assert_eq!(listed("goliath plunderer"), Some(Listing::Onslaught));
        assert_eq!(listed("triton warden"), None);
    }

    #[test]
    fn every_line_of_the_list_is_a_heading_a_comment_or_a_name() {
        for line in LIST.lines().map(str::trim) {
            assert!(
                line.is_empty()
                    || line.starts_with('#')
                    || line == "[grounds]"
                    || line == "[onslaught]"
                    || line
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == ' ' || c == '-'),
                "{line:?}"
            );
        }
    }
}
