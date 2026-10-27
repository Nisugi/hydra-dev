//! The small widgets filled from a character's state: each window of a kind
//! drawn here built from its settings and the state, then drawn into the
//! inside of its frame.
//!
//! The frame itself is the window's chrome (`crate::chrome`), drawn once, so
//! every widget here is built borderless and over a transparent background.

use hydra_model::{GameState, Hand};
use hydra_ui::RunLink;
use hydra_ui::theme::Token;
use hydra_ui::widget::Indicator as Lamp;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::support::{EncumbranceState, LinkData, MiniVitalsState, VitalEntry};
use super::{compass, countdown, dashboard, encumbrance, hand, indicator, injury_doll};
use super::{minivitals, progress_bar};
use crate::hits::{Hits, Target};
use crate::layout::vellum_schema::{
    BorderSides, CompassWidgetData, CountdownWidgetData, DashboardLayout, DashboardWidgetData,
    EncumbranceWidgetData, HandWidgetData, IndicatorWidgetData, InjuryDollWidgetData,
    MiniVitalsWidgetData, ProgressWidgetData, WindowBase, WindowDef,
};
use crate::widgets::Seen;

/// A colour as the widgets take it, `#rrggbb`.
fn hex(color: Color) -> String {
    match color {
        Color::Rgb(red, green, blue) => format!("#{red:02x}{green:02x}{blue:02x}"),
        _ => "#ffffff".to_owned(),
    }
}

/// The colour a window's settings give its text, else the theme's.
fn text_color(base: &WindowBase, seen: &Seen<'_>) -> String {
    base.text_color
        .clone()
        .unwrap_or_else(|| hex(seen.colors.color(Token::Text)))
}

/// Draw window `def` into `area`, the inside of its frame, when it is a
/// kind the widgets here draw. Whether it was.
pub fn draw(
    def: &WindowDef,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) -> bool {
    if area.width == 0 || area.height == 0 {
        return true;
    }
    match def {
        WindowDef::Progress { base, data } => progress((base, data), buf, area, seen),
        WindowDef::Countdown { base, data } => countdown_of((base, data), buf, area, seen),
        WindowDef::Hand { base, data } => hand_of((base, data), buf, area, (seen, hits)),
        WindowDef::Compass { base, data } => compass_of((base, data), buf, area, seen),
        WindowDef::Indicator { base, data } => indicator_of((base, data), buf, area, seen),
        WindowDef::Dashboard { base, data } => dashboard_of((base, data), buf, area, seen),
        WindowDef::InjuryDoll { base, data } => injuries_of((base, data), buf, area, seen),
        WindowDef::MiniVitals { base, data } => minivitals_of((base, data), buf, area, seen),
        WindowDef::Encumbrance { base, data } => encumbrance_of((base, data), buf, area, seen),
        WindowDef::Spacer { .. } => true,
        WindowDef::Targets { base, data } => {
            super::lists::targets((base, data), buf, area, (seen, hits));
            true
        }
        WindowDef::Players { base, .. } => {
            super::lists::players(base, buf, area, (seen, hits));
            true
        }
        WindowDef::Items { base, .. } => {
            super::lists::items(base, buf, area, seen);
            true
        }
        WindowDef::Room { base, data } => {
            super::lists::room((base, data), buf, area, (seen, hits));
            true
        }
        WindowDef::GS4Experience { base, data } => {
            super::lists::experience((base, data), buf, area, seen);
            true
        }
        WindowDef::Quickbar { base, .. } => {
            super::lists::quick(base, buf, area, (seen, hits));
            true
        }
        WindowDef::MissingSpells { .. } => {
            super::panels::missing(buf, area, (seen, hits));
            true
        }
        WindowDef::Quests { base } => {
            super::panels::quests(base, buf, area, (seen, hits));
            true
        }
        WindowDef::Spells { base, .. } => {
            super::panels::spells(base, buf, area, (seen, hits));
            true
        }
        WindowDef::Inventory { base, data } => {
            super::panels::inventory((base, data), buf, area, (seen, hits));
            true
        }
        WindowDef::Container { base, data } => {
            super::panels::container((base, data), buf, area, (seen, hits));
            true
        }
        WindowDef::Containers { base, .. } => {
            super::panels::containers(base, buf, area, (seen, hits));
            true
        }
        WindowDef::Betrayer { base, data } => {
            super::panels::betrayer((base, data), buf, area, seen);
            true
        }
        WindowDef::DialogPanel { data, .. } => {
            super::panels::dialog_panel(data, buf, area, seen);
            true
        }
        _ => false,
    }
}

