//! A typed line as a cast asked for: a spell number the table has, or one of
//! the character's spell aliases; then, if given, a target; then, if given,
//! how many casts.
//!
//! - `901`: the spell alone.
//! - `901 kobold`, `901 second kobold`: at a target, in the game's words.
//! - `901 kobold 3`: three casts; `101 3`, three casts at no target.
//! - `zap kobold`: the same, `zap` an alias.
//!
//! Any other line is not a cast, and goes on as typed: a number that is no
//! spell (`1234`), a word that is no alias.

use crate::settings::CasterSettings;

/// A cast asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The spell.
    pub spell: u16,
    /// What it is cast at, in the words typed.
    pub target: Option<String>,
    /// How many casts at once.
    pub count: Option<u32>,
    /// The alias it was typed by, lower case.
    pub alias: Option<String>,
}

/// `line` as a cast asked for, by `settings`' aliases; `None` when it is not
/// one.
#[must_use]
pub fn request(line: &str, settings: &CasterSettings) -> Option<Request> {
    let mut words = line.split_whitespace();
    let first = words.next()?;
    let (spell, alias) =
        if (3..=4).contains(&first.len()) && first.chars().all(|letter| letter.is_ascii_digit()) {
            let number = first.parse::<u16>().ok()?;
            hydra_model::spell(number)?;
            (number, None)
        } else {
            let alias = first.to_lowercase();
            let number = *settings.aliases.get(&alias)?;
            (number, Some(alias))
        };
    let mut rest: Vec<&str> = words.collect();
    // A number last is how many casts.
    let count = rest
        .last()
        .filter(|word| word.chars().all(|letter| letter.is_ascii_digit()))
        .and_then(|word| word.parse::<u32>().ok())
        .filter(|count| *count > 0);
    if count.is_some() {
        rest.pop();
    }
    let target = (!rest.is_empty()).then(|| rest.join(" "));
    Some(Request {
        spell,
        target,
        count,
        alias,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(spell: u16, target: Option<&str>, count: Option<u32>, alias: Option<&str>) -> Request {
        Request {
            spell,
            target: target.map(str::to_owned),
            count,
            alias: alias.map(str::to_owned),
        }
    }

    #[test]
    fn each_shape_of_a_typed_cast() {
        let mut settings = CasterSettings::default();
        settings.alias("901", "zap").unwrap();
        assert_eq!(
            request("901", &settings),
            Some(asked(901, None, None, None))
        );
        assert_eq!(
            request("901 kobold", &settings),
            Some(asked(901, Some("kobold"), None, None))
        );
        assert_eq!(
            request("901 second kobold 3", &settings),
            Some(asked(901, Some("second kobold"), Some(3), None))
        );
        assert_eq!(
            request("101 3", &settings),
            Some(asked(101, None, Some(3), None))
        );
        assert_eq!(
            request("ZAP kobold", &settings),
            Some(asked(901, Some("kobold"), None, Some("zap")))
        );
        assert_eq!(
            request("9705", &settings),
            Some(asked(9705, None, None, None)),
            "a society power: four digits"
        );
    }

    #[test]
    fn what_is_not_a_cast_goes_on_as_typed() {
        let settings = CasterSettings::default();
        for line in [
            "",
            "look",
            "zap kobold",
            "1234",
            "12",
            "90",
            "901x",
            "inc 901",
        ] {
            assert_eq!(request(line, &settings), None, "{line:?}");
        }
    }
}
