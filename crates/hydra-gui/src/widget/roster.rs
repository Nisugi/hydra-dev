//! The Targets and Players widgets: who is in the room, one to a line,
//! with what the game says of each.
//!
//! **Targets** stacks the hostile creatures: each a link to it, marked
//! when it is the one targeted, its statuses after it, and its health as
//! a thin bar with the percent when the game states it. A dead creature,
//! an animated decoy and a bare appendage (an arm, a claw, a tentacle) are
//! left out, as `CreatureInstance::valid_target` leaves them; a line at
//! the foot can count the appendages instead. Its page chooses how the
//! name is said (whole, without its article, the noun, or the noun once
//! the line is full), the order of name, statuses and percent on the
//! line, the bar and how tall it is, the percent, the bar's colour from
//! each percent up, the colour of the one targeted, the bestiary book
//! after the name, and the statuses: how each is said (the game's word,
//! or whatever the player puts in its place, `STN` or a glyph), in what
//! colour, in what order of importance, and how many are shown at most.
//! What is chosen is the board's [`TargetsLook`], which the web page
//! follows too.
//!
//! **Players** stacks the players: each a link, what they are doing after
//! it (`hiding`, `sitting`, `appears dead`), and `[G]` before a member of
//! the character's group when asked.

use egui::Color32;
use egui::text::{LayoutJob, TextFormat};
use hydra_board::targets::{NAMES, NameShown, PARTS, Part, StatusLook, StatusShown, TargetsLook};
pub(crate) use hydra_board::targets::{Target, targets as targets_in};
use hydra_model::{GameState, StatusName};
use hydra_session::Snapshot;
use hydra_ui::settings::{Column, Row, RowKind, Value};
use serde::{Deserialize, Serialize};

use super::Clicked;
use super::described::{rgb_of, say};
use crate::bar::{Amount, Bar, Says};
use crate::theme::{self, T};
use hydra_ui::room::{object_run, player_runs};

/// What the player chose for one Targets or Players widget on its page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RosterLook {
    /// Targets: everything chosen for the list, as the page follows it.
    #[serde(flatten)]
    pub(crate) targets: TargetsLook,
    /// Players: `[G]` before each member of the character's group.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) group: bool,
    /// Players: one the room says is dead drawn faint.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub(crate) dim_dead: bool,
}

const fn yes() -> bool {
    true
}

impl Default for RosterLook {
    fn default() -> Self {
        Self {
            targets: TargetsLook::default(),
            group: false,
            dim_dead: true,
        }
    }
}

const ARMS: &str = "arms";
const GROUP: &str = "group";
const NAME: &str = "name";
const BOOK: &str = "book";
/// The three places on the line, each a row choosing the part there.
const PLACES: [&str; 3] = ["first", "second", "third"];
const BAR: &str = "bar";
const HEIGHT: &str = "height";
const PERCENT: &str = "percent";
const THRESHOLDS: &str = "thresholds";
const CURRENT: &str = "current";
/// See [`CURRENT`].
const BOSS: &str = "boss";
/// See [`CURRENT`].
const DIM_DEAD: &str = "dim_dead";
const SHOWN: &str = "shown";
const WRAP: &str = "wrap";
const STATUSES: &str = "statuses";

impl RosterLook {
    /// What stands for `status`: what the player chose, or its word.
    #[cfg(test)]
    pub(crate) fn status_shown(&self, status: StatusName) -> String {
        self.targets.status_shown(status)
    }

    /// The bar's colour at `percent` left: the player's thresholds, from
    /// each percent up; with none, the theme's health colour above half,
    /// the warning colour to a quarter, the wound colour below.
    fn health_color(&self, ctx: &egui::Context, percent: u32) -> Color32 {
        if let Some([r, g, b]) = self.targets.threshold_color(percent) {
            return Color32::from_rgb(r, g, b);
        }
        if !self.targets.thresholds.is_empty() || percent > 50 {
            theme::color(ctx, T::Health)
        } else if percent > 25 {
            theme::color(ctx, T::Warning)
        } else {
            theme::color(ctx, T::Wrong)
        }
    }

    /// The colour of the one targeted.
    fn current_color(&self, ctx: &egui::Context) -> Color32 {
        self.targets.current.map_or_else(
            || theme::color(ctx, T::Accent),
            |[r, g, b]| Color32::from_rgb(r, g, b),
        )
    }
}

