//! The reports the game prints of ships and the trade: `SHIP INFO`, bare
//! and of one hull, `OSA
//! INFO`, `OSA TASK`, `OSA ROLE`, `OSA FINES`, `REPUTATION KRAKEN`, a dock
//! handler's weather, and the captain's map.
//!
//! Each is read from the chunk its prompt closed, and only from a chunk
//! that holds the report's own opening line. A report replaces what the
//! last one of its kind said.

use std::sync::OnceLock;

use crate::state::numbers::grouped;
use crate::state::text::Pat;

/// One labelled value of a report: `Hull Level`, `4`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// The heading it stood under: `Mechanical Upgrades`.
    pub section: String,
    /// Its label.
    pub label: String,
    /// Its value, as printed.
    pub value: String,
}

/// A ship owned, as `SHIP INFO` gave it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShipInfo {
    /// The hull: `Sloop`.
    pub hull: String,
    /// The ship's name.
    pub name: Option<String>,
    /// The port it is docked at.
    pub docked_at: Option<String>,
    /// What the report said of its fees and repairs, a sentence each.
    pub status: Vec<String>,
    /// Every labelled value, in the report's order.
    pub fields: Vec<Field>,
}

impl ShipInfo {
    /// How the ship looks from the pier, as the report's customization has
    /// it: its hull colour and material, `shadowy black mistwood`; `None`
    /// when neither is set, the ship being a plain one.
    #[must_use]
    pub fn look(&self) -> Option<String> {
        let set = |label: &str| {
            self.field(label)
                .map(str::trim)
                .filter(|value| !value.is_empty() && *value != "Not Set")
        };
        let words: Vec<&str> = [set("Hull Color"), set("Hull Material")]
            .into_iter()
            .flatten()
            .collect();
        (!words.is_empty()).then(|| words.join(" "))
    }

    /// Whether `text`, a ship as a room names it (`shadowy black mistwood
    /// sloop flying an obsidian cendal flag`), is this ship: its hull, and
    /// its look when it has one; a plain ship is one named by its hull
    /// alone.
    #[must_use]
    pub fn is_mine(&self, text: &str) -> bool {
        let text = text.trim().to_lowercase();
        let hull = self.hull.to_lowercase();
        if hull.is_empty() || !text.contains(&hull) {
            return false;
        }
        match self.look() {
            Some(look) => look
                .split_whitespace()
                .all(|word| text.contains(&word.to_lowercase())),
            None => {
                text == hull || text.ends_with(&format!(" {hull}")) && text.len() < hull.len() + 5
            }
        }
    }

    /// The value under `label`.
    #[must_use]
    pub fn field(&self, label: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| field.label == label)
            .map(|field| field.value.as_str())
    }
}

/// One of the five roles, and how far the character has come in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Role {
    /// The role: `Navigator`.
    pub name: String,
    /// The rank in it: `Master`.
    pub rank: String,
    /// Experience in it, now and at most.
    pub experience: Option<(u32, u32)>,
}

/// The task the Sea Hag's Roost gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OsaTask {
    /// What the report said of the task, a line each.
    pub text: Vec<String>,
    /// Whether a new task can be taken, as the report put it.
    pub eligibility: Option<String>,
    /// How many have been completed.
    pub completed: Option<u32>,
}

/// The character's standing in the trade.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Osa {
    /// The reputation rank with Kraken's Fall: `Ally`.
    pub reputation_rank: Option<String>,
    /// Reputation with Kraken's Fall, now and at most.
    pub reputation: Option<(u32, u32)>,
    /// Every line of `OSA INFO`: the label, then the value.
    pub info: Vec<(String, String)>,
    /// Every line of `OSA FINES`: the label, then the value.
    pub fines: Vec<(String, String)>,
    /// The role declared.
    pub role: Option<String>,
    /// The bonuses that role gives now, a line each.
    pub bonuses: Vec<String>,
    /// Every role's rank.
    pub roles: Vec<Role>,
    /// The task.
    pub task: Option<OsaTask>,
}

impl Osa {
    /// The value `OSA INFO` gave under `label`.
    #[must_use]
    pub fn info(&self, label: &str) -> Option<&str> {
        self.info
            .iter()
            .find(|(known, _)| known == label)
            .map(|(_, value)| value.as_str())
    }
}

/// One sea's weather, as a dock handler told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeaWeather {
    /// The ocean the sea was listed under: `The Great Western Sea`.
    pub ocean: String,
    /// The sea.
    pub sea: String,
    /// Its weather: `Calm seas and blue skies`.
    pub weather: String,
}

