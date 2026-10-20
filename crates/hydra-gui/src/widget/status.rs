//! Widgets of the character's condition: each status indicator its own
//! widget, and the four lists of effects the game keeps -- Active Spells,
//! Buffs, Debuffs, Cooldowns -- each a widget, with a panel of them a preset
//! of the four stacked as tabs.

use egui::{Align2, FontId, Sense, Stroke, StrokeKind, Vec2};
use hydra_model::GameState;
use hydra_model::state::world::Pulse;
use serde::{Deserialize, Serialize};

use hydra_ui::hotbar::Icon;
use hydra_ui::settings::{Row, RowKind, Value};

use crate::bar::{Amount, Bar};
use crate::theme::{self, T, readable_on};
use crate::widget::LINE;

/// One status indicator, as the game names it
/// (`crates/hydra-model/src/status.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Indicator {
    /// Standing.
    Standing,
    /// Kneeling.
    Kneeling,
    /// Sitting.
    Sitting,
    /// Lying down.
    Prone,
    /// Stunned.
    Stunned,
    /// Bleeding.
    Bleeding,
    /// Hidden.
    Hidden,
    /// Invisible.
    Invisible,
    /// Webbed.
    Webbed,
    /// In a group.
    Joined,
    /// Dead.
    Dead,
    /// Bound.
    Bound,
    /// Calmed.
    Calmed,
    /// Throat cut.
    Cutthroat,
    /// Silenced.
    Silenced,
    /// Asleep.
    Sleeping,
    /// Thorned.
    Thorned,
    /// Poisoned.
    Poisoned,
    /// Diseased.
    Diseased,
    /// Leading a group with members: the model's own status, from the
    /// group's lines.
    Leader,
}

impl Indicator {
    /// Every indicator, in the order the model lists them.
    pub(crate) const ALL: [Indicator; 20] = [
        Indicator::Standing,
        Indicator::Kneeling,
        Indicator::Sitting,
        Indicator::Prone,
        Indicator::Stunned,
        Indicator::Bleeding,
        Indicator::Hidden,
        Indicator::Invisible,
        Indicator::Webbed,
        Indicator::Joined,
        Indicator::Dead,
        Indicator::Bound,
        Indicator::Calmed,
        Indicator::Cutthroat,
        Indicator::Silenced,
        Indicator::Sleeping,
        Indicator::Thorned,
        Indicator::Poisoned,
        Indicator::Diseased,
        Indicator::Leader,
    ];

    /// The model's id for it (`StatusInfo`), which is its name there.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Indicator::Standing => "standing",
            Indicator::Kneeling => "kneeling",
            Indicator::Sitting => "sitting",
            Indicator::Prone => "prone",
            Indicator::Stunned => "stunned",
            Indicator::Bleeding => "bleeding",
            Indicator::Hidden => "hidden",
            Indicator::Invisible => "invisible",
            Indicator::Webbed => "webbed",
            Indicator::Joined => "joined",
            Indicator::Dead => "dead",
            Indicator::Bound => "bound",
            Indicator::Calmed => "calmed",
            Indicator::Cutthroat => "cutthroat",
            Indicator::Silenced => "silenced",
            Indicator::Sleeping => "sleeping",
            Indicator::Thorned => "thorned",
            Indicator::Poisoned => "poisoned",
            Indicator::Diseased => "diseased",
            Indicator::Leader => "leader",
        }
    }

    /// What a player calls it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Indicator::Standing => "Standing",
            Indicator::Kneeling => "Kneeling",
            Indicator::Sitting => "Sitting",
            Indicator::Prone => "Prone",
            Indicator::Stunned => "Stunned",
            Indicator::Bleeding => "Bleeding",
            Indicator::Hidden => "Hidden",
            Indicator::Invisible => "Invisible",
            Indicator::Webbed => "Webbed",
            Indicator::Joined => "Grouped",
            Indicator::Dead => "Dead",
            Indicator::Bound => "Bound",
            Indicator::Calmed => "Calmed",
            Indicator::Cutthroat => "Throat cut",
            Indicator::Silenced => "Silenced",
            Indicator::Sleeping => "Asleep",
            Indicator::Thorned => "Thorned",
            Indicator::Poisoned => "Poisoned",
            Indicator::Diseased => "Diseased",
            Indicator::Leader => "Group leader",
        }
    }

    /// The palette's token for it when on: the dangers warm, the postures
    /// and the rest cool.
    pub(crate) fn token(self) -> T {
        match self {
            Indicator::Stunned | Indicator::Webbed | Indicator::Bound | Indicator::Calmed => {
                T::Stunned
            }
            Indicator::Bleeding | Indicator::Dead | Indicator::Cutthroat => T::Bleeding,
            Indicator::Poisoned | Indicator::Diseased | Indicator::Thorned => T::Poisoned,
            Indicator::Hidden | Indicator::Invisible => T::Hidden,
            Indicator::Silenced | Indicator::Sleeping => T::Silenced,
            Indicator::Standing
            | Indicator::Kneeling
            | Indicator::Sitting
            | Indicator::Prone
            | Indicator::Joined
            | Indicator::Leader => T::Posture,
        }
    }
}

