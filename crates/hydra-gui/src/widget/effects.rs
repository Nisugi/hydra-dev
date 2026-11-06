//! The effect lists, with the character's tracked effects (`crate::tracked`):
//! the four lists (Active spells, Buffs, Debuffs, Cooldowns), the Missing
//! widget, and the Timers panel that merges them.
//!
//! A tracked row wears its colour and label, and its name runs its command
//! when clicked. A row that is a spell wears its circle's colour
//! (`hydra_ui::effects`) when it has no colour of its own. A tracked effect
//! with missing on that is not up is listed in an amber Missing box at the
//! top. Right-click a row to track it, untrack it, or change what it
//! carries; *Track all listed* tracks every row.
//!
//! How rows are drawn ([`EffectRows`]): a spell by its name, its number or
//! both, each bar's height, the gap between bars, and the outline round
//! each bar's words. A bar's trough is a dull cast of its fill, so one
//! text colour reads over both without an outline. Every effects window
//! follows the character's choice ([`EveryEffects`]), and each list's page,
//! and the Timers panel's, may set its own over it ([`OwnRows`]).

use std::borrow::Cow;

use egui::{Color32, RichText, Sense};
use hydra_model::state::custom_timers::List;
use hydra_model::{Effect, GameState, spells};
use hydra_ui::effects::{Circles, Up, circle_color, own_timers, up};
use serde::{Deserialize, Serialize};

use super::Clicked;
use super::status::{Category, clock};
use crate::bar::{Amount, Bar, Says, Track};
use crate::theme::{self, T};
use crate::tracked::{self, Change, Tracked, TrackedEffects};

