//! The character at a glance: the vitals and the game's other gauges as
//! bars, the clocks counting down, the hands and the spell prepared, where
//! it aims, an indicator lit, the custom statuses; and what the game says
//! of it in words -- its level, training points, experience, society,
//! resources, objectives, the world's events, and the lag of its answers.

use hydra_model::{GameState, Hand, Vital};
use hydra_ui::RunLink;
use hydra_ui::sheet::{self, Resource, grouped, worded};
use hydra_ui::theme::Token;
use hydra_ui::widget::{Indicator, Widget, clock};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::{Row, Seen, gauge, gauge_row, line, note, word};
use crate::hits::Hits;
use crate::text::{Piece, draw_row};

/// How many of the newest answers the Lag widget says the median of.
const LAG_OF: usize = 10;

/// A vital's numbers, as its bar says them.
fn vital_said(vital: Option<&Vital>) -> String {
    match vital {
        None => "?".to_owned(),
        Some(Vital {
            current: Some(current),
            max: Some(max),
            ..
        }) => format!("{current}/{max}"),
        Some(vital) => format!("{}%", vital.percent),
    }
}

/// A bar of the character's: a vital, a gauge the game words, the pulse.
pub(super) fn gauges(widget: &Widget, buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let colors = seen.colors;
    let state = seen.state();
    let token = widget.bar_token().unwrap_or(Token::Accent);
    let vital = |id: fn(&GameState) -> Option<Vital>| state.and_then(id);
    let amount = match widget {
        Widget::Health => Some(("HP", vital(GameState::health))),
        Widget::Mana => Some(("MP", vital(GameState::mana))),
        Widget::Stamina => Some(("SP", vital(GameState::stamina))),
        Widget::Spirit => Some(("Sp", vital(GameState::spirit))),
        Widget::FieldExperience => Some(("Field", state.and_then(sheet::field_experience))),
        Widget::BloodPoints => Some(("Blood", state.and_then(sheet::blood_points))),
        _ => None,
    };
    if let Some((label, amount)) = amount {
        gauge(
            buf,
            area,
            (&seen.named(label), &vital_said(amount.as_ref())),
            amount.map(|amount| amount.percent),
            (token, colors),
        );
        return;
    }
    if *widget == Widget::Pulse {
        let now = state.and_then(GameState::game_time_now);
        let pulse = state.and_then(|state| state.world.pulse.as_ref());
        let token = if pulse.is_some_and(|pulse| pulse.mana) {
            Token::Mana
        } else {
            Token::Pulse
        };
        let (label, percent) = hydra_ui::widget::pulse_said(pulse, now, &seen.named("Pulse"));
        gauge(buf, area, (&label, ""), percent, (token, colors));
        return;
    }
    let character = state.map(|state| &state.character);
    let experience = character.map(|character| &character.experience);
    let (label, words, percent) = match widget {
        Widget::Stance => (
            "Stance",
            character.and_then(|c| c.stance.as_deref()),
            character.and_then(|c| c.stance_percent),
        ),
        Widget::Encumbrance => (
            "Encumbrance",
            character.and_then(|c| c.encumbrance.level.as_deref()),
            character.and_then(|c| c.encumbrance.percent),
        ),
        Widget::Mind => (
            "Mind",
            experience.and_then(|e| e.mind_state.as_deref()),
            experience.and_then(|e| e.mind_percent),
        ),
        _ => (
            "Next",
            experience.and_then(|e| e.next_level.as_deref()),
            experience.and_then(|e| e.next_level_percent),
        ),
    };
    let said = words.map_or_else(|| "?".to_owned(), |words| worded(words).to_owned());
    gauge(
        buf,
        area,
        (&seen.named(label), &said),
        percent,
        (token, colors),
    );
}