/// One of the game's lists of effects, as it names its dialogs
/// (`crates/hydra-model/src/effects.rs`, `EFFECT_DIALOGS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Category {
    /// Active Spells.
    ActiveSpells,
    /// Buffs.
    Buffs,
    /// Debuffs.
    Debuffs,
    /// Cooldowns.
    Cooldowns,
}

impl Category {
    /// Every list, in the order the game's dialogs name them.
    pub(crate) const ALL: [Category; 4] = [
        Category::ActiveSpells,
        Category::Buffs,
        Category::Debuffs,
        Category::Cooldowns,
    ];

    /// The game's dialog id for it, as the model files its effects: exact,
    /// because effects are looked up by it.
    pub(crate) fn game_id(self) -> &'static str {
        match self {
            Category::ActiveSpells => "Active Spells",
            Category::Buffs => "Buffs",
            Category::Debuffs => "Debuffs",
            Category::Cooldowns => "Cooldowns",
        }
    }

    /// What a player calls it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Category::ActiveSpells => "Active spells",
            Category::Buffs => "Buffs",
            Category::Debuffs => "Debuffs",
            Category::Cooldowns => "Cooldowns",
        }
    }

    /// The palette's token its bars fill with.
    pub(crate) fn token(self) -> T {
        match self {
            Category::ActiveSpells => T::ActiveSpells,
            Category::Buffs => T::Buffs,
            Category::Debuffs => T::Debuffs,
            Category::Cooldowns => T::Cooldowns,
        }
    }
}

/// How an indicator widget is drawn, chosen on its page: a pill lit in its
/// colour, or an icon, grey and faded while it is off; and nothing at all
/// while it is off, when chosen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct IndicatorLook {
    /// The icon drawn in place of the pill: a cell of one of the icons
    /// folder's sheets, or a picture in it. None, the pill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) icon: Option<Icon>,
    /// The icon's edge, in points; none, as big as its room lets it be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) size: Option<u32>,
    /// Nothing is drawn while it is off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) hide_off: bool,
}

/// An indicator widget's look, with the icons folder its icon is found in.
#[derive(Clone, Debug, Default)]
pub(crate) struct IndicatorShown {
    /// Its look.
    pub(crate) look: IndicatorLook,
    /// The icons folder and its sheets.
    pub(crate) icons: crate::widget::hotbar::Icons,
    /// Its picture in the indicator style the layout wears, when it wears
    /// one and this is a game indicator: drawn while lit, nothing while off.
    pub(crate) styled: Option<String>,
}

/// The key of an indicator's page row for its icon.
pub(crate) const ICON: &str = "indicator_icon";
/// The key of an indicator's page row for its icon's size.
pub(crate) const SIZE: &str = "indicator_size";
/// The key of an indicator's page row for hiding it while off.
pub(crate) const HIDE: &str = "indicator_hide";