/// One of the four lists: its Missing box, then its rows, a bar each, as
/// `look` draws them.
pub(super) fn list(
    ui: &mut egui::Ui,
    category: Category,
    state: Option<&GameState>,
    (tracked, circles): (Option<&TrackedEffects>, Option<&Circles>),
    look: &EffectRows,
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
    look.spaced(ui, |ui| {
        for row in &rows {
            if let Some(asked) = bar(ui, row, state, (tracked, circles), &names, (None, look)) {
                clicked = Some(asked);
            }
        }
    });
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
    /// How its rows are drawn, where it says, over every effects window's.
    #[serde(default, skip_serializing_if = "OwnRows::is_plain")]
    pub(crate) rows: OwnRows,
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
            rows: OwnRows::default(),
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
/// glyph, and the Missing box when it is on; its rows drawn as `drawn_as`
/// says.
pub(super) fn timers(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    (tracked, circles): (Option<&TrackedEffects>, Option<&Circles>),
    (look, drawn_as): (&TimersLook, &EffectRows),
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
    drawn_as.spaced(ui, |ui| {
        if look.custom {
            for (effect, left) in own_timers(state, List::Custom, "") {
                any = true;
                own_bar(ui, &effect, left, (drawn_as.height, drawn_as.outline));
            }
        }
        for category in shown {
            let rows = up(state, category);
            let names: Vec<String> = rows.iter().map(|row| row.effect.text.clone()).collect();
            for row in rows.iter().filter(|row| {
                !look.only_tracked
                    || tracked
                        .is_some_and(|tracked| tracked.find(category, &row.effect.text).is_some())
            }) {
                any = true;
                let mark = Some(glyph(category));
                let drawn = (mark, drawn_as);
                if let Some(asked) = bar(ui, row, state, (tracked, circles), &names, drawn) {
                    clicked = Some(asked);
                }
            }
        }
    });
    if !any {
        ui.weak("None.");
    }
    clicked
}

/// One of the player's own custom timers in the Timers panel: its mark,
/// its name, and its time left at the right end of a bar `height` tall of
/// how much is left.
fn own_bar(ui: &mut egui::Ui, effect: &Effect, left: u32, (height, outline): (u8, u8)) {
    let left = clock(left);
    ui.horizontal(|ui| {
        ui.label(RichText::new("◆").color(theme::color(ui.ctx(), T::Accent)));
        ui.add(
            Bar::new(
                &effect.text,
                Some(Amount {
                    percent: effect.percent,
                    current: None,
                    max: None,
                }),
            )
            .fill(theme::color(ui.ctx(), T::Accent))
            .track(Track::Tinted)
            .outlined(outline)
            .size([ui.available_width(), f32::from(height)])
            .says(Says {
                label: true,
                numbers: false,
                percent: false,
                words: false,
            })
            .end(&left),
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

/// One effect that is up, as a bar: its label, or its name or spell's
/// number as `look` says, at the left, cut short before its time left at
/// the right; in its colour, its spell's circle's, or its list's. A click
/// runs its command, a right-click its menu.
fn bar(
    ui: &mut egui::Ui,
    row: &Up<'_>,
    state: &GameState,
    (tracked, circles): (Option<&TrackedEffects>, Option<&Circles>),
    names: &[String],
    (mark, look): (Option<(&str, T)>, &EffectRows),
) -> Option<Clicked> {
    let entry = tracked.and_then(|tracked| tracked.find(row.category, &row.effect.text));
    let called = look.called(&row.effect.text);
    let name = entry
        .and_then(|entry| entry.label.as_deref())
        .unwrap_or(&called);
    // Its time left at the bar's right end, its name cut short before it.
    let left = row.left.map(clock);
    let fill = entry
        .and_then(|entry| entry.color)
        .or_else(|| circles.and_then(|circles| circle_color(circles, &row.effect.text)))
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
            Bar::new(name, Some(amount))
                .fill(fill)
                .track(Track::Tinted)
                .outlined(look.outline)
                .size([ui.available_width(), f32::from(look.height)])
                .says(Says {
                    label: true,
                    numbers: false,
                    percent: false,
                    words: false,
                })
                // At the left with no time to show too, as every row reads.
                .end(left.as_deref().unwrap_or_default()),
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

/// How a spell's row names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Said {
    /// Its name: `Wall of Thorns`.
    #[default]
    Name,
    /// Its number: `640`.
    Number,
    /// Both: `Wall of Thorns (640)`.
    Both,
}

impl Said {
    /// Each, as the page offers it: its value and what a player calls it.
    const CHOICES: [(Said, &'static str, &'static str); 3] = [
        (Said::Name, "name", "Its name"),
        (Said::Number, "number", "Its number"),
        (Said::Both, "both", "Its name and its number"),
    ];

    /// Its value on the page.
    fn word(self) -> &'static str {
        Self::CHOICES
            .iter()
            .find(|(said, _, _)| *said == self)
            .map_or("name", |(_, word, _)| word)
    }

    /// What `to` says: a word of [`Self::CHOICES`], or `on` and `off`, as
    /// the switch it was took them.
    fn read(to: &str) -> Result<Self, String> {
        match to.trim() {
            "on" | "true" => return Ok(Said::Number),
            "off" | "false" => return Ok(Said::Name),
            _ => {}
        }
        Self::CHOICES
            .iter()
            .find(|(_, word, _)| *word == to.trim())
            .map(|(said, _, _)| *said)
            .ok_or_else(|| format!("{to:?} is not name, number or both"))
    }
}

impl<'de> Deserialize<'de> for Said {
    /// As written, or as the switch it was: `true` its number, `false` its
    /// name.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Switch(bool),
            Word(String),
        }
        match Written::deserialize(deserializer)? {
            Written::Switch(true) => Ok(Said::Number),
            Written::Switch(false) => Ok(Said::Name),
            Written::Word(word) => Said::read(&word).map_err(serde::de::Error::custom),
        }
    }
}

/// How an effect list draws its rows: a spell by its name, its number or
/// both, each bar's height, the gap between bars, and the outline round
/// each bar's words. Each list's own, and the Timers panel's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EffectRows {
    /// How a spell's row names it.
    #[serde(default, skip_serializing_if = "is_name")]
    pub(crate) numbers: Said,
    /// Each bar's height, in points.
    #[serde(default = "bar_height")]
    pub(crate) height: u8,
    /// The gap between bars, in points; none, the theme's spacing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) gap: Option<u8>,
    /// The outline round each bar's words, in points; 0 none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) outline: u8,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_name(said: &Said) -> bool {
    *said == Said::Name
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_zero(outline: &u8) -> bool {
    *outline == 0
}

/// The widest an outline round a bar's words may be, in points.
const OUTLINE_MOST: u8 = crate::bar::Look::OUTLINE_MOST;

/// A bar's height unless its page says: what every list drew before.
const BAR_HEIGHT: u8 = 16;
/// The least and most a bar's height may be, in points.
const HEIGHTS: (u8, u8) = (8, 40);
/// The least and most the gap between bars may be, in points.
const GAPS: (u8, u8) = (0, 20);

/// [`BAR_HEIGHT`], for a page kept before it had a height.
const fn bar_height() -> u8 {
    BAR_HEIGHT
}

impl Default for EffectRows {
    /// Names, bars of [`BAR_HEIGHT`], the theme's gap.
    fn default() -> Self {
        Self {
            numbers: Said::Name,
            height: BAR_HEIGHT,
            gap: None,
            outline: 0,
        }
    }
}

impl EffectRows {
    /// Whether it draws rows as every list did before it had a page of its
    /// own.
    pub(crate) fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// What a row says for the effect the game calls `text`: with `text` a
    /// spell's name, the spell's number in its place, or after it, as the
    /// list says, a percent or count after the name kept (`620 (50%)`,
    /// `Resist Nature (620) (50%)`); otherwise `text`.
    fn called<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.numbers == Said::Name {
            return Cow::Borrowed(text);
        }
        let (name, after) = text
            .find(" (")
            .map_or((text, ""), |at| (&text[..at], &text[at..]));
        match spells::spell_named(name.trim()) {
            Some(spell) if self.numbers == Said::Number => {
                Cow::Owned(format!("{}{after}", spell.number))
            }
            Some(spell) => Cow::Owned(format!("{name} ({}){after}", spell.number)),
            None => Cow::Borrowed(text),
        }
    }

    /// `draw` with the gap between bars it says.
    fn spaced(&self, ui: &mut egui::Ui, draw: impl FnOnce(&mut egui::Ui)) {
        ui.scope(|ui| {
            if let Some(gap) = self.gap {
                ui.spacing_mut().item_spacing.y = f32::from(gap);
            }
            draw(ui);
        });
    }
}

/// A window's own choices of how its rows are drawn, each over every
/// effects window's: one it leaves unset follows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OwnRows {
    /// How a spell's row names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) numbers: Option<Said>,
    /// Each bar's height, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) height: Option<u8>,
    /// The gap between bars, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) gap: Option<u8>,
    /// The outline round each bar's words, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) outline: Option<u8>,
}

