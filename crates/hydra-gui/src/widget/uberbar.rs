//! The Uberbar widget: the injury doll with the day's numbers beside it,
//! the vitals under those, and the bars across the panel under them, each
//! row as its page chose (`hydra_board::uberbar`).
//!
//! The panel is laid out as the Lich script of the same name laid its
//! dialog out: the doll top left; right of it the labels, a name and its
//! value a line; under the labels, still right of the doll, the four
//! vitals saying their numbers alone; the favor under the doll; and across
//! the whole width the bars for the next ascension point, the next level,
//! the mind, the stance, the burden, the profession's resource (this week
//! and in all, side by side), a sorcerer's shadow essence and the way to
//! the cap. No bar wears a label until its row's look gives it one: each
//! says what the script's said.

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use hydra_board::rows::{Resolved, RowLooks};
use hydra_board::uberbar::{
    CAP_EXPERIENCE, FACTS_EVERY, FIELD_EXPERIENCE, Facts, ROWS, SECTIONS, UberbarLook, grouped,
};
use hydra_model::GameState;
use hydra_ui::settings::{Row, RowKind, Value};
use hydra_ui::widget::LINE;

use super::doll::DollLook;
use super::rows::{self, Kind, Named};
use crate::bar::Amount;
use crate::theme::T;

/// The doll's column, points across.
const DOLL_WIDTH: f32 = 110.0;
/// The least height the doll's box has, points: it grows to what the
/// doll needs to fill the column's width.
const DOLL_HEIGHT: f32 = 150.0;
/// The gap between two bars on one row, points.
const GAP: f32 = 4.0;
/// Ascension experience from one point to the next.
const ASCENSION_POINT: u32 = 50_000;
/// The profession's resource caps, this week and in all.
const WEEKLY_CAP: u32 = 50_000;
/// See [`WEEKLY_CAP`].
const TOTAL_CAP: u32 = 200_000;

/// What an Uberbar widget draws from beyond the state: its rows, the
/// day's numbers when they are shown, and the doll's picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct UberbarShown {
    /// Which rows.
    pub(crate) look: UberbarLook,
    /// The day's numbers, read from the ledger; none until read, or when no
    /// row wants them.
    pub(crate) facts: Option<Facts>,
    /// The doll's picture, as an Injuries widget in this layout has it.
    pub(crate) doll: Option<DollLook>,
}

/// Draw the panel for `state` as `shown` says.
pub(super) fn draw(ui: &mut egui::Ui, state: Option<&GameState>, shown: &UberbarShown) {
    let look = &shown.look;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(DOLL_WIDTH);
            // The box offers the panel's height so the doll scales to the
            // column's width, not to a fixed height; it takes only what
            // the doll draws.
            let tall = ui.available_height().max(DOLL_HEIGHT);
            ui.allocate_ui(egui::vec2(DOLL_WIDTH, tall), |ui| {
                let injuries = state.map(|state| &state.character.injuries);
                super::doll::doll(ui, injuries, shown.doll.as_ref());
            });
            if let Some(favor) = state.and_then(|state| state.character.currency.voln_favor) {
                label(ui, &look.rows, "favor", ("Favor", favor));
            }
        });
        ui.vertical(|ui| {
            ui.set_min_width(ui.available_width());
            labels(ui, state, shown);
            vitals(ui, state, &look.rows);
        });
    });
    bars(ui, state, look);
}

/// A vital read off the state.
type VitalOf = fn(&GameState) -> Option<hydra_model::Vital>;

/// How the day's labels go unless their rows say: the name and its number.
fn label_way() -> Resolved {
    Resolved::default()
}

/// How a bar across the panel goes unless its row says: the script's words
/// alone, the bar's whole text as its label.
fn bar_way() -> Resolved {
    Resolved {
        says_numbers: false,
        ..Resolved::default()
    }
}

/// One of the day's labels: `name` and its `amount`, as its row `key`'s
/// look says.
fn label(ui: &mut egui::Ui, looks: &RowLooks, key: &str, (name, amount): (&str, i64)) {
    let look = looks.over(key, &label_way());
    rows::line(
        ui,
        &look,
        name,
        (&grouped(amount), u64::try_from(amount).ok()),
    );
}

/// A bar across the panel: `text` the script's words for it, `percent`
/// full, as its row `key`'s look says, in the theme's `token` unless it
/// does.
fn worded_bar(
    ui: &mut egui::Ui,
    looks: &RowLooks,
    key: &str,
    (text, percent): (&str, Option<u32>),
    token: T,
) {
    let amount = percent.map(|percent| Amount {
        percent,
        current: None,
        max: None,
    });
    rows::gauge(ui, &looks.over(key, &bar_way()), text, amount, token);
}

