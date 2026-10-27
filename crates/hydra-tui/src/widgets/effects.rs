//! The effect lists, with the character's tracked effects: the four lists
//! (Active spells, Buffs, Debuffs, Cooldowns), the Missing widget, and the
//! Timers panel that merges them.
//!
//! Each effect up is a row on a bar: its name, or its tracked label, cut
//! short, its time left pinned to the right (`[HH:MM]` from an hour,
//! `[MM:SS]` under), and the row filled behind them by the time left in its
//! tracked colour, its spell's circle's, or its list's. A
//! tracked one with a command runs it when clicked. A tracked effect with
//! missing on that is not up is listed under *Missing* at the top of its
//! list, and in the Missing widget. The tracked effects are the
//! character's, kept beside its layout by the windows, where they are
//! tracked and changed; a terminal reads them.
//!
//! The Timers panel merges the buffs, debuffs and cooldowns, each row
//! marked with its list's glyph, after the player's own custom timers.

use hydra_board::tracked::{self, Tracked, TrackedEffects};
use hydra_model::GameState;
use hydra_model::state::custom_timers::List;
use hydra_ui::effects::{Up, circle_color, circle_palette, own_timers, up};
use hydra_ui::theme::Token;
use hydra_ui::widget::Category;
use ratatui::style::Color;

use super::{Row, Seen, button, effect_bar, note, tinted, word};
use crate::theme::rgb;

/// The character's tracked effects, read from its file in `data` off the
/// drawing thread and kept until the file changes; none before the first
/// read, with no file, or one of another version.
fn tracking(seen: &Seen<'_>) -> TrackedEffects {
    let Some((seat, data)) = seen.seated else {
        return TrackedEffects::default();
    };
    let path = tracked::file(&data.join("layouts"), seat.instance.as_deref(), &seat.name);
    let key = format!("tui-tracked:{}", path.display());
    hydra_board::disk::Disk::hydras()
        .kept(&key, &path, None, TrackedEffects::read)
        .map(|(_, tracking)| tracking)
        .unwrap_or_default()
}

/// An effect up as a bar `width` wide, after `mark` in the Timers panel:
/// its label or name and its time left, in its colour; a button running
/// its tracked command, on the window's own character's.
fn effect_row(
    row: &Up<'_>,
    (state, tracking): (&GameState, &TrackedEffects),
    (seen, width): (&Seen<'_>, u16),
    mark: Option<(&str, Token)>,
) -> Row {
    let colors = seen.colors;
    let entry = tracking.find(row.category, &row.effect.text);
    let name = entry
        .and_then(|entry| entry.label.as_deref())
        .unwrap_or(&row.effect.text);
    let said = row
        .left
        .map_or_else(String::new, |left| seen.times.left(left));
    let fill = entry
        .and_then(|entry| entry.color)
        .or_else(|| circle_color(&circle_palette(), &row.effect.text))
        .map_or_else(|| colors.color(row.category.token()), rgb);
    let mut bits = Vec::new();
    let mut width = width;
    if let Some((glyph, token)) = mark {
        bits.push(word(format!("{glyph} "), colors.text(token)));
        width = width.saturating_sub(2);
    }
    let mut gauge = effect_bar(width, (name, &said), row.effect.percent, (fill, colors));
    if seen.own
        && let Some(command) = entry.and_then(|entry| tracked::command(entry, state))
        && let Some(label) = gauge.first_mut()
    {
        label.press = Some(format!("typed:{command}"));
    }
    bits.extend(gauge);
    bits
}

/// The tracked effects not up, under *Missing*, each a button running its
/// command when it has one.
fn missing_rows(gone: &[&Tracked], (state, seen): (&GameState, &Seen<'_>)) -> Vec<Row> {
    let colors = seen.colors;
    if gone.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![vec![word("Missing", colors.text(Token::Warning))]];
    for entry in gone {
        let name = entry.label.as_deref().unwrap_or(&entry.name);
        let style = entry.color.map_or_else(
            || colors.text(Token::Warning),
            |color| tinted(rgb(color), colors),
        );
        let shown = format!("  {name}");
        rows.push(vec![
            match tracked::command(entry, state).filter(|_| seen.own) {
                Some(command) => button(shown, style, format!("typed:{command}")),
                None => word(shown, style),
            },
        ]);
    }
    rows
}

/// One of the four lists: its Missing, then its rows, a bar each.
pub(super) fn list(category: Category, seen: &Seen<'_>, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note(format!("{} unknown", category.name()), colors)];
    };
    let tracking = tracking(seen);
    let mut rows = missing_rows(&tracking.missing(category, state), (state, seen));
    let up = up(state, category);
    if up.is_empty() {
        rows.push(note("None.", colors));
    }
    for row in &up {
        rows.push(effect_row(row, (state, &tracking), (seen, width), None));
    }
    rows
}

/// The Missing widget: every tracked effect with missing on that is not
/// up, in every list.
pub(super) fn missing(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Missing unknown", colors)];
    };
    let tracking = tracking(seen);
    let gone: Vec<&Tracked> = Category::ALL
        .into_iter()
        .flat_map(|category| tracking.missing(category, state))
        .collect();
    if gone.is_empty() {
        return vec![note("Nothing missing.", colors)];
    }
    missing_rows(&gone, (state, seen))
        .into_iter()
        .skip(1)
        .collect()
}

