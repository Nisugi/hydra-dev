//! The character sheet in words, whatever draws it: the gauges the game
//! words, the vitals Hydra works out (field experience, the Betrayer
//! panel's blood points), and the lines its widgets say -- level, training
//! points, the experience numbers, society, resources, objectives and the
//! world's events. Each reads a fact the model already holds; a line the
//! game has not told yet says so.

use std::fmt::Write as _;

use hydra_model::state::dialogs::Part;
use hydra_model::{GameState, Vital};

use crate::widget::clock;

/// The weekly cap on a profession's resource.
const WEEKLY_CAP: u64 = 50_000;
/// The cap on a profession's resource in all.
const TOTAL_CAP: u64 = 200_000;
/// The most Covert Arts charges held.
const COVERT_ARTS_CAP: u64 = 200;
/// The most shadow essence held.
const SHADOW_ESSENCE_CAP: u64 = 5;

/// `current` of `max` as a vital is: its percent, and the pair.
fn out_of(current: u64, max: u64) -> Option<Vital> {
    let percent = current.saturating_mul(100).checked_div(max)?;
    Some(Vital {
        percent: u32::try_from(percent.min(100)).unwrap_or(100),
        current: i32::try_from(current).ok(),
        max: i32::try_from(max).ok(),
    })
}

/// Field experience against its most, as the mind bar's `field_exp` and
/// `max_field_exp` say.
#[must_use]
pub fn field_experience(state: &GameState) -> Option<Vital> {
    let experience = &state.character.experience;
    out_of(
        experience.field_experience?.into(),
        experience.field_experience_max?.into(),
    )
}

/// The Betrayer panel's `Blood Points: 50`, out of 100: a label in the
/// game's `BetrayerPanel` dialog, seen in game logs from 0 to 100.
#[must_use]
pub fn blood_points(state: &GameState) -> Option<Vital> {
    let panel = state.dialogs.get("BetrayerPanel")?;
    let points = panel.parts.iter().find_map(|(id, part)| match part {
        Part::Label { text, .. } if id == "lblBPs" => text
            .strip_prefix("Blood Points:")?
            .trim()
            .parse::<u64>()
            .ok(),
        _ => None,
    })?;
    out_of(points, 100)
}

/// The game's words for a state without the percent it adds to some:
/// stance's `defensive (100%)` is `defensive`, the percent the bar's own.
#[must_use]
pub fn worded(text: &str) -> &str {
    match text.rsplit_once(" (") {
        Some((words, rest)) if rest.ends_with("%)") => words,
        _ => text,
    }
}

/// `n` with its thousands grouped by commas, as the game writes them.
#[must_use]
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The level, as the game words it.
#[must_use]
pub fn level(state: Option<&GameState>) -> String {
    state
        .and_then(|state| state.character.experience.level.clone())
        .unwrap_or_else(|| "Level ?".to_owned())
}

/// Physical and mental training points.
#[must_use]
pub fn training(state: Option<&GameState>) -> String {
    let experience = state.map(|state| &state.character.experience);
    let points = |value: Option<u32>| value.map_or_else(|| "?".to_owned(), |n| grouped(n.into()));
    format!(
        "PTPs {} · MTPs {}",
        points(experience.and_then(|e| e.physical_training)),
        points(experience.and_then(|e| e.mental_training)),
    )
}

/// Physical training points converted to mental, as the `skills` table's
/// footer last said; `?` before it has.
#[must_use]
pub fn converted_training(state: Option<&GameState>) -> String {
    let converted = state.and_then(|state| state.character.experience.converted_training);
    match converted {
        Some(n) => format!("Converted {} Phy to Mnt", grouped(n.into())),
        None => "Converted ?".to_owned(),
    }
}

/// The experience numbers the game has told, one a line: none before it
/// has told any.
#[must_use]
pub fn experience(state: &GameState) -> Vec<String> {
    let experience = &state.character.experience;
    let mut lines = Vec::new();
    if let Some(total) = experience.total_experience {
        lines.push(format!("Total {}", grouped(total)));
    }
    if let (Some(field), Some(max)) = (experience.field_experience, experience.field_experience_max)
    {
        lines.push(format!(
            "Field {}/{}",
            grouped(field.into()),
            grouped(max.into())
        ));
    }
    if let Some(ascension) = experience.ascension_experience {
        lines.push(format!("Ascension {}", grouped(ascension)));
    }
    if let Some(long_term) = experience.long_term_experience {
        lines.push(format!("Long-term {}", grouped(long_term.into())));
    }
    if let Some(deeds) = experience.deeds {
        lines.push(format!("Deeds {deeds}"));
    }
    lines
}

/// The society and its rank.
#[must_use]
pub fn society(state: Option<&GameState>) -> String {
    let standing = state.map(|state| &state.character.standing);
    match standing.and_then(|standing| standing.society.as_ref()) {
        None => "Society unknown".to_owned(),
        Some(None) => "Society: none".to_owned(),
        Some(Some(society)) => match standing.and_then(|standing| standing.society_rank) {
            Some(rank) => format!("{society}, rank {rank}"),
            None => society.to_string(),
        },
    }
}