fn toggle(key: &str, label: &str, help: &str, on: bool, default: bool) -> Row {
    Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(on),
        here: on != default,
        from: None,
        needs: None,
    }
}

/// A heading over the rows after it.
fn heading(label: &str) -> Row {
    Row {
        key: String::new(),
        label: label.to_owned(),
        help: String::new(),
        kind: RowKind::Heading,
        value: Value::Unset,
        here: false,
        from: None,
        needs: None,
    }
}

/// A colour's row, `#rrggbb`; empty, none.
fn color_row(key: &str, label: &str, help: &str, color: Option<[u8; 3]>) -> Row {
    Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Color,
        value: Value::Text(color.map(crate::menu::hex).unwrap_or_default()),
        here: color.is_some(),
        from: None,
        needs: None,
    }
}

/// A choice's row among `choices`, each its value and what the page calls
/// it.
fn choice_row(
    key: &str,
    label: &str,
    help: &str,
    choices: &[(&str, &str)],
    now: &str,
    here: bool,
) -> Row {
    Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Choice(
            choices
                .iter()
                .map(|(written, called)| ((*written).to_owned(), (*called).to_owned()))
                .collect(),
        ),
        value: Value::Text(now.to_owned()),
        here,
        from: None,
        needs: None,
    }
}

/// The Targets widget's rows about the name: how it is said, the book,
/// the colours, the appendages.
fn name_rows(look: &TargetsLook, default: &TargetsLook) -> Vec<Row> {
    let names: Vec<(&str, &str)> = NAMES
        .iter()
        .map(|(_, written, called)| (*written, *called))
        .collect();
    vec![
        heading("Name"),
        choice_row(
            NAME,
            "Name",
            "How each creature is named: as the room's line says it, article and all; \
             without its article; its noun alone; or whole while the line has room for it \
             with the rest, the noun once it would wrap.",
            &names,
            look.name.as_str(),
            look.name != default.name,
        ),
        toggle(
            BOOK,
            "Bestiary link",
            "A book after the name: a hint of its level and hit points, and a click opens \
             its bestiary entry.",
            look.book,
            default.book,
        ),
        color_row(
            CURRENT,
            "Targeted colour",
            "The colour of the creature targeted now, #rrggbb; empty, the theme's accent.",
            look.current,
        ),
        color_row(
            BOSS,
            "Boss colour",
            "The colour of a creature the bestiary calls a boss, #rrggbb, unless it is the \
             one targeted; empty, the creature colour.",
            look.boss,
        ),
        toggle(
            ARMS,
            "Count the appendages",
            "Arms, claws and tentacles are not listed; on, a line at the foot says how many \
             there are.",
            look.arms,
            default.arms,
        ),
    ]
}

/// The Targets widget's rows about the health: the bar, its height, the
/// percent, the bar's colours.
fn health_rows(look: &TargetsLook, default: &TargetsLook) -> Vec<Row> {
    // How the bar is drawn: nothing to set while there is none.
    let barless = (!look.bar).then(|| "Turn on Health bar first.".to_owned());
    vec![
        heading("Health"),
        toggle(
            BAR,
            "Health bar",
            "A thin bar under each creature's line, as full as its health, when the game \
             states it.",
            look.bar,
            default.bar,
        ),
        Row {
            key: HEIGHT.to_owned(),
            label: "Bar height".to_owned(),
            help: "How tall the health bar is, in points.".to_owned(),
            kind: RowKind::Whole { min: 1, max: 40 },
            value: Value::Text(look.height.to_string()),
            here: look.height != default.height,
            from: None,
            needs: barless.clone(),
        },
        toggle(
            PERCENT,
            "Health percent",
            "The percent left, on the line, when the game states it.",
            look.percent,
            default.percent,
        ),
        Row {
            key: THRESHOLDS.to_owned(),
            label: "Bar colour by health".to_owned(),
            help: "From each percent up, the bar in that row's colour until a higher \
                   row's percent; below them all, the theme's health colour. With \
                   no rows, the theme's: health above half, warning to a quarter, wound \
                   below. Put the percents your skills turn on at."
                .to_owned(),
            kind: RowKind::Table(vec![Column::words("From %"), Column::colour("Colour")]),
            value: Value::Table(
                look.thresholds
                    .iter()
                    .map(|threshold| {
                        vec![
                            threshold.from.to_string(),
                            crate::menu::hex(threshold.color),
                        ]
                    })
                    .collect(),
            ),
            here: !look.thresholds.is_empty(),
            from: None,
            needs: barless,
        },
    ]
}

