//! Widgets of the character's condition: each status indicator its own
//! widget, and the four lists of effects the game keeps -- Active Spells,
//! Buffs, Debuffs, Cooldowns -- each a widget, with a panel of them a preset
//! of the four stacked as tabs.

use egui::{Align2, FontId, Sense, Stroke, StrokeKind, Vec2};
use hydra_model::GameState;
#[cfg(test)]
pub(super) use hydra_ui::widget::pulse_clock;
pub(crate) use hydra_ui::widget::{Category, Indicator};
pub(super) use hydra_ui::widget::{clock, pulse_said};

use crate::bar::{Amount, Bar};
use crate::theme::{self, T, readable_on};
use crate::widget::LINE;

/// An indicator, filling what it is given: lit in its colour when on, dim
/// when off, and asking when the game has not said. A screen reader hears
/// which: *"Stunned: yes"*.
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
        None => "unknown",
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{name}: {said}"))
    });
    let lit = theme::color(ui.ctx(), indicator.token());
    let painter = ui.painter();
    let rect = rect.shrink(1.0);
    let (text, color) = match known {
        Some(true) => {
            painter.rect_filled(rect, theme::corner(ui.ctx()), lit);
            (name.to_owned(), readable_on(lit))
        }
        Some(false) => {
            painter.rect_stroke(
                rect,
                theme::corner(ui.ctx()),
                Stroke::new(1.0, ui.visuals().weak_text_color()),
                StrokeKind::Inside,
            );
            (name.to_owned(), ui.visuals().weak_text_color())
        }
        None => (format!("{name} ?"), ui.visuals().weak_text_color()),
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        color,
    );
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
