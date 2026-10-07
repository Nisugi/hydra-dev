//! The effect lists, with the character's tracked effects (`crate::tracked`):
//! the four lists (Active spells, Buffs, Debuffs, Cooldowns), the Missing
//! widget, and the Timers panel that merges them.
//!
//! A tracked row wears its colour and label, and its name runs its command
//! when clicked. A row that is a spell wears its circle's colour
//! (`super::circles`) when it has no colour of its own. A tracked effect with missing on that is not up is listed in
//! an amber Missing box at the top. Right-click a row to track it, untrack
//! it, or change what it carries; *Track all listed* tracks every row.

use std::borrow::Cow;

use egui::{Color32, RichText, Sense};
use hydra_model::state::custom_timers::List;
use hydra_model::{Effect, GameState};
use serde::{Deserialize, Serialize};

use super::Clicked;
use super::circles::{self, Circles};
use super::status::{Category, clock};
use crate::bar::{Amount, Bar, Says};
use crate::theme::{self, T};
use crate::tracked::{self, Change, Tracked, TrackedEffects};

/// One row of a list: an effect that is up, and its time left. A timer of
/// the player's own is a row too, made an effect of its list.
struct Up<'a> {
    category: Category,
    effect: Cow<'a, Effect>,
    left: Option<u32>,
}

/// The player's own timers in `list` that are running at the game's
/// second `now`: each as an effect of the list `game_id`, filled by how
/// much of it is left, and its seconds left.
fn own_timers(state: &GameState, list: List, game_id: &str) -> Vec<(Effect, u32)> {
    let Some(now) = state.game_time_now() else {
        return Vec::new();
    };
    state
        .custom_timers
        .timers()
        .filter(|(_, timer)| timer.list == list)
        .filter_map(|(name, timer)| {
            let left = timer.ends.checked_sub(now).filter(|left| *left > 0)?;
            let whole = timer
                .set_at
                .and_then(|set_at| timer.ends.checked_sub(set_at))
                .filter(|whole| *whole >= left);
            let percent = whole.map_or(100, |whole| left * 100 / whole);
            Some((
                Effect {
                    category: game_id.to_owned(),
                    text: name.to_owned(),
                    ends_at: Some(timer.ends),
                    percent,
                },
                left,
            ))
        })
        .collect()
}

/// The effects of `category` that are up, one per name: the one with the
/// most time left, in the game's order.
fn up(state: &GameState, category: Category) -> Vec<Up<'_>> {
    let now = state.game_time_now();
    let mut rows: Vec<Up<'_>> = Vec::new();
    for (id, effect) in state.effects.in_category(category.game_id()) {
        // Still listed, but run out by the clock: down, as Missing has it.
        if now.is_some_and(|now| state.effects.active(id, now) == Some(false)) {
            continue;
        }
        let left = now.and_then(|now| state.effects.remaining(id, now));
        match rows.iter_mut().find(|row| row.effect.text == effect.text) {
            Some(row) if left > row.left => {
                row.effect = Cow::Borrowed(effect);
                row.left = left;
            }
            Some(_) => {}
            None => rows.push(Up {
                category,
                effect: Cow::Borrowed(effect),
                left,
            }),
        }
    }
    // The player's own timers filed with this list, after the game's.
    let list = List::named(category.game_id()).unwrap_or_default();
    for (effect, left) in own_timers(state, list, category.game_id()) {
        rows.push(Up {
            category,
            effect: Cow::Owned(effect),
            left: Some(left),
        });
    }
    rows
}

/// One of the four lists: its Missing box, then its rows, a bar each.
pub(super) fn list(
    ui: &mut egui::Ui,
    category: Category,
    state: Option<&GameState>,
    (tracked, circles): (Option<&TrackedEffects>, Option<&Circles>),
) -> Option<Clicked> {
    let Some(state) = state else {
        ui.weak(format!("{} unknown", category.name()));
        return None;
    };
    let mut clicked = None;
    if let Some(tracked) = tracked {
        missing_box(ui, state, &tracked.missing(category, state), &mut clicked);
    }
    let rows = up(state, category);
    let names: Vec<String> = rows.iter().map(|row| row.effect.text.clone()).collect();
    for row in &rows {
        if let Some(asked) = bar(ui, row, state, (tracked, circles), &names, None) {
            clicked = Some(asked);
        }
    }
    if rows.is_empty() {
        ui.weak("None.");
    }
    clicked
}

