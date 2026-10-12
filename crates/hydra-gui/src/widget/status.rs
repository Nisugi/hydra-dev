//! Widgets of the character's condition: each status indicator its own
//! widget, and the four lists of effects the game keeps -- Active Spells,
//! Buffs, Debuffs, Cooldowns -- each a widget, with a panel of them a preset
//! of the four stacked as tabs.

use egui::{Align2, FontId, Sense, Stroke, StrokeKind, Vec2};
use hydra_model::GameState;
use hydra_model::state::world::Pulse;
use serde::{Deserialize, Serialize};

use crate::bar::{Amount, Bar};
use crate::theme::{self, T, readable_on};
use crate::widget::LINE;

/// One status indicator, as the game names it
/// (`crates/hydra-model/src/status.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Indicator {
    /// Standing.
    Standing,
    /// Kneeling.
    Kneeling,
    /// Sitting.
    Sitting,
    /// Lying down.
    Prone,
    /// Stunned.
    Stunned,
    /// Bleeding.
    Bleeding,
    /// Hidden.
    Hidden,
    /// Invisible.
    Invisible,
    /// Webbed.
    Webbed,
    /// In a group.
    Joined,
    /// Dead.
    Dead,
    /// Bound.
    Bound,
    /// Calmed.
    Calmed,
    /// Throat cut.
    Cutthroat,
    /// Silenced.
    Silenced,
    /// Asleep.
    Sleeping,
    /// Thorned.
    Thorned,
    /// Poisoned.
    Poisoned,
    /// Diseased.
    Diseased,
}

impl Indicator {
    /// Every indicator, in the order the model lists them.
    pub(crate) const ALL: [Indicator; 19] = [
        Indicator::Standing,
        Indicator::Kneeling,
        Indicator::Sitting,
        Indicator::Prone,
        Indicator::Stunned,
        Indicator::Bleeding,
        Indicator::Hidden,
        Indicator::Invisible,
        Indicator::Webbed,
        Indicator::Joined,
        Indicator::Dead,
        Indicator::Bound,
        Indicator::Calmed,
        Indicator::Cutthroat,
        Indicator::Silenced,
        Indicator::Sleeping,
        Indicator::Thorned,
        Indicator::Poisoned,
        Indicator::Diseased,
    ];

    /// The model's id for it (`StatusInfo`), which is its name there.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Indicator::Standing => "standing",
            Indicator::Kneeling => "kneeling",
            Indicator::Sitting => "sitting",
            Indicator::Prone => "prone",
            Indicator::Stunned => "stunned",
            Indicator::Bleeding => "bleeding",
            Indicator::Hidden => "hidden",
            Indicator::Invisible => "invisible",
            Indicator::Webbed => "webbed",
            Indicator::Joined => "joined",
            Indicator::Dead => "dead",
            Indicator::Bound => "bound",
            Indicator::Calmed => "calmed",
            Indicator::Cutthroat => "cutthroat",
            Indicator::Silenced => "silenced",
            Indicator::Sleeping => "sleeping",
            Indicator::Thorned => "thorned",
            Indicator::Poisoned => "poisoned",
            Indicator::Diseased => "diseased",
        }
    }

    /// What a player calls it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Indicator::Standing => "Standing",
            Indicator::Kneeling => "Kneeling",
            Indicator::Sitting => "Sitting",
            Indicator::Prone => "Prone",
            Indicator::Stunned => "Stunned",
            Indicator::Bleeding => "Bleeding",
            Indicator::Hidden => "Hidden",
            Indicator::Invisible => "Invisible",
            Indicator::Webbed => "Webbed",
            Indicator::Joined => "Grouped",
            Indicator::Dead => "Dead",
            Indicator::Bound => "Bound",
            Indicator::Calmed => "Calmed",
            Indicator::Cutthroat => "Throat cut",
            Indicator::Silenced => "Silenced",
            Indicator::Sleeping => "Asleep",
            Indicator::Thorned => "Thorned",
            Indicator::Poisoned => "Poisoned",
            Indicator::Diseased => "Diseased",
        }
    }

    /// The palette's token for it when on: the dangers warm, the postures
    /// and the rest cool.
    pub(crate) fn token(self) -> T {
        match self {
            Indicator::Stunned | Indicator::Webbed | Indicator::Bound | Indicator::Calmed => {
                T::Stunned
            }
            Indicator::Bleeding | Indicator::Dead | Indicator::Cutthroat => T::Bleeding,
            Indicator::Poisoned | Indicator::Diseased | Indicator::Thorned => T::Poisoned,
            Indicator::Hidden | Indicator::Invisible => T::Hidden,
            Indicator::Silenced | Indicator::Sleeping => T::Silenced,
            Indicator::Standing
            | Indicator::Kneeling
            | Indicator::Sitting
            | Indicator::Prone
            | Indicator::Joined => T::Posture,
        }
    }
}

