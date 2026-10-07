//! A character's caster settings: the `ecaster` section of its settings
//! file (`hydra_session::settings_store`).
//!
//! - **on**: whether typed spells are cast at all; off until turned on.
//! - **options**, character-wide: channel, conserve, safety, stance, hide.
//! - **aliases**: a name typed in place of a spell number.
//! - **verbs** and **stances**, by spell number or by alias: how that spell,
//!   or that alias of it, is cast; an alias's own wins over its spell's.
//! - **hide**: the spells to hide after, while the hide option is on.
//!
//! Each change says what it did, in the words the player is told.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The stances a spell may be cast from, most offensive first.
pub const STANCES: [&str; 6] = [
    "offensive",
    "advance",
    "forward",
    "neutral",
    "guarded",
    "defensive",
];

/// The character-wide switches.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one of the caster's own switches, as the player sets it"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Channel a spell that can be channeled, cast with no verb of its own.
    pub channel: bool,
    /// Refuse a cast short of mana, or at a target that is not here.
    pub conserve: bool,
    /// Refuse an attack spell with no live target in the room.
    pub safety: bool,
    /// Cast an aimed spell from offensive, and go back to guarded after.
    pub stance: bool,
    /// Hide after a spell on the hide list.
    pub hide: bool,
}

/// How a spell is cast, when the player chose: a verb of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chosen {
    /// `cast` (or `incant`), the default.
    Cast,
    /// `channel`.
    Channel,
    /// `evoke`.
    Evoke,
}

impl Chosen {
    /// The verb `word` names.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "cast" => Some(Self::Cast),
            "channel" => Some(Self::Channel),
            "evoke" => Some(Self::Evoke),
            _ => None,
        }
    }

    /// Its word.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Cast => "cast",
            Self::Channel => "channel",
            Self::Evoke => "evoke",
        }
    }
}

/// The `ecaster` section.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CasterSettings {
    /// Typed spells are cast.
    pub on: bool,
    /// The character-wide switches.
    pub options: Options,
    /// Each alias, lower case, and its spell.
    pub aliases: BTreeMap<String, u16>,
    /// A verb by spell number or alias.
    pub verbs: BTreeMap<String, Chosen>,
    /// A stance by spell number or alias.
    pub stances: BTreeMap<String, String>,
    /// The spells to hide after.
    pub hide: BTreeSet<u16>,
}

/// `spell` as a spell number the table has, in the words a refusal uses.
fn spell(spell: &str) -> Result<u16, String> {
    spell
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|number| hydra_model::spell(*number).is_some())
        .ok_or_else(|| format!("`{spell}` is not a spell number."))
}

/// `key`, a spell number or an alias, as kept: an alias in lower case.
fn key(key: &str) -> String {
    key.trim().to_lowercase()
}

impl CasterSettings {
    /// The section's name in the settings file.
    pub const SECTION: &str = "ecaster";

    /// The verb `alias` (when typed by one) or `number` has; an alias's own
    /// first.
    #[must_use]
    pub fn verb(&self, number: u16, alias: Option<&str>) -> Option<Chosen> {
        alias
            .and_then(|alias| self.verbs.get(alias))
            .or_else(|| self.verbs.get(&number.to_string()))
            .copied()
    }

    /// The stance `alias` or `number` has; an alias's own first.
    #[must_use]
    pub fn stance(&self, number: u16, alias: Option<&str>) -> Option<&str> {
        alias
            .and_then(|alias| self.stances.get(alias))
            .or_else(|| self.stances.get(&number.to_string()))
            .map(String::as_str)
    }

    /// Typed spells are cast from now, or not.
    pub fn switch(&mut self, on: bool) -> String {
        self.on = on;
        if on {
            "Typed spells are cast.".to_owned()
        } else {
            "Typed spells are sent as typed.".to_owned()
        }
    }

    /// `name` typed casts `number`.
    ///
    /// # Errors
    ///
    /// No such spell, or a name that is not one word.
    pub fn alias(&mut self, number: &str, name: &str) -> Result<String, String> {
        let number = spell(number)?;
        let name = key(name);
        if name.is_empty()
            || !name
                .chars()
                .all(|letter| letter.is_alphanumeric() || letter == '_')
        {
            return Err("An alias is one word of letters and digits.".to_owned());
        }
        if name.chars().all(|letter| letter.is_ascii_digit()) {
            return Err("An alias is not a number: that is a spell's own.".to_owned());
        }
        Ok(match self.aliases.insert(name.clone(), number) {
            Some(was) if was != number => {
                format!("The alias {name} was spell {was}; it is now {number}.")
            }
            _ => format!("The alias {name} casts spell {number}."),
        })
    }