/// A clock counting down in whole seconds, as many cells after it as
/// seconds left; a dash when none runs.
fn countdown(buf: &mut Buffer, area: Rect, label: &str, seconds: Option<u32>, style: Style) {
    match seconds.filter(|seconds| *seconds > 0) {
        Some(seconds) => {
            let said = format!("{label} {seconds}s ");
            let room = usize::from(area.width).saturating_sub(said.chars().count());
            let blocks = "▮".repeat((seconds as usize).min(room));
            line(
                buf,
                area,
                &[Piece::new(said, style), Piece::new(blocks, style)],
            );
        }
        None => line(buf, area, &[Piece::new(format!("{label} —"), style)]),
    }
}

/// Roundtime, cast time, and the stun left: its seconds while the rounds
/// the game gave run, `Stunned` while the indicator stays lit past them.
pub(super) fn clocks(widget: &Widget, buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let colors = seen.colors;
    let state = seen.state();
    match widget {
        Widget::Roundtime => {
            let left = state.and_then(GameState::roundtime_remaining);
            let style = running(left, Token::Warning, seen);
            countdown(buf, area, &seen.named("RT"), left, style);
        }
        Widget::CastTime => {
            let left = state.and_then(GameState::casttime_remaining);
            let style = running(left, Token::Mana, seen);
            countdown(buf, area, &seen.named("CT"), left, style);
        }
        _ => {
            let left = state.and_then(GameState::stun_remaining).unwrap_or(0);
            if left > 0 {
                countdown(
                    buf,
                    area,
                    &seen.named("Stun"),
                    Some(left),
                    colors.text(Token::Wrong),
                );
            } else if state.is_some_and(|state| state.status.get("stunned")) {
                line(
                    buf,
                    area,
                    &[Piece::new(seen.named("Stunned"), colors.text(Token::Wrong))],
                );
            } else {
                line(
                    buf,
                    area,
                    &[Piece::new(seen.named("Stun —"), colors.muted())],
                );
            }
        }
    }
}

/// A clock's colour: `token`'s while it runs, muted while it does not.
fn running(left: Option<u32>, token: Token, seen: &Seen<'_>) -> Style {
    if left.is_some_and(|left| left > 0) {
        seen.colors.text(token)
    } else {
        seen.colors.muted()
    }
}

/// What a hand holds, or the spell prepared, after which: a link to it on
/// the window's own character, as the game sends it.
pub(super) fn hands(
    widget: &Widget,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let colors = seen.colors;
    let state = seen.state();
    let (label, said, link, token) = if *widget == Widget::Prepared {
        let spell = match state.map(|state| state.prepared.as_deref()) {
            None => "?",
            Some(None) => "none",
            Some(Some(spell)) if spell.eq_ignore_ascii_case("none") => "none",
            Some(Some(spell)) => spell,
        };
        let link = state
            .and_then(|state| state.prepared_id.clone())
            .map(|exist| RunLink::Object {
                exist,
                noun: String::new(),
                coord: None,
            });
        ("Spell", spell.to_owned(), link, Token::Mana)
    } else {
        let (label, held) = if *widget == Widget::RightHand {
            ("Right", state.map(|state| &state.right_hand))
        } else {
            ("Left", state.map(|state| &state.left_hand))
        };
        match held {
            None | Some(Hand::Unknown) => (label, "?".to_owned(), None, Token::Muted),
            Some(Hand::Empty) => (label, "empty".to_owned(), None, Token::Muted),
            Some(Hand::Holding { id, noun, name }) => {
                let link = id.as_ref().map(|id| RunLink::Object {
                    exist: id.clone(),
                    noun: noun.clone().unwrap_or_default(),
                    coord: None,
                });
                (label, name.clone(), link, Token::Object)
            }
        }
    };
    let pieces = [
        Piece::new(format!("{}: ", seen.named(label)), colors.muted()),
        Piece::linked(said, colors.text(token), link),
    ];
    draw_row(
        buf,
        (area.x, area.y, area.width),
        &pieces,
        hits,
        seen.linked(),
    );
}