/// The Targets widget's rows.
pub(crate) fn targets_rows(look: Option<&RosterLook>) -> Vec<Row> {
    let default = TargetsLook::default();
    let look = look.map(|look| look.targets.clone()).unwrap_or_default();
    let parts: Vec<(&str, &str)> = PARTS
        .iter()
        .map(|(_, written, called)| (*written, *called))
        .collect();
    let mut rows = name_rows(&look, &default);
    rows.extend(health_rows(&look, &default));
    rows.push(heading("Order on the line"));
    for (at, place) in PLACES.iter().enumerate() {
        rows.push(choice_row(
            place,
            &format!("{} part", ["First", "Second", "Third"][at]),
            "Which of the name, the statuses and the health percent comes here on the line; \
             the part that was here goes where this one was, so each is on the line once.",
            &parts,
            look.order[at].as_str(),
            look.order != default.order,
        ));
    }
    rows.push(heading("Statuses"));
    rows.push(Row {
        key: SHOWN.to_owned(),
        label: "Statuses shown".to_owned(),
        help: "How many of a creature's statuses are on its line at most, the most \
               important first as the table orders them; 0, all of them."
            .to_owned(),
        kind: RowKind::Whole { min: 0, max: 40 },
        value: Value::Text(look.shown.to_string()),
        here: look.shown != default.shown,
        from: None,
        needs: None,
    });
    rows.push(toggle(
        WRAP,
        "Wrap",
        "A line longer than the widget wraps onto the next; off, it is cut at the edge \
         with the statuses that matter first, and a wider widget shows more.",
        look.wrap,
        default.wrap,
    ));
    rows.push(Row {
        key: STATUSES.to_owned(),
        label: "Statuses".to_owned(),
        help: "Every status the game can say, the most important first: move one up or \
               down to rank it. What stands for it on the line: the game's word as it \
               comes, or put anything in its place, STN or a glyph. Its colour; none, \
               faint text. The colour behind it; none, nothing behind it."
            .to_owned(),
        kind: RowKind::Table(vec![
            Column::words("Status"),
            Column::words("Shown as"),
            Column::colour_or_none("Colour"),
            Column::colour_or_none("Behind"),
        ]),
        value: Value::Table(
            look.listed()
                .into_iter()
                .map(|status| {
                    vec![
                        status.status.clone(),
                        status.shown.unwrap_or(status.status),
                        status.color.map(crate::menu::hex).unwrap_or_default(),
                        status.background.map(crate::menu::hex).unwrap_or_default(),
                    ]
                })
                .collect(),
        ),
        here: !look.statuses.is_empty(),
        from: None,
        needs: None,
    });
    rows
}

/// The Players widget's rows.
pub(crate) fn players_rows(look: Option<&RosterLook>) -> Vec<Row> {
    let group = look.is_some_and(|look| look.group);
    let dim_dead = look.is_none_or(|look| look.dim_dead);
    vec![
        toggle(
            GROUP,
            "Mark your group",
            "[G] before each player in your group.",
            group,
            false,
        ),
        toggle(
            DIM_DEAD,
            "Dim the dead",
            "A player the room says is dead is drawn faint.",
            dim_dead,
            true,
        ),
    ]
}

/// On or off, as the page writes a switch; none, `default`.
fn switch(to: Option<&str>, default: bool) -> Result<bool, String> {
    match to.map(str::trim) {
        None => Ok(default),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => Err(format!("`{other}` is not on or off.")),
    }
}

/// A whole number from `min` to `max`, as the page writes one; none,
/// `default`.
fn whole(to: Option<&str>, default: u32, min: u32, max: u32) -> Result<u32, String> {
    let Some(written) = to.map(str::trim) else {
        return Ok(default);
    };
    written
        .parse::<u32>()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("`{written}` is not a whole number from {min} to {max}."))
}

/// A colour, as the page writes one; empty or none, none.
fn color(to: Option<&str>) -> Result<Option<[u8; 3]>, String> {
    match to.map(str::trim).filter(|to| !to.is_empty()) {
        None => Ok(None),
        Some(to) => crate::menu::rgb(to)
            .map(Some)
            .ok_or_else(|| format!("`{to}` is not a colour.")),
    }
}