/// A colour a setting gives, when it gives one.
fn color_of(written: Option<&str>) -> Option<Color> {
    written.and_then(super::support::parse_color_to_ratatui)
}

/// The indicator a layout names `id`.
fn lamp(id: &str) -> Option<Lamp> {
    let id = id.to_ascii_lowercase();
    let id = id.strip_prefix("icon").unwrap_or(&id);
    Lamp::ALL
        .into_iter()
        .find(|lamp| lamp.id() == id || lamp.name().eq_ignore_ascii_case(id))
}

/// The game's bar `id` as a bar shows it: how full, out of 100, and the
/// words the game puts on it (`health 348/400`, `defensive`).
fn progress_of(state: &GameState, id: &str) -> Option<(u32, String)> {
    let vital = |name: &str, vital: Option<hydra_model::state::vitals::Vital>| {
        let vital = vital?;
        let said = match (vital.current, vital.max) {
            (Some(current), Some(max)) => format!("{name} {current}/{max}"),
            _ => format!("{name} {}%", vital.percent),
        };
        Some((vital.percent, said))
    };
    let character = &state.character;
    let experience = &character.experience;
    let worded = |words: Option<&String>, percent: Option<u32>| {
        Some((
            percent.unwrap_or(0),
            words.map(|words| hydra_ui::sheet::worded(words).to_owned())?,
        ))
    };
    match id {
        "health" => vital("health", state.health()),
        "mana" | "concentration" => vital("mana", state.mana()),
        "stamina" => vital("stamina", state.stamina()),
        "spirit" => vital("spirit", state.spirit()),
        "pbarStance" | "stance" => worded(character.stance.as_ref(), character.stance_percent),
        "encumlevel" | "encumbrance" => worded(
            character.encumbrance.level.as_ref(),
            character.encumbrance.percent,
        ),
        "mindState" | "mind" => worded(experience.mind_state.as_ref(), experience.mind_percent),
        "nextLvlPB" => worded(
            experience.next_level.as_ref(),
            experience.next_level_percent,
        ),
        _ => None,
    }
}

/// The numbers in a bar's words, `348/400` in `health 348/400`.
fn numbers(said: &str) -> Option<(String, String)> {
    let (current, max) = said.split_whitespace().last()?.split_once('/')?;
    Some((current.to_owned(), max.to_owned()))
}

/// The colour the game's bar `id` takes when its window gives none.
fn bar_color(id: &str) -> Option<&'static str> {
    Some(match id {
        "health" => "#6e0202",
        "mana" => "#08086d",
        "stamina" => "#bd7b00",
        "spirit" => "#6e727c",
        "encumlevel" => "#ffff00",
        "pbarStance" => "#ffa500",
        "mindState" => "#9370db",
        "lblBPs" => "#ff4500",
        _ => return None,
    })
}

/// What a hand of `kind` holds, as words, and the thing held to link to:
/// its id and noun.
fn held(state: Option<&GameState>, kind: hand::HandType) -> (String, Option<(String, String)>) {
    let Some(state) = state else {
        return (String::new(), None);
    };
    match kind {
        hand::HandType::Spell => (
            state
                .prepared
                .clone()
                .filter(|spell| !spell.eq_ignore_ascii_case("none"))
                .unwrap_or_default(),
            state
                .prepared_id
                .clone()
                .map(|exist| (exist, String::new())),
        ),
        hand::HandType::Left | hand::HandType::Right => {
            let hand = if matches!(kind, hand::HandType::Left) {
                &state.left_hand
            } else {
                &state.right_hand
            };
            match hand {
                Hand::Holding { id, noun, name } => (
                    name.clone(),
                    id.clone().map(|id| (id, noun.clone().unwrap_or_default())),
                ),
                Hand::Empty | Hand::Unknown => (String::new(), None),
            }
        }
    }
}