impl OwnRows {
    /// The rows as drawn: each choice its own where it made one, else
    /// `every`'s.
    pub(crate) fn over(&self, every: &EffectRows) -> EffectRows {
        EffectRows {
            numbers: self.numbers.unwrap_or(every.numbers),
            height: self.height.unwrap_or(every.height),
            gap: self.gap.or(every.gap),
            outline: self.outline.unwrap_or(every.outline),
        }
    }

    /// Whether it makes no choice of its own.
    pub(crate) fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// What every effects window follows where its own page leaves it unset:
/// how its rows are drawn, and its text's font and size. The character's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct EveryEffects {
    /// How the rows are drawn.
    #[serde(default, skip_serializing_if = "EffectRows::is_plain")]
    pub(crate) rows: EffectRows,
    /// The text's font and size; none, each kind's in the theme.
    #[serde(default, skip_serializing_if = "hydra_ui::theme::Face::is_empty")]
    pub(crate) face: hydra_ui::theme::Face,
}

impl EveryEffects {
    /// Whether it is as Hydra starts it.
    pub(crate) fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// The rows' settings on a window's page, by key.
const NUMBERS: &str = "spell_numbers";
const HEIGHT: &str = "bar_height";
const GAP: &str = "bar_gap";
const OUTLINE: &str = "word_outline";
/// The same, every effects window's.
const EVERY_NUMBERS: &str = "every_spell_numbers";
const EVERY_HEIGHT: &str = "every_bar_height";
const EVERY_GAP: &str = "every_bar_gap";
const EVERY_OUTLINE: &str = "every_word_outline";

/// Where a window's row's value comes from while it sets none.
pub(crate) const FROM_EVERY: &str = "as every effects window";

/// The four rows showing `now` under `keys`: each `here` when the page
/// sets it, else said to come `from` where it does; `whose`, said at the
/// end of each one's help.
fn rows_showing(
    now: &EffectRows,
    keys: [&str; 4],
    (here, from): ([bool; 4], [bool; 4]),
    whose: &str,
) -> Vec<hydra_ui::settings::Row> {
    use hydra_ui::settings::{Row, RowKind, Value};
    let from = from.map(|from| from.then(|| FROM_EVERY.to_owned()));
    vec![
        Row {
            key: keys[0].to_owned(),
            label: "Spells said as".to_owned(),
            help: format!(
                "A spell's row by its name, its number, or both: Wall of Thorns, 640, or Wall \
                 of Thorns (640). An effect that is no spell, and one you have labelled, \
                 keeps its name. {whose}"
            ),
            kind: RowKind::Choice(
                Said::CHOICES
                    .iter()
                    .map(|(_, word, called)| ((*word).to_owned(), (*called).to_owned()))
                    .collect(),
            ),
            value: Value::Text(now.numbers.word().to_owned()),
            here: here[0],
            from: from[0].clone(),
            needs: None,
        },
        Row {
            key: keys[1].to_owned(),
            label: "Bar height".to_owned(),
            help: format!(
                "Each bar's height, in points, {} to {}. {whose}",
                HEIGHTS.0, HEIGHTS.1
            ),
            kind: RowKind::Whole {
                min: u32::from(HEIGHTS.0),
                max: u32::from(HEIGHTS.1),
            },
            value: Value::Text(now.height.to_string()),
            here: here[1],
            from: from[1].clone(),
            needs: None,
        },
        Row {
            key: keys[2].to_owned(),
            label: "Gap between bars".to_owned(),
            help: format!(
                "In points, {} to {}; unset everywhere, the theme's spacing. {whose}",
                GAPS.0, GAPS.1
            ),
            kind: RowKind::Whole {
                min: u32::from(GAPS.0),
                max: u32::from(GAPS.1),
            },
            value: now
                .gap
                .map_or(Value::Unset, |gap| Value::Text(gap.to_string())),
            here: here[2],
            from: from[2].clone(),
            needs: None,
        },
        Row {
            key: keys[3].to_owned(),
            label: "Word outline".to_owned(),
            help: format!(
                "The outline round each bar's words, in points, 0 to {OUTLINE_MOST}: none \
                 unless chosen, the trough being a dull cast of the fill that the words read \
                 over as they are. {whose}"
            ),
            kind: RowKind::Whole {
                min: 0,
                max: u32::from(OUTLINE_MOST),
            },
            value: Value::Text(now.outline.to_string()),
            here: here[3],
            from: from[3].clone(),
            needs: None,
        },
    ]
}

/// An effect list's page, and the Timers panel's: how its rows are drawn,
/// under their heading, `own` its choices over `every`'s.
pub(crate) fn rows_rows(own: Option<&OwnRows>, every: &EffectRows) -> Vec<hydra_ui::settings::Row> {
    let own = own.cloned().unwrap_or_default();
    let plain = EffectRows::default();
    let here = [
        own.numbers.is_some(),
        own.height.is_some(),
        own.gap.is_some(),
        own.outline.is_some(),
    ];
    let differs = [
        every.numbers != plain.numbers,
        every.height != plain.height,
        every.gap.is_some(),
        every.outline != plain.outline,
    ];
    let from = [0, 1, 2, 3].map(|at| !here[at] && differs[at]);
    let mut rows = vec![hydra_ui::settings::Row::heading("Bars")];
    rows.extend(rows_showing(
        &own.over(every),
        [NUMBERS, HEIGHT, GAP, OUTLINE],
        (here, from),
        "This window's own; unset, as every effects window.",
    ));
    rows
}

/// The *Every effects window* rows of how rows are drawn: `every`'s.
pub(crate) fn every_rows(every: &EffectRows) -> Vec<hydra_ui::settings::Row> {
    let plain = EffectRows::default();
    let here = [
        every.numbers != plain.numbers,
        every.height != plain.height,
        every.gap.is_some(),
        every.outline != plain.outline,
    ];
    rows_showing(
        every,
        [EVERY_NUMBERS, EVERY_HEIGHT, EVERY_GAP, EVERY_OUTLINE],
        (here, [false; 4]),
        "Every effects window's, unless its own page says.",
    )
}

/// `to` read as a whole number of points from `least` to `most`, `what`
/// naming it when it is not.
fn whole(to: &str, (least, most): (u8, u8), what: &str) -> Result<u8, String> {
    to.trim()
        .parse::<u8>()
        .ok()
        .filter(|points| (least..=most).contains(points))
        .ok_or_else(|| format!("{what} is a whole number of points, {least} to {most}."))
}

/// Set a window's own `key` to `to`, or with none back to following every
/// effects window.
///
/// # Errors
///
/// A key the rows do not have, or a value out of its bounds.
pub(crate) fn rows_set(own: &mut OwnRows, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        NUMBERS => own.numbers = to.map(Said::read).transpose()?,
        OUTLINE => {
            own.outline = to
                .map(|to| whole(to, (0, OUTLINE_MOST), "The outline round a bar's words"))
                .transpose()?;
        }
        HEIGHT => {
            own.height = to
                .map(|to| whole(to, HEIGHTS, "A bar's height"))
                .transpose()?;
        }
        GAP => {
            own.gap = to
                .map(|to| whole(to, GAPS, "The gap between bars"))
                .transpose()?;
        }
        _ => return Err(format!("an effect list has no {key}")),
    }
    Ok(())
}