/// One of the game's lists of effects, as it names its dialogs
/// (`crates/hydra-model/src/effects.rs`, `EFFECT_DIALOGS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Category {
    /// Active Spells.
    ActiveSpells,
    /// Buffs.
    Buffs,
    /// Debuffs.
    Debuffs,
    /// Cooldowns.
    Cooldowns,
}

impl Category {
    /// Every list, in the order the game's dialogs name them.
    pub(crate) const ALL: [Category; 4] = [
        Category::ActiveSpells,
        Category::Buffs,
        Category::Debuffs,
        Category::Cooldowns,
    ];

    /// The game's dialog id for it, as the model files its effects: exact,
    /// because effects are looked up by it.
    pub(crate) fn game_id(self) -> &'static str {
        match self {
            Category::ActiveSpells => "Active Spells",
            Category::Buffs => "Buffs",
            Category::Debuffs => "Debuffs",
            Category::Cooldowns => "Cooldowns",
        }
    }

    /// What a player calls it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Category::ActiveSpells => "Active spells",
            Category::Buffs => "Buffs",
            Category::Debuffs => "Debuffs",
            Category::Cooldowns => "Cooldowns",
        }
    }

    /// The palette's token its bars fill with.
    pub(crate) fn token(self) -> T {
        match self {
            Category::ActiveSpells => T::ActiveSpells,
            Category::Buffs => T::Buffs,
            Category::Debuffs => T::Debuffs,
            Category::Cooldowns => T::Cooldowns,
        }
    }
}

/// An indicator, filling what it is given: lit in its colour when on, dim
/// when off. One the game has not reported since the character came in is
/// drawn off, as every condition reads it, and its hover says so. A screen
/// reader hears which: *"Stunned: yes"*, *"Bleeding: not reported yet"*.
pub(super) fn indicator(
    ui: &mut egui::Ui,
    indicator: Indicator,
    state: Option<&GameState>,
    name: &str,
) {
    let known = state.and_then(|state| {
        state
            .status
            .is_known(indicator.id())
            .then(|| state.status.get(indicator.id()))
    });
    let size = Vec2::new(
        ui.available_width(),
        LINE.min(ui.available_height().max(LINE)),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let said = match known {
        Some(true) => "yes",
        Some(false) => "no",
        None => "not reported yet",
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{name}: {said}"))
    });
    let lit = theme::color(ui.ctx(), indicator.token());
    let painter = ui.painter();
    let rect = rect.shrink(1.0);
    let color = if known == Some(true) {
        painter.rect_filled(rect, theme::corner(ui.ctx()), lit);
        readable_on(lit)
    } else {
        painter.rect_stroke(
            rect,
            theme::corner(ui.ctx()),
            Stroke::new(1.0, ui.visuals().weak_text_color()),
            StrokeKind::Inside,
        );
        ui.visuals().weak_text_color()
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(12.0),
        color,
    );
    if known.is_none() {
        response.on_hover_text(format!(
            "{name}: the game has not reported it since this character came in, so it counts as off."
        ));
    }
}

/// The custom statuses `lit` at server second `now`, each lit with its name
/// and the time it has left; a line saying so when none is.
pub(super) fn statuses(ui: &mut egui::Ui, lit: &hydra_ui::condition::Flags, now: Option<u32>) {
    let shown: Vec<(&str, Option<u32>)> = lit.lit(now).collect();
    if shown.is_empty() {
        ui.weak("No custom status is lit.");
        return;
    }
    let fill = theme::color(ui.ctx(), T::Accent);
    ui.horizontal_wrapped(|ui| {
        for (name, left) in shown {
            let text = match left {
                Some(left) => format!("{name} {}", clock(left)),
                None => name.to_owned(),
            };
            egui::Frame::new()
                .fill(fill)
                .corner_radius(theme::corner(ui.ctx()))
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(text).color(readable_on(fill)));
                });
        }
    });
}

