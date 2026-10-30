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
//! the cap. No bar wears a label: each says what the script's said.

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use hydra_board::uberbar::{CAP_EXPERIENCE, FACTS_EVERY, Facts, UberbarLook, grouped};
use hydra_model::GameState;
use hydra_ui::settings::{Row, RowKind, Value};
use hydra_ui::widget::LINE;

use super::doll::DollLook;
use crate::bar::{Amount, Bar, Says};
use crate::theme::{self, T};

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
            if look.favor
                && let Some(favor) = state.and_then(|state| state.character.currency.voln_favor)
            {
                ui.label("Favor");
                ui.strong(grouped(favor));
            }
        });
        ui.vertical(|ui| {
            ui.set_min_width(ui.available_width());
            labels(ui, state, shown);
            if look.vitals {
                vitals(ui, state);
            }
        });
    });
    bars(ui, state, look);
}

/// A vital read off the state.
type VitalOf = fn(&GameState) -> Option<hydra_model::Vital>;

/// One bar's row: a line across the space, so each bar fits a line of its
/// own rather than the first taking all the room left.
fn row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), LINE),
        egui::Layout::top_down(egui::Align::Min),
        add,
    );
}

/// A bar that says `text` and nothing else, `percent` full in `color`.
fn worded_bar(ui: &mut egui::Ui, text: &str, percent: Option<u32>, color: egui::Color32) {
    let amount = percent.map(|percent| Amount {
        percent,
        current: None,
        max: None,
    });
    let bar = Bar::new(text, amount).fill(color).says(Says {
        label: true,
        numbers: false,
        percent: false,
        words: false,
    });
    ui.add(bar.fitted(ui));
}

/// The labels beside the doll: a name and its value a line.
fn labels(ui: &mut egui::Ui, state: Option<&GameState>, shown: &UberbarShown) {
    let look = &shown.look;
    let facts = shown.facts.unwrap_or_default();
    let mut rows: Vec<(&str, String)> = Vec::new();
    if look.today {
        rows.push(("Today:", grouped(facts.today)));
    }
    if look.per_hour {
        rows.push(("AVG/Hr:", grouped(facts.per_hour)));
    }
    if look.pulse {
        rows.push(("Pulse:", grouped(facts.pulse)));
    }
    if look.room {
        let room = state
            .and_then(|state| state.room.id.clone())
            .unwrap_or_else(|| "?".to_owned());
        rows.push(("Room:", room));
    }
    if look.silver {
        rows.push(("Silver:", grouped(facts.silver)));
    }
    if look.bounty {
        rows.push(("Bounty:", grouped(facts.bounty)));
    }
    egui::Grid::new(ui.next_auto_id())
        .num_columns(2)
        .spacing([8.0, 2.0])
        .show(ui, |ui| {
            for (name, value) in rows {
                ui.label(name);
                ui.strong(value);
                ui.end_row();
            }
        });
}

/// The four vitals under the labels, each saying its numbers alone.
fn vitals(ui: &mut egui::Ui, state: Option<&GameState>) {
    let vitals: [(VitalOf, T); 4] = [
        (GameState::health, T::Health),
        (GameState::mana, T::Mana),
        (GameState::stamina, T::Stamina),
        (GameState::spirit, T::Spirit),
    ];
    for (vital, token) in vitals {
        row(ui, |ui| {
            let amount = state.and_then(vital).map(|vital| Amount {
                percent: vital.percent,
                current: vital.current,
                max: vital.max,
            });
            let bar = Bar::new("", amount)
                .fill(theme::color(ui.ctx(), token))
                .says(Says {
                    label: false,
                    numbers: true,
                    percent: false,
                    words: false,
                });
            ui.add(bar.fitted(ui));
        });
    }
}