/// The statuses the table `written` says, in its order: each row the
/// game's word, what stands for it, its colour and the colour behind it.
/// Kept as chosen: every row when the order is not the game's, so the order
/// is; else only the rows that say something other than the word, or a
/// colour.
fn statuses(written: &str) -> Result<Vec<StatusLook>, String> {
    use hydra_board::targets::{status_named, word};
    let rows: Vec<Vec<String>> =
        serde_json::from_str(written).map_err(|_| "not rows of cells".to_owned())?;
    let mut listed: Vec<StatusLook> = Vec::new();
    for mut cells in rows {
        cells.resize(4, String::new());
        let status = cells[0].trim();
        if status.is_empty() {
            continue;
        }
        let Some(known) = status_named(status) else {
            return Err(format!("`{status}` is not a status the game says."));
        };
        let status = word(known);
        if listed.iter().any(|look| look.status == status) {
            continue;
        }
        let shown = cells[1].trim();
        listed.push(StatusLook {
            shown: (!shown.is_empty() && shown != status).then(|| shown.to_owned()),
            color: color(Some(&cells[2]))?,
            background: color(Some(&cells[3]))?,
            status,
        });
    }
    let game_order: Vec<String> = StatusName::ALL
        .into_iter()
        .map(word)
        .filter(|word| listed.iter().any(|look| look.status == *word))
        .collect();
    let in_game_order = listed
        .iter()
        .map(|look| look.status.clone())
        .collect::<Vec<_>>()
        == game_order;
    if in_game_order {
        listed.retain(|look| {
            look.shown.is_some() || look.color.is_some() || look.background.is_some()
        });
    }
    Ok(listed)
}

/// Set the widget's `key` to `to`, or back to its own.
pub(crate) fn set(look: &mut RosterLook, key: &str, to: Option<&str>) -> Result<(), String> {
    let default = TargetsLook::default();
    let targets = &mut look.targets;
    if let Some(place) = PLACES.iter().position(|place| *place == key) {
        match to {
            None => targets.order = default.order,
            Some(to) => {
                let part = Part::parse(to)?;
                if let Some(was) = targets.order.iter().position(|here| *here == part) {
                    targets.order.swap(place, was);
                }
            }
        }
        return Ok(());
    }
    match key {
        ARMS => targets.arms = switch(to, default.arms)?,
        GROUP => look.group = switch(to, false)?,
        NAME => targets.name = to.map_or(Ok(default.name), NameShown::parse)?,
        BOOK => targets.book = switch(to, default.book)?,
        BAR => targets.bar = switch(to, default.bar)?,
        HEIGHT => targets.height = whole(to, default.height, 1, 40)?,
        PERCENT => targets.percent = switch(to, default.percent)?,
        DIM_DEAD => look.dim_dead = switch(to, true)?,
        BOSS => targets.boss = color(to)?,
        CURRENT => targets.current = color(to)?,
        SHOWN => targets.shown = whole(to, default.shown, 0, 40)?,
        WRAP => targets.wrap = switch(to, default.wrap)?,
        THRESHOLDS => {
            targets.thresholds = match to {
                None => Vec::new(),
                Some(written) => crate::play::thresholds(written)?,
            };
        }
        STATUSES => {
            targets.statuses = match to {
                None => Vec::new(),
                Some(written) => statuses(written)?,
            };
        }
        other => return Err(format!("The list has no setting {other}.")),
    }
    Ok(())
}

/// The targets in the room, in the game's order, and how many appendages
/// were left out; `None` until the game has said what is here.
pub(crate) fn targets(
    snapshot: &Snapshot,
    tags: Option<hydra_model::targetid::Style>,
    look: &RosterLook,
) -> Option<(Vec<Target>, usize)> {
    targets_in(&snapshot.state, tags, &look.targets)
}

/// Draw the Targets list for `snapshot`; links live when `own`.
pub(super) fn draw_targets(
    ui: &mut egui::Ui,
    snapshot: Option<&Snapshot>,
    tags: Option<hydra_model::targetid::Style>,
    look: &RosterLook,
    own: bool,
) -> Option<Clicked> {
    let Some((listed, arms)) = snapshot.and_then(|snapshot| targets(snapshot, tags, look)) else {
        ui.weak("Targets unknown");
        return None;
    };
    if listed.is_empty() {
        ui.weak("No targets");
    }
    let mut clicked = None;
    for target in &listed {
        clicked = clicked.or(draw_target(ui, target, look, own));
    }
    if look.targets.arms && arms > 0 {
        ui.weak(format!(
            "{arms} {}",
            if arms == 1 { "appendage" } else { "appendages" }
        ));
    }
    clicked
}