    /// `name` is no longer an alias.
    ///
    /// # Errors
    ///
    /// It was none.
    pub fn clear_alias(&mut self, name: &str) -> Result<String, String> {
        let name = key(name);
        self.aliases
            .remove(&name)
            .map(|_| format!("The alias {name} is taken away."))
            .ok_or_else(|| format!("There is no alias {name}."))
    }

    /// `which`, a spell number or an alias, is cast with `verb`, or as it
    /// would be (`clear`).
    ///
    /// # Errors
    ///
    /// No such spell or alias, or no such verb.
    pub fn set_verb(&mut self, which: &str, verb: &str) -> Result<String, String> {
        let which = self.which(which)?;
        if verb.eq_ignore_ascii_case("clear") {
            return Ok(match self.verbs.remove(&which) {
                Some(_) => format!("{which} is cast as it would be."),
                None => format!("{which} had no verb of its own."),
            });
        }
        let chosen = Chosen::named(verb)
            .ok_or_else(|| format!("`{verb}` is not a verb: cast, channel or evoke."))?;
        Ok(match self.verbs.insert(which.clone(), chosen) {
            Some(was) if was != chosen => {
                format!(
                    "{which} was cast with {}; it is now {}.",
                    was.word(),
                    chosen.word()
                )
            }
            _ => format!("{which} is cast with {}.", chosen.word()),
        })
    }

    /// `which` is cast from `stance`, or with none of its own (`clear`).
    ///
    /// # Errors
    ///
    /// No such spell or alias, or no such stance.
    pub fn set_stance(&mut self, which: &str, stance: &str) -> Result<String, String> {
        let which = self.which(which)?;
        if stance.eq_ignore_ascii_case("clear") {
            return Ok(match self.stances.remove(&which) {
                Some(_) => format!("{which} has no stance of its own."),
                None => format!("{which} had no stance of its own."),
            });
        }
        let stance = stance.to_ascii_lowercase();
        if !STANCES.contains(&stance.as_str()) {
            return Err(format!(
                "`{stance}` is not a stance: {}.",
                STANCES.join(", ")
            ));
        }
        Ok(match self.stances.insert(which.clone(), stance.clone()) {
            Some(was) if was != stance => {
                format!("{which} was cast from {was}; it is now cast from {stance}.")
            }
            _ => format!("{which} is cast from {stance}."),
        })
    }

    /// `number` goes onto the hide list, or off it if it was on.
    ///
    /// # Errors
    ///
    /// No such spell.
    pub fn toggle_hide(&mut self, number: &str) -> Result<String, String> {
        let number = spell(number)?;
        Ok(if self.hide.remove(&number) {
            format!("{number} is off the hide list.")
        } else {
            self.hide.insert(number);
            let note = if self.options.hide {
                ""
            } else {
                " The hide option is off: .ec set hide on."
            };
            format!("{number} is on the hide list.{note}")
        })
    }

    /// The option `name` switched `on` or off.
    ///
    /// # Errors
    ///
    /// No such option, or a value that is not on or off.
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<String, String> {
        let on = match value.to_ascii_lowercase().as_str() {
            "on" => true,
            "off" => false,
            _ => return Err(format!("`{value}` is not on or off.")),
        };
        let name = name.to_ascii_lowercase();
        let option = match name.as_str() {
            "channel" => &mut self.options.channel,
            "conserve" => &mut self.options.conserve,
            "safety" => &mut self.options.safety,
            "stance" => &mut self.options.stance,
            "hide" => &mut self.options.hide,
            _ => {
                return Err(format!(
                    "`{name}` is not an option: channel, conserve, safety, stance or hide."
                ));
            }
        };
        *option = on;
        Ok(format!("{name} is {}.", if on { "on" } else { "off" }))
    }

    /// `which` as a key: a spell number the table has, or an alias there is.
    fn which(&self, which: &str) -> Result<String, String> {
        let which = key(which);
        if self.aliases.contains_key(&which) {
            return Ok(which);
        }
        spell(&which).map(|number| number.to_string())
    }