/// Set every effects window's `key` to `to`, or with none back to Hydra's.
///
/// # Errors
///
/// A key the rows do not have, or a value out of its bounds.
pub(crate) fn every_set(every: &mut EffectRows, key: &str, to: Option<&str>) -> Result<(), String> {
    let plain = EffectRows::default();
    match key {
        EVERY_NUMBERS => every.numbers = to.map_or(Ok(plain.numbers), Said::read)?,
        EVERY_OUTLINE => {
            every.outline = to.map_or(Ok(plain.outline), |to| {
                whole(to, (0, OUTLINE_MOST), "The outline round a bar's words")
            })?;
        }
        EVERY_HEIGHT => {
            every.height =
                to.map_or(Ok(plain.height), |to| whole(to, HEIGHTS, "A bar's height"))?;
        }
        EVERY_GAP => {
            every.gap = to
                .map(|to| whole(to, GAPS, "The gap between bars"))
                .transpose()?;
        }
        _ => return Err(format!("every effects window has no {key}")),
    }
    Ok(())
}

/// Whether `key` is one of a window's own rows' settings.
fn is_rows(key: &str) -> bool {
    [NUMBERS, HEIGHT, GAP, OUTLINE].contains(&key)
}

/// Whether `key` is one of every effects window's rows' settings.
pub(crate) fn is_every(key: &str) -> bool {
    [EVERY_NUMBERS, EVERY_HEIGHT, EVERY_GAP, EVERY_OUTLINE].contains(&key)
}