/// The statuses as one run of text: each in its colour, faint unless one
/// was chosen, a comma between.
fn statuses_job(ui: &egui::Ui, statuses: &[StatusShown]) -> LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let weak = ui.visuals().weak_text_color();
    let format = |color: Color32| TextFormat {
        font_id: font.clone(),
        color,
        ..TextFormat::default()
    };
    let mut job = LayoutJob::default();
    for (at, status) in statuses.iter().enumerate() {
        if at > 0 {
            job.append(", ", 0.0, format(weak));
        }
        let color = status
            .color
            .map_or(weak, |[r, g, b]| Color32::from_rgb(r, g, b));
        let background = status
            .background
            .map_or(Color32::TRANSPARENT, |[r, g, b]| Color32::from_rgb(r, g, b));
        job.append(
            &status.words,
            0.0,
            TextFormat {
                background,
                ..format(color)
            },
        );
    }
    job
}

/// Whether the whole line, `words`, has room across `ui` without wrapping.
fn fits(ui: &egui::Ui, words: &str) -> bool {
    words_width(ui, words) <= ui.available_width()
}

/// How wide `words` are, unwrapped, in the body font.
fn words_width(ui: &egui::Ui, words: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(words.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

/// How wide the parts the look puts after the statuses are on one row,
/// each with the gap before it: the statuses are cut short of them, so
/// they stay in sight. `name` is the name as shown.
fn after_statuses(ui: &egui::Ui, target: &Target, look: &TargetsLook, name: &str) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    look.order
        .iter()
        .skip_while(|part| **part != Part::Statuses)
        .skip(1)
        .map(|part| match part {
            Part::Name => {
                let mut words = vec![name.to_owned()];
                if let Some(tag) = &target.tag {
                    words.push(format!("({tag})"));
                }
                if look.book && target.codex.is_some() {
                    words.push("\u{1f4d6}".to_owned());
                }
                words.iter().map(|word| words_width(ui, word) + gap).sum()
            }
            Part::Health => match (target.health, look.percent) {
                (Some(percent), true) => words_width(ui, &format!("{percent}%")) + gap,
                _ => 0.0,
            },
            Part::Statuses => 0.0,
        })
        .sum()
}

/// The whole line as words, to see whether the full name has room on it.
fn line_words(target: &Target, look: &TargetsLook) -> String {
    let mut words = vec![target.name.clone()];
    if let Some(tag) = &target.tag {
        words.push(format!("({tag})"));
    }
    if look.book && target.codex.is_some() {
        words.push("\u{1f4d6}".to_owned());
    }
    if !target.statuses.is_empty() {
        words.push(
            target
                .statuses
                .iter()
                .map(|status| status.words.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if let (Some(percent), true) = (target.health, look.percent) {
        words.push(format!("{percent}%"));
    }
    words.join(" ")
}

/// One target: its name, a link to it, in the targeted colour when
/// targeted; its tag; its statuses; its health as a percent and a thin
/// bar when stated, as the look asks, the parts in the order it says.
fn draw_target(
    ui: &mut egui::Ui,
    target: &Target,
    look: &RosterLook,
    own: bool,
) -> Option<Clicked> {
    let chosen = &look.targets;
    let color = if target.current {
        look.current_color(ui.ctx())
    } else if let (true, Some([r, g, b])) = (target.boss, chosen.boss) {
        Color32::from_rgb(r, g, b)
    } else {
        theme::color(ui.ctx(), T::Creature)
    };
    let name = target.named(chosen.name, || fits(ui, &line_words(target, chosen)));
    let line = |ui: &mut egui::Ui| {
        let mut clicked = None;
        for part in chosen.order {
            match part {
                // The targeted one is known by its colour alone: a mark
                // before it would push its name over.
                Part::Name => {
                    let id = target.id.to_string();
                    let run = object_run(
                        name,
                        (&id, target.noun.as_deref().unwrap_or_default()),
                        rgb_of(color),
                    );
                    clicked = clicked.or(say(ui, &[run], own));
                    if let Some(tag) = &target.tag {
                        ui.weak(format!("({tag})"));
                    }
                    // The book: a hint of its level and hit points, and
                    // its entry.
                    if let (true, true, Some((template, _, _)), Some(hint)) =
                        (chosen.book, own, &target.codex, target.hint())
                        && ui
                            .small_button("\u{1f4d6}")
                            .on_hover_text(format!("{hint}; its bestiary entry"))
                            .clicked()
                    {
                        clicked = Some(Clicked::Command(format!("bestiary {template}")));
                    }
                }
                Part::Statuses => {
                    if !target.statuses.is_empty() {
                        let statuses = egui::Label::new(statuses_job(ui, &target.statuses));
                        if chosen.wrap {
                            ui.add(statuses);
                        } else {
                            // On one row, cut with an ellipsis short of the
                            // parts after them, which stay in sight.
                            let room = (ui.available_width()
                                - after_statuses(ui, target, chosen, name))
                            .max(0.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(room, ui.available_height()),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| ui.add(statuses.truncate()),
                            );
                        }
                    }
                }
                Part::Health => {
                    if let (Some(percent), true) = (target.health, chosen.percent) {
                        ui.weak(format!("{percent}%"));
                    }
                }
            }
        }
        clicked
    };
    let clicked = if chosen.wrap {
        ui.horizontal_wrapped(line).inner
    } else {
        // One row, the widget's width and no more, whatever it holds: a long
        // name or a long row of statuses is cut at the edge and never pushes
        // the window wider. The statuses are in the order that matters, so
        // what is cut is what matters least.
        let height = ui.text_style_height(&egui::TextStyle::Body);
        let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), height));
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("target", target.id))
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.set_clip_rect(rect.intersect(ui.clip_rect()));
        line(&mut row)
    };
    if let (Some(percent), true) = (target.health, chosen.bar) {
        #[expect(clippy::cast_precision_loss, reason = "a height in points, at most 40")]
        let height = chosen.height as f32;
        let bar = Bar::new(
            &target.name,
            Some(Amount {
                percent,
                current: None,
                max: None,
            }),
        )
        .fill(look.health_color(ui.ctx(), percent))
        .size([ui.available_width(), height])
        .says(Says {
            label: false,
            numbers: false,
            percent: false,
            words: false,
        });
        ui.add(bar);
    }
    clicked
}