/// The smallest and largest an indicator's icon may be asked to be.
const SIZES: (u32, u32) = (8, 512);

/// An indicator widget's page rows: its icon, its size, hiding while off.
pub(crate) fn indicator_rows(look: Option<&IndicatorLook>) -> Vec<Row> {
    let look = look.cloned().unwrap_or_default();
    vec![
        Row {
            key: ICON.to_owned(),
            label: "Icon".to_owned(),
            help: "Drawn in place of the pill: a cell of one of the icons folder's sheets, or \
                   a picture in it. Lit, in its own colours; off, grey and faded."
                .to_owned(),
            kind: RowKind::Icon,
            value: look
                .icon
                .as_ref()
                .and_then(|icon| serde_json::to_string(icon).ok())
                .map_or(Value::Unset, Value::Text),
            here: look.icon.is_some(),
            from: None,
        },
        Row {
            key: SIZE.to_owned(),
            label: "Icon size".to_owned(),
            help: format!(
                "The icon's edge, in points, {} to {}; unset, as big as its window lets it be. \
                 A window smaller than it draws it smaller.",
                SIZES.0, SIZES.1
            ),
            kind: RowKind::Whole {
                min: SIZES.0,
                max: SIZES.1,
            },
            value: look
                .size
                .map_or(Value::Unset, |size| Value::Text(size.to_string())),
            here: look.size.is_some(),
            from: None,
        },
        Row {
            key: HIDE.to_owned(),
            label: "Hide when not lit".to_owned(),
            help: "Nothing is drawn while it is off: an icon floating in a clear window shows \
                   only while it is lit."
                .to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(look.hide_off),
            here: look.hide_off,
            from: None,
        },
    ]
}

/// `key`, one of an indicator's page rows, set to `to` in `look`; back to
/// its default with none.
///
/// # Errors
///
/// The key is not an indicator's, or `to` does not read as its row's.
pub(crate) fn indicator_set(
    look: &mut IndicatorLook,
    key: &str,
    to: Option<&str>,
) -> Result<(), String> {
    match key {
        ICON => {
            look.icon = match to {
                None => None,
                Some(written) => Some(
                    serde_json::from_str(written)
                        .map_err(|why| format!("That is not an icon: {why}."))?,
                ),
            };
        }
        SIZE => {
            look.size = match to.map(str::trim) {
                None => None,
                Some(written) => Some(
                    written
                        .parse::<u32>()
                        .ok()
                        .filter(|size| (SIZES.0..=SIZES.1).contains(size))
                        .ok_or_else(|| {
                            format!("`{written}` is not a size, {} to {}.", SIZES.0, SIZES.1)
                        })?,
                ),
            };
        }
        HIDE => {
            look.hide_off = match to {
                None | Some("off") => false,
                Some("on") => true,
                Some(other) => return Err(format!("`{other}` is not on or off.")),
            };
        }
        other => return Err(format!("An indicator has no `{other}`.")),
    }
    Ok(())
}

/// A game indicator, drawn by [`lamp`]: lit in its colour when on, dim
/// when off; or its icon, when its look has one, grey and faded while off;
/// or nothing while off, when its look says. One the game has not reported
/// since the character came in is drawn off, as every condition reads it,
/// and its hover says so. A screen reader hears which: *"Stunned: yes"*,
/// *"Bleeding: not reported yet"*.
pub(super) fn indicator(
    ui: &mut egui::Ui,
    indicator: Indicator,
    state: Option<&GameState>,
    name: &str,
    shown: Option<&IndicatorShown>,
) {
    let known = state.and_then(|state| {
        state
            .status
            .is_known(indicator.id())
            .then(|| state.status.get(indicator.id()))
    });
    let told = known.ok_or_else(|| {
        (
            "not reported yet",
            format!(
                "{name}: the game has not reported it since this character came in, so it counts as off."
            ),
        )
    });
    lamp(ui, name, &told, indicator.token(), shown);
}