    /// What the settings are, a line each, for `.ec help`.
    #[must_use]
    pub fn listed(&self) -> Vec<String> {
        let on = |on: bool| if on { "on" } else { "off" };
        let options = self.options;
        let mut lines = vec![
            format!("Typed spells cast: {}", on(self.on)),
            format!(
                "Options: channel {}, conserve {}, safety {}, stance {}, hide {}",
                on(options.channel),
                on(options.conserve),
                on(options.safety),
                on(options.stance),
                on(options.hide)
            ),
        ];
        let joined = |pairs: Vec<String>| {
            if pairs.is_empty() {
                "none".to_owned()
            } else {
                pairs.join(", ")
            }
        };
        lines.push(format!(
            "Aliases: {}",
            joined(
                self.aliases
                    .iter()
                    .map(|(name, number)| format!("{name} {number}"))
                    .collect()
            )
        ));
        lines.push(format!(
            "Verbs: {}",
            joined(
                self.verbs
                    .iter()
                    .map(|(which, verb)| format!("{which} {}", verb.word()))
                    .collect()
            )
        ));
        lines.push(format!(
            "Stances: {}",
            joined(
                self.stances
                    .iter()
                    .map(|(which, stance)| format!("{which} {stance}"))
                    .collect()
            )
        ));
        lines.push(format!(
            "Hide after: {}",
            joined(self.hide.iter().map(u16::to_string).collect())
        ));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_verbs_stances_and_the_hide_list() {
        let mut settings = CasterSettings::default();
        assert_eq!(
            settings.alias("901", "Zap"),
            Ok("The alias zap casts spell 901.".to_owned())
        );
        assert_eq!(
            settings.alias("903", "zap"),
            Ok("The alias zap was spell 901; it is now 903.".to_owned())
        );
        assert!(settings.alias("99999", "x").is_err(), "no such spell");
        assert!(settings.alias("901", "two words").is_err());
        assert!(settings.alias("901", "123").is_err());
        settings.alias("901", "zap").unwrap();

        assert_eq!(
            settings.set_verb("901", "evoke"),
            Ok("901 is cast with evoke.".to_owned())
        );
        settings.set_verb("ZAP", "channel").unwrap();
        assert_eq!(
            settings.verb(901, Some("zap")),
            Some(Chosen::Channel),
            "the alias's own"
        );
        assert_eq!(settings.verb(901, None), Some(Chosen::Evoke));
        assert!(settings.set_verb("901", "incant").is_err());
        assert!(settings.set_verb("nothing", "cast").is_err());
        settings.set_verb("901", "clear").unwrap();
        assert_eq!(settings.verb(901, None), None);

        settings.set_stance("901", "Forward").unwrap();
        assert_eq!(
            settings.stance(901, Some("zap")),
            Some("forward"),
            "the spell's"
        );
        assert!(settings.set_stance("901", "sideways").is_err());

        assert_eq!(
            settings.toggle_hide("901"),
            Ok("901 is on the hide list. The hide option is off: .ec set hide on.".to_owned())
        );
        assert_eq!(
            settings.toggle_hide("901"),
            Ok("901 is off the hide list.".to_owned())
        );
        assert_eq!(
            settings.set_option("Safety", "on"),
            Ok("safety is on.".to_owned())
        );
        assert!(settings.options.safety);
        assert!(settings.set_option("speed", "on").is_err());
        assert!(settings.set_option("safety", "maybe").is_err());
        assert_eq!(
            settings.clear_alias("zap"),
            Ok("The alias zap is taken away.".to_owned())
        );
        assert!(settings.clear_alias("zap").is_err());
    }

    #[test]
    fn a_section_reads_back_as_written() {
        let mut settings = CasterSettings::default();
        settings.switch(true);
        settings.alias("901", "zap").unwrap();
        settings.set_verb("zap", "evoke").unwrap();
        settings.toggle_hide("901").unwrap();
        let mut file = hydra_session::settings_store::SettingsFile::new("Prime", "Ashryn");
        file.set_section(CasterSettings::SECTION, &settings)
            .unwrap();
        let back: CasterSettings = file.section(CasterSettings::SECTION).unwrap();
        assert_eq!(back, settings);
        assert_eq!(
            file.section::<CasterSettings>("missing").unwrap(),
            CasterSettings::default(),
            "off until turned on"
        );
    }
}
