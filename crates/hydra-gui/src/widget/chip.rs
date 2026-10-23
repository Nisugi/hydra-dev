//! The Chip widget: one effect chip, a mark and a few words summing up the
//! effects it gathers (`hydra_board::chips`), coloured by how soon the
//! first of them runs out. Hovering it opens a popup listing them, which
//! stays while the pointer is on the chip or the popup and closes when it
//! leaves both. Its page shapes the chip: what it gathers, its mark and
//! colour, what it says, its thresholds.

use egui::{Color32, RichText, Stroke};
use hydra_board::chips::{Chip, Empty, Gathered, Level, Says, clock};
use hydra_model::GameState;
use hydra_ui::settings::{Row, RowKind, Value};

use super::status::Category;
use crate::theme::{self, T};
use crate::tracked::TrackedEffects;

/// How many frames the popup stays after the pointer leaves the chip and
/// the popup both: the move from one to the other crosses nothing, and
/// a twitch off the edge does not shut it.
const GRACE_FRAMES: u32 = 12;
/// The popup's tallest, in points; more scrolls.
const POPUP_HEIGHT: f32 = 320.0;

/// The keys of a chip's rows.
const NAME: &str = "name";
const TIMERS: &str = "timers";
const MISSING: &str = "missing";
const NAMED: &str = "named";
const MARK: &str = "mark";
const COLOR: &str = "color";
const SAYS: &str = "says";
const WARN: &str = "warn";
const CRITICAL: &str = "critical";
const EMPTY: &str = "empty";

/// The chip's page: its name, what it gathers, its mark and colour, what
/// it says, its seconds, and what it does with nothing to show.
pub(crate) fn rows(chip: Option<&Chip>) -> Vec<Row> {
    let default = Chip::default();
    let now = chip.cloned().unwrap_or_default();
    let mut rows = vec![
        Row {
            key: NAME.to_owned(),
            label: "Name".to_owned(),
            help: "What the chip is called: its page's title, and its name on the page.".to_owned(),
            kind: RowKind::Text,
            value: Value::Text(now.name.clone()),
            here: now.name != default.name,
            from: None,
            needs: None,
        },
        heading("Shows"),
    ];
    for category in Category::ALL {
        let on = now.lists.iter().any(|list| list == category.game_id());
        rows.push(toggle(
            category.game_id(),
            category.name(),
            "Every effect of this list, as the game lists it.",
            on,
            false,
        ));
    }
    rows.push(toggle(
        TIMERS,
        "Custom timers",
        "The player's own timers, the ones filed with no list of the game's.",
        now.timers,
        default.timers,
    ));
    rows.push(toggle(
        MISSING,
        "Missing",
        "The effects tracked as missing that are not up, listed as down.",
        now.missing,
        default.missing,
    ));
    rows.push(Row {
        key: NAMED.to_owned(),
        label: "Named effects".to_owned(),
        help: "Effects by name or number, from any list, a comma between each: 640, \
               Barkskin, a timer's name. A chip of one name alone says its clock, or down."
            .to_owned(),
        kind: RowKind::Words,
        value: Value::List(now.named.clone()),
        here: !now.named.is_empty(),
        from: None,
        needs: None,
    });
    rows.extend(look_rows(&now, &default));
    rows
}

/// The chip's look: its mark and colour, what it says, its seconds, and
/// what it does with nothing to show.
fn look_rows(now: &Chip, default: &Chip) -> Vec<Row> {
    let mut rows = vec![heading("Look")];
    rows.push(Row {
        key: MARK.to_owned(),
        label: "Mark".to_owned(),
        help: "A symbol or an emoji before the words.".to_owned(),
        kind: RowKind::Text,
        value: Value::Text(now.mark.clone()),
        here: now.mark != default.mark,
        from: None,
        needs: None,
    });
    rows.push(Row {
        key: COLOR.to_owned(),
        label: "Colour".to_owned(),
        help: "The chip's border and mark; none, the theme's accent.".to_owned(),
        kind: RowKind::Color,
        value: Value::Text(now.color.map(crate::menu::hex).unwrap_or_default()),
        here: now.color.is_some(),
        from: None,
        needs: None,
    });
    rows.push(Row {
        key: SAYS.to_owned(),
        label: "Says".to_owned(),
        help: "Beside the mark: how many are up and the soonest clock; the soonest clock \
               alone; or the soonest effect's name with its clock."
            .to_owned(),
        kind: RowKind::Choice(
            Says::ALL
                .iter()
                .map(|says| {
                    (
                        says.as_str().to_owned(),
                        match says {
                            Says::Count => "Count and soonest",
                            Says::Soonest => "Soonest clock",
                            Says::Name => "Soonest by name",
                        }
                        .to_owned(),
                    )
                })
                .collect(),
        ),
        value: Value::Text(now.says.as_str().to_owned()),
        here: now.says != default.says,
        from: None,
        needs: None,
    });
    rows.push(Row {
        key: WARN.to_owned(),
        label: "Warn under".to_owned(),
        help: "Seconds left on the soonest under which the chip warns.".to_owned(),
        kind: RowKind::Whole { min: 0, max: 3600 },
        value: Value::Text(now.warn.to_string()),
        here: now.warn != default.warn,
        from: None,
        needs: None,
    });
    rows.push(Row {
        key: CRITICAL.to_owned(),
        label: "Critical under".to_owned(),
        help: "Seconds left on the soonest under which the chip is critical.".to_owned(),
        kind: RowKind::Whole { min: 0, max: 3600 },
        value: Value::Text(now.critical.to_string()),
        here: now.critical != default.critical,
        from: None,
        needs: None,
    });
    rows.push(Row {
        key: EMPTY.to_owned(),
        label: "With nothing up".to_owned(),
        help: "Hidden, or shown with a count of none.".to_owned(),
        kind: RowKind::Choice(vec![
            ("hidden".to_owned(), "Hidden".to_owned()),
            ("zero".to_owned(), "Shown at zero".to_owned()),
        ]),
        value: Value::Text(
            match now.empty {
                Empty::Hidden => "hidden",
                Empty::Zero => "zero",
            }
            .to_owned(),
        ),
        here: now.empty != default.empty,
        from: None,
        needs: None,
    });
    rows
}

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