/// The captain's map: the water around the ship, drawn in characters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chart {
    /// The sea named at its top.
    pub sea: String,
    /// The drawing's rows, as printed, between its two rules.
    pub rows: Vec<String>,
    /// The seas it points to: the direction, then the sea.
    pub beside: Vec<(String, String)>,
    /// [`Ship::moves`](super::Ship::moves) when it was looked at.
    pub as_of: u32,
    /// The server's second at the prompt before it, when one is known.
    pub at: Option<u32>,
}

struct Patterns {
    sea: Pat,
    beside: Pat,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        sea: Pat::new(r#"^Scribbled at the top of the map is the name, "(.+?)\.?"$"#),
        beside: Pat::new(r#"^There is a line drawn (\w+) to the name, "(.+?)\.?"$"#),
    })
}

/// `Label: value`, both trimmed; `None` for a line with no value.
fn labelled(text: &str) -> Option<(&str, &str)> {
    let (label, value) = text.trim().split_once(": ")?;
    let (label, value) = (label.trim(), value.trim());
    (!label.is_empty() && !value.is_empty()).then_some((label, value))
}

/// `10,000/10,000`.
fn of(text: &str) -> Option<(u32, u32)> {
    let (have, most) = text.trim().split_once('/')?;
    Some((grouped(have)?, grouped(most)?))
}

fn pairs(texts: &[&str]) -> Vec<(String, String)> {
    texts
        .iter()
        .filter_map(|text| labelled(text))
        .map(|(label, value)| (label.to_owned(), value.to_owned()))
        .collect()
}

impl super::Ship {
    /// Every report a closed chunk holds.
    pub(super) fn read_reports(&mut self, texts: &[String]) {
        let texts: Vec<&str> = texts.iter().map(|text| text.trim()).collect();
        let opens = |opener: &str| texts.iter().position(|text| *text == opener);
        // Keyed as the listing keys it, `Sloop`, so one ship is one entry;
        // what the listing said of where it lies is kept when the report
        // does not say.
        if let Some(from) = opens("SHIP INFO")
            && let Some(mut info) = ship_info(texts.get(from + 1..).unwrap_or_default())
        {
            let key = super::HULLS
                .iter()
                .find(|known| known.eq_ignore_ascii_case(&info.hull))
                .map_or_else(|| info.hull.clone(), |known| (*known).to_owned());
            if info.docked_at.is_none()
                && let Some(was) = self.owned.get(&key)
            {
                info.docked_at.clone_from(&was.docked_at);
            }
            self.owned.insert(key, info);
        }
        if let Some(from) = opens("Ships you own:") {
            self.read_owned(texts.get(from + 1..).unwrap_or_default());
        }
        if let Some(from) = opens("OSA INFO") {
            self.osa.info = pairs(texts.get(from + 1..).unwrap_or_default());
        }
        if texts.contains(&"Kraken's Fall") {
            for (label, value) in texts.iter().filter_map(|text| labelled(text)) {
                match label {
                    "Reputation Rank" => self.osa.reputation_rank = Some(value.to_owned()),
                    "Total Reputation" => self.osa.reputation = of(value).or(self.osa.reputation),
                    _ => {}
                }
            }
        }
        if let Some(from) = texts
            .iter()
            .position(|text| text.starts_with("Pending fines:"))
        {
            self.osa.fines = pairs(texts.get(from..).unwrap_or_default());
        }
        if let Some(from) = opens("OSA TASK")
            && let Some(task) = task(texts.get(from + 1..).unwrap_or_default())
        {
            self.osa.task = Some(task);
        }
        if let Some(from) = opens("Roles") {
            self.read_roles(texts.get(from + 1..).unwrap_or_default());
        }
        if let Some(from) = texts
            .iter()
            .position(|text| text.contains("here is what the ocean is lookin' like"))
        {
            let weather = weather(texts.get(from + 1..).unwrap_or_default());
            if !weather.is_empty() {
                self.weather = weather;
            }
        }
    }

    /// `SHIP INFO` with no hull named: each ship owned and where it lies,
    /// `SLOOP    Docked at: Solhaven`.
    fn read_owned(&mut self, texts: &[&str]) {
        for text in texts {
            let Some((hull, port)) = text.split_once("Docked at: ") else {
                break;
            };
            let Some(hull) = super::HULLS
                .iter()
                .find(|known| known.eq_ignore_ascii_case(hull.trim()))
            else {
                continue;
            };
            let info = self.owned.entry((*hull).to_owned()).or_default();
            (*hull).clone_into(&mut info.hull);
            info.docked_at = Some(port.trim().to_owned());
        }
    }