/// The Missing widget: every tracked effect with missing on that is not up,
/// in every list.
pub(super) fn missing(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    tracked: Option<&TrackedEffects>,
) -> Option<Clicked> {
    let (Some(state), Some(tracked)) = (state, tracked) else {
        ui.weak("Missing unknown");
        return None;
    };
    let mut clicked = None;
    let mut any = false;
    for category in Category::ALL {
        for entry in tracked.missing(category, state) {
            any = true;
            missing_row(ui, state, entry, &mut clicked);
        }
    }
    if !any {
        ui.weak("Nothing missing.");
    }
    clicked
}

/// The Timers panel's own settings: which lists it merges, and how.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TimersLook {
    /// The lists merged in.
    pub(crate) lists: Vec<Category>,
    /// Only the tracked effects: the player's own pick.
    pub(crate) only_tracked: bool,
    /// The Missing box at the top.
    pub(crate) missing: bool,
    /// The player's own custom timers, after the lists.
    #[serde(default = "shown")]
    pub(crate) custom: bool,
}

/// On, for a switch a page kept before it had it.
const fn shown() -> bool {
    true
}

impl Default for TimersLook {
    /// Buffs, debuffs and cooldowns, every one, no Missing box, and the
    /// player's own timers.
    fn default() -> Self {
        Self {
            lists: vec![Category::Buffs, Category::Debuffs, Category::Cooldowns],
            only_tracked: false,
            missing: false,
            custom: true,
        }
    }
}

impl TimersLook {
    /// Whether it merges `category`.
    pub(crate) fn shows(&self, category: Category) -> bool {
        self.lists.contains(&category)
    }
}

/// The Timers panel: the lists it merges, each row marked with its list's
/// glyph, and the Missing box when it is on.
pub(super) fn timers(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    (tracked, circles): (Option<&TrackedEffects>, Option<&Circles>),
    look: &TimersLook,
) -> Option<Clicked> {
    let Some(state) = state else {
        ui.weak("Timers unknown");
        return None;
    };
    let shown: Vec<Category> = Category::ALL
        .into_iter()
        .filter(|category| look.shows(*category))
        .collect();
    let mut clicked = None;
    if look.missing
        && let Some(tracked) = tracked
    {
        let gone: Vec<&Tracked> = shown
            .iter()
            .flat_map(|category| tracked.missing(*category, state))
            .collect();
        missing_box(ui, state, &gone, &mut clicked);
    }
    let mut any = false;
    if look.custom {
        for (effect, left) in own_timers(state, List::Custom, "") {
            any = true;
            own_bar(ui, &effect, left);
        }
    }
    for category in shown {
        let rows = up(state, category);
        let names: Vec<String> = rows.iter().map(|row| row.effect.text.clone()).collect();
        for row in rows.iter().filter(|row| {
            !look.only_tracked
                || tracked.is_some_and(|tracked| tracked.find(category, &row.effect.text).is_some())
        }) {
            any = true;
            let mark = Some(glyph(category));
            if let Some(asked) = bar(ui, row, state, (tracked, circles), &names, mark) {
                clicked = Some(asked);
            }
        }
    }
    if !any {
        ui.weak("None.");
    }
    clicked
}

/// One of the player's own custom timers in the Timers panel: its mark,
/// its name and time left, and a bar of how much is left.
fn own_bar(ui: &mut egui::Ui, effect: &Effect, left: u32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("◆").color(theme::color(ui.ctx(), T::Accent)));
        ui.add(
            Bar::new(
                &format!("{} {}", effect.text, clock(left)),
                Some(Amount {
                    percent: effect.percent,
                    current: None,
                    max: None,
                }),
            )
            .fill(theme::color(ui.ctx(), T::Accent))
            .size([ui.available_width(), 16.0])
            .says(Says {
                label: true,
                numbers: false,
                percent: false,
                words: false,
            }),
        );
    });
}

/// A list's mark in the Timers panel.
fn glyph(category: Category) -> (&'static str, T) {
    match category {
        Category::ActiveSpells => ("✦", T::ActiveSpells),
        Category::Buffs => ("▲", T::Buffs),
        Category::Debuffs => ("▼", T::Debuffs),
        Category::Cooldowns => ("⏱", T::Cooldowns),
    }
}