/// Set the chip's `key` to `to`; none, back to its default.
///
/// # Errors
///
/// A key the chip does not have, or a value it cannot take.
pub(crate) fn set(chip: &mut Chip, key: &str, to: Option<&str>) -> Result<(), String> {
    let default = Chip::default();
    let switch = |to: Option<&str>, default: bool| -> Result<bool, String> {
        match to.map(str::trim) {
            None => Ok(default),
            Some("on") => Ok(true),
            Some("off") => Ok(false),
            Some(other) => Err(format!("`{other}` is not on or off.")),
        }
    };
    let whole = |to: Option<&str>, default: u32| -> Result<u32, String> {
        match to.map(str::trim) {
            None => Ok(default),
            Some(words) => words
                .parse::<u32>()
                .map_err(|_| format!("`{words}` is not a number of seconds."))
                .and_then(|n| {
                    (n <= 3600)
                        .then_some(n)
                        .ok_or_else(|| "At most 3600 seconds.".to_owned())
                }),
        }
    };
    match key {
        NAME => {
            chip.name = to
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map_or(default.name, str::to_owned);
        }
        TIMERS => chip.timers = switch(to, default.timers)?,
        MISSING => chip.missing = switch(to, default.missing)?,
        NAMED => {
            chip.named = to
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect();
        }
        MARK => chip.mark = to.map_or(default.mark, |mark| mark.trim().to_owned()),
        COLOR => {
            chip.color = match to.map(str::trim).filter(|c| !c.is_empty()) {
                None => None,
                Some(written) => Some(
                    crate::menu::rgb(written)
                        .ok_or_else(|| format!("`{written}` is not a colour, #rrggbb."))?,
                ),
            };
        }
        SAYS => {
            chip.says = match to.map(str::trim) {
                None => default.says,
                Some(words) => Says::ALL
                    .into_iter()
                    .find(|says| says.as_str() == words)
                    .ok_or_else(|| format!("`{words}` is not count, soonest or name."))?,
            };
        }
        WARN => chip.warn = whole(to, default.warn)?,
        CRITICAL => chip.critical = whole(to, default.critical)?,
        EMPTY => {
            chip.empty = match to.map(str::trim) {
                None => default.empty,
                Some("hidden") => Empty::Hidden,
                Some("zero") => Empty::Zero,
                Some(other) => return Err(format!("`{other}` is not hidden or zero.")),
            };
        }
        list => {
            let category = Category::ALL
                .into_iter()
                .find(|category| category.game_id() == list)
                .ok_or_else(|| format!("A chip has no `{key}`."))?;
            let on = switch(to, false)?;
            chip.lists.retain(|each| each != category.game_id());
            if on {
                chip.lists.push(category.game_id().to_owned());
            }
        }
    }
    Ok(())
}