/// An indicator drawn, filling what it is given: `told` whether it is lit,
/// or, when that cannot be told, what a screen reader hears in place of
/// yes or no and what its hover says, drawn off. Lit, a pill filled with
/// the palette's `token`; off, an outline. Or its icon, when its look has
/// one, grey and faded while off; or nothing while off, when its look says.
pub(super) fn lamp(
    ui: &mut egui::Ui,
    name: &str,
    told: &Result<bool, (&str, String)>,
    token: T,
    shown: Option<&IndicatorShown>,
) {
    let lit = *told == Ok(true);
    let look = shown.map(|shown| &shown.look);
    let iconed = shown.and_then(|shown| shown.look.icon.as_ref().map(|icon| (icon, shown)));
    // An icon of its own wins over the layout's style.
    let styled = shown
        .and_then(|shown| shown.styled.as_deref())
        .filter(|_| iconed.is_none());
    // An icon takes the room it is given, up to its size; a pill, a line.
    let size = match iconed.map(|_| ()).or(styled.map(|_| ())) {
        Some(()) => {
            let room = ui.available_size().max(Vec2::splat(LINE));
            #[expect(
                clippy::cast_precision_loss,
                reason = "an icon is a few hundred points"
            )]
            let most = look
                .and_then(|look| look.size)
                .map_or(f32::INFINITY, |size| size as f32);
            Vec2::new(room.x, room.y.min(most))
        }
        None => Vec2::new(
            ui.available_width(),
            LINE.min(ui.available_height().max(LINE)),
        ),
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let said = match told {
        Ok(true) => "yes",
        Ok(false) => "no",
        Err((said, _)) => said,
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{name}: {said}"))
    });
    if let Err((_, why)) = told {
        response.clone().on_hover_text(why);
    }
    // A style's icon shows while lit and is hidden while off, never greyed.
    if let Some(path) = styled {
        if !lit {
            return;
        }
        if let Some(picture) = crate::pictures::picture(ui.ctx(), path) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "an icon is a few hundred points"
            )]
            let most = look
                .and_then(|look| look.size)
                .map_or(f32::INFINITY, |size| size as f32);
            let edge = rect.width().min(rect.height()).min(most);
            let place = egui::Rect::from_center_size(rect.center(), Vec2::splat(edge));
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter()
                .image(picture.id(), place, whole, egui::Color32::WHITE);
            return;
        }
    }
    if !lit && look.is_some_and(|look| look.hide_off) {
        return;
    }
    let painter = ui.painter();
    if let Some((icon, shown)) = iconed {
        #[expect(
            clippy::cast_precision_loss,
            reason = "an icon is a few hundred points"
        )]
        let most = shown.look.size.map_or(f32::INFINITY, |size| size as f32);
        let edge = rect.width().min(rect.height()).min(most);
        let place = egui::Rect::from_center_size(rect.center(), Vec2::splat(edge));
        let drawn = crate::widget::hotbar::paint_icon(
            painter,
            place,
            icon,
            &shown.icons,
            (!lit, if lit { 1.0 } else { 0.4 }),
        );
        if drawn {
            return;
        }
    }
    let fill = theme::color(ui.ctx(), token);
    let rect = rect.shrink(1.0);
    let color = if lit {
        painter.rect_filled(rect, theme::corner(ui.ctx()), fill);
        readable_on(fill)
    } else {
        painter.rect_stroke(
            rect,
            theme::corner(ui.ctx()),
            Stroke::new(1.0, ui.visuals().weak_text_color()),
            StrokeKind::Inside,
        );
        ui.visuals().weak_text_color()
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(12.0),
        color,
    );
}