/// The labels beside the doll: a name and its value a line.
fn labels(ui: &mut egui::Ui, state: Option<&GameState>, shown: &UberbarShown) {
    let looks = &shown.look.rows;
    let facts = shown.facts.unwrap_or_default();
    label(ui, looks, "today", ("Today", facts.today));
    label(ui, looks, "per_hour", ("AVG/Hr", facts.per_hour));
    label(ui, looks, "pulse", ("Pulse", facts.pulse));
    let room = looks.over("room", &label_way());
    let number = state
        .and_then(|state| state.room.id.as_deref())
        .unwrap_or("?");
    rows::line(ui, &room, "Room", (number, None));
    label(ui, looks, "silver", ("Silver", facts.silver));
    label(ui, looks, "bounty", ("Bounty", facts.bounty));
}

/// The four vitals under the labels, each saying its numbers alone unless
/// its row says.
fn vitals(ui: &mut egui::Ui, state: Option<&GameState>, looks: &RowLooks) {
    let vitals: [(VitalOf, &str, T); 4] = [
        (GameState::health, "health", T::Health),
        (GameState::mana, "mana", T::Mana),
        (GameState::stamina, "stamina", T::Stamina),
        (GameState::spirit, "spirit", T::Spirit),
    ];
    let way = Resolved {
        says_label: false,
        ..Resolved::default()
    };
    for (vital, key, token) in vitals {
        let amount = state.and_then(vital).map(|vital| Amount {
            percent: vital.percent,
            current: vital.current,
            max: vital.max,
        });
        let name = ROWS
            .iter()
            .find(|(each, ..)| *each == key)
            .map_or("", |(_, name, ..)| name);
        rows::gauge(ui, &looks.over(key, &way), name, amount, token);
    }
}

/// The bars across the panel, each with the words the script gave it.
fn bars(ui: &mut egui::Ui, state: Option<&GameState>, look: &UberbarLook) {
    let looks = &look.rows;
    let experience = state.map(|state| &state.character.experience);
    let character = state.map(|state| &state.character);
    let next = experience.and_then(|e| e.until_ascension_point);
    let points = experience.and_then(|e| e.ascension_points).unwrap_or(0);
    let text = next.map_or_else(
        || "Ascension ?".to_owned(),
        |next| format!("{} until next ATP [ {} ]", grouped(next.into()), points),
    );
    let percent = next.map(|next| 100u32.saturating_sub(next * 100 / ASCENSION_POINT));
    worded_bar(ui, looks, "ascension", (&text, percent), T::Level);
    let percent = experience.and_then(|e| e.next_level_percent);
    let text = match (
        experience.and_then(|e| e.level.as_deref()),
        experience.and_then(|e| e.next_level.as_deref()),
        percent,
    ) {
        (Some(level), Some(next), Some(percent)) => format!(
            "{}  ({percent}%)   {} TNL",
            level.replace("Level ", "Level: "),
            next.trim_end_matches(" experience")
                .trim_end_matches(" until next level")
        ),
        _ => "Next level ?".to_owned(),
    };
    worded_bar(ui, looks, "next_level", (&text, percent), T::Level);
    let words = experience
        .and_then(|e| e.mind_state.as_deref())
        .unwrap_or("Mind ?");
    let field = look
        .field_experience
        .then(|| experience.and_then(|e| e.field_experience.zip(e.field_experience_max)))
        .flatten();
    let text = match field {
        Some((held, most)) => format!("{words} ({held}/{most})"),
        None => words.to_owned(),
    };
    let percent = experience.and_then(|e| e.mind_percent);
    worded_bar(ui, looks, "mind", (&text, percent), T::Mind);
    let text = character
        .and_then(|c| c.stance.as_deref())
        .unwrap_or("Stance ?");
    let percent = character.and_then(|c| c.stance_percent);
    worded_bar(ui, looks, "stance", (text, percent), T::Stance);
    let text = character
        .and_then(|c| c.encumbrance.level.as_deref())
        .unwrap_or("Encumbrance ?");
    let percent = character.and_then(|c| c.encumbrance.percent);
    worded_bar(ui, looks, "encumbrance", (text, percent), T::Encumbrance);
    resources(ui, state, looks);
    last_bars(ui, state, looks);
}