/// One effect that is up, as a bar: its label or name and time left, in its
/// colour, its spell's circle's, or its list's; a click runs its command, a
/// right-click its menu.
fn bar(
    ui: &mut egui::Ui,
    row: &Up<'_>,
    state: &GameState,
    (tracked, circles): (Option<&TrackedEffects>, Option<&Circles>),
    names: &[String],
    mark: Option<(&str, T)>,
) -> Option<Clicked> {
    let entry = tracked.and_then(|tracked| tracked.find(row.category, &row.effect.text));
    let name = entry
        .and_then(|entry| entry.label.as_deref())
        .unwrap_or(&row.effect.text);
    let label = match row.left {
        Some(seconds) => format!("{name} {}", clock(seconds)),
        None => name.to_owned(),
    };
    let fill = entry
        .and_then(|entry| entry.color)
        .or_else(|| circles.and_then(|circles| circles::color(circles, &row.effect.text)))
        .map_or_else(
            || theme::color(ui.ctx(), row.category.token()),
            |[r, g, b]| Color32::from_rgb(r, g, b),
        );
    let amount = Amount {
        percent: row.effect.percent,
        current: None,
        max: None,
    };
    let mut clicked = None;
    let mut row = |ui: &mut egui::Ui| {
        if let Some((glyph, token)) = mark {
            ui.label(RichText::new(glyph).color(theme::color(ui.ctx(), token)));
        }
        let drawn = ui.add(
            Bar::new(&label, Some(amount))
                .fill(fill)
                .size([ui.available_width(), 16.0])
                .says(Says {
                    label: true,
                    numbers: false,
                    percent: false,
                    words: false,
                }),
        );
        if tracked.is_none() {
            return;
        }
        let command = entry.and_then(|entry| tracked::command(entry, state));
        let click = ui.interact(
            drawn.rect,
            drawn.id.with(("effect", row.category, &row.effect.text)),
            Sense::click(),
        );
        let click = match &command {
            Some(command) => click.on_hover_text(format!("Click: {command}")),
            None => click,
        };
        if click.clicked()
            && let Some(command) = command
        {
            clicked = Some(Clicked::Send(command));
        }
        click.context_menu(|ui| {
            if let Some(change) = row_menu(ui, row.category, &row.effect.text, entry, names) {
                clicked = Some(Clicked::Track(change));
            }
        });
    };
    // Only the Timers panel marks its rows: a list's bars stay one under
    // another, spaced as a list's are.
    if mark.is_some() {
        ui.horizontal(|ui| row(ui));
    } else {
        row(ui);
    }
    clicked
}

/// The amber Missing box: each tracked effect not up, its name a button
/// when it has something to send.
fn missing_box(
    ui: &mut egui::Ui,
    state: &GameState,
    gone: &[&Tracked],
    clicked: &mut Option<Clicked>,
) {
    if gone.is_empty() {
        return;
    }
    let warning = theme::color(ui.ctx(), T::Warning);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, warning))
        .inner_margin(4.0)
        .show(ui, |ui| {
            ui.label(RichText::new("Missing").small().color(warning));
            for entry in gone {
                missing_row(ui, state, entry, clicked);
            }
        });
}

/// One missing effect: its label or name, a link when clicking sends
/// something, and its menu on a right-click.
fn missing_row(
    ui: &mut egui::Ui,
    state: &GameState,
    entry: &Tracked,
    clicked: &mut Option<Clicked>,
) {
    let name = entry.label.as_deref().unwrap_or(&entry.name);
    let color = entry.color.map_or_else(
        || theme::color(ui.ctx(), T::Warning),
        |[r, g, b]| Color32::from_rgb(r, g, b),
    );
    let response = match tracked::command(entry, state) {
        Some(command) => {
            let link = ui
                .link(RichText::new(name).color(color))
                .on_hover_text(format!("Click: {command}"));
            if link.clicked() {
                *clicked = Some(Clicked::Send(command));
            }
            link
        }
        None => ui.label(RichText::new(name).color(color)),
    };
    response.context_menu(|ui| {
        if let Some(change) = row_menu(ui, entry.category, &entry.name, Some(entry), &[]) {
            *clicked = Some(Clicked::Track(change));
        }
    });
}