/// The custom statuses `lit` at server second `now`, each lit with its name
/// and the time it has left; a line saying so when none is.
pub(super) fn statuses(ui: &mut egui::Ui, lit: &hydra_ui::condition::Flags, now: Option<u32>) {
    let shown: Vec<(&str, Option<u32>)> = lit.lit(now).collect();
    if shown.is_empty() {
        ui.weak("No custom status is lit.");
        return;
    }
    let fill = theme::color(ui.ctx(), T::Accent);
    ui.horizontal_wrapped(|ui| {
        for (name, left) in shown {
            let text = match left {
                Some(left) => format!("{name} {}", clock(left)),
                None => name.to_owned(),
            };
            egui::Frame::new()
                .fill(fill)
                .corner_radius(theme::corner(ui.ctx()))
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(text).color(readable_on(fill)));
                });
        }
    });
}

/// Seconds as a clock: `1:59`, or `1:02:03` past the hour.
pub(super) fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// When the next pulse comes, as a bar that fills toward it, drawn as
/// `look` says.
pub(super) fn pulse(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    name: &str,
    look: Option<&crate::bar::Look>,
) {
    let now = state.and_then(GameState::game_time_now);
    let pulse = state.and_then(|state| state.world.pulse.as_ref());
    // The next pulse brings mana: drawn in the mana's colour.
    let colour = theme::color(
        ui.ctx(),
        if pulse.is_some_and(|pulse| pulse.mana) {
            T::Mana
        } else {
            T::Pulse
        },
    );
    let (label, percent) = pulse_said(pulse, now, name);
    if look.is_some_and(|look| look.clock) {
        super::draw::line(ui, egui::RichText::new(label).color(colour));
        return;
    }
    let amount = percent.map(|percent| Amount {
        percent,
        current: None,
        max: None,
    });
    let drawn = super::draw::as_looks(ui, Bar::new(&label, amount).fill(colour), look);
    ui.add(drawn.fitted(ui));
}

/// What the pulse bar says at server second `now`, and how full it is: a
/// countdown from the pulse to the earliest the next can come, 45 seconds,
/// which goes on below zero until it does -- *"Pulse 20s"*, *"Pulse 0s"*,
/// *"Pulse -12s"*, the next coming by -30 -- and a mark, `✦`, when the next
/// brings mana; the bar filling as it nears and full once it is due;
/// `name` asking before the first pulse or the game's clock.
pub(super) fn pulse_said(
    pulse: Option<&Pulse>,
    now: Option<u32>,
    name: &str,
) -> (String, Option<u32>) {
    let clock = pulse
        .zip(now)
        .and_then(|(pulse, now)| pulse_clock(pulse, now).map(|left| (pulse, left)));
    match clock {
        None => (format!("{name} ?"), None),
        Some((pulse, left)) => {
            let min = i64::from(pulse.min.max(1));
            let passed = (min - left).clamp(0, min);
            let full = u32::try_from(passed * 100 / min).unwrap_or(100);
            let mana = if pulse.mana { " \u{2726}" } else { "" };
            (format!("{name} {left}s{mana}"), Some(full))
        }
    }
}

/// The pulse as a clock at server second `now`: seconds to its earliest,
/// then below zero, how late it is, until it comes and the clock starts
/// again: 20 counting down to 0, then -1, -2, -3, until the pulse comes.
pub(super) fn pulse_clock(pulse: &Pulse, now: u32) -> Option<i64> {
    let at = pulse.at?;
    Some(i64::from(pulse.min) - i64::from(now.saturating_sub(at)))
}

/// The world events under way, each with where and how long it has left.
pub(super) fn world_events(ui: &mut egui::Ui, state: Option<&GameState>) {
    let Some(state) = state else {
        ui.weak("World events unknown");
        return;
    };
    let now = state.game_time_now();
    let events: Vec<(Option<&str>, &str, Option<u32>)> = state
        .world
        .events(now)
        .map(|event| {
            (
                event.realm.as_deref(),
                event.text.as_str(),
                now.zip(event.expires_at)
                    .map(|(now, at)| at.saturating_sub(now)),
            )
        })
        .collect();
    events_listed(ui, &events);
}