/// The last bars across the panel: a sorcerer's shadow essence and the way
/// to the cap.
fn last_bars(ui: &mut egui::Ui, state: Option<&GameState>, looks: &RowLooks) {
    let experience = state.map(|state| &state.character.experience);
    let character = state.map(|state| &state.character);
    if let Some(essence) = character.and_then(|c| c.standing.shadow_essence) {
        let text = format!("Essence {essence}/5");
        let percent = Some(u32::from(essence) * 20);
        worded_bar(ui, looks, "shadow_essence", (&text, percent), T::Mana);
    }
    let total = experience.and_then(|e| e.total_experience);
    let hundredths = total.map(|total| total * 10_000 / CAP_EXPERIENCE);
    let text = hundredths.map_or_else(
        || "Capped ?".to_owned(),
        |h| format!("{}.{:02} % Capped", h / 100, h % 100),
    );
    let percent = hundredths.map(|h| u32::try_from(h / 100).unwrap_or(100));
    worded_bar(ui, looks, "percent_capped", (&text, percent), T::Level);
}

/// The profession's resource, this week and in all, side by side: one row,
/// so one look for both.
fn resources(ui: &mut egui::Ui, state: Option<&GameState>, looks: &RowLooks) {
    let look = looks.over("resources", &bar_way());
    if !look.shown {
        return;
    }
    let amounts = state.and_then(|state| state.character.standing.resources);
    let half = (ui.available_width() - GAP) / 2.0;
    let one = |ui: &mut egui::Ui, held: Option<u32>, cap: u32| {
        let text = held.map_or_else(
            || "?".to_owned(),
            |held| format!("{}/{}", grouped(held.into()), grouped(cap.into())),
        );
        let amount = held.map(|held| rows::amount_of(held.into(), cap.into()));
        ui.allocate_ui_with_layout(
            egui::vec2(half, LINE),
            egui::Layout::top_down(egui::Align::Min),
            |ui| rows::gauge(ui, &look, &text, amount, T::Mind),
        );
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        one(ui, amounts.map(|a| a.weekly), WEEKLY_CAP);
        one(ui, amounts.map(|a| a.total), TOTAL_CAP);
    });
}

/// The widget's page: a fold a row with its look, the day's numbers under
/// one heading and the bars under another, the field experience switch
/// in the mind's fold, then a fold for all rows.
pub(crate) fn rows(look: Option<&UberbarLook>) -> Vec<Row> {
    let now = look.cloned().unwrap_or_default();
    let named: Vec<Named> = ROWS
        .iter()
        .map(|(key, name, _, bar)| Named {
            key: (*key).to_owned(),
            name: (*name).to_owned(),
            kind: if *bar { Kind::Bar } else { Kind::Line },
        })
        .collect();
    let mut page = Vec::new();
    for row in &named {
        if let Some((_, section)) = SECTIONS.iter().find(|(at, _)| *at == row.key) {
            page.push(Row::heading(section));
        }
        page.extend(rows::fold(&now.rows, row));
        if row.key == "mind" {
            page.push(Row {
                key: FIELD_EXPERIENCE.to_owned(),
                label: "Field experience on the mind".to_owned(),
                help: "The field experience held, in numbers, on the mind's bar.".to_owned(),
                kind: RowKind::Toggle,
                value: Value::On(now.field_experience),
                here: !now.field_experience,
                from: None,
                needs: None,
            });
        }
    }
    page.extend(rows::all_fold(&now.rows, &named));
    page
}

/// The page's `key` set to `to`: the field experience switch `on` or
/// `off`, or a row's part as its rows take it; or back to its own.
pub(crate) fn set(look: &mut UberbarLook, key: &str, to: Option<&str>) -> Result<(), String> {
    if key == FIELD_EXPERIENCE {
        look.field_experience = match to.map(str::trim) {
            Some("on") | None => true,
            Some("off") => false,
            Some(other) => return Err(format!("`{other}` is neither on nor off.")),
        };
        return Ok(());
    }
    rows::set(&mut look.rows, key, to)
}

/// The day's numbers for the window's character: read from the ledger on
/// a thread of their own no oftener than `FACTS_EVERY`, kept here between.
#[derive(Debug, Default)]
pub(crate) struct FactsKeeper {
    facts: Option<Facts>,
    /// When the ledger was last asked.
    asked: Option<Instant>,
    /// The read under way, until it answers.
    coming: Option<Receiver<Option<Facts>>>,
}

impl FactsKeeper {
    /// The numbers as last read; none until the first read answers.
    pub(crate) fn facts(&self) -> Option<Facts> {
        self.facts
    }