/// Where the character aims, as the game last said.
pub(super) fn aim(buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let at = seen
        .state()
        .filter(|state| state.aim_said)
        .and_then(|state| state.aiming.as_deref());
    let text = seen.named(&format!("Aim: {}", at.unwrap_or("—")));
    let style = if at.is_some() {
        seen.colors.text(Token::Accent)
    } else {
        seen.colors.muted()
    };
    line(buf, area, &[Piece::new(text, style)]);
}

/// An indicator: lit in its colour when on, dim when off, asking when the
/// game has not said.
pub(super) fn indicator(buf: &mut Buffer, area: Rect, indicator: Indicator, seen: &Seen<'_>) {
    let colors = seen.colors;
    let known = seen.state().and_then(|state| {
        state
            .status
            .is_known(indicator.id())
            .then(|| state.status.get(indicator.id()))
    });
    let name = seen.named(indicator.name());
    let (text, style) = match known {
        Some(true) => (
            format!(" {name} "),
            Style::new()
                .fg(colors.color(Token::Canvas))
                .bg(colors.color(indicator.token())),
        ),
        Some(false) => (format!(" {name} "), colors.muted()),
        None => (format!(" {name} ? "), colors.muted()),
    };
    line(buf, area, &[Piece::new(text, style)]);
}

/// The custom statuses the triggers lit, each with its time left.
pub(super) fn statuses(buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let colors = seen.colors;
    let now = seen.state().and_then(GameState::game_time_now);
    let lit: Vec<(&str, Option<u32>)> = seen.story.statuses.lit(now).collect();
    if lit.is_empty() {
        line(
            buf,
            area,
            &[Piece::new("No custom status is lit.", colors.muted())],
        );
        return;
    }
    let mut row: Row = Vec::new();
    for (name, left) in lit {
        let text = match left {
            Some(left) => format!(" {name} {} ", clock(left)),
            None => format!(" {name} "),
        };
        row.push(word(
            text,
            Style::new()
                .fg(colors.color(Token::Canvas))
                .bg(colors.color(Token::Accent)),
        ));
        row.push(word(" ", colors.canvas()));
    }
    let mut state = super::State::default();
    super::rows(buf, area, &[row], (seen, &mut Hits::default()), &mut state);
}

/// What a one-line widget of words says of the character: its level, its
/// training points, those converted, its society, its encumbrance in the
/// game's sentence, its lag.
pub(super) fn said(widget: &Widget, buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let colors = seen.colors;
    let state = seen.state();
    let (text, style) = match widget {
        Widget::Level => (sheet::level(state), colors.canvas()),
        Widget::TrainingPoints => (sheet::training(state), colors.canvas()),
        Widget::ConvertedTrainingPoints => (sheet::converted_training(state), colors.canvas()),
        Widget::Society => (sheet::society(state), colors.canvas()),
        Widget::EncumbranceDetail => (
            state
                .and_then(|state| state.character.encumbrance.detail.clone())
                .unwrap_or_else(|| "Encumbrance unknown".to_owned()),
            colors.canvas(),
        ),
        _ => return lag(buf, area, seen),
    };
    line(buf, area, &[Piece::new(seen.named(&text), style)]);
}

/// The game's lag, as its last [`LAG_OF`] answers to what was typed had
/// it, in the colour its time reads in; a dash before anything is typed.
fn lag(buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    use hydra_ui::perf::{Grade, LAG, took};
    let colors = seen.colors;
    let label = seen.named("Lag");
    let Some((median, _)) = seen.story.perf.reply.last_spread(LAG_OF) else {
        line(
            buf,
            area,
            &[Piece::new(format!("{label} —"), colors.muted())],
        );
        return;
    };
    let token = match LAG.grade(median) {
        Grade::Quick => Token::Stamina,
        Grade::Noticeable => Token::Warning,
        Grade::Slow => Token::Wrong,
    };
    line(
        buf,
        area,
        &[Piece::new(
            format!("{label} {}", took(median)),
            colors.text(token),
        )],
    );
}