/// The bars across the panel, each with the words the script gave it.
fn bars(ui: &mut egui::Ui, state: Option<&GameState>, look: &UberbarLook) {
    let experience = state.map(|state| &state.character.experience);
    let character = state.map(|state| &state.character);
    if look.ascension {
        let next = experience.and_then(|e| e.until_ascension_point);
        let points = experience.and_then(|e| e.ascension_points).unwrap_or(0);
        let text = next.map_or_else(
            || "Ascension ?".to_owned(),
            |next| format!("{} until next ATP [ {} ]", grouped(next.into()), points),
        );
        let percent = next.map(|next| 100u32.saturating_sub(next * 100 / ASCENSION_POINT));
        row(ui, |ui| {
            worded_bar(ui, &text, percent, theme::color(ui.ctx(), T::Level));
        });
    }
    if look.next_level {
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
        row(ui, |ui| {
            worded_bar(ui, &text, percent, theme::color(ui.ctx(), T::Level));
        });
    }
    if look.mind {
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
        row(ui, |ui| {
            worded_bar(ui, &text, percent, theme::color(ui.ctx(), T::Mind));
        });
    }
    if look.stance {
        let text = character
            .and_then(|c| c.stance.as_deref())
            .unwrap_or("Stance ?");
        let percent = character.and_then(|c| c.stance_percent);
        row(ui, |ui| {
            worded_bar(ui, text, percent, theme::color(ui.ctx(), T::Stance));
        });
    }
    if look.encumbrance {
        let text = character
            .and_then(|c| c.encumbrance.level.as_deref())
            .unwrap_or("Encumbrance ?");
        let percent = character.and_then(|c| c.encumbrance.percent);
        row(ui, |ui| {
            worded_bar(ui, text, percent, theme::color(ui.ctx(), T::Encumbrance));
        });
    }
    if look.resources {
        resources(ui, state);
    }
    if look.shadow_essence
        && let Some(essence) = character.and_then(|c| c.standing.shadow_essence)
    {
        let text = format!("Essence {essence}/5");
        row(ui, |ui| {
            worded_bar(
                ui,
                &text,
                Some(u32::from(essence) * 20),
                theme::color(ui.ctx(), T::Mana),
            );
        });
    }
    if look.percent_capped {
        let total = experience.and_then(|e| e.total_experience);
        let hundredths = total.map(|total| total * 10_000 / CAP_EXPERIENCE);
        let text = hundredths.map_or_else(
            || "Capped ?".to_owned(),
            |h| format!("{}.{:02} % Capped", h / 100, h % 100),
        );
        let percent = hundredths.map(|h| u32::try_from(h / 100).unwrap_or(100));
        row(ui, |ui| {
            worded_bar(ui, &text, percent, theme::color(ui.ctx(), T::Level));
        });
    }
}

/// The profession's resource, this week and in all, side by side.
fn resources(ui: &mut egui::Ui, state: Option<&GameState>) {
    let amounts = state.and_then(|state| state.character.standing.resources);
    let half = (ui.available_width() - GAP) / 2.0;
    let one = |ui: &mut egui::Ui, held: Option<u32>, cap: u32| {
        let text = held.map_or_else(
            || "?".to_owned(),
            |held| format!("{}/{}", grouped(held.into()), grouped(cap.into())),
        );
        let percent = held.map(|held| (held.min(cap) * 100 / cap.max(1)).min(100));
        ui.allocate_ui_with_layout(
            egui::vec2(half, LINE),
            egui::Layout::top_down(egui::Align::Min),
            |ui| worded_bar(ui, &text, percent, theme::color(ui.ctx(), T::Mind)),
        );
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        one(ui, amounts.map(|a| a.weekly), WEEKLY_CAP);
        one(ui, amounts.map(|a| a.total), TOTAL_CAP);
    });
}

/// The widget's page: a switch a row.
pub(crate) fn rows(look: Option<&UberbarLook>) -> Vec<Row> {
    let default = UberbarLook::default();
    let now = look.cloned().unwrap_or_default();
    hydra_board::uberbar::ROWS
        .iter()
        .map(|(key, label, help)| {
            let on = now.shows(key);
            Row {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                help: (*help).to_owned(),
                kind: RowKind::Toggle,
                value: Value::On(on),
                here: on != default.shows(key),
                from: None,
                needs: None,
            }
        })
        .collect()
}

/// The page's `key` set to `to`, `on` or `off`, or back to its own.
pub(crate) fn set(look: &mut UberbarLook, key: &str, to: Option<&str>) -> Result<(), String> {
    let on = match to.map(str::trim) {
        Some("on") => Some(true),
        Some("off") => Some(false),
        Some(other) => return Err(format!("`{other}` is neither on nor off.")),
        None => None,
    };
    look.set(key, on)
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