    /// Take a read that has answered, and start another when one is due:
    /// `who`'s day, from the ledger under `data`. The window is asked to
    /// repaint when the next is due, so the numbers move without a hand on
    /// the window.
    pub(crate) fn fresh(&mut self, ctx: &egui::Context, data: &Path, who: hydra_ledger::Who) {
        if let Some(coming) = &self.coming {
            match coming.try_recv() {
                Ok(read) => {
                    self.facts = read.or(self.facts);
                    self.coming = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.coming = None,
            }
        }
        let due = self
            .asked
            .is_none_or(|asked| asked.elapsed() >= FACTS_EVERY);
        if due && self.coming.is_none() {
            self.asked = Some(Instant::now());
            let (tx, rx) = std::sync::mpsc::channel();
            self.coming = Some(rx);
            let path = hydra_ledger::Ledger::path_in(data);
            let context = ctx.clone();
            std::thread::Builder::new()
                .name("hydra-uberbar".to_owned())
                .spawn(move || {
                    let read = hydra_ledger::Ledger::open(path)
                        .and_then(|ledger| ledger.reader())
                        .and_then(|reader| Facts::read(&reader, &who, hydra_net::eastern::now()))
                        .ok();
                    let _ = tx.send(read);
                    context.request_repaint();
                })
                .ok();
        }
        ctx.request_repaint_after(FACTS_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page is the day's numbers then the bars, a fold a row, the
    /// field experience switch in the mind's fold; a bar's colour set is
    /// shown as its hex and marked as the row's own, and cleared again
    /// with nothing.
    #[test]
    fn the_page_is_a_fold_a_row_under_two_headings() {
        let mut look = UberbarLook::default();
        let page = rows(Some(&look));
        let listed: Vec<String> = page
            .iter()
            .map(|row| match row.kind {
                RowKind::Heading => format!("= {}", row.label),
                RowKind::Fold => format!("> {}", row.label),
                _ => row.key.clone(),
            })
            .collect();
        assert_eq!(listed[0], "= The day's numbers");
        assert_eq!(listed[1], "> Today");
        assert_eq!(listed[2], "row:today:shown");
        assert!(listed.contains(&"= Bars".to_owned()));
        assert!(listed.contains(&"> Health".to_owned()));
        assert!(listed.contains(&"row:mind:color".to_owned()));
        assert!(
            !listed.contains(&"row:today:color".to_owned()),
            "a label has no fill"
        );
        let mind = listed
            .iter()
            .position(|key| key == "> Mind")
            .unwrap_or_default();
        let next_fold = listed[mind + 1..]
            .iter()
            .position(|key| key.starts_with("> "))
            .unwrap_or_default();
        assert!(
            listed[mind + 1..mind + 1 + next_fold].contains(&FIELD_EXPERIENCE.to_owned()),
            "the switch is in the mind's fold"
        );
        assert_eq!(listed.last().map(String::as_str), Some("row:*:background"));
        assert!(page.iter().all(|row| !row.here), "the widget's own way");
        set(&mut look, "row:mind:color", Some("#ff8800")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(look.rows.of("mind").color, Some([0xff, 0x88, 0x00]));
        let row = rows(Some(&look))
            .into_iter()
            .find(|row| row.key == "row:mind:color")
            .unwrap_or_else(|| panic!("the mind's colour row"));
        assert!(row.here);
        assert_eq!(row.value, Value::Text("#ff8800".to_owned()));
        assert_eq!(
            set(&mut look, "row:mind:color", Some("orange-ish")),
            Err("`orange-ish` is not a colour.".to_owned())
        );
        set(&mut look, "row:mind:color", Some("")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(look.rows.of("mind").color, None);
        set(&mut look, FIELD_EXPERIENCE, Some("off")).unwrap_or_else(|e| panic!("{e}"));
        assert!(!look.field_experience);
        set(&mut look, FIELD_EXPERIENCE, None).unwrap_or_else(|e| panic!("{e}"));
        assert!(look.field_experience);
        assert!(set(&mut look, "doll", Some("on")).is_err());
    }

    /// A row's way is the panel's unless its look says: a vital says its
    /// numbers alone, a bar across the panel its words alone.
    #[test]
    fn each_rows_way_is_the_panels_until_its_look_says() {
        let mut look = UberbarLook::default();
        let vital = Resolved {
            says_label: false,
            ..Resolved::default()
        };
        let health = look.rows.over("health", &vital);
        assert!(!health.says_label && health.says_numbers);
        let mind = look.rows.over("mind", &bar_way());
        assert!(mind.says_label && !mind.says_numbers && !mind.says_percent);
        set(&mut look, "row:mind:says_percent", Some("on")).unwrap_or_else(|e| panic!("{e}"));
        assert!(look.rows.over("mind", &bar_way()).says_percent);
    }
}
