//! The Enhancive timers widget: each time-charged enhancive item held or
//! worn as a bar counting down to its charged-until time, soonest first.
//! A bar is full and in the theme's colour until the end is within the
//! minutes the page sets, then drains over them in the warning colour; one
//! past its time is empty and says so. Items charged until further off
//! than the page's hours are left out, so a year's potion sits out of the
//! way of a half-hour one. The times come from the model's list, so the
//! widget asks nothing.

use hydra_board::enhancive_timers::{COLOR, EnhanciveTimersLook, ROWS};
use hydra_model::{Charges, EnhanciveItem, GameState};
use hydra_ui::settings::{Row, RowKind, Value};

use crate::bar::{Amount, Bar, Says};
use crate::theme::{self, T};

/// How often the bars are drawn again while the widget shows.
const EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// One item's bar, figured from its time left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Timer {
    /// What the bar says: the item's name, without its article, and what
    /// is left.
    pub(crate) text: String,
    /// How full, 0 to 100.
    pub(crate) percent: u32,
    /// Whether the end is near: the warning colour.
    pub(crate) near: bool,
}

/// The timers for `items` at `now`, soonest first, under `look`.
pub(crate) fn timers<'a>(
    items: impl Iterator<Item = &'a EnhanciveItem>,
    now: i64,
    look: &EnhanciveTimersLook,
) -> Vec<Timer> {
    let warn = look.warn_within().max(1);
    let mut timed: Vec<(i64, &EnhanciveItem)> = items
        .filter_map(|item| match &item.charges {
            Charges::Until { at: Some(at), .. } => Some((*at, item)),
            _ => None,
        })
        .filter(|(at, _)| look.hide_beyond().is_none_or(|beyond| at - now <= beyond))
        .collect();
    timed.sort_by_key(|(at, _)| *at);
    timed
        .into_iter()
        .map(|(at, item)| {
            let left = at - now;
            let name = short(&item.name);
            if left <= 0 {
                return Timer {
                    text: format!("{name}: out"),
                    percent: 0,
                    near: true,
                };
            }
            let near = left <= warn;
            let percent = if near {
                u32::try_from(left * 100 / warn)
                    .unwrap_or(100)
                    .clamp(1, 100)
            } else {
                100
            };
            Timer {
                text: format!("{name} {}", hydra_report::duration(left)),
                percent,
                near,
            }
        })
        .collect()
}

/// `name` without its article: `a gilded locus` is `gilded locus`.
fn short(name: &str) -> &str {
    ["a ", "an ", "some "]
        .iter()
        .find_map(|article| name.strip_prefix(article))
        .unwrap_or(name)
}

/// The widget: a bar an item, or a line saying why there is none.
pub(super) fn draw(ui: &mut egui::Ui, state: Option<&GameState>, look: &EnhanciveTimersLook) {
    let Some(state) = state else {
        ui.weak("Enhancives unknown");
        return;
    };
    let items = &state.character.enhancive_items;
    if !items.listed {
        ui.weak("Enhancives not listed yet");
        return;
    }
    ui.ctx().request_repaint_after(EVERY);
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    )
    .unwrap_or(0);
    let timers = timers(items.all(), now, look);
    if timers.is_empty() {
        ui.weak("No time-charged enhancive");
        return;
    }
    let warning = look
        .color
        .map_or_else(|| theme::color(ui.ctx(), T::Warning), theme::rgb);
    let steady = theme::color(ui.ctx(), T::Level);
    for timer in timers {
        let amount = Amount {
            percent: timer.percent,
            current: None,
            max: None,
        };
        let bar = Bar::new(&timer.text, Some(amount))
            .fill(if timer.near { warning } else { steady })
            .says(Says {
                label: true,
                numbers: false,
                percent: false,
                words: false,
            });
        ui.add(bar.fitted(ui));
    }
}

/// The widget's page.
pub(crate) fn rows(look: Option<&EnhanciveTimersLook>) -> Vec<Row> {
    let now = look.cloned().unwrap_or_default();
    ROWS.iter()
        .map(|(key, label, help)| {
            let (kind, value, here) = match *key {
                COLOR => (
                    RowKind::Color,
                    Value::Text(now.color.map(crate::menu::hex).unwrap_or_default()),
                    now.color.is_some(),
                ),
                hydra_board::enhancive_timers::WARN_WITHIN => (
                    RowKind::Whole { min: 0, max: 1440 },
                    Value::Text((now.warn_within() / 60).to_string()),
                    now.warn_within_minutes.is_some(),
                ),
                _ => (
                    RowKind::Whole {
                        min: 0,
                        max: 24 * 400,
                    },
                    Value::Text(now.hide_beyond_hours.unwrap_or(0).to_string()),
                    now.hide_beyond_hours.is_some(),
                ),
            };
            Row {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                help: (*help).to_owned(),
                kind,
                value,
                here,
                from: None,
                needs: None,
            }
        })
        .collect()
}

/// The page's `key` set to `to`, or back to its own.
pub(crate) fn set(
    look: &mut EnhanciveTimersLook,
    key: &str,
    to: Option<&str>,
) -> Result<(), String> {
    look.set(key, to, crate::menu::rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn until(name: &str, at: i64) -> EnhanciveItem {
        EnhanciveItem {
            name: name.to_owned(),
            exist: None,
            noun: None,
            charges: Charges::Until {
                said: String::new(),
                at: Some(at),
            },
            hidden: false,
            tucked: false,
            depleted: false,
        }
    }

    #[test]
    fn a_bar_is_full_until_the_end_is_near_then_drains_and_turns() {
        let items = [
            until("a gilded locus", 10_000 + 30 * 86_400),
            until("a veniom-bound badge", 10_000 + 300),
            until("some ebon-inked puppies", 9_000),
            EnhanciveItem {
                charges: Charges::Count {
                    current: 6,
                    max: 11,
                },
                ..until("a long bow", 0)
            },
        ];
        let look = EnhanciveTimersLook::default();
        let bars = timers(items.iter(), 10_000, &look);
        assert_eq!(
            bars,
            [
                Timer {
                    text: "ebon-inked puppies: out".to_owned(),
                    percent: 0,
                    near: true
                },
                Timer {
                    text: "veniom-bound badge 5m".to_owned(),
                    percent: 50,
                    near: true
                },
                Timer {
                    text: "gilded locus 720h 00m".to_owned(),
                    percent: 100,
                    near: false
                },
            ]
        );
        let hidden = EnhanciveTimersLook {
            hide_beyond_hours: Some(24),
            ..EnhanciveTimersLook::default()
        };
        let bars = timers(items.iter(), 10_000, &hidden);
        assert_eq!(bars.len(), 2, "the month's is left out");
        let page = rows(Some(&hidden));
        assert_eq!(page.len(), 3);
        assert!(page[1].here && page[1].value == Value::Text("24".to_owned()));
        assert!(!page[0].here && page[0].value == Value::Text("10".to_owned()));
        let mut look = EnhanciveTimersLook::default();
        set(&mut look, "color", Some("#ff0000")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(look.color, Some([255, 0, 0]));
    }
}