/// The Timers panel's two switches, as its page names each: key, label, help.
const SWITCHES: [(&str, &str, &str); 3] = [
    (
        "custom",
        "Your own timers",
        "Show your custom timers, from .timer, a trigger or a script.",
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

/// The Timers panel's page: a toggle for each list, then the switches,
/// then how its rows are drawn, its own over `every`'s.
pub(crate) fn timers_rows(
    look: Option<&TimersLook>,
    every: &EffectRows,
) -> Vec<hydra_ui::settings::Row> {
    use hydra_ui::settings::{Row, RowKind, Value};
    let default = TimersLook::default();
    let now = look.cloned().unwrap_or_default();
    let lists =
        Category::ALL.map(|category| (category.game_id(), category.name(), "Merge this list in."));
    let mut rows: Vec<Row> = lists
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
                needs: None,
            }
        })
        .collect();
    rows.extend(rows_rows(Some(&now.rows), every));
    rows
}

/// Set the Timers panel's `key` to `to` (`on` or `off`), or its own.
///
/// # Errors
///
/// A key it does not have, or neither on nor off.
pub(crate) fn timers_set(look: &mut TimersLook, key: &str, to: Option<&str>) -> Result<(), String> {
    if is_rows(key) {
        return rows_set(&mut look.rows, key, to);
    }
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
                    let rows = EffectRows::default();
                    let _ = timers(ui, Some(&state), (None, None), (&look, &rows));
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
            let look = EffectRows::default();
            let drawn = list(
                ui,
                Category::Buffs,
                Some(&state),
                (Some(&tracked), None),
                &look,
            );
            if let Some(clicked) = drawn {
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

    /// A spell's row says its number, or its name and number, as its page
    /// asks, a percent after its name kept; an effect that is no spell,
    /// and one labelled, keep theirs. By name, every row says its name.
    #[test]
    fn a_spell_says_its_number_when_its_page_asks() {
        let state = listing(&[(
            Category::ActiveSpells,
            &[
                "Spirit Warding I",
                "Spirit Defense",
                "Vulnerable",
                "Resist Nature (50%)",
            ],
        )]);
        let mut tracked = tracking(&[(Category::ActiveSpells, "Spirit Defense")]);
        tracked.apply(Change::Label(
            Category::ActiveSpells,
            "Spirit Defense".into(),
            Some("SD".into()),
        ));
        let drawn = |numbers: Said| {
            let (state, tracked) = (state.clone(), tracked.clone());
            let look = EffectRows {
                numbers,
                ..EffectRows::default()
            };
            Harness::builder()
                .with_size((300.0, 200.0))
                .build_ui(move |ui| {
                    let mine = (Some(&tracked), None);
                    let _ = list(ui, Category::ActiveSpells, Some(&state), mine, &look);
                })
        };
        let on = drawn(Said::Number);
        assert!(on.query_by_label("101").is_some(), "its number");
        assert!(on.query_by_label("Spirit Warding I").is_none());
        assert!(on.query_by_label("620 (50%)").is_some(), "its percent kept");
        assert!(on.query_by_label("SD").is_some(), "its label");
        assert!(on.query_by_label("Vulnerable").is_some(), "no spell");
        let off = drawn(Said::Name);
        assert!(off.query_by_label("Spirit Warding I").is_some());
        assert!(off.query_by_label("101").is_none());
        let both = drawn(Said::Both);
        assert!(both.query_by_label("Spirit Warding I (101)").is_some());
        assert!(
            both.query_by_label("Resist Nature (620) (50%)").is_some(),
            "its number after its name, its percent after"
        );
        assert!(both.query_by_label("Vulnerable").is_some(), "no spell");
        assert_eq!(Said::read("on"), Ok(Said::Number), "as the switch it was");
        assert!(Said::read("maybe").is_err());
    }

    /// A list's bars are as tall as its page says, the gap between them its
    /// page's too.
    #[test]
    fn a_lists_bars_are_its_height_and_gap_apart() {
        let state = listing(&[(Category::Buffs, &["Heroism", "Celerity"])]);
        let look = EffectRows {
            height: 24,
            gap: Some(10),
            ..EffectRows::default()
        };
        let harness = Harness::builder()
            .with_size((300.0, 200.0))
            .build_ui(move |ui| {
                let _ = list(ui, Category::Buffs, Some(&state), (None, None), &look);
            });
        let first = harness.get_by_label("Celerity").rect();
        let second = harness.get_by_label("Heroism").rect();
        let (first, second) = if first.min.y < second.min.y {
            (first, second)
        } else {
            (second, first)
        };
        assert!((first.height() - 24.0).abs() < 0.5, "{first:?}");
        assert!((second.height() - 24.0).abs() < 0.5, "{second:?}");
        assert!(
            (second.min.y - first.max.y - 10.0).abs() < 0.5,
            "{first:?} {second:?}"
        );
    }

    /// A window's own rows' settings are set within their bounds, shown on
    /// the page as set, and put back to following every effects window's;
    /// the Timers panel keeps them as its own, written only once set, and a
    /// panel kept before them reads as before.
    #[test]
    fn the_rows_settings_are_set_shown_and_kept() {
        let every = EffectRows::default();
        let mut own = OwnRows::default();
        rows_set(&mut own, NUMBERS, Some("on")).expect("on");
        rows_set(&mut own, HEIGHT, Some("24")).expect("a height");
        rows_set(&mut own, GAP, Some("0")).expect("a gap");
        assert_eq!(
            own.over(&every),
            EffectRows {
                numbers: Said::Number,
                height: 24,
                gap: Some(0),
                outline: 0,
            }
        );
        assert!(rows_set(&mut own, HEIGHT, Some("41")).is_err(), "too tall");
        assert!(rows_set(&mut own, GAP, Some("wide")).is_err());
        assert!(rows_set(&mut own, "colour", Some("on")).is_err());
        rows_set(&mut own, OUTLINE, Some("2")).expect("an outline");
        assert_eq!(own.over(&every).outline, 2);
        assert!(rows_set(&mut own, OUTLINE, Some("5")).is_err(), "too wide");
        let rows = rows_rows(Some(&own), &every);
        assert!(
            rows.iter()
                .filter(|row| !row.key.is_empty())
                .all(|row| row.here)
        );
        rows_set(&mut own, GAP, None).expect("every window's");
        let gap = rows_rows(Some(&own), &every)
            .into_iter()
            .find(|row| row.key == GAP)
            .expect("its row");
        assert_eq!(gap.value, hydra_ui::settings::Value::Unset);
        assert!(!gap.here);

        let mut timers = TimersLook::default();
        timers_set(&mut timers, HEIGHT, Some("20")).expect("its own");
        assert_eq!(timers.rows.height, Some(20));
        assert!(
            timers_rows(Some(&timers), &every)
                .iter()
                .any(|row| row.key == HEIGHT && row.here)
        );
        let plain = serde_json::to_string(&TimersLook::default()).expect("written");
        assert!(!plain.contains("rows"), "{plain}");
        let written = serde_json::to_string(&timers).expect("written");
        let read: TimersLook = serde_json::from_str(&written).expect("read");
        assert_eq!(read, timers);
        let before: TimersLook =
            serde_json::from_str(r#"{"lists":[],"only_tracked":false,"missing":false}"#)
                .expect("read");
        assert!(before.rows.is_plain());
    }

    /// A window follows every effects window's choice until its own page
    /// makes one, and says so; its own wins until put back.
    #[test]
    fn a_window_follows_every_effects_window_until_it_says() {
        let mut every = EffectRows::default();
        every_set(&mut every, EVERY_NUMBERS, Some("on")).expect("on");
        every_set(&mut every, EVERY_HEIGHT, Some("12")).expect("a height");
        every_set(&mut every, EVERY_GAP, Some("2")).expect("a gap");
        every_set(&mut every, EVERY_OUTLINE, Some("1")).expect("an outline");
        assert!(every_rows(&every).iter().all(|row| row.here));
        let mut own = OwnRows::default();
        assert_eq!(own.over(&every), every, "follows");
        let height = |own: &OwnRows| {
            rows_rows(Some(own), &every)
                .into_iter()
                .find(|row| row.key == HEIGHT)
                .expect("its row")
        };
        assert_eq!(height(&own).from.as_deref(), Some(FROM_EVERY));
        assert!(!height(&own).here);
        rows_set(&mut own, HEIGHT, Some("30")).expect("its own");
        assert_eq!(own.over(&every).height, 30);
        assert_eq!(
            own.over(&every).numbers,
            Said::Number,
            "the rest still follows"
        );
        assert!(height(&own).here);
        assert_eq!(height(&own).from, None);
        rows_set(&mut own, HEIGHT, None).expect("back");
        assert_eq!(own.over(&every).height, 12);
        every_set(&mut every, EVERY_HEIGHT, None).expect("Hydra's");
        assert_eq!(every.height, BAR_HEIGHT);
        assert!(
            every_set(&mut every, HEIGHT, Some("20")).is_err(),
            "a window's key"
        );
        // A window's own kept before it followed reads as its own.
        let kept: OwnRows =
            serde_json::from_str(r#"{"numbers":true,"height":16,"gap":0}"#).expect("read");
        assert_eq!(kept.height, Some(16));
        assert_eq!(kept.numbers, Some(Said::Number), "the switch it was");
        let kept: OwnRows = serde_json::from_str(r#"{"numbers":"both"}"#).expect("read");
        assert_eq!(kept.numbers, Some(Said::Both));
        assert_eq!(
            serde_json::to_string(&kept).expect("written"),
            r#"{"numbers":"both"}"#
        );
        assert_eq!(
            serde_json::to_string(&OwnRows::default()).expect("written"),
            "{}"
        );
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
                    let rows = EffectRows::default();
                    let mine = (Some(&tracked), None);
                    let _ = timers(ui, Some(&state), mine, (&look, &rows));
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