    fn read_roles(&mut self, texts: &[&str]) {
        let mut roles = Vec::new();
        for (at, text) in texts.iter().enumerate() {
            let Some(rank) = text.strip_prefix("Rank: ") else {
                continue;
            };
            let Some(name) = at.checked_sub(1).and_then(|before| texts.get(before)) else {
                continue;
            };
            roles.push(Role {
                name: (*name).to_owned(),
                rank: rank.to_owned(),
                experience: texts
                    .get(at + 1)
                    .and_then(|next| next.strip_prefix("Total Experience: "))
                    .and_then(of),
            });
        }
        let Some(first) = roles.first().map(|role: &Role| role.name.clone()) else {
            return;
        };
        self.osa.role = texts
            .iter()
            .find_map(|text| text.strip_prefix("Current Role: "))
            .map(str::to_owned);
        self.osa.bonuses = texts
            .iter()
            .skip_while(|text| **text != "Active Bonuses")
            .skip(1)
            .take_while(|text| **text != first)
            .filter(|text| !text.is_empty())
            .map(|text| (*text).to_owned())
            .collect();
        self.osa.roles = roles;
    }

    /// The captain's map, when a closed chunk holds one, or the game's word
    /// that the ship is not at sea.
    pub(super) fn read_chart(&mut self, texts: &[String], at: Option<u32>) {
        let p = patterns();
        let texts: Vec<&str> = texts.iter().map(|text| text.trim_end()).collect();
        if texts
            .iter()
            .any(|text| text.contains("You're pretty sure you're not on the ocean"))
        {
            self.chart = None;
            return;
        }
        let Some((from, sea)) = texts
            .iter()
            .enumerate()
            .find_map(|(at, text)| Some((at, p.sea.captures(text)?[1].to_owned())))
        else {
            return;
        };
        let is_rule = |text: &&str| text.len() > 8 && text.bytes().all(|byte| byte == b'-');
        let after = texts.get(from + 1..).unwrap_or_default();
        let Some(top) = after.iter().position(is_rule) else {
            return;
        };
        let drawn = after.get(top + 1..).unwrap_or_default();
        let Some(bottom) = drawn.iter().position(is_rule) else {
            return;
        };
        self.chart = Some(Chart {
            sea,
            rows: drawn
                .iter()
                .take(bottom)
                .map(|row| (*row).to_owned())
                .collect(),
            beside: drawn
                .iter()
                .skip(bottom)
                .filter_map(|text| p.beside.captures(text))
                .map(|found| (found[1].to_owned(), found[2].to_owned()))
                .collect(),
            as_of: self.moves,
            at,
        });
    }
}

/// `SHIP INFO`'s lines, for a ship that is owned.
fn ship_info(texts: &[&str]) -> Option<ShipInfo> {
    let mut info = ShipInfo::default();
    let mut section = String::new();
    for text in texts.iter().filter(|text| !text.is_empty()) {
        match labelled(text) {
            Some(("Ship Type", hull)) => {
                let hull = hull.strip_prefix("an ").unwrap_or(hull);
                hull.strip_prefix("a ")
                    .unwrap_or(hull)
                    .clone_into(&mut info.hull);
            }
            Some(("Ship Name", name)) => info.name = Some(name.to_owned()),
            Some(("Ship is currently docked at", port)) => info.docked_at = Some(port.to_owned()),
            Some((label, value)) => info.fields.push(Field {
                section: section.clone(),
                label: label.to_owned(),
                value: value.to_owned(),
            }),
            None if section == "Ship Status" && text.ends_with('.') => {
                info.status.push((*text).to_owned());
            }
            None => text.trim_end_matches(':').clone_into(&mut section),
        }
    }
    (!info.hull.is_empty()).then_some(info)
}

/// `OSA TASK`'s lines, from under its opening line.
fn task(texts: &[&str]) -> Option<OsaTask> {
    let from = texts.iter().position(|text| *text == "Current Task")?;
    let mut task = OsaTask::default();
    for text in texts.get(from + 1..).unwrap_or_default() {
        if text.starts_with("OSA TASK") {
            break;
        }
        match labelled(text) {
            Some(("New Task Eligibility", value)) => task.eligibility = Some(value.to_owned()),
            Some(("Total Bounties Completed", value)) => task.completed = grouped(value),
            _ if !text.is_empty() => task.text.push((*text).to_owned()),
            _ => {}
        }
    }
    Some(task)
}

/// The weather by sea, from under the dock handler's words.
fn weather(texts: &[&str]) -> Vec<SeaWeather> {
    let mut ocean = String::new();
    let mut seas = Vec::new();
    for text in texts.iter().filter(|text| !text.is_empty()) {
        match text.split_once(':') {
            Some((sea, weather)) if !weather.trim().is_empty() => seas.push(SeaWeather {
                ocean: ocean.clone(),
                sea: sea.trim().to_owned(),
                weather: weather.trim().to_owned(),
            }),
            _ => text.trim_end_matches(':').clone_into(&mut ocean),
        }
    }
    seas
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_compiles() {
        let p = patterns();
        assert!(p.sea.compiled() && p.beside.compiled());
    }
}