/// `events` -- where, what, and seconds left when the game gave an expiry
/// -- a line each, or that there are none.
pub(super) fn events_listed(ui: &mut egui::Ui, events: &[(Option<&str>, &str, Option<u32>)]) {
    if events.is_empty() {
        ui.weak("No world events.");
    }
    for (realm, text, left) in events {
        let mut line = match realm {
            Some(realm) => format!("{realm}: {text}"),
            None => (*text).to_owned(),
        };
        if let Some(left) = left {
            line = format!("{line} ({} left)", clock(*left));
        }
        ui.label(line);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;

    /// An indicator's page rows say its look, and each is set and put back:
    /// an icon in JSON, a size within its bounds, hiding while off.
    #[test]
    fn an_indicators_look_is_set_from_its_rows() {
        let mut look = IndicatorLook::default();
        let icon = Icon::of(hydra_ui::hotbar::Art::Cell {
            sheet: "runes".to_owned(),
            cell: 2,
        });
        let json = serde_json::to_string(&icon).unwrap();
        indicator_set(&mut look, ICON, Some(&json)).unwrap();
        indicator_set(&mut look, SIZE, Some("48")).unwrap();
        indicator_set(&mut look, HIDE, Some("on")).unwrap();
        assert_eq!(
            look,
            IndicatorLook {
                icon: Some(icon),
                size: Some(48),
                hide_off: true,
            }
        );
        let rows = indicator_rows(Some(&look));
        let said: Vec<(&str, Value)> = rows
            .iter()
            .map(|row| (row.key.as_str(), row.value.clone()))
            .collect();
        assert_eq!(
            said,
            [
                (ICON, Value::Text(json)),
                (SIZE, Value::Text("48".to_owned())),
                (HIDE, Value::On(true)),
            ]
        );
        assert!(rows.iter().all(|row| row.here), "each set here");
        assert!(
            indicator_set(&mut look, SIZE, Some("4")).is_err(),
            "too small"
        );
        assert!(indicator_set(&mut look, ICON, Some("a sword")).is_err());
        assert!(indicator_set(&mut look, "colour", Some("red")).is_err());
        for key in [ICON, SIZE, HIDE] {
            indicator_set(&mut look, key, None).unwrap();
        }
        assert_eq!(look, IndicatorLook::default(), "all put back");
    }

    /// Indicators drawn as icons: lit, in the icon's colours; off, grey and
    /// faded; off and hidden, nothing, though a screen reader still hears
    /// it; and one with no icon, its pill.
    #[test]
    fn indicators_as_icons_as_drawn() {
        use hydra_ui::hotbar::{Art, Sheet, Sheets};
        let dir =
            std::env::temp_dir().join(format!("hydra-indicator-icons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Two cells of 16 pixels: red, then green.
        image::RgbaImage::from_fn(32, 16, |x, _| {
            if x < 16 {
                image::Rgba([220, 40, 40, 255])
            } else {
                image::Rgba([40, 200, 60, 255])
            }
        })
        .save(dir.join("runes.png"))
        .unwrap();
        let mut sheets = Sheets::default();
        sheets.sheets.insert(
            "runes".to_owned(),
            Sheet {
                path: "runes.png".to_owned(),
                cell: Some(16),
            },
        );
        let icons = crate::widget::hotbar::Icons {
            dir: dir.clone(),
            sheets,
            size: None,
        };
        let shown = |cell, hide_off| IndicatorShown {
            look: IndicatorLook {
                icon: Some(Icon::of(Art::Cell {
                    sheet: "runes".to_owned(),
                    cell,
                })),
                size: Some(40),
                hide_off,
            },
            icons: icons.clone(),
            styled: None,
        };
        let mut state = crate::fixture::snapshot().state;
        state.status.set("stunned", true);
        state.status.set("hidden", false);
        state.status.set("poisoned", false);
        let drawn = [
            (Indicator::Stunned, Some(shown(1, false))),
            (Indicator::Hidden, Some(shown(2, false))),
            (Indicator::Poisoned, Some(shown(1, true))),
            (Indicator::Dead, None),
        ];
        let mut harness = Harness::builder()
            .with_size((280.0, 60.0))
            .build_ui(move |ui| {
                ui.horizontal(|ui| {
                    for (kind, shown) in &drawn {
                        ui.allocate_ui(Vec2::new(56.0, 48.0), |ui| {
                            indicator(ui, *kind, Some(&state), kind.name(), shown.as_ref());
                        });
                    }
                });
            });
        // The pictures load on the first frame and are drawn on the next.
        harness.run();
        harness.run();
        assert!(
            harness.query_by_label("Poisoned: no").is_some(),
            "hidden, and heard"
        );
        crate::fixture::picture(&mut harness, "indicator_icons");
        drop(harness);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An indicator style worn: each indicator's picture by its name, shown
    /// while lit and nothing while off, not greyed; one with an icon of its
    /// own keeps it; a picture the style lacks falls back to the pill. The
    /// leader lit as the model says.
    #[test]
    fn an_indicator_style_shows_each_while_lit() {
        let dir =
            std::env::temp_dir().join(format!("hydra-indicator-style-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        // A disc in each indicator's colour, so which is drawn shows.
        for (name, colour) in [
            ("standing", [0x40, 0xa0, 0x60]),
            ("stunned", [0xd0, 0xa0, 0x30]),
            ("leader", [0xd4, 0xaf, 0x37]),
        ] {
            let picture = image::RgbaImage::from_fn(32, 32, |x, y| {
                let (dx, dy) = (x.abs_diff(16), y.abs_diff(16));
                if dx * dx + dy * dy < 196 {
                    image::Rgba([colour[0], colour[1], colour[2], 0xff])
                } else {
                    image::Rgba([0, 0, 0, 0])
                }
            });
            picture
                .save(dir.join(format!("{name}.png")))
                .expect("saved");
        }
        let styled = |which: Indicator| IndicatorShown {
            look: IndicatorLook::default(),
            icons: crate::widget::hotbar::Icons::default(),
            styled: Some(
                dir.join(format!("{}.png", which.id()))
                    .to_string_lossy()
                    .into_owned(),
            ),
        };
        let mut state = crate::fixture::snapshot().state;
        state.status.set("standing", true);
        state.status.set("stunned", false);
        state.status.set("leader", true);
        state.status.set("hidden", true);
        let drawn = [
            (Indicator::Standing, Some(styled(Indicator::Standing))),
            (Indicator::Stunned, Some(styled(Indicator::Stunned))),
            (Indicator::Leader, Some(styled(Indicator::Leader))),
            (Indicator::Hidden, Some(styled(Indicator::Hidden))),
        ];
        let mut harness = Harness::builder()
            .with_size((280.0, 60.0))
            .build_ui(move |ui| {
                ui.horizontal(|ui| {
                    for (kind, shown) in &drawn {
                        ui.allocate_ui(Vec2::new(56.0, 48.0), |ui| {
                            indicator(ui, *kind, Some(&state), kind.name(), shown.as_ref());
                        });
                    }
                });
            });
        harness.run();
        harness.run();
        assert!(
            harness.query_by_label("Stunned: no").is_some(),
            "hidden, and heard"
        );
        assert!(harness.query_by_label("Group leader: yes").is_some());
        crate::fixture::picture(&mut harness, "indicator_style");
        drop(harness);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The custom statuses lit, one with its time left and one until
    /// cleared; none lit says so.
    #[test]
    fn the_custom_statuses_as_drawn() {
        let mut lit = hydra_ui::condition::Flags::default();
        lit.set("primed", Some(1090));
        lit.set("ready", None);
        let mut harness = Harness::builder()
            .with_size((260.0, 60.0))
            .build_ui(|ui| statuses(ui, &lit, Some(1000)));
        harness.run();
        crate::fixture::picture(&mut harness, "custom_statuses");
        let none = hydra_ui::condition::Flags::default();
        let harness = Harness::builder()
            .with_size((260.0, 40.0))
            .build_ui(|ui| statuses(ui, &none, Some(1000)));
        assert!(harness.query_by_label("No custom status is lit.").is_some());
    }
}