/// The rows of a widget of the character's that is a list: its experience
/// numbers, its resources, its objectives, the world's events; `width` for
/// the resources' bars.
pub(super) fn listed(widget: &Widget, seen: &Seen<'_>, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let state = seen.state();
    let mut rows: Vec<Row> = seen.who.map(|who| note(who, colors)).into_iter().collect();
    let plain = |text: String| vec![word(text, colors.canvas())];
    match widget {
        Widget::ExperienceTotals => {
            let lines = state.map(sheet::experience).unwrap_or_default();
            if lines.is_empty() {
                rows.push(note("Experience unknown", colors));
            }
            rows.extend(lines.into_iter().map(plain));
        }
        Widget::Resources => match state {
            Some(state) => {
                let found = resources(state, seen, width);
                if found.is_empty() {
                    rows.push(note("Resources unknown", colors));
                }
                rows.extend(found);
            }
            None => rows.push(note("Resources unknown", colors)),
        },
        Widget::Objectives => match state {
            Some(state) if state.objectives.is_empty() => rows.push(note("No objectives", colors)),
            Some(state) => rows.extend(sheet::objectives(state).into_iter().map(plain)),
            None => rows.push(note("Objectives unknown", colors)),
        },
        _ => match state {
            Some(state) => {
                let events: Vec<String> = sheet::world_events(state)
                    .into_iter()
                    .map(|(realm, text, left)| sheet::event_line(realm, text, left))
                    .collect();
                if events.is_empty() {
                    rows.push(note("No world events.", colors));
                }
                rows.extend(events.into_iter().map(plain));
            }
            None => rows.push(note("World events unknown", colors)),
        },
    }
    rows
}

/// The resource the character's profession gathers, and its kin, each a
/// bar `width` wide against its cap.
fn resources(state: &GameState, seen: &Seen<'_>, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let fill = colors.color(Token::Mind);
    sheet::resources(state)
        .into_iter()
        .map(|resource| match resource {
            Resource::Gauge {
                label, amount, cap, ..
            } => gauge_row(
                width,
                (&label, &format!("{}/{}", grouped(amount), grouped(cap))),
                Some(sheet::percent_of(amount, cap)),
                (fill, colors),
            ),
            Resource::Line { label, amount, .. } => vec![word(
                format!("{label}: {}", grouped(amount)),
                colors.canvas(),
            )],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Colors;
    use crate::widgets::tests::{drawn, seen_of};

    /// The fixture's vitals, roundtime and hands, each on its row.
    #[test]
    fn the_vitals_clocks_and_hands_are_drawn() {
        let (story, snapshot) = (hydra_ui::fixture::story(), hydra_ui::fixture::snapshot());
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let (text, _) = drawn(&Widget::Health, &seen, (30, 1));
        assert!(
            text[0].starts_with("HP █") && text[0].ends_with("348/400"),
            "{text:?}"
        );
        let (text, _) = drawn(&Widget::Roundtime, &seen, (20, 1));
        assert!(text[0].starts_with("RT 30s ▮"), "{text:?}");
        let (text, _) = drawn(&Widget::LeftHand, &seen, (40, 1));
        assert_eq!(text[0], "Left: a steel broadsword");
        let (text, _) = drawn(&Widget::Level, &seen, (20, 1));
        assert_eq!(text[0], "Level ?");
        let (text, _) = drawn(&Widget::TrainingPoints, &seen, (30, 1));
        assert_eq!(text[0], "PTPs ? · MTPs ?");
        let (text, _) = drawn(&Widget::Lag, &seen, (20, 1));
        assert_eq!(text[0], "Lag —");
        let (text, _) = drawn(&Widget::Objectives, &seen, (20, 2));
        assert_eq!(text[0], "No objectives");
        let (text, _) = drawn(&Widget::WorldEvents, &seen, (20, 2));
        assert_eq!(text[0], "No world events.");
        let (text, _) = drawn(&Widget::ExperienceTotals, &seen, (20, 2));
        assert_eq!(text[0], "Experience unknown");
    }
}