/// One figure of the character's, as a widget of several rows shows it:
/// a resource of the Resources widget, a number of the Experience totals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resource {
    /// An amount against its cap, drawn as a bar.
    Gauge {
        /// Its name in a layout, which does not change: `weekly`.
        key: &'static str,
        /// What it is.
        label: String,
        /// How much is held.
        amount: u64,
        /// The most there can be.
        cap: u64,
    },
    /// An amount with no cap, said in a line.
    Line {
        /// Its name in a layout, which does not change: `suffused`.
        key: &'static str,
        /// What it is.
        label: String,
        /// How much is held.
        amount: u64,
    },
}

impl Resource {
    /// Its name in a layout, which does not change.
    #[must_use]
    pub const fn key(&self) -> &'static str {
        match self {
            Resource::Gauge { key, .. } | Resource::Line { key, .. } => key,
        }
    }

    /// What it is, as the game names it.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Resource::Gauge { label, .. } | Resource::Line { label, .. } => label,
        }
    }

    /// Whether it is drawn as a bar.
    #[must_use]
    pub const fn is_gauge(&self) -> bool {
        matches!(self, Resource::Gauge { .. })
    }
}

/// The experience numbers the game has told, as the Experience totals
/// widget's rows: the field experience a bar against its most, the rest
/// lines; none before the game has told any.
#[must_use]
pub fn experience_rows(state: &GameState) -> Vec<Resource> {
    let experience = &state.character.experience;
    let line = |key: &'static str, label: &str, amount: u64| Resource::Line {
        key,
        label: label.to_owned(),
        amount,
    };
    let mut rows = Vec::new();
    if let Some(total) = experience.total_experience {
        rows.push(line("total", "Total", total));
    }
    if let (Some(field), Some(max)) = (experience.field_experience, experience.field_experience_max)
    {
        rows.push(Resource::Gauge {
            key: "field",
            label: "Field".to_owned(),
            amount: field.into(),
            cap: max.into(),
        });
    }
    if let Some(ascension) = experience.ascension_experience {
        rows.push(line("ascension", "Ascension", ascension));
    }
    if let Some(long_term) = experience.long_term_experience {
        rows.push(line("long_term", "Long-term", long_term.into()));
    }
    if let Some(deeds) = experience.deeds {
        rows.push(line("deeds", "Deeds", deeds.into()));
    }
    rows
}

/// The resource the character's profession gathers, and its kin, in the
/// order the widget shows them: none before the game has told any.
#[must_use]
pub fn resources(state: &GameState) -> Vec<Resource> {
    let standing = &state.character.standing;
    let gauge = |key: &'static str, label: String, amount: u64, cap: u64| Resource::Gauge {
        key,
        label,
        amount,
        cap,
    };
    let mut found = Vec::new();
    if let (Some(kind), Some(amounts)) = (standing.resource_type, standing.resources.as_ref()) {
        found.push(gauge(
            "weekly",
            format!("{kind} this week"),
            amounts.weekly.into(),
            WEEKLY_CAP,
        ));
        found.push(gauge(
            "total",
            format!("{kind} in all"),
            amounts.total.into(),
            TOTAL_CAP,
        ));
    }
    if let Some(suffused) = standing.suffused {
        found.push(Resource::Line {
            key: "suffused",
            label: "Suffused".to_owned(),
            amount: suffused.into(),
        });
    }
    if let Some(charges) = standing.covert_arts_charges {
        found.push(gauge(
            "covert_arts",
            "Covert Arts charges".to_owned(),
            u64::try_from(charges).unwrap_or(0),
            COVERT_ARTS_CAP,
        ));
    }
    if let Some(essence) = standing.shadow_essence {
        found.push(gauge(
            "shadow_essence",
            "Shadow essence".to_owned(),
            essence.into(),
            SHADOW_ESSENCE_CAP,
        ));
    }
    found
}

/// How full `amount` of `cap` is, 0 to 100.
#[must_use]
pub fn percent_of(amount: u64, cap: u64) -> u32 {
    u32::try_from(amount.saturating_mul(100) / cap.max(1))
        .unwrap_or(100)
        .min(100)
}

/// Every objective the game has stated, a line each: its name, its kind,
/// where, and how it stands.
#[must_use]
pub fn objectives(state: &GameState) -> Vec<String> {
    state
        .objectives
        .all()
        .map(|objective| {
            let name = objective.name.as_deref().unwrap_or(&objective.id);
            let mut line = format!("{name} ({})", objective.kind.to_lowercase());
            if let Some(location) = &objective.location {
                let _ = write!(line, " — {location}");
            }
            if let Some(state) = &objective.state {
                let _ = write!(line, " [{state}]");
            }
            line
        })
        .collect()
}