/// Every tracked effect that is missing, by the name it is shown by, with
/// what a click on it types when it types anything; and how many effects
/// are tracked.
pub(crate) fn gone(seen: &Seen<'_>) -> (Vec<(String, Option<String>)>, usize) {
    let tracking = tracking(seen);
    let tracked = tracking.effects.len();
    let Some(state) = seen.state() else {
        return (Vec::new(), tracked);
    };
    let gone = Category::ALL
        .into_iter()
        .flat_map(|category| tracking.missing(category, state))
        .map(|entry| {
            let name = entry.label.clone().unwrap_or_else(|| entry.name.clone());
            let command = tracked::command(entry, state).filter(|_| seen.own);
            (name, command)
        })
        .collect();
    (gone, tracked)
}

/// A list's mark in the Timers panel.
fn glyph(category: Category) -> (&'static str, Token) {
    match category {
        Category::ActiveSpells => ("✦", Token::ActiveSpells),
        Category::Buffs => ("▲", Token::Buffs),
        Category::Debuffs => ("▼", Token::Debuffs),
        Category::Cooldowns => ("◷", Token::Cooldowns),
    }
}

/// The Timers panel: the player's own timers, then the buffs, debuffs and
/// cooldowns merged, each row marked with its list's glyph.
pub(super) fn timers(seen: &Seen<'_>, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Timers unknown", colors)];
    };
    let tracking = tracking(seen);
    let mut rows = Vec::new();
    let accent: Color = colors.color(Token::Accent);
    for (effect, left) in own_timers(state, List::Custom, "") {
        let mut row = vec![word("◆ ", tinted(accent, colors))];
        row.extend(effect_bar(
            width.saturating_sub(2),
            (&effect.text, &seen.times.left(left)),
            effect.percent,
            (accent, colors),
        ));
        rows.push(row);
    }
    for category in [Category::Buffs, Category::Debuffs, Category::Cooldowns] {
        for row in up(state, category) {
            rows.push(effect_row(
                &row,
                (state, &tracking),
                (seen, width),
                Some(glyph(category)),
            ));
        }
    }
    if rows.is_empty() {
        rows.push(note("None.", colors));
    }
    rows
}

#[cfg(test)]
mod tests {
    use hydra_board::Seat;
    use hydra_model::Effect;
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::hits::Target;
    use crate::theme::Colors;
    use crate::widgets::PRESS;
    use crate::widgets::tests::{drawn, seen_of};

    /// A state whose `category` lists `names`, half full.
    fn listing(lists: &[(Category, &[&str])]) -> GameState {
        let mut state = GameState::default();
        for (category, names) in lists {
            state.effects.clear_category(category.game_id());
            for name in *names {
                state.effects.insert(
                    format!("{}:{name}", category.game_id()),
                    Effect {
                        category: category.game_id().to_owned(),
                        text: (*name).to_owned(),
                        ends_at: None,
                        percent: 50,
                    },
                );
            }
        }
        state
    }

    /// The tracked effects are read from the character's file: a tracked
    /// one up wears its label and runs its command; one not up is missing,
    /// in its list and in the Missing widget.
    #[test]
    fn tracked_effects_are_read_and_shown() {
        let data = std::env::temp_dir().join(format!("hydra-tui-tracked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("layouts")).expect("made");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        std::fs::write(
            tracked::file(&data.join("layouts"), seat.instance.as_deref(), &seat.name),
            r#"{"version":1,"effects":[
                {"category":"buffs","name":"Rapid Fire","label":"RF","command":"incant 515"},
                {"category":"buffs","name":"Mobility"}]}"#,
        )
        .expect("written");
        let story = Story::default();
        let snapshot = hydra_session::Snapshot {
            state: listing(&[(Category::Buffs, &["Rapid Fire", "Heroism"])]),
            ..hydra_ui::fixture::snapshot()
        };
        let colors = Colors::default();
        let mut seen = seen_of(&story, Some(&snapshot), &colors);
        seen.seated = Some((seat.as_ref(), data.as_path()));
        let (text, hits) = drawn(&Widget::Effects(Category::Buffs), &seen, (30, 6));
        assert_eq!(text[0], "Missing");
        assert_eq!(text[1], "  Mobility");
        // In the game's order, as the model files them.
        assert!(text[2].starts_with("Heroism"), "{text:?}");
        assert!(text[3].starts_with("RF"), "{text:?}");
        assert_eq!(
            hits.at(0, 3),
            Some(&Target::Button(format!("{PRESS}typed:incant 515")))
        );
        let (text, _) = drawn(&Widget::Missing, &seen, (30, 3));
        assert_eq!(text[0], "  Mobility");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// The Timers panel merges its lists, each row marked; with nothing
    /// up it says so.
    #[test]
    fn the_timers_merge_their_lists() {
        let story = Story::default();
        let snapshot = hydra_session::Snapshot {
            state: listing(&[
                (Category::Debuffs, &["Vulnerable"]),
                (Category::ActiveSpells, &["Heroism"]),
            ]),
            ..hydra_ui::fixture::snapshot()
        };
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let (text, _) = drawn(&Widget::Timers, &seen, (30, 3));
        assert!(text[0].starts_with("▼ Vulnerable"), "{text:?}");
        assert!(
            !text.iter().any(|row| row.contains("Heroism")),
            "not merged"
        );
        let empty = hydra_session::Snapshot {
            state: GameState::default(),
            ..hydra_ui::fixture::snapshot()
        };
        let seen = seen_of(&story, Some(&empty), &colors);
        let (text, _) = drawn(&Widget::Timers, &seen, (30, 2));
        assert_eq!(text[0], "None.");
    }
}