/// Draw the Players list for `state`; links live when `own`.
pub(super) fn draw_players(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    look: &RosterLook,
    own: bool,
) -> Option<Clicked> {
    let Some(state) = state.filter(|state| state.room.saw_players()) else {
        ui.weak("Players unknown");
        return None;
    };
    if state.room.players.is_empty() {
        ui.weak("No players");
    }
    let color = theme::color(ui.ctx(), T::Player);
    let mut clicked = None;
    for player in &state.room.players {
        let grouped = look.group && state.group.contains(&player.id);
        // The dead drawn faint: the room says `who appears dead`.
        let dead = look.dim_dead
            && player
                .status
                .as_ref()
                .is_some_and(|status| status.as_str().contains("dead"));
        let color = if dead {
            color.gamma_multiply(0.45)
        } else {
            color
        };
        let here = ui
            .horizontal_wrapped(|ui| {
                if grouped {
                    ui.colored_label(theme::color(ui.ctx(), T::Accent), "[G]");
                }
                let clicked = say(ui, &player_runs(player, rgb_of(color)), own);
                if let Some(status) = &player.status {
                    ui.weak(status.as_str());
                }
                clicked
            })
            .inner;
        clicked = clicked.or(here);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_switch() {
        let mut look = RosterLook::default();
        set(&mut look, "arms", Some("on")).expect("on");
        set(&mut look, "group", Some("on")).expect("on");
        set(&mut look, "bar", Some("off")).expect("off");
        set(&mut look, "percent", Some("off")).expect("off");
        assert!(look.targets.arms && look.group && !look.targets.bar && !look.targets.percent);
        let rows = targets_rows(Some(&look));
        let row = |key: &str| rows.iter().find(|row| row.key == key).expect("a row");
        assert_eq!(row("bar").value, Value::On(false));
        assert_eq!(row("book").value, Value::On(false), "off unless chosen");
        assert_eq!(players_rows(Some(&look))[0].value, Value::On(true));
        set(&mut look, "arms", None).expect("back");
        set(&mut look, "bar", None).expect("back");
        assert!(!look.targets.arms && look.targets.bar);
        assert!(set(&mut look, "arms", Some("maybe")).is_err());
        assert!(set(&mut look, "colour", Some("on")).is_err());
    }

    /// A status shown as the player wrote, the rest as the game's words;
    /// a word that is not a status refused; the table lists every one.
    #[test]
    fn statuses_are_shown_as_written() {
        let mut look = RosterLook::default();
        let table = r##"[["natures decay","leaf"],["prone",""],["stunned","STN","#ff0000"],["webbed","webbed"]]"##;
        set(&mut look, "statuses", Some(table)).expect("set");
        assert_eq!(look.status_shown(StatusName::Stunned), "STN");
        assert_eq!(
            look.targets.status_color(StatusName::Stunned),
            Some([255, 0, 0])
        );
        assert_eq!(look.status_shown(StatusName::Prone), "prone");
        assert_eq!(look.targets.status_color(StatusName::Prone), None);
        assert_eq!(look.status_shown(StatusName::Webbed), "webbed");
        assert_eq!(
            look.targets.statuses.len(),
            2,
            "in the game's order, only what differs is kept"
        );
        assert!(set(&mut look, "statuses", Some(r#"[["sleepy","Z"]]"#)).is_err());
        assert!(set(&mut look, "statuses", Some(r#"[["prone","","red"]]"#)).is_err());
        let rows = targets_rows(Some(&look));
        let table = rows
            .iter()
            .find(|row| row.key == "statuses")
            .expect("a row");
        assert!(table.here);
        if let Value::Table(rows) = &table.value {
            assert_eq!(rows.len(), StatusName::ALL.len());
            assert!(rows.contains(&vec![
                "stunned".to_owned(),
                "STN".to_owned(),
                "#ff0000".to_owned(),
                String::new()
            ]));
            assert_eq!(rows[0][0], "natures decay", "the chosen come first");
            assert_eq!(rows[1][0], "stunned");
        } else {
            panic!("a table");
        }
        set(&mut look, "statuses", None).expect("back");
        assert!(look.targets.statuses.is_empty());
    }

    /// The table's order ranks the statuses: put out of the game's order,
    /// every row is kept so the order is; a line shows the most important
    /// first and no more than chosen. An older file's map still reads.
    #[test]
    fn statuses_are_ranked_and_capped() {
        let mut look = RosterLook::default();
        let table = r#"[["stunned","STN"],["prone",""],["blind",""]]"#;
        set(&mut look, "statuses", Some(table)).expect("set");
        assert_eq!(
            look.targets.statuses.len(),
            3,
            "out of the game's order, all kept"
        );
        let shown = look.targets.statuses_shown(vec![
            StatusName::Blind,
            StatusName::Webbed,
            StatusName::Stunned,
            StatusName::Prone,
        ]);
        let words: Vec<&str> = shown.iter().map(|status| status.words.as_str()).collect();
        assert_eq!(words, ["STN", "prone", "blind", "webbed"]);
        set(&mut look, "shown", Some("2")).expect("set");
        let shown = look.targets.statuses_shown(vec![
            StatusName::Webbed,
            StatusName::Prone,
            StatusName::Stunned,
        ]);
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].words, "STN");
        assert!(set(&mut look, "shown", Some("41")).is_err());
        set(&mut look, "shown", None).expect("back");
        assert_eq!(look.targets.shown, 0);
        assert!(!look.targets.wrap, "cut at the edge unless asked");
        set(&mut look, "wrap", Some("on")).expect("set");
        assert!(look.targets.wrap);
        set(&mut look, "wrap", None).expect("back");
        assert!(!look.targets.wrap);
        let older: RosterLook =
            serde_json::from_str(r#"{"statuses":{"stunned":"STN"}}"#).expect("an older file");
        assert_eq!(older.status_shown(StatusName::Stunned), "STN");
        let written = serde_json::to_string(&look).expect("written");
        let read: RosterLook = serde_json::from_str(&written).expect("read back");
        assert_eq!(read, look);
    }

    /// The name's way is chosen; the order of the parts swaps so each is
    /// on the line once; the bar's height and the book are chosen.
    #[test]
    fn the_name_the_order_and_the_bar_are_chosen() {
        let mut look = RosterLook::default();
        set(&mut look, "name", Some("noun")).expect("set");
        assert_eq!(look.targets.name, NameShown::Noun);
        assert!(set(&mut look, "name", Some("short")).is_err());
        set(&mut look, "name", None).expect("back");
        assert_eq!(look.targets.name, NameShown::Full);

        set(&mut look, "first", Some("health")).expect("set");
        assert_eq!(
            look.targets.order,
            [Part::Health, Part::Statuses, Part::Name]
        );
        set(&mut look, "second", Some("name")).expect("set");
        assert_eq!(
            look.targets.order,
            [Part::Health, Part::Name, Part::Statuses]
        );
        assert!(set(&mut look, "third", Some("bar")).is_err());
        let rows = targets_rows(Some(&look));
        let second = rows.iter().find(|row| row.key == "second").expect("a row");
        assert_eq!(second.value, Value::Text("name".to_owned()));
        assert!(second.here);
        set(&mut look, "first", None).expect("back");
        assert_eq!(look.targets.order, hydra_board::targets::ORDER);

        set(&mut look, "height", Some("12")).expect("set");
        assert_eq!(look.targets.height, 12);
        assert!(set(&mut look, "height", Some("0")).is_err());
        set(&mut look, "book", Some("on")).expect("on");
        assert!(look.targets.book);
    }

    /// The bar's colour comes from the thresholds from each percent up,
    /// and the theme's bands with none; the targeted colour is chosen.
    #[test]
    fn colours_follow_the_thresholds_and_the_choice() {
        let ctx = egui::Context::default();
        let mut look = RosterLook::default();
        set(
            &mut look,
            "thresholds",
            Some(r##"[["75","#00ff00"],["40","#ffff00"]]"##),
        )
        .expect("set");
        assert_eq!(look.targets.thresholds.len(), 2);
        assert_eq!(look.targets.thresholds[0].from, 40, "lowest first");
        assert_eq!(look.health_color(&ctx, 80), Color32::from_rgb(0, 255, 0));
        assert_eq!(look.health_color(&ctx, 50), Color32::from_rgb(255, 255, 0));
        assert_eq!(
            look.health_color(&ctx, 10),
            theme::color(&ctx, T::Health),
            "below them all, the health colour"
        );
        set(&mut look, "current", Some("#102030")).expect("set");
        assert_eq!(look.targets.current, Some([0x10, 0x20, 0x30]));
        assert_eq!(
            look.current_color(&ctx),
            Color32::from_rgb(0x10, 0x20, 0x30)
        );
        set(&mut look, "current", Some("")).expect("empty is none");
        assert_eq!(look.targets.current, None);
        set(&mut look, "boss", Some("#ff0000")).expect("set");
        assert_eq!(look.targets.boss, Some([0xff, 0, 0]));
        assert!(set(&mut look, "boss", Some("red")).is_err());
        set(&mut look, "dim_dead", Some("off")).expect("off");
        assert!(!look.dim_dead);
        set(&mut look, "dim_dead", None).expect("back");
        assert!(look.dim_dead, "on unless chosen");
        assert!(set(&mut look, "thresholds", Some(r##"[["x","#000000"]]"##)).is_err());
    }

    /// On one row, a target's statuses are cut at the widget's edge, short
    /// of its health after them, and a long name is cut there too: the row
    /// never asks for more width than the widget has, so its window is not
    /// pushed wider by what is never seen.
    #[test]
    fn a_long_row_of_statuses_is_cut_at_the_edge() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable as _;
        for name in ["a brawny gigas shield-maiden", "a kobold"] {
            let target = hydra_board::targets::Target {
                name: name.to_owned(),
                id: 5,
                noun: Some("shield-maiden".to_owned()),
                tag: None,
                current: false,
                boss: false,
                codex: None,
                statuses: [
                    "prone", "stunned", "webbed", "blinded", "sleeping", "calmed",
                ]
                .map(|status| StatusShown {
                    words: status.to_owned(),
                    color: None,
                    background: None,
                })
                .to_vec(),
                health: Some(49),
            };
            let look = RosterLook::default();
            assert!(!look.targets.wrap, "one row unless chosen");
            // How wide the row asked to be, and where the widget ends.
            let mut harness = Harness::builder().with_size((300.0, 120.0)).build_ui_state(
                move |ui, (wide, edge): &mut (f32, f32)| {
                    ui.set_max_width(160.0);
                    *edge = ui.max_rect().right();
                    let _ = draw_target(ui, &target, &look, true);
                    *wide = ui.min_rect().width();
                },
                (0.0, 0.0),
            );
            harness.run();
            let (wide, edge) = *harness.state();
            assert!(wide <= 160.5, "{name}: {wide}");
            if name == "a kobold" {
                let health = harness.get_by_label("49%").rect().right();
                assert!(
                    health <= edge + 0.5,
                    "the health in sight: {health} > {edge}"
                );
            }
        }
    }
}