/// A row's right-click menu: track or untrack it, and for a tracked one, its
/// Missing, colour, label and command; and track every row listed.
fn row_menu(
    ui: &mut egui::Ui,
    category: Category,
    name: &str,
    entry: Option<&Tracked>,
    names: &[String],
) -> Option<Change> {
    let effect = name.to_owned();
    let mut change = None;
    match entry {
        None => {
            if ui.button("Track").clicked() {
                change = Some(Change::Track(category, effect.clone()));
                ui.close();
            }
        }
        Some(entry) => {
            if ui.button("Untrack").clicked() {
                change = Some(Change::Untrack(category, effect.clone()));
                ui.close();
            }
            let mut missing = entry.missing;
            if ui.checkbox(&mut missing, "List when missing").changed() {
                change = Some(Change::Missing(category, effect.clone(), missing));
            }
            ui.horizontal(|ui| {
                let mut rgb = entry.color.unwrap_or([0x80, 0x80, 0x80]);
                ui.label("Colour");
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    change = Some(Change::Color(category, effect.clone(), Some(rgb)));
                }
                if entry.color.is_some() && ui.small_button("Its list's").clicked() {
                    change = Some(Change::Color(category, effect.clone(), None));
                }
            });
            if let Some(typed) = typed(
                ui,
                ("label", category, name),
                "Label",
                entry.label.as_deref(),
            ) {
                change = Some(Change::Label(category, effect.clone(), Some(typed)));
            }
            if let Some(typed) = typed(
                ui,
                ("command", category, name),
                "Command",
                entry.command.as_deref(),
            ) {
                change = Some(Change::Command(category, effect.clone(), Some(typed)));
            }
        }
    }
    if !names.is_empty() {
        ui.separator();
        if ui.button("Track all listed").clicked() {
            change = Some(Change::TrackAll(category, names.to_vec()));
            ui.close();
        }
    }
    change
}

/// A field in a menu, with what it holds now; what was typed, once Enter is
/// pressed or the field is left changed.
fn typed(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    now: Option<&str>,
) -> Option<String> {
    let id = egui::Id::new(("tracked-field", key));
    let now = now.unwrap_or_default().to_owned();
    let mut text = ui
        .data_mut(|data| data.get_temp::<String>(id))
        .unwrap_or_else(|| now.clone());
    let mut done = None;
    let mut editing = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let field = ui.add(egui::TextEdit::singleline(&mut text).desired_width(140.0));
        editing = field.has_focus();
        if field.lost_focus() && text != now {
            done = Some(text.trim().to_owned());
        }
    });
    if editing {
        ui.data_mut(|data| data.insert_temp(id, text));
    } else {
        ui.data_mut(|data| data.remove::<String>(id));
    }
    done
}

/// The Timers panel's two switches, as its page names each: key, label, help.
const SWITCHES: [(&str, &str, &str); 3] = [
    (
        "custom",
        "Your own timers",
        "Show your custom timers, from .timer, a highlight or a script.",
    ),
    (
        "only_tracked",
        "Only tracked",
        "Show only the effects you track: your own pick of timers.",
    ),
    (
        "missing",
        "Missing box",
        "List the tracked effects that are not up, at the top.",
    ),
];

/// Whether `key` is on in `look`: a list's key is its category's game id.
fn is_on(look: &TimersLook, key: &str) -> Option<bool> {
    match key {
        "only_tracked" => Some(look.only_tracked),
        "missing" => Some(look.missing),
        "custom" => Some(look.custom),
        _ => Category::ALL
            .into_iter()
            .find(|category| category.game_id() == key)
            .map(|category| look.shows(category)),
    }
}

/// The Timers panel's page: a toggle for each list, then the switches.
pub(crate) fn timers_rows(look: Option<&TimersLook>) -> Vec<hydra_ui::settings::Row> {
    use hydra_ui::settings::{Row, RowKind, Value};
    let default = TimersLook::default();
    let now = look.cloned().unwrap_or_default();
    let lists =
        Category::ALL.map(|category| (category.game_id(), category.name(), "Merge this list in."));
    lists
        .iter()
        .chain(SWITCHES.iter())
        .map(|(key, label, help)| {
            let on = is_on(&now, key).unwrap_or_default();
            Row {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                help: (*help).to_owned(),
                kind: RowKind::Toggle,
                value: Value::On(on),
                here: is_on(&default, key) != Some(on),
                from: None,
            }
        })
        .collect()
}