/// A progress window drawn: whether it was.
fn progress(
    (base, data): (&WindowBase, &ProgressWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let id = data.id.as_deref().unwrap_or(&base.name);
    // Nothing known yet: an empty bar.
    let (percent, said) = state
        .and_then(|state| progress_of(state, id))
        .unwrap_or_default();
    let mut bar = progress_bar::ProgressBar::new("");
    bar.set_border_config(false, None, None, BorderSides::default());
    let text = if data.current_only || data.numbers_only {
        // The numbers alone, from what the game said.
        numbers(&said).map_or_else(
            || said.clone(),
            |(current, max)| {
                if data.current_only {
                    current
                } else {
                    format!("{current}/{max}")
                }
            },
        )
    } else {
        said
    };
    bar.set_value_with_text(percent, 100, Some(text));
    let fill = data
        .color
        .clone()
        .or_else(|| bar_color(id).map(str::to_owned));
    bar.set_colors(fill, None);
    bar.set_text_color(Some(text_color(base, seen)));
    bar.set_transparent_background(true);
    bar.render(area, buf);
    true
}

/// A countdown window drawn: whether it was.
fn countdown_of(
    (base, data): (&WindowBase, &CountdownWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let id = data.id.as_deref().unwrap_or(&base.name);
    let left = state.and_then(|state| match id {
        "casttime" => state.casttime_remaining(),
        "stun" | "stuntime" => state.stun_remaining(),
        _ => state.roundtime_remaining(),
    });
    let mut clock = countdown::Countdown::new("");
    clock.set_border_config(false, None, None);
    if let Some(icon) = data.icon {
        clock.set_icon(icon);
    }
    clock.set_show_when_zero(data.show_when_zero.unwrap_or(false));
    clock.set_count_past_zero(data.count_past_zero.unwrap_or(false));
    clock.set_text_color(Some(
        data.color.clone().unwrap_or_else(|| text_color(base, seen)),
    ));
    clock.set_background_color(data.countdown_background_color.clone());
    clock.set_transparent_background(data.countdown_background_color.is_none());
    // The end as a moment on the computer's clock, the game's seconds
    // left from now.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        });
    clock.set_end_time(now + i64::from(left.unwrap_or(0)));
    clock.render(area, buf, 0, &super::support::AppTheme::default());
    true
}

/// A hand window drawn: whether it was.
fn hand_of(
    (base, data): (&WindowBase, &HandWidgetData),
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) -> bool {
    let state = seen.state();
    let which = data
        .hand
        .as_deref()
        .unwrap_or(&base.name)
        .to_ascii_lowercase();
    let kind = match which.as_str() {
        "left" | "left_hand" => hand::HandType::Left,
        "spell" | "spell_hand" => hand::HandType::Spell,
        _ => hand::HandType::Right,
    };
    let mut widget = hand::Hand::new("", kind);
    widget.set_border_config(false, None, None);
    if let Some(icon) = &data.icon {
        widget.set_icon(icon.clone());
    }
    widget.set_icon_color(data.icon_color.clone());
    widget.set_text_color(Some(text_color(base, seen)));
    let (content, link) = held(state, kind);
    widget.set_content(content);
    let linked = link.is_some();
    widget.set_link_data(link.clone().map(|link| LinkData {
        exist_id: link.0,
        noun: link.1,
        text: String::new(),
        coord: None,
    }));
    // A held thing reads as a link: the hand's own colour, else the
    // links'.
    let highlight = data
        .hand_text_color
        .clone()
        .or_else(|| linked.then(|| hex(seen.colors.color(Token::Link))));
    widget.set_content_highlight_color(highlight);
    widget.set_transparent_background(true);
    widget.render(area, buf);
    if let (Some((exist, noun)), Some(seat)) = (link, seen.own.then_some(seen.seat)) {
        hits.add(
            area,
            Target::Link {
                seat,
                link: RunLink::Object {
                    exist,
                    noun,
                    coord: None,
                },
            },
        );
    }
    true
}

/// A compass window drawn: whether it was.
fn compass_of(
    (base, data): (&WindowBase, &CompassWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let mut widget = compass::Compass::new("");
    widget.set_border_config(false, None, None);
    widget.set_directions(
        state
            .and_then(|state| state.room.exits.clone())
            .unwrap_or_default(),
    );
    widget.set_colors(data.active_color.clone(), data.inactive_color.clone());
    widget.set_content_align(base.content_align.clone());
    widget.set_transparent_background(true);
    widget.render(area, buf);
    true
}

/// An indicator window drawn: whether it was.
fn indicator_of(
    (base, data): (&WindowBase, &IndicatorWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let id = data.indicator_id.as_deref().unwrap_or(&base.name);
    let Some(lamp) = lamp(id) else {
        return false;
    };
    let mut widget = indicator::Indicator::new("");
    widget.set_border_config(false, None, None);
    widget.set_title(data.icon.clone().unwrap_or_else(|| lamp.name().to_owned()));
    widget.set_active(state.is_some_and(|state| state.status.get(lamp.id())));
    let on = data
        .active_color
        .clone()
        .unwrap_or_else(|| hex(seen.colors.color(lamp.token())));
    let off = data
        .inactive_color
        .clone()
        .unwrap_or_else(|| "#555555".to_owned());
    widget.set_colors(off, on);
    widget.set_transparent_background(true);
    widget.render(area, buf);
    true
}

/// A dashboard window drawn: whether it was.
fn dashboard_of(
    (base, data): (&WindowBase, &DashboardWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let mut widget = dashboard::Dashboard::new("", DashboardLayout::parse(&data.layout));
    widget.set_border_config(false, None, None);
    widget.set_spacing(data.spacing);
    widget.set_hide_inactive(data.hide_inactive);
    widget.set_content_align(base.content_align.clone());
    for each in &data.indicators {
        let colors = if each.colors.is_empty() {
            vec!["#ffffff".to_owned()]
        } else {
            each.colors.clone()
        };
        widget.add_indicator(each.id.clone(), each.icon.clone(), colors);
        let on = lamp(&each.id)
            .is_some_and(|lamp| state.is_some_and(|state| state.status.get(lamp.id())));
        widget.set_indicator_value(&each.id, u8::from(on));
    }
    widget.set_transparent_background(true);
    widget.render(area, buf);
    true
}

/// An injury doll window drawn: whether it was.
fn injuries_of(
    (base, data): (&WindowBase, &InjuryDollWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let mut widget = injury_doll::InjuryDoll::new("");
    widget.set_border_config(false, None, None);
    widget.set_content_align(base.content_align.clone());
    widget.set_colors(data.resolved_colors().to_vec());
    if let Some(state) = state {
        for (part, injury) in &state.character.injuries {
            let level = if injury.wound > 0 {
                injury.wound
            } else if injury.scar > 0 {
                3 + injury.scar
            } else {
                0
            };
            widget.set_injury(part.clone(), level);
        }
    }
    widget.set_transparent_background(true);
    widget.render(area, buf);
    true
}

/// A minivitals window drawn: whether it was.
fn minivitals_of(
    (base, data): (&WindowBase, &MiniVitalsWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let mut widget = minivitals::MiniVitals::new("", false);
    widget.set_show_border(false);
    widget.set_show_title(false);
    widget.set_display_mode(data.numbers_only, data.current_only);
    widget.set_bar_order(data.bar_order.clone());
    widget.set_depleted_color(data.depleted_color.clone());
    if let Some(color) = color_of(base.text_color.as_deref()) {
        widget.set_text_color(color);
    }
    for (set, color) in [
        (
            minivitals::MiniVitals::set_health_color as fn(&mut minivitals::MiniVitals, Color),
            &data.health_color,
        ),
        (minivitals::MiniVitals::set_mana_color, &data.mana_color),
        (
            minivitals::MiniVitals::set_stamina_color,
            &data.stamina_color,
        ),
        (minivitals::MiniVitals::set_spirit_color, &data.spirit_color),
    ] {
        if let Some(color) = color_of(color.as_deref()) {
            set(&mut widget, color);
        }
    }
    if let Some(state) = state {
        let entry = |id: &str| {
            progress_of(state, id).map_or_else(VitalEntry::default, |(value, text)| VitalEntry {
                value,
                max: 100,
                text,
            })
        };
        widget.update_from_state(&MiniVitalsState {
            health: entry("health"),
            mana: entry("mana"),
            stamina: entry("stamina"),
            spirit: entry("spirit"),
            generation: 1,
        });
    }
    widget.render(area, buf);
    true
}

/// An encumbrance window drawn: whether it was.
fn encumbrance_of(
    (base, data): (&WindowBase, &EncumbranceWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) -> bool {
    let state = seen.state();
    let mut widget = encumbrance::Encumbrance::new("", &data.align, data.show_label);
    widget.set_show_border(false);
    widget.set_show_title(false);
    if let Some(color) = color_of(base.text_color.as_deref()) {
        widget.set_text_color(color);
    }
    if let Some(state) = state {
        let encumbrance = &state.character.encumbrance;
        widget.update_from_state(&EncumbranceState {
            value: encumbrance.percent.unwrap_or(0),
            text: encumbrance.level.clone().unwrap_or_default(),
            blurb: encumbrance.detail.clone().unwrap_or_default(),
            generation: 1,
        });
    }
    widget.render(area, buf);
    true
}