/// Seconds as a clock: `1:59`, or `1:02:03` past the hour.
pub(super) fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// When the next pulse comes, as a bar that fills toward it, drawn as
/// `look` says.
pub(super) fn pulse(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    name: &str,
    look: Option<&crate::bar::Look>,
) {
    let now = state.and_then(GameState::game_time_now);
    let pulse = state.and_then(|state| state.world.pulse.as_ref());
    // The next pulse brings mana: drawn in the mana's colour.
    let colour = theme::color(
        ui.ctx(),
        if pulse.is_some_and(|pulse| pulse.mana) {
            T::Mana
        } else {
            T::Pulse
        },
    );
    let (label, percent) = pulse_said(pulse, now, name);
    if look.is_some_and(|look| look.clock) {
        super::draw::line(ui, egui::RichText::new(label).color(colour));
        return;
    }
    let amount = percent.map(|percent| Amount {
        percent,
        current: None,
        max: None,
    });
    let drawn = super::draw::as_looks(ui, Bar::new(&label, amount).fill(colour), look);
    ui.add(drawn.fitted(ui));
}

/// What the pulse bar says at server second `now`, and how full it is: a
/// countdown from the pulse to the earliest the next can come, 45 seconds,
/// which goes on below zero until it does -- *"Pulse 20s"*, *"Pulse 0s"*,
/// *"Pulse -12s"*, the next coming by -30 -- and a mark, `✦`, when the next
/// brings mana; the bar filling as it nears and full once it is due;
/// `name` asking before the first pulse or the game's clock.
pub(super) fn pulse_said(
    pulse: Option<&Pulse>,
    now: Option<u32>,
    name: &str,
) -> (String, Option<u32>) {
    let clock = pulse
        .zip(now)
        .and_then(|(pulse, now)| pulse_clock(pulse, now).map(|left| (pulse, left)));
    match clock {
        None => (format!("{name} ?"), None),
        Some((pulse, left)) => {
            let min = i64::from(pulse.min.max(1));
            let passed = (min - left).clamp(0, min);
            let full = u32::try_from(passed * 100 / min).unwrap_or(100);
            let mana = if pulse.mana { " \u{2726}" } else { "" };
            (format!("{name} {left}s{mana}"), Some(full))
        }
    }
}

/// The pulse as a clock at server second `now`: seconds to its earliest,
/// then below zero, how late it is, until it comes and the clock starts
/// again: 20 counting down to 0, then -1, -2, -3, until the pulse comes.
pub(super) fn pulse_clock(pulse: &Pulse, now: u32) -> Option<i64> {
    let at = pulse.at?;
    Some(i64::from(pulse.min) - i64::from(now.saturating_sub(at)))
}

/// The world events under way, each with where and how long it has left.
pub(super) fn world_events(ui: &mut egui::Ui, state: Option<&GameState>) {
    let Some(state) = state else {
        ui.weak("World events unknown");
        return;
    };
    let now = state.game_time_now();
    let events: Vec<(Option<&str>, &str, Option<u32>)> = state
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
        .collect();
    events_listed(ui, &events);
}

/// `events` -- where, what, and seconds left when the game gave an expiry
/// -- a line each, or that there are none.
pub(super) fn events_listed(ui: &mut egui::Ui, events: &[(Option<&str>, &str, Option<u32>)]) {
    if events.is_empty() {
        ui.weak("No world events.");
    }
    for (realm, text, left) in events {
        let mut line = match realm {
            Some(realm) => format!("{realm}: {text}"),
            None => (*text).to_owned(),
        };
        if let Some(left) = left {
            line = format!("{line} ({} left)", clock(*left));
        }
        ui.label(line);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;

    /// The custom statuses lit, one with its time left and one until
    /// cleared; none lit says so.
    #[test]
    fn the_custom_statuses_as_drawn() {
        let mut lit = hydra_ui::condition::Flags::default();
        lit.set("primed", Some(1090));
        lit.set("ready", None);
        let mut harness = Harness::builder()
            .with_size((260.0, 60.0))
            .build_ui(|ui| statuses(ui, &lit, Some(1000)));
        harness.run();
        crate::fixture::picture(&mut harness, "custom_statuses");
        let none = hydra_ui::condition::Flags::default();
        let harness = Harness::builder()
            .with_size((260.0, 40.0))
            .build_ui(|ui| statuses(ui, &none, Some(1000)));
        assert!(harness.query_by_label("No custom status is lit.").is_some());
    }
}