/// Draw `chip` for `state`: nothing when it is hidden with nothing up.
/// `tracked` gives the names missing, for a chip that gathers them.
pub(super) fn draw(
    ui: &mut egui::Ui,
    id: egui::Id,
    chip: Option<&Chip>,
    state: Option<&GameState>,
    tracked: Option<&TrackedEffects>,
) {
    let Some(state) = state else {
        ui.weak("Effects unknown");
        return;
    };
    let chip = chip.cloned().unwrap_or_default();
    let now = state.game_time_now();
    let missing: Vec<String> = if chip.missing {
        tracked
            .map(|tracked| {
                Category::ALL
                    .into_iter()
                    .flat_map(|category| tracked.missing(category, state))
                    .map(|each| each.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let gathered = chip.gather(state, now, &missing);
    if !chip.shown(&gathered) {
        return;
    }
    let own = chip.color.map_or_else(
        || theme::color(ui.ctx(), T::Accent),
        |[r, g, b]| Color32::from_rgb(r, g, b),
    );
    let color = match chip.level(&gathered) {
        Level::Plain => own,
        Level::Warn => theme::color(ui.ctx(), T::Warning),
        Level::Critical => theme::color(ui.ctx(), T::Wrong),
    };
    let words = chip.words(&gathered);
    let said = if chip.mark.is_empty() {
        words
    } else {
        format!("{} {words}", chip.mark)
    };
    let button = ui.add(
        egui::Button::new(RichText::new(said).color(color))
            .stroke(Stroke::new(1.0, color))
            .corner_radius(12.0),
    );
    // A clock runs on it: redrawn each second while anything counts down.
    if gathered.soonest.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    }
    popup(ui, id, &button, &chip, &gathered, color);
}

/// The popup under the chip, while the pointer is on the chip or on it.
fn popup(
    ui: &mut egui::Ui,
    id: egui::Id,
    chip_response: &egui::Response,
    chip: &Chip,
    gathered: &Gathered,
    color: Color32,
) {
    let grace_id = id.with("chip-popup-grace");
    let popup_rect_id = id.with("chip-popup-rect");
    let pointer = ui.ctx().pointer_latest_pos();
    let last_rect: Option<egui::Rect> = ui.data(|data| data.get_temp(popup_rect_id));
    let on_popup = pointer
        .zip(last_rect)
        .is_some_and(|(pointer, rect)| rect.contains(pointer));
    let mut grace: u32 = ui.data(|data| data.get_temp(grace_id)).unwrap_or(0);
    if chip_response.hovered() || on_popup {
        grace = GRACE_FRAMES;
    } else {
        grace = grace.saturating_sub(1);
    }
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        grace = 0;
    }
    ui.data_mut(|data| data.insert_temp(grace_id, grace));
    if grace == 0 || gathered.rows.is_empty() {
        ui.data_mut(|data| data.remove::<egui::Rect>(popup_rect_id));
        return;
    }
    // Touching the chip's bottom edge, so the pointer crosses no gap.
    let at = chip_response.rect.left_bottom();
    let area = egui::Area::new(id.with("chip-popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .stroke(Stroke::new(1.0, color))
                .show(ui, |ui| {
                    ui.set_min_width(chip_response.rect.width().max(180.0));
                    ui.label(RichText::new(&chip.name).strong().color(color));
                    egui::ScrollArea::vertical()
                        .max_height(POPUP_HEIGHT)
                        .show(ui, |ui| {
                            for row in &gathered.rows {
                                ui.horizontal(|ui| {
                                    let name = RichText::new(&row.name);
                                    if row.up {
                                        ui.label(name);
                                    } else {
                                        ui.label(name.weak());
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| match (row.up, row.left) {
                                            (true, Some(left)) => {
                                                ui.weak(clock(left));
                                            }
                                            (true, None) => {
                                                ui.weak("up");
                                            }
                                            (false, _) => {
                                                ui.weak("down");
                                            }
                                        },
                                    );
                                });
                            }
                        });
                });
        });
    ui.data_mut(|data| data.insert_temp(popup_rect_id, area.response.rect));
    ui.ctx().request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page's rows set what they show: a list toggled on, names given
    /// a comma apart, seconds within reach, and back to the default.
    #[test]
    fn the_rows_set_the_chip_and_refuse_what_it_cannot_take() {
        let mut chip = Chip::default();
        set(&mut chip, "Buffs", Some("on")).expect("a list on");
        set(&mut chip, "Active Spells", Some("on")).expect("another");
        set(&mut chip, "Buffs", Some("off")).expect("and off");
        assert_eq!(chip.lists, ["Active Spells"]);
        set(&mut chip, NAMED, Some("640, Barkskin ,")).expect("names");
        assert_eq!(chip.named, ["640", "Barkskin"]);
        set(&mut chip, WARN, Some("60")).expect("seconds");
        assert_eq!(chip.warn, 60);
        assert!(set(&mut chip, WARN, Some("4000")).is_err());
        assert!(set(&mut chip, SAYS, Some("loud")).is_err());
        set(&mut chip, SAYS, Some("name")).expect("a way");
        assert_eq!(chip.says, Says::Name);
        set(&mut chip, EMPTY, Some("zero")).expect("shown at zero");
        assert_eq!(chip.empty, Empty::Zero);
        set(&mut chip, COLOR, Some("#0ac81e")).expect("a colour");
        assert_eq!(chip.color, Some([10, 200, 30]));
        set(&mut chip, COLOR, None).expect("none");
        assert_eq!(chip.color, None);
        assert!(set(&mut chip, "loudness", Some("on")).is_err());
        let rows = rows(Some(&chip));
        assert!(
            rows.iter()
                .any(|row| row.key == "Active Spells" && row.value == Value::On(true))
        );
        assert!(rows.iter().any(|row| row.key == NAMED && row.here));
    }
}