/// A world event as a line: where, what, and how long it has left, in
/// seconds, when the game gave it an end.
#[must_use]
pub fn event_line(realm: Option<&str>, text: &str, left: Option<u32>) -> String {
    let line = match realm {
        Some(realm) => format!("{realm}: {text}"),
        None => text.to_owned(),
    };
    match left {
        Some(left) => format!("{line} ({} left)", clock(left)),
        None => line,
    }
}

/// The world events under way, each where, what, and its seconds left
/// when the game gave it an end.
#[must_use]
pub fn world_events(state: &GameState) -> Vec<(Option<&str>, &str, Option<u32>)> {
    let now = state.game_time_now();
    state
        .world
        .events(now)
        .map(|event| {
            (
                event.realm.as_deref(),
                event.text.as_str(),
                now.zip(event.expires_at)
                    .map(|(now, at)| at.saturating_sub(now)),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's words lose the percent the bar shows.
    #[test]
    fn the_games_words_lose_their_percent() {
        assert_eq!(worded("defensive (100%)"), "defensive");
        assert_eq!(worded("Clear as a bell"), "Clear as a bell");
        assert_eq!(worded("fresh (as a daisy)"), "fresh (as a daisy)");
    }

    /// Numbers are grouped by thousands, as the game writes them.
    #[test]
    fn numbers_are_grouped_as_the_game_writes_them() {
        for (n, said) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1,000"),
            (68_809_898, "68,809,898"),
        ] {
            assert_eq!(grouped(n), said);
        }
    }

    /// Field experience and the betrayer's Blood Points as vitals: the mind
    /// bar's pair, and the Betrayer panel's label out of 100.
    #[test]
    fn field_experience_and_blood_points_are_vitals() {
        let mut state = GameState::default();
        assert_eq!(field_experience(&state), None);
        assert_eq!(blood_points(&state), None);
        state.character.experience.field_experience = Some(648);
        state.character.experience.field_experience_max = Some(1_403);
        state.apply(&hydra_protocol::Frame::Label {
            id: "lblBPs".to_owned(),
            value: "Blood Points: 50".to_owned(),
            dialog: Some("BetrayerPanel".to_owned()),
            attrs: Vec::new(),
        });
        let field = field_experience(&state).expect("field");
        assert_eq!(
            (field.percent, field.current, field.max),
            (46, Some(648), Some(1_403))
        );
        let blood = blood_points(&state).expect("blood");
        assert_eq!(
            (blood.percent, blood.current, blood.max),
            (50, Some(50), Some(100))
        );
    }

    /// Before the game has told them, the lines say so.
    #[test]
    fn untold_lines_say_so() {
        assert_eq!(level(None), "Level ?");
        assert_eq!(training(None), "PTPs ? · MTPs ?");
        assert_eq!(converted_training(None), "Converted ?");
        assert_eq!(society(None), "Society unknown");
        let state = GameState::default();
        assert!(experience(&state).is_empty());
        assert!(resources(&state).is_empty());
        assert!(objectives(&state).is_empty());
    }

    /// The numbers told are said, grouped; a resource is a bar against its
    /// cap, or a line.
    #[test]
    fn told_numbers_are_said() {
        let mut state = GameState::default();
        let experience_now = &mut state.character.experience;
        experience_now.physical_training = Some(1_234);
        experience_now.mental_training = Some(5);
        experience_now.total_experience = Some(68_809_898);
        experience_now.deeds = Some(3);
        state.character.standing.suffused = Some(12_000);
        state.character.standing.shadow_essence = Some(2);
        assert_eq!(training(Some(&state)), "PTPs 1,234 · MTPs 5");
        assert_eq!(experience(&state), ["Total 68,809,898", "Deeds 3"]);
        assert_eq!(
            experience_rows(&state),
            [
                Resource::Line {
                    key: "total",
                    label: "Total".to_owned(),
                    amount: 68_809_898,
                },
                Resource::Line {
                    key: "deeds",
                    label: "Deeds".to_owned(),
                    amount: 3,
                },
            ]
        );
        state.character.experience.field_experience = Some(988);
        state.character.experience.field_experience_max = Some(1405);
        assert_eq!(
            experience_rows(&state)[1],
            Resource::Gauge {
                key: "field",
                label: "Field".to_owned(),
                amount: 988,
                cap: 1405,
            },
            "the field experience is a bar against its most"
        );
        assert_eq!(
            resources(&state),
            [
                Resource::Line {
                    key: "suffused",
                    label: "Suffused".to_owned(),
                    amount: 12_000,
                },
                Resource::Gauge {
                    key: "shadow_essence",
                    label: "Shadow essence".to_owned(),
                    amount: 2,
                    cap: 5,
                },
            ]
        );
        assert_eq!(percent_of(2, 5), 40);
        assert_eq!(percent_of(9, 5), 100, "never past full");
    }

    /// An event says where, what, and how long it has left.
    #[test]
    fn an_event_says_where_and_how_long() {
        assert_eq!(
            event_line(Some("Elanith"), "A storm", Some(125)),
            "Elanith: A storm (2:05 left)"
        );
        assert_eq!(event_line(None, "A storm", None), "A storm");
    }
}
