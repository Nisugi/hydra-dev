//! The reports named, for a window that lists them: each with the words
//! that ask for it and a line saying what it shows. Only the reports.

/// One report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What the list calls it.
    pub name: &'static str,
    /// The words after `rewards` that ask for it; none for the character's own.
    pub words: &'static str,
    /// A line on what it shows.
    pub blurb: &'static str,
}

/// Every report, in the order a list shows them.
pub const CATALOG: &[Entry] = &[
    Entry {
        name: "Login reward",
        words: "",
        blurb: "Whether today's login reward is in, and the last ten",
    },
    Entry {
        name: "Login rewards, everyone",
        words: "all",
        blurb: "Every character's latest login reward, and whether today's is in",
    },
    Entry {
        name: "Store SimuCoins",
        words: "store",
        blurb: "Each account's monthly store SimuCoins: the last claimed, the balance, and when the next is",
    },
];

impl Entry {
    /// The command line that asks for it: `rewards`, `rewards all`.
    #[must_use]
    pub fn command(&self) -> String {
        if self.words.is_empty() {
            "rewards".to_owned()
        } else {
            format!("rewards {}", self.words)
        }
    }

    /// Whether `query`'s words all appear in its name or its blurb.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let text = format!("{} {} {}", self.name, self.words, self.blurb).to_lowercase();
        query
            .split_whitespace()
            .all(|word| text.contains(&word.to_lowercase()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_asks_for_a_report_the_command_knows() {
        for entry in CATALOG {
            assert!(entry.command().starts_with("rewards"));
            assert!(entry.matches(entry.name));
        }
        assert_eq!(CATALOG[0].command(), "rewards");
        assert_eq!(CATALOG[1].command(), "rewards all");
        assert_eq!(CATALOG[2].command(), "rewards store");
    }
}