/// Set the Timers panel's `key` to `to` (`on` or `off`), or its own.
///
/// # Errors
///
/// A key it does not have, or neither on nor off.
pub(crate) fn timers_set(look: &mut TimersLook, key: &str, to: Option<&str>) -> Result<(), String> {
    let on = match to {
        Some("on") => true,
        Some("off") => false,
        Some(other) => return Err(format!("{other:?} is neither on nor off")),
        None => is_on(&TimersLook::default(), key)
            .ok_or_else(|| format!("the timers panel has no {key}"))?,
    };
    match key {
        "only_tracked" => look.only_tracked = on,
        "missing" => look.missing = on,
        "custom" => look.custom = on,
        _ => {
            let category = Category::ALL
                .into_iter()
                .find(|category| category.game_id() == key)
                .ok_or_else(|| format!("the timers panel has no {key}"))?;
            look.lists.retain(|each| *each != category);
            if on {
                look.lists.push(category);
                look.lists.sort();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use hydra_model::{Effect, GameState};

    use super::*;

    /// A state whose `category` lists `names`, each two minutes from now.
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

    fn tracking(entries: &[(Category, &str)]) -> TrackedEffects {
        let mut tracked = TrackedEffects::default();
        for (category, name) in entries {
            tracked.apply(Change::Track(*category, (*name).to_owned()));
        }
        tracked
    }

    /// An effect still listed but run out by the clock is down: not a row
    /// of the list, where it would show as a live 0:00 beside Missing.
    #[test]
    fn a_run_out_effect_is_not_a_row() {
        let mut state = listing(&[(Category::Buffs, &["Heroism"])]);
        state.effects.insert(
            "Buffs:Celerity".to_owned(),
            Effect {
                category: "Buffs".to_owned(),
                text: "Celerity".to_owned(),
                ends_at: Some(100),
                percent: 0,
            },
        );
        let mut parser = hydra_protocol::Parser::new();
        for frame in parser.parse_line("<prompt time=\"200\">&gt;</prompt>") {
            state.apply(&frame);
        }
        let rows = up(&state, Category::Buffs);
        let names: Vec<&str> = rows.iter().map(|row| row.effect.text.as_str()).collect();
        assert_eq!(names, ["Heroism"]);
    }

    /// The state at the game's second `now`, with the player's own timers
    /// `timers`: a name, the second it ends, its list.
    fn timed(now: u32, timers: &[(&str, u32, &str)]) -> GameState {
        let mut state = listing(&[(Category::Buffs, &["Heroism"])]);
        let mut parser = hydra_protocol::Parser::new();
        for frame in parser.parse_line(&format!("<prompt time=\"{now}\">&gt;</prompt>")) {
            state.apply(&frame);
        }
        for (name, ends, list) in timers {
            state.apply(&hydra_protocol::Frame::Timer {
                id: (*name).to_owned(),
                value: *ends,
                category: Some((*list).to_owned()),
            });
        }
        state
    }

    /// A timer of the player's own filed with the buffs is a row of the
    /// Buffs list, with its time left and how much of it is left; one run
    /// out, or filed elsewhere, is not.
    #[test]
    fn a_players_timer_is_a_row_of_its_list() {
        let mut state = timed(
            1_000,
            &[
                ("cata", 1_090, "buff"),
                ("gone", 900, "buff"),
                ("stun", 1_030, "debuff"),
                ("mine", 1_030, "custom"),
            ],
        );
        // Set at 1,000; half its time gone at 1,045.
        let mut parser = hydra_protocol::Parser::new();
        for frame in parser.parse_line("<prompt time=\"1045\">&gt;</prompt>") {
            state.apply(&frame);
        }
        let rows = up(&state, Category::Buffs);
        let names: Vec<&str> = rows.iter().map(|row| row.effect.text.as_str()).collect();
        assert_eq!(names, ["Heroism", "cata"]);
        let cata = rows
            .iter()
            .find(|row| row.effect.text == "cata")
            .expect("a row");
        assert_eq!(cata.left, Some(45));
        assert_eq!(cata.effect.percent, 50);
    }

    /// The Timers panel shows the player's own custom timers, marked as
    /// theirs, until its page says not to.
    #[test]
    fn the_timers_panel_shows_the_players_own() {
        let state = timed(1_000, &[("mine", 1_090, "custom")]);
        let drawn = |look: TimersLook| {
            let state = state.clone();
            let harness = Harness::builder()
                .with_size((300.0, 200.0))
                .build_ui(move |ui| {
                    let _ = timers(ui, Some(&state), (None, None), &look);
                });
            harness.query_by_label_contains("mine").is_some()
        };
        assert!(drawn(TimersLook::default()), "shown");
        let mut off = TimersLook::default();
        timers_set(&mut off, "custom", Some("off")).expect("a switch");
        assert!(!drawn(off), "switched off");
    }

    /// A list shows a tracked effect that is down in its Missing box, a
    /// tracked one that is up by its label, and sends a tracked row's
    /// command when it is clicked.
    #[test]
    fn a_list_shows_its_missing_and_its_tracked_rows() {
        let state = listing(&[(Category::Buffs, &["Rapid Fire", "Heroism"])]);
        let mut tracked = tracking(&[
            (Category::Buffs, "Rapid Fire"),
            (Category::Buffs, "Mobility"),
        ]);
        tracked.apply(Change::Label(
            Category::Buffs,
            "Rapid Fire".into(),
            Some("RF".into()),
        ));
        tracked.apply(Change::Command(
            Category::Buffs,
            "Rapid Fire".into(),
            Some("incant 515".into()),
        ));
        let mut sent = None;
        let mut harness = Harness::builder().with_size((300.0, 200.0)).build_ui(|ui| {
            if let Some(clicked) = list(ui, Category::Buffs, Some(&state), (Some(&tracked), None)) {
                sent = Some(clicked);
            }
        });
        harness.run();
        assert!(harness.query_by_label("Missing").is_some());
        assert!(harness.query_by_label("Mobility").is_some(), "missing");
        assert!(harness.query_by_label("RF").is_some(), "its label");
        assert!(harness.query_by_label("Heroism").is_some(), "untracked");
        harness.get_by_label("RF").click();
        harness.run();
        drop(harness);
        assert!(matches!(sent, Some(Clicked::Send(command)) if command == "incant 515"));
    }

    /// The Missing widget lists every list's missing; nothing missing says so.
    #[test]
    fn the_missing_widget_lists_every_lists_missing() {
        let state = listing(&[
            (Category::ActiveSpells, &["Spirit Warding I"]),
            (Category::Cooldowns, &[]),
        ]);
        let tracked = tracking(&[
            (Category::ActiveSpells, "Spirit Warding I"),
            (Category::ActiveSpells, "Spirit Defense"),
            (Category::Cooldowns, "Surge of Strength"),
        ]);
        let harness = Harness::builder().with_size((300.0, 200.0)).build_ui(|ui| {
            let _ = missing(ui, Some(&state), Some(&tracked));
        });
        assert!(harness.query_by_label("Spirit Defense").is_some());
        assert!(harness.query_by_label("Surge of Strength").is_some());
        assert!(harness.query_by_label("Spirit Warding I").is_none(), "up");
        let none = TrackedEffects::default();
        let harness = Harness::builder().with_size((300.0, 200.0)).build_ui(|ui| {
            let _ = missing(ui, Some(&state), Some(&none));
        });
        assert!(harness.query_by_label("Nothing missing.").is_some());
    }

    /// The Timers panel merges the lists it is set to, each row marked;
    /// with only tracked on, just the tracked.
    #[test]
    fn the_timers_merge_their_lists_or_only_the_tracked() {
        let state = listing(&[
            (Category::Buffs, &["Rapid Fire"]),
            (Category::Debuffs, &["Vulnerable"]),
            (Category::ActiveSpells, &["Heroism"]),
        ]);
        let tracked = tracking(&[(Category::Debuffs, "Vulnerable")]);
        let drawn = |look: TimersLook| {
            let state = state.clone();
            let tracked = tracked.clone();
            Harness::builder()
                .with_size((300.0, 200.0))
                .build_ui(move |ui| {
                    let _ = timers(ui, Some(&state), (Some(&tracked), None), &look);
                })
        };
        let all = drawn(TimersLook::default());
        assert!(all.query_by_label("Rapid Fire").is_some());
        assert!(all.query_by_label("Vulnerable").is_some());
        assert!(all.query_by_label("▼").is_some(), "a debuff's mark");
        assert!(
            all.query_by_label("Heroism").is_none(),
            "active spells not merged"
        );
        let mut look = TimersLook::default();
        timers_set(&mut look, "only_tracked", Some("on")).expect("set");
        timers_set(&mut look, "Active Spells", Some("on")).expect("set");
        assert!(timers_set(&mut look, "weather", Some("on")).is_err());
        let picked = drawn(look);
        assert!(picked.query_by_label("Vulnerable").is_some());
        assert!(picked.query_by_label("Rapid Fire").is_none(), "not tracked");
        assert!(picked.query_by_label("Heroism").is_none(), "not tracked");
    }
}
