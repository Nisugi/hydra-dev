//! A widget's own page: a health bar's right-click, *Settings...*, takes
//! the player to that bar's settings -- horizontal or vertical, its text
//! inside or outside it, a percent, current/max, a label with numbers or
//! any mix, its colour, its overlay. Every way in opens the one settings
//! menu at its place (`settings_menu.rs`): the right-click's *Settings...*
//! asks for this widget's page there.
//!
//! The pages are the play window's, built from its layout, and a change is
//! made to the layout and saved with it: no behavior is behind them. A bar
//! widget's page holds its [`Look`]; the Room widget's, which of its parts
//! it shows ([`RoomParts`]): which streams show in the Room window.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hydra_ui::settings::{Page, Row, RowKind, Value};

use super::Play;
use crate::bar::{Fills, Place};
use crate::widget::doll::DollLook;
use crate::widget::{BarLook, Lines, Listing, RoomParts, Stamps, Widget};
pub(crate) use bar::thresholds;
use bar::{bar_rows, set};
use doll::{doll_rows, doll_set};
use hydra_ui::story::Hours;

mod bar;
mod doll;
mod shelves;
mod window;

pub(crate) use window::DRAWERS_PAGE;

/// What a widget page's id begins with; the widget's id follows.
pub(crate) const PREFIX: &str = "widget:";

/// The start of a custom window's own page's id, before the window's id.
pub(crate) const WINDOW_PREFIX: &str = "widget:window:";

/// The id of custom window `holder`'s own page.
pub(crate) fn window_page_id(holder: u32) -> String {
    format!("{WINDOW_PREFIX}{holder}")
}

pub(crate) use shelves::Shelved;

/// The page id of widget `placed`.
pub(crate) fn page_id(placed: u32) -> String {
    format!("{PREFIX}{placed}")
}

/// Whether `widget` has a page of its own: every widget has, for its font
/// and its text's size at least.
pub(crate) fn has_page(_widget: &Widget) -> bool {
    true
}

/// The page's keys for a widget's own font and size.
const FONT: &str = "font";
/// See [`FONT`].
const TEXT_SIZE: &str = "text_size";

/// The page's keys for every effects window's font and size.
const EVERY_FONT: &str = "every_effects_font";
/// See [`EVERY_FONT`].
const EVERY_TEXT_SIZE: &str = "every_effects_text_size";

/// A widget's own font and size, as its page shows them: none, the theme's
/// for its kind; an effects window's, with `every` what every effects
/// window wears, none of its own is every one's.
fn face_rows(
    face: Option<&hydra_ui::theme::Face>,
    every: Option<&hydra_ui::theme::Face>,
) -> Vec<Row> {
    let from = |own: bool, theirs: bool| {
        (!own && theirs).then(|| crate::widget::effects::FROM_EVERY.to_owned())
    };
    let font = face.and_then(|face| face.font.clone());
    let size = face.and_then(|face| face.size);
    let every_font = every.and_then(|every| every.font.clone());
    let every_size = every.and_then(|every| every.size);
    vec![
        Row {
            key: FONT.to_owned(),
            label: "Font".to_owned(),
            help: "This widget's own font, from the fonts folder or the computer's; none, its kind's in the theme.".to_owned(),
            kind: RowKind::Font,
            value: font
                .clone()
                .or_else(|| every_font.clone())
                .map_or(Value::Unset, Value::Text),
            here: font.is_some(),
            from: from(font.is_some(), every_font.is_some()),
            needs: None,
        },
        Row {
            key: TEXT_SIZE.to_owned(),
            label: "Text size".to_owned(),
            help: "This widget's own text size, in points; 0, its kind's in the theme.".to_owned(),
            kind: RowKind::Number {
                min: 0.0,
                max: 48.0,
            },
            value: size
                .or(every_size)
                .map_or(Value::Unset, |size| Value::Text(format!("{size}"))),
            here: size.is_some(),
            from: from(size.is_some(), every_size.is_some()),
            needs: None,
        },
    ]
}

/// The *Every effects window* rows on an effects window's page, the
/// character's: how every one draws its rows and its text, the effects it
/// tracks, and the spell circles' colours, folded.
fn every_effects_rows(
    layout: &crate::layout::Layout,
    tracked: &crate::tracked::TrackedEffects,
) -> Vec<Row> {
    let every = &layout.every_effects;
    let mut rows = vec![Row::fold("Every effects window")];
    rows.extend(crate::widget::effects::every_rows(&every.rows));
    rows.extend(
        face_rows(Some(&every.face), None)
            .into_iter()
            .map(|mut row| {
                let key = if row.key == FONT {
                    EVERY_FONT
                } else {
                    EVERY_TEXT_SIZE
                };
                key.clone_into(&mut row.key);
                row.help = format!(
                    "Every effects window's {}, unless its own page says; none, the theme's.",
                    row.label.to_lowercase()
                );
                row
            }),
    );
    rows.push(crate::tracked::table(tracked));
    rows.push(Row::fold("Spell circle colours"));
    rows.push(hydra_ui::effects::circles_row(layout.circles.as_ref()));
    rows
}

/// The *Colours* rows of a widget's page: its words, its ground and its
/// border, each as `colours` has it or empty for the theme's.
fn colour_rows(colours: Option<&hydra_board::colours::Colours>) -> Vec<Row> {
    hydra_board::colours::ROWS
        .iter()
        .map(|(key, label, help)| {
            let set = colours.and_then(|colours| colours.get(key));
            Row {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                help: (*help).to_owned(),
                kind: RowKind::Color,
                value: Value::Text(set.map(crate::menu::hex).unwrap_or_default()),
                here: set.is_some(),
                from: None,
                needs: None,
            }
        })
        .collect()
}

/// `face` with the page's `key` set `to`, as the page writes it, or back to
/// the theme's (`None`).
fn face_set(face: &mut hydra_ui::theme::Face, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        FONT => {
            face.font = to
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
        }
        _ => {
            face.size = match to.map(str::trim) {
                None => None,
                Some(written) => {
                    let size: f32 = written
                        .parse()
                        .map_err(|_| format!("`{written}` is not a size."))?;
                    (size >= 6.0).then(|| size.min(48.0))
                }
            };
        }
    }
    Ok(())
}

/// The pictures a widget's page offers, from the data folder: a bar's
/// images in `overlays`, a doll's in the player's `dolls` and in the pool's
/// `global/images/dolls`, where a pack puts them, and the compass sets in
/// the pool's `global/images/compass`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pictures {
    /// The orbs' art in the pool, each a folder of PNGs by pack: the
    /// liquids, the glasses and the rims.
    pub(crate) orbs: OrbArt,
    /// The strips in the pool, for rings and bars: the liquids.
    pub(crate) strips: StripArt,
    /// The indicator styles in the pool: `global/images/indicators/
    /// <pack>/<style>/`, each a picture for every indicator.
    pub(crate) indicators: Vec<PathBuf>,
    /// The emblem styles in the pool, a panel's overlay:
    /// `global/images/emblems/<pack>/<style>/`, each a picture for every
    /// stat.
    pub(crate) emblems: Vec<PathBuf>,
    /// Each doll picture, the player's own first, then the pool's; their
    /// overlay layers left out.
    pub(crate) dolls: Vec<PathBuf>,
    /// Each compass set's folder (`compass_art.rs`).
    pub(crate) compasses: Vec<PathBuf>,
}

/// The orbs' art installed in the pool: every PNG under each of its three
/// folders, a pack's folder deep, by path.
#[derive(Clone, Debug, Default)]
pub(crate) struct OrbArt {
    /// `global/images/fills/orb/<pack>/<name>.png`: grey liquids.
    pub(crate) fills: Vec<PathBuf>,
    /// `global/images/backgrounds/orb/<pack>/<name>.png`: glasses.
    pub(crate) backgrounds: Vec<PathBuf>,
    /// `global/images/overlays/orb/<pack>/<style>.png`: rims.
    pub(crate) overlays: Vec<PathBuf>,
    /// `global/images/vessels/<pack>/<style>/<vessel>.png`: hourglasses,
    /// flasks and lanterns, their masks left out.
    pub(crate) vessels: Vec<PathBuf>,
}

impl OrbArt {
    /// Where the orbs' art of `kind` (`fills`, `backgrounds`, `overlays`)
    /// is under `data`.
    pub(crate) fn folder(data: &std::path::Path, kind: &str) -> PathBuf {
        data.join("global").join("images").join(kind).join("orb")
    }

    /// As the pool under `data` holds it now.
    fn listed(data: &std::path::Path) -> Self {
        Self {
            fills: pngs_within(&Self::folder(data, "fills")),
            backgrounds: pngs_within(&Self::folder(data, "backgrounds")),
            overlays: pngs_within(&Self::folder(data, "overlays")),
            vessels: vessels_in(&data.join("global").join("images").join("vessels")),
        }
    }
}

/// The styles under `folder`, each a pack's folder deep, by path.
fn styles_in(folder: &std::path::Path) -> Vec<PathBuf> {
    let folders = |of: &std::path::Path| -> Vec<PathBuf> {
        std::fs::read_dir(of)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut found: Vec<PathBuf> = folders(folder)
        .iter()
        .flat_map(|pack| folders(pack))
        .collect();
    found.sort();
    found
}

/// The vessels under `folder`, a pack's folder and a style's deep: every
/// PNG but the masks, by path.
fn vessels_in(folder: &std::path::Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let folders = |of: &std::path::Path| -> Vec<PathBuf> {
        std::fs::read_dir(of)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir())
                    .collect()
            })
            .unwrap_or_default()
    };
    for pack in folders(folder) {
        for style in folders(&pack) {
            found.extend(pngs(&style).into_iter().filter(|path| {
                !path
                    .file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().ends_with("_mask"))
            }));
        }
    }
    found.sort();
    found
}

/// The strips installed in the pool, each a looping picture drawn round a
/// ring or along a bar: every PNG under its folder, a pack's folder deep.
#[derive(Clone, Debug, Default)]
pub(crate) struct StripArt {
    /// `global/images/fills/strip/<pack>/<name>.png`: grey liquids.
    pub(crate) fills: Vec<PathBuf>,
    /// `global/images/backgrounds/strip/<pack>/<name>.png`: tracks, each
    /// pack's `backgrounds.toml` saying which span.
    pub(crate) backgrounds: Vec<PathBuf>,
    /// `global/images/overlays/strip/<pack>/<style>/`: kits, each a folder
    /// with `kit.toml`, rails and caps.
    pub(crate) overlays: Vec<PathBuf>,
}

impl StripArt {
    /// Where the strips of `kind` (`fills`, `backgrounds`) are under `data`.
    pub(crate) fn folder(data: &std::path::Path, kind: &str) -> PathBuf {
        data.join("global").join("images").join(kind).join("strip")
    }

    /// As the pool under `data` holds it now.
    fn listed(data: &std::path::Path) -> Self {
        Self {
            fills: pngs_within(&Self::folder(data, "fills")),
            backgrounds: pngs_within(&Self::folder(data, "backgrounds")),
            overlays: kits_within(&Self::folder(data, "overlays")),
        }
    }
}

impl Pictures {
    /// The orbs' art and the strips in `data`'s pool, and the doll
    /// pictures in its `dolls` and then its pool's, their overlay layers
    /// left out, as they are on the disk now.
    pub(crate) fn listed(data: &std::path::Path) -> Self {
        let mut dolls = pngs(&data.join("dolls"));
        dolls.extend(pngs(&Self::pool_dolls(data)));
        dolls.retain(|path| !crate::doll_art::is_layer(path));
        Self {
            orbs: OrbArt::listed(data),
            strips: StripArt::listed(data),
            emblems: styles_in(&data.join("global").join("images").join("emblems")),
            indicators: styles_in(&data.join("global").join("images").join("indicators")),
            dolls,
            compasses: crate::compass_art::sets(data),
        }
    }

    /// Where a pack's dolls are under `data`.
    pub(crate) fn pool_dolls(data: &std::path::Path) -> PathBuf {
        data.join("global").join("images").join("dolls")
    }
}

/// The kit folders in `folder`'s folders, a pack's each: every folder
/// holding a `kit.toml`, by path; none when it cannot be read. A kit loose
/// in `folder` itself counts too.
fn kits_within(folder: &std::path::Path) -> Vec<PathBuf> {
    let kits_in = |pack: &std::path::Path| -> Vec<PathBuf> {
        std::fs::read_dir(pack)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.join("kit.toml").is_file())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut found = kits_in(folder);
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                found.extend(kits_in(&path));
            }
        }
    }
    found.sort();
    found
}

/// The PNGs in `folder`'s folders, a pack's each, by path; none when it
/// cannot be read. A PNG loose in `folder` itself counts too.
fn pngs_within(folder: &std::path::Path) -> Vec<PathBuf> {
    let mut found = pngs(folder);
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                found.extend(pngs(&path));
            }
        }
    }
    found.sort();
    found
}

/// The PNGs in `folder`, by name; none when it cannot be read.
fn pngs(folder: &std::path::Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("png"))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// Where a line's time goes, as the page names each.
const STAMPS: [(Stamps, &str, &str); 3] = [
    (Stamps::None, "none", "None"),
    (Stamps::Start, "start", "At the start"),
    (Stamps::End, "end", "At the end"),
];

/// The clock a time is said on, as the page names each.
const HOURS: [(Hours, &str, &str); 2] = [
    (Hours::Twelve, "12", "12-hour, AM/PM"),
    (Hours::TwentyFour, "24", "24-hour"),
];

/// The Room widget's parts, as its page names each: its key, what a player
/// calls it, and a line of what it is.
const PARTS: [(&str, &str, &str); 7] = [
    (
        "title",
        "Title",
        "The room's name, and the game's number for it.",
    ),
    ("description", "Description", "What the room looks like."),
    (
        "objects",
        "Objects",
        "What else is here: the game's \"You also see\".",
    ),
    (
        "creatures",
        "Creatures",
        "The creatures here, on their own line when they stand apart.",
    ),
    ("players", "Players", "Who else is here, when anyone is."),
    ("exits", "Exits", "The ways out."),
    (
        "apart",
        "Creatures apart",
        "Objects and creatures each on a line of their own, split by the game's bold, rather than run on after the description.",
    ),
];

/// The part of `parts` a page's `key` names.
fn part<'a>(parts: &'a mut RoomParts, key: &str) -> Option<&'a mut bool> {
    Some(match key {
        "title" => &mut parts.title,
        "description" => &mut parts.description,
        "objects" => &mut parts.objects,
        "creatures" => &mut parts.creatures,
        "players" => &mut parts.players,
        "exits" => &mut parts.exits,
        "apart" => &mut parts.apart,
        _ => return None,
    })
}

/// Whether the part a page's `key` names is on in `parts`.
fn shows(mut parts: RoomParts, key: &str) -> bool {
    part(&mut parts, key).is_some_and(|on| *on)
}

/// Which way a bar fills, as the page names each.
const FILLS: [(Fills, &str, &str); 7] = [
    (Fills::Right, "right", "Across, from the left"),
    (Fills::Left, "left", "Across, from the right"),
    (Fills::Up, "up", "Upright, from the bottom"),
    (Fills::Down, "down", "Upright, from the top"),
    (Fills::Orb, "orb", "Orb, filling from the bottom"),
    (Fills::Ring, "ring", "Ring, clockwise from the top"),
    (
        Fills::Panel,
        "panel",
        "Panel with its emblem, from the bottom",
    ),
];

/// Where a bar's text goes, as the page names each.
const PLACES: [(Place, &str, &str); 7] = [
    (Place::Inside, "inside", "Inside"),
    (Place::Above, "above", "Above"),
    (Place::Below, "below", "Below"),
    (Place::Left, "left", "Left"),
    (Place::Right, "right", "Right"),
    (
        Place::Corner,
        "corner",
        "Label above, numbers in the corner",
    ),
    (Place::Hidden, "hidden", "None"),
];

impl Play {
    /// A page for each widget in this window that has one, in the order its
    /// windows are drawn; `overlays` the images a bar may lay over itself.
    #[cfg(test)]
    pub(crate) fn widget_pages(&self, pictures: &Pictures) -> Vec<Page> {
        self.widget_pages_at(pictures, None, None)
    }

    /// Where each of [`Play::widget_pages`] stands in Settings' list of
    /// widgets.
    pub(crate) fn widget_shelves(&self) -> Vec<Shelved> {
        self.layout
            .as_ref()
            .map(shelves::shelves)
            .unwrap_or_default()
    }

    /// [`Play::widget_pages`], `now` the game's clock (unix seconds) where it
    /// is known: the time of day a page shows as the game's own; and
    /// `state` the character's, where it is known: a widget of several
    /// rows lists those the character has.
    pub(crate) fn widget_pages_at(
        &self,
        pictures: &Pictures,
        now: Option<u32>,
        state: Option<&hydra_model::GameState>,
    ) -> Vec<Page> {
        let Some(layout) = &self.layout else {
            return Vec::new();
        };
        let file = self
            .layouts
            .as_ref()
            .map_or_else(String::new, |dir| dir.display().to_string());
        let mut pages = Vec::new();
        for holder in &layout.holders {
            let window = holder.holds.title();
            // A custom window's own page, before its widgets': its window's
            // settings are its own, not theirs.
            if let Some(title) = window {
                pages.push(custom_window_page(holder, title, &file));
            }
            for one in holder.holds.placed() {
                let mut rows = self.own_rows(layout, one, pictures, (now, state));
                let indicator =
                    matches!(one.widget, Widget::Indicator(_) | Widget::CustomIndicator);
                let effects = one.widget.is_effects_window();
                // Every page ends the same way, each part folded: its
                // colours, its text, its tab's, its window's, then what is
                // the character's. An indicator's text is its pill's alone.
                rows.push(Row::fold("Colours"));
                rows.extend(colour_rows(layout.colours.get(&one.id)));
                rows.push(Row::fold(if indicator { "Pill text" } else { "Text" }));
                let every_face = effects.then_some(&layout.every_effects.face);
                rows.extend(face_rows(layout.faces.get(&one.id), every_face));
                // Its tab's own, for what can be a tab of a stack.
                if one.widget.stacks() {
                    rows.push(Row::fold("Tab"));
                    rows.extend(crate::widget::tab::rows(layout.tabs.get(&one.id)));
                    rows.push(crate::widget::tab::bar_row(layout.tab_bar(one.id)));
                    rows.push(crate::widget::tab::look_row(layout.tab_look(one.id)));
                    rows.push(crate::widget::tab::height_row(layout.tab_height(one.id)));
                }
                // A standalone window's, set once and seldom again, folded
                // away under its widget's rows.
                if window.is_none() {
                    rows.push(Row::fold("Window"));
                    rows.extend(window_rows(holder));
                }
                // Last, what is the character's, not this widget's.
                if indicator {
                    rows.extend(every_indicator_rows(layout, &one.widget, pictures));
                }
                if effects {
                    rows.extend(every_effects_rows(layout, &self.tracked));
                }
                // A custom indicator's page is called by its own name.
                let name = shelves::called(layout, one);
                pages.push(Page {
                    id: page_id(one.id),
                    title: window
                        .map_or_else(|| name.to_string(), |window| format!("{name} ({window})")),
                    file: file.clone(),
                    takes: "at once".to_owned(),
                    problem: None,
                    rows,
                });
            }
        }
        // The window's own pages, after its widgets': its title bar, and its
        // drawers.
        pages.push(layout.title.page(file.clone()));
        pages.push(window::drawers_page(&layout.drawers, file));
        pages
    }

    /// The rows of widget `one`'s page that are its kind's own, before its
    /// face's, its tab's and its window's; `now` the game's clock, as
    /// [`Play::widget_pages_at`] has it.
    fn own_rows(
        &self,
        layout: &crate::layout::Layout,
        one: &crate::layout::Placed,
        pictures: &Pictures,
        (now, state): (Option<u32>, Option<&hydra_model::GameState>),
    ) -> Vec<Row> {
        match (&one.widget, one.widget.bar_look()) {
            (_, Some(default)) => {
                let clock = matches!(
                    one.widget,
                    Widget::Pulse | Widget::Roundtime | Widget::CastTime | Widget::Stun
                );
                let mut rows = bar_rows(
                    layout
                        .looks
                        .get(&one.id)
                        .cloned()
                        .zip(one.widget.bar_token())
                        .map(|(look, token)| look.themed(token))
                        .as_ref(),
                    &default,
                    pictures,
                    (clock, one.widget.emblems()),
                );
                // The stack's orb and rings each have a colour of their own.
                if one.widget == Widget::Vitals {
                    rows.extend(crate::widget::rows::rows(
                        layout.row_looks.get(&one.id),
                        &crate::widget::rows::rings(),
                    ));
                }
                rows
            }
            (Widget::Injuries, None) => doll_rows(layout.dolls.get(&one.id), &pictures.dolls, now),
            (Widget::Uberbar, None) => crate::widget::uberbar::rows(layout.uberbars.get(&one.id)),
            (Widget::EnhanciveTimers, None) => {
                crate::widget::enhancive_timers::rows(layout.enhancive_timers.get(&one.id))
            }
            (Widget::Resources, None) => crate::widget::rows::rows(
                layout.row_looks.get(&one.id),
                &crate::widget::character::resource_rows(state),
            ),
            (Widget::ExperienceTotals, None) => crate::widget::rows::rows(
                layout.row_looks.get(&one.id),
                &crate::widget::character::experience_rows(state),
            ),
            (Widget::Room, None) => room_rows(layout.rooms.get(&one.id)),
            (Widget::Aim, None) => crate::widget::aim::rows(layout.aims.get(&one.id)),
            (Widget::RightHand | Widget::LeftHand | Widget::Prepared | Widget::Reserve, None) => {
                crate::widget::labels::rows(&one.widget, layout.labels.get(&one.id))
            }
            (Widget::Timers, None) => crate::widget::effects::timers_rows(
                layout.timers.get(&one.id),
                &layout.every_effects.rows,
            ),
            (Widget::Chip, None) => crate::widget::chip::rows(layout.chips.get(&one.id)),
            (Widget::Effects(_), None) => crate::widget::effects::rows_rows(
                layout.effects.get(&one.id),
                &layout.every_effects.rows,
            ),
            (Widget::Quick, None) => hydra_ui::quick::rows(layout.quicks.get(&one.id)),
            (Widget::Hotbar, None) => {
                crate::widget::hotbar::rows(layout.hotbars.get(&one.id), &self.hotbars.names())
            }
            (Widget::Minimap, None) => {
                crate::widget::minimap::look::rows(layout.minimaps.get(&one.id))
            }
            (Widget::Creatures, None) => {
                crate::widget::roster::targets_rows(layout.rosters.get(&one.id))
            }
            (Widget::Players, None) => {
                crate::widget::roster::players_rows(layout.rosters.get(&one.id))
            }
            (Widget::Npcs | Widget::Objects, None) => list_rows(layout.lists.get(&one.id).copied()),
            (Widget::Indicator(_), _) => {
                let style = layout
                    .indicator_style
                    .as_deref()
                    .map(|style| art_name(std::path::Path::new(style)));
                crate::widget::status::indicator_rows(
                    layout.indicators.get(&one.id),
                    &layout.every_indicator,
                    (true, style.as_deref()),
                )
            }
            (Widget::CustomIndicator, _) => crate::widget::custom_indicator::rows(
                layout.customs.get(&one.id),
                &layout.every_indicator,
            ),
            (Widget::Compass, None) => {
                crate::compass_art::rows(layout.compasses.get(&one.id), &pictures.compasses)
            }
            (Widget::Story | Widget::Stream(_), None) => {
                lines_rows(layout.lines.get(&one.id), lines_kind(&one.widget))
            }
            _ => Vec::new(),
        }
    }

    /// Take off every status put on an Infinite puppet from its page: they
    /// are for a look while Settings is open, and as it closes the puppet
    /// shows the character's own again.
    pub(crate) fn forget_shown(&mut self) {
        if let Some(layout) = &mut self.layout {
            for look in layout.dolls.values_mut() {
                look.shown.clear();
            }
        }
    }

    /// Set `key` on the widget page `page` to `to`, as the page writes it,
    /// or back to the kind's own (`None`); the layout saved. What was done.
    ///
    /// # Errors
    ///
    /// Why nothing was: no such widget, or not a value it takes.
    /// Turn every Injuries widget in the window to `deg` (`.doll face`).
    /// How many there were.
    pub(crate) fn turn_dolls(&mut self, deg: i16) -> usize {
        let dolls: Vec<u32> = self
            .layout
            .as_ref()
            .map(|layout| {
                layout
                    .placed()
                    .into_iter()
                    .filter(|one| one.widget == Widget::Injuries)
                    .map(|one| one.id)
                    .collect()
            })
            .unwrap_or_default();
        for &placed in &dolls {
            let _ = self.widget_change(&page_id(placed), "facing", Some(&deg.to_string()));
        }
        dolls.len()
    }

    /// The title of window `holder` shown, or hidden for `to` off; its
    /// strip taken off or given back when next drawn, so what it holds
    /// stays where it was (`holders.rs`).
    fn title_change(&mut self, holder: u32, to: Option<&str>) -> Result<String, String> {
        let shown = match to {
            None => true,
            Some(to) => on_off(to)?,
        };
        let holder = self
            .layout
            .as_mut()
            .and_then(|layout| layout.holders.iter_mut().find(|found| found.id == holder))
            .ok_or_else(|| "That window is no longer there.".to_owned())?;
        let was = holder.shows_title(false);
        holder.untitled = !shown;
        if holder.shows_title(false) != was {
            let id = holder.id;
            self.retitled.retain(|(one, _)| *one != id);
            self.retitled.push((id, shown));
        }
        self.save();
        Ok(if shown {
            "Its window shows its title.".to_owned()
        } else {
            "Its window's title is hidden.".to_owned()
        })
    }

    /// `key` set to `to` on custom window `holder`'s own page: its name, its
    /// title shown or hidden, its title's colour and size, how solid it is,
    /// its layer. What was done.
    fn custom_window_change(
        &mut self,
        holder: u32,
        key: &str,
        to: Option<&str>,
    ) -> Result<String, String> {
        if key == TITLED {
            return self.title_change(holder, to);
        }
        let layout = self
            .layout
            .as_mut()
            .ok_or_else(|| "The window has no layout yet.".to_owned())?;
        let said = if key == WINDOW_NAME {
            let name = to
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| "A window needs a name.".to_owned())?;
            layout.rename(holder, name);
            format!("The window is called {name}.")
        } else {
            holder_change(layout, holder, key, to)?
        };
        self.save();
        Ok(said)
    }

    /// `key` set to `to` on one of the play window's own pages -- *Window*,
    /// its title bar and its arranging, or *Drawers* -- or back to its
    /// own, and the layout kept. What was done.
    fn window_change(&mut self, page: &str, key: &str, to: Option<&str>) -> Result<String, String> {
        let layout = self
            .layout
            .as_mut()
            .ok_or_else(|| "The window has no layout yet.".to_owned())?;
        let said = if page == DRAWERS_PAGE {
            window::drawers_set(&mut layout.drawers, key, to)?
        } else {
            layout.title.set(key, to)?
        };
        self.save();
        Ok(said)
    }

    pub(crate) fn widget_change(
        &mut self,
        page: &str,
        key: &str,
        to: Option<&str>,
    ) -> Result<String, String> {
        if page == super::titlebar::PAGE || page == DRAWERS_PAGE {
            return self.window_change(page, key, to);
        }
        if let Some(holder) = page.strip_prefix(WINDOW_PREFIX) {
            let holder = holder
                .parse::<u32>()
                .map_err(|_| format!("There is no {page} page."))?;
            return self.custom_window_change(holder, key, to);
        }
        let placed = page
            .strip_prefix(PREFIX)
            .and_then(|id| id.parse::<u32>().ok())
            .ok_or_else(|| format!("There is no {page} page."))?;
        // The character's, not the widget's: every effect list shares them.
        if key == crate::tracked::TABLE {
            let effects = match to {
                Some(written) => crate::tracked::from_table(written)?,
                None => Vec::new(),
            };
            self.track(crate::tracked::Change::All(effects));
            return Ok("Tracked effects: changed.".to_owned());
        }
        let layout = self
            .layout
            .as_mut()
            .ok_or_else(|| "The window has no layout yet.".to_owned())?;
        // The character's too, not the widget's.
        if let Some(said) = character_change(layout, key, to) {
            let said = said?;
            self.save();
            return Ok(said);
        }
        let widget = layout
            .placed()
            .into_iter()
            .find(|one| one.id == placed)
            .map(|one| one.widget.clone())
            .ok_or_else(|| "That widget is no longer in the window.".to_owned())?;
        let holder = layout
            .holders
            .iter()
            .find(|holder| holder.holds.placed().any(|one| one.id == placed))
            .map(|holder| holder.id)
            .ok_or_else(|| "That widget is no longer in the window.".to_owned())?;
        if [BACKGROUND, LAYER, TITLE_COLOR, TITLE_SIZE].contains(&key) {
            let said = holder_change(layout, holder, key, to)?;
            self.save();
            return Ok(said);
        }
        if key == TITLED {
            return self.title_change(holder, to);
        }
        // The cell's, not the tab's: every tab of the cell shares its strip.
        if [
            crate::widget::tab::BAR,
            crate::widget::tab::LOOK,
            crate::widget::tab::HEIGHT,
        ]
        .contains(&key)
        {
            let said = strip_change(layout, placed, (key, to))?;
            self.save();
            return Ok(said);
        }
        if key.starts_with(crate::widget::tab::PREFIX) {
            keep(
                &mut layout.tabs,
                placed,
                &crate::widget::tab::TabLook::default(),
                |look| crate::widget::tab::set(look, key, to),
            )?;
            self.save();
            return Ok(format!("{}: its tab changed.", widget.name()));
        }
        if key == FONT || key == TEXT_SIZE {
            keep(
                &mut layout.faces,
                placed,
                &hydra_ui::theme::Face::default(),
                |face| face_set(face, key, to),
            )?;
            self.save();
            return Ok(format!("{}: changed.", widget.name()));
        }
        if hydra_board::colours::Colours::has(key) {
            keep(
                &mut layout.colours,
                placed,
                &hydra_board::colours::Colours::default(),
                |colours| colours.set(key, to, crate::menu::rgb),
            )?;
            self.save();
            return Ok(format!("{}: changed.", widget.name()));
        }
        // A row's key is its rows' look, whichever else the widget's page
        // holds: a Vitals stack's bar look, an Uberbar's switch.
        if key.starts_with(hydra_board::rows::PREFIX) {
            character_panel_change(layout, &widget, placed, (key, to))?;
        } else {
            layout_change(layout, &widget, placed, (key, to))?;
        }
        self.save();
        Ok(format!("{}: changed.", widget.name()))
    }
}

/// The strip of the cell holding widget `placed` -- the side it runs along,
/// how its tabs are drawn, or how tall -- set as `key` and `to` say. What
/// was done.
fn strip_change(
    layout: &mut crate::layout::Layout,
    placed: u32,
    (key, to): (&str, Option<&str>),
) -> Result<String, String> {
    if key == crate::widget::tab::HEIGHT {
        let (least, most) = crate::widget::tab::HEIGHTS;
        let height = match to.map(str::trim) {
            None => None,
            Some(written) => Some(
                written
                    .parse::<u8>()
                    .ok()
                    .filter(|height| (least..=most).contains(height))
                    .ok_or_else(|| format!("`{written}` is not a height, {least} to {most}."))?,
            ),
        };
        if !layout.set_tab_height(placed, height) {
            return Err("That widget is in no cell.".to_owned());
        }
        return Ok(match height {
            Some(height) => format!("Its tabs are {height} points tall."),
            None => "Its tabs are as tall as the theme's title bars.".to_owned(),
        });
    }
    if key == crate::widget::tab::LOOK {
        let look = match to.map(str::trim) {
            None | Some(crate::widget::tab::THEMES) => None,
            Some(to) => Some(
                hydra_ui::theme::TabStyle::named(to)
                    .ok_or_else(|| format!("`{to}` is not a tab look."))?,
            ),
        };
        if !layout.set_tab_look(placed, look) {
            return Err("That widget is in no cell.".to_owned());
        }
        return Ok(match look {
            Some(look) => format!("Its tabs are drawn {}.", look.name()),
            None => "Its tabs are drawn as the theme says.".to_owned(),
        });
    }
    let bar = match to.map(str::trim) {
        None => crate::layout::Bar::default(),
        Some(to) => crate::layout::Bar::of_key(to)
            .ok_or_else(|| format!("`{to}` is not a side of the cell."))?,
    };
    if !layout.set_tab_bar(placed, bar) {
        return Err("That widget is in no cell.".to_owned());
    }
    Ok(format!(
        "Its tabs run along the {}.",
        bar.label().to_lowercase()
    ))
}

/// `key` set to `to` on the widget `widget` placed as `placed`, kept in
/// `layout` by its kind.
/// A character panel's own rows -- the doll's, the Uberbar's, the
/// Enhancive timers', the Resources' -- `key` set to `to`.
fn character_panel_change(
    layout: &mut crate::layout::Layout,
    widget: &Widget,
    placed: u32,
    (key, to): (&str, Option<&str>),
) -> Result<(), String> {
    match widget {
        Widget::Injuries => keep(&mut layout.dolls, placed, &DollLook::default(), |look| {
            doll_set(look, key, to)
        }),
        Widget::Uberbar => keep(
            &mut layout.uberbars,
            placed,
            &hydra_board::uberbar::UberbarLook::default(),
            |look| crate::widget::uberbar::set(look, key, to),
        ),
        Widget::EnhanciveTimers => keep(
            &mut layout.enhancive_timers,
            placed,
            &hydra_board::enhancive_timers::EnhanciveTimersLook::default(),
            |look| crate::widget::enhancive_timers::set(look, key, to),
        ),
        Widget::Resources | Widget::ExperienceTotals | Widget::Vitals => keep(
            &mut layout.row_looks,
            placed,
            &hydra_board::rows::RowLooks::default(),
            |looks| crate::widget::rows::set(looks, key, to),
        ),
        _ => Ok(()),
    }
}

fn layout_change(
    layout: &mut crate::layout::Layout,
    widget: &Widget,
    placed: u32,
    (key, to): (&str, Option<&str>),
) -> Result<(), String> {
    match widget {
        Widget::Room => keep(&mut layout.rooms, placed, &RoomParts::default(), |parts| {
            room_set(parts, key, to)
        })?,
        Widget::Npcs | Widget::Objects => {
            keep(&mut layout.lists, placed, &Listing::default(), |listing| {
                list_set(listing, key, to)
            })?;
        }
        Widget::Creatures | Widget::Players => keep(
            &mut layout.rosters,
            placed,
            &crate::widget::roster::RosterLook::default(),
            |look| crate::widget::roster::set(look, key, to),
        )?,
        Widget::Injuries | Widget::Uberbar | Widget::EnhanciveTimers | Widget::Resources => {
            character_panel_change(layout, widget, placed, (key, to))?;
        }
        Widget::RightHand | Widget::LeftHand | Widget::Prepared | Widget::Reserve => keep(
            &mut layout.labels,
            placed,
            &crate::widget::labels::LabelLook::default(),
            |look| crate::widget::labels::set(look, key, to),
        )?,
        Widget::Indicator(_) => keep(
            &mut layout.indicators,
            placed,
            &crate::widget::IndicatorLook::default(),
            |look| crate::widget::status::indicator_set(look, key, to),
        )?,
        Widget::CustomIndicator => keep(
            &mut layout.customs,
            placed,
            &crate::widget::custom_indicator::CustomIndicator::default(),
            |custom| crate::widget::custom_indicator::set(custom, key, to),
        )?,
        Widget::Compass => keep(
            &mut layout.compasses,
            placed,
            &crate::compass_art::CompassLook::default(),
            |look| crate::compass_art::set(look, key, to),
        )?,
        Widget::Aim => keep(
            &mut layout.aims,
            placed,
            &crate::widget::aim::AimLook::default(),
            |look| crate::widget::aim::set(look, key, to),
        )?,
        Widget::Timers => keep(
            &mut layout.timers,
            placed,
            &crate::widget::effects::TimersLook::default(),
            |look| crate::widget::effects::timers_set(look, key, to),
        )?,
        Widget::Effects(_) => keep(
            &mut layout.effects,
            placed,
            &crate::widget::effects::OwnRows::default(),
            |look| crate::widget::effects::rows_set(look, key, to),
        )?,
        Widget::Chip => keep(
            &mut layout.chips,
            placed,
            &hydra_board::chips::Chip::default(),
            |chip| crate::widget::chip::set(chip, key, to),
        )?,
        Widget::Quick => keep(
            &mut layout.quicks,
            placed,
            &hydra_ui::quick::QuickLook::default(),
            |look| hydra_ui::quick::set(look, key, to),
        )?,
        Widget::Hotbar => keep(
            &mut layout.hotbars,
            placed,
            &crate::widget::hotbar::HotbarLook::default(),
            |look| crate::widget::hotbar::set(look, key, to),
        )?,
        Widget::Minimap => keep(
            &mut layout.minimaps,
            placed,
            &crate::widget::minimap::MinimapLook::default(),
            |look| crate::widget::minimap::look::set(look, key, to),
        )?,
        Widget::Story | Widget::Stream(_) => {
            let kind = lines_kind(widget);
            keep(&mut layout.lines, placed, &Lines::default(), |lines| {
                lines_set(lines, key, to, kind)
            })?;
        }
        _ => {
            let default = widget
                .bar_look()
                .ok_or_else(|| format!("{} has no settings of its own.", widget.name()))?;
            keep(&mut layout.looks, placed, &default, |look| {
                set(look, &default, key, to)
            })?;
        }
    }
    Ok(())
}

/// Widget `placed`'s entry in `kept` changed by `change`: kept only while it
/// differs from its kind's own, `default`.
fn keep<T: Clone + PartialEq>(
    kept: &mut BTreeMap<u32, T>,
    placed: u32,
    default: &T,
    change: impl FnOnce(&mut T) -> Result<(), String>,
) -> Result<(), String> {
    let mut now = kept
        .get(&placed)
        .cloned()
        .unwrap_or_else(|| default.clone());
    change(&mut now)?;
    if now == *default {
        kept.remove(&placed);
    } else {
        kept.insert(placed, now);
    }
    Ok(())
}

/// `on` or `off`, as the menu writes a switch.
/// The key of a widget page's row for its window's title.
const TITLED: &str = "titled";

/// `key` set to `to` when it is one of the character's own rows on a
/// widget's page -- what every effects window or every indicator follows,
/// the style every indicator wears, the circles' colours every effect list
/// wears: what was done; none when it is not one.
fn character_change(
    layout: &mut crate::layout::Layout,
    key: &str,
    to: Option<&str>,
) -> Option<Result<String, String>> {
    let done = |said: &str| Ok(said.to_owned());
    Some(if crate::widget::effects::is_every(key) {
        crate::widget::effects::every_set(&mut layout.every_effects.rows, key, to)
            .and_then(|()| done("Every effects window: changed."))
    } else if key == EVERY_FONT || key == EVERY_TEXT_SIZE {
        let face_key = if key == EVERY_FONT { FONT } else { TEXT_SIZE };
        face_set(&mut layout.every_effects.face, face_key, to)
            .and_then(|()| done("Every effects window: changed."))
    } else if crate::widget::status::is_every(key) {
        crate::widget::status::every_set(&mut layout.every_indicator, key, to)
            .and_then(|()| done("Every indicator: changed."))
    } else if key == INDICATOR_STYLE {
        layout.indicator_style = to
            .map(str::trim)
            .filter(|style| !style.is_empty())
            .map(str::to_owned);
        done("Indicator style: changed, for every indicator.")
    } else if key == hydra_ui::effects::CIRCLES {
        match to.map(hydra_ui::effects::read_circles).transpose() {
            Ok(circles) => {
                layout.circles = circles;
                done("Spell circle colours: changed.")
            }
            Err(why) => Err(why),
        }
    } else {
        return None;
    })
}

/// Window `holder`, its row `key` set `to`: a percent for its background,
/// a layer, a colour or a size for its title. What was done.
///
/// # Errors
///
/// The window is no longer there, or `to` does not read.
fn holder_change(
    layout: &mut crate::layout::Layout,
    holder: u32,
    key: &str,
    to: Option<&str>,
) -> Result<String, String> {
    let holder = layout
        .holders
        .iter_mut()
        .find(|found| found.id == holder)
        .ok_or_else(|| "That window is no longer there.".to_owned())?;
    if key == TITLE_COLOR || key == TITLE_SIZE {
        return title_look_change(holder, key, to);
    }
    if key == LAYER {
        let layer = match to.map(str::trim) {
            None | Some("") => 0,
            Some(to) => to
                .parse::<u8>()
                .ok()
                .filter(|layer| *layer <= crate::layout::LAYERS)
                .ok_or_else(|| {
                    format!("`{to}` is not a layer from 0 to {}.", crate::layout::LAYERS)
                })?,
        };
        holder.set_layer(layer);
        return Ok(if layer == 0 {
            "Its window takes its turn with the others.".to_owned()
        } else {
            format!("Its window is on layer {layer}, above every lower one.")
        });
    }
    let percent = match to.map(str::trim) {
        None => None,
        Some(to) => Some(
            to.parse::<f32>()
                .ok()
                .filter(|percent| (0.0..=100.0).contains(percent))
                .ok_or_else(|| format!("`{to}` is not a percent, 0 to 100."))?,
        ),
    };
    holder.background = percent
        .filter(|percent| *percent < 100.0)
        .map(|percent| percent / 100.0);
    Ok(match holder.background {
        None => "Its window is solid.".to_owned(),
        Some(clear) if clear <= 0.0 => "Its window is clear: its widgets alone, and a click \
                                        goes through it. Arrange shows it whole."
            .to_owned(),
        Some(_) => "Its window is see-through.".to_owned(),
    })
}

/// The key of a widget page's row for its window's title's colour.
const TITLE_COLOR: &str = "window_title_color";

/// The key of a widget page's row for its window's title's size.
const TITLE_SIZE: &str = "window_title_size";

/// The smallest and largest a window's title may be, in points.
const TITLE_SIZES: (f32, f32) = (6.0, 48.0);

/// `holder`'s title's colour or size, `key`, set `to`; the theme's again
/// with none: what was done.
fn title_look_change(
    holder: &mut crate::layout::Holder,
    key: &str,
    to: Option<&str>,
) -> Result<String, String> {
    let to = to.map(str::trim).filter(|to| !to.is_empty());
    if key == TITLE_COLOR {
        holder.title_color = match to {
            None => None,
            Some(to) => {
                Some(crate::menu::rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?)
            }
        };
        return Ok(if holder.title_color.is_some() {
            "Its window's title has a colour of its own.".to_owned()
        } else {
            "Its window's title is the theme's colour.".to_owned()
        });
    }
    let (least, most) = TITLE_SIZES;
    holder.title_size = match to {
        None => None,
        Some(to) => Some(
            to.parse::<f32>()
                .ok()
                .filter(|size| (least..=most).contains(size))
                .ok_or_else(|| format!("`{to}` is not a size, {least} to {most}."))?,
        ),
    };
    Ok(match holder.title_size {
        Some(size) => format!("Its window's title is {size} points."),
        None => "Its window's title is the theme's size.".to_owned(),
    })
}

/// The rows for the colour and size of the title of the window a widget is
/// in.
fn title_look_rows(holder: &crate::layout::Holder) -> [Row; 2] {
    let (least, most) = TITLE_SIZES;
    [
        Row {
            key: TITLE_COLOR.to_owned(),
            label: "Its window's title colour".to_owned(),
            help: "The colour of its window's title; empty, the theme's.".to_owned(),
            kind: RowKind::Color,
            value: Value::Text(holder.title_color.map(crate::menu::hex).unwrap_or_default()),
            here: holder.title_color.is_some(),
            from: None,
            needs: None,
        },
        Row {
            key: TITLE_SIZE.to_owned(),
            label: "Its window's title size".to_owned(),
            help: format!(
                "The size of its window's title, in points, {least} to {most}; empty, the \
                 theme's. A larger title makes its title bar taller."
            ),
            kind: RowKind::Number {
                min: f64::from(least),
                max: f64::from(most),
            },
            value: holder
                .title_size
                .map_or(Value::Unset, |size| Value::Text(size.to_string())),
            here: holder.title_size.is_some(),
            from: None,
            needs: None,
        },
    ]
}

/// The key of a widget page's row for how solid its window is.
const BACKGROUND: &str = "window_background";

/// The *Every indicator* rows on indicator `widget`'s page, the
/// character's: the style every game indicator wears, on a game
/// indicator's page, and what every indicator follows.
fn every_indicator_rows(
    layout: &crate::layout::Layout,
    widget: &Widget,
    pictures: &Pictures,
) -> Vec<Row> {
    let mut rows = vec![Row::fold("Every indicator")];
    if matches!(widget, Widget::Indicator(_)) {
        rows.push(indicator_style_row(
            layout.indicator_style.as_deref(),
            &pictures.indicators,
        ));
    }
    rows.extend(crate::widget::status::every_rows(&layout.every_indicator));
    rows
}

/// The key of an indicator's page row for the style every indicator wears.
const INDICATOR_STYLE: &str = "indicator_style";

/// The row for the indicator style the layout wears, from `styles`, the
/// installed ones.
fn indicator_style_row(style: Option<&str>, styles: &[PathBuf]) -> Row {
    Row {
        key: INDICATOR_STYLE.to_owned(),
        label: "Style".to_owned(),
        help: "One style from the indicator packs for every indicator of this character: \
               each shows its icon while lit and grey and faded while off, or nothing where \
               its Hide when not lit is on. The plain pack's flat \
               style reads at small sizes, down to 12 points; the others from about 32. An \
               indicator given an icon of its own keeps it."
            .to_owned(),
        kind: art_choice(styles),
        value: Value::Text(style.unwrap_or_default().to_owned()),
        here: style.is_some(),
        from: None,
        needs: None,
    }
}

/// The key of a widget page's row for its window's layer.
const LAYER: &str = "window_layer";

/// The row for how solid the window a widget is in is drawn, a percent.
fn background_row(background: Option<f32>) -> Row {
    let percent = background.map_or(100.0, |background| f64::from(background) * 100.0);
    Row {
        key: BACKGROUND.to_owned(),
        label: "Window background".to_owned(),
        help: "How solid its window is, in percent. At 0 it has no frame, background or \
               title, only its widgets, and a click goes through it to what is under it, \
               a button of its own among them. Every window is drawn whole while Arrange is \
               on, so a clear one can be found and moved."
            .to_owned(),
        kind: RowKind::Slider {
            min: 0.0,
            max: 100.0,
            step: 5.0,
        },
        value: Value::Text(percent.round().to_string()),
        here: background.is_some(),
        from: None,
        needs: None,
    }
}

/// The row for the layer of the window a widget is in.
fn layer_row(layer: u8) -> Row {
    Row {
        key: LAYER.to_owned(),
        label: "Its window's layer".to_owned(),
        help: format!(
            "0 to {}: a window on a higher layer is always above one on a lower, \
             whatever is clicked; on the same layer the last clicked is on top. Above 0 \
             it is above the drawers' windows too. 0 is every window's own.",
            crate::layout::LAYERS
        ),
        kind: RowKind::Whole {
            min: 0,
            max: u32::from(crate::layout::LAYERS),
        },
        value: Value::Text(layer.to_string()),
        here: layer > 0,
        from: None,
        needs: None,
    }
}

/// The rows of how window `holder` is drawn: its title shown, its title's
/// colour and size, how solid it is, its layer.
fn window_rows(holder: &crate::layout::Holder) -> Vec<Row> {
    let mut rows = vec![title_row(holder.untitled)];
    rows.extend(title_look_rows(holder));
    rows.push(background_row(holder.background));
    rows.push(layer_row(holder.layer()));
    rows
}

/// The key of a custom window's page row for its name.
const WINDOW_NAME: &str = "window_name";

/// Custom window `holder`'s own page, called `title`: its name, and how
/// its window is drawn. Its widgets' pages leave these to it.
fn custom_window_page(holder: &crate::layout::Holder, title: &str, file: &str) -> Page {
    let mut rows = vec![Row {
        key: WINDOW_NAME.to_owned(),
        label: "Name".to_owned(),
        help: "The window's name: on its title, and in this list.".to_owned(),
        kind: RowKind::Text,
        value: Value::Text(title.to_owned()),
        here: false,
        from: None,
        needs: None,
    }];
    rows.extend(window_rows(holder));
    // Said of the window itself, not of a widget's window.
    for row in &mut rows {
        let label = match row.key.as_str() {
            TITLED => "Show its title",
            TITLE_COLOR => "Title colour",
            TITLE_SIZE => "Title size",
            BACKGROUND => "Background",
            LAYER => "Layer",
            _ => continue,
        };
        label.clone_into(&mut row.label);
    }
    Page {
        id: window_page_id(holder.id),
        title: title.to_owned(),
        file: file.to_owned(),
        takes: "at once".to_owned(),
        problem: None,
        rows,
    }
}

/// The row that shows or hides the title of the window a widget is in.
fn title_row(untitled: bool) -> Row {
    Row {
        key: TITLED.to_owned(),
        label: "Show its window's title".to_owned(),
        help: "Off, the window has no title strip and its widget takes the room, while \
               arranging too: a window is dragged from anywhere, and named on its menu."
            .to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(!untitled),
        here: untitled,
        from: None,
        needs: None,
    }
}

fn on_off(to: &str) -> Result<bool, String> {
    match to {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(format!("`{other}` is not on or off.")),
    }
}

/// The Room's part `key` set to `to`, or to all shown.
fn room_set(parts: &mut RoomParts, key: &str, to: Option<&str>) -> Result<(), String> {
    let shown = match to {
        Some(to) => on_off(to)?,
        None => shows(RoomParts::default(), key),
    };
    *part(parts, key).ok_or_else(|| format!("The room has no part {key}."))? = shown;
    Ok(())
}

/// How lines are drawn, `key` set to `to` or to the kind's own; the
/// prompts and what was typed only on the `story`.
/// Which widget of lines it is, for the rows only some have: the story's
/// prompts and echo, the bounty's summary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinesKind {
    Story,
    Bounty,
    Stream,
}

/// The kind of `widget`, a widget of lines.
fn lines_kind(widget: &Widget) -> LinesKind {
    match widget {
        Widget::Story => LinesKind::Story,
        Widget::Stream(id) if id == hydra_model::state::bounty::STREAM => LinesKind::Bounty,
        _ => LinesKind::Stream,
    }
}

fn lines_set(
    lines: &mut Lines,
    key: &str,
    to: Option<&str>,
    kind: LinesKind,
) -> Result<(), String> {
    let story = kind == LinesKind::Story;
    let default = Lines::default();
    let switch = |to: Option<&str>, default: bool| to.map_or(Ok(default), on_off);
    match (key, to) {
        ("stamps", Some(to)) => {
            lines.stamps = STAMPS
                .iter()
                .find(|(_, value, _)| *value == to)
                .map(|(stamps, ..)| *stamps)
                .ok_or_else(|| format!("A line's time does not go `{to}`."))?;
        }
        ("stamps", None) => lines.stamps = default.stamps,
        ("hours", Some(to)) => {
            lines.hours = HOURS
                .iter()
                .find(|(_, value, _)| *value == to)
                .map(|(hours, ..)| *hours)
                .ok_or_else(|| format!("There is no `{to}`-hour clock."))?;
        }
        ("hours", None) => lines.hours = default.hours,
        ("seconds", to) => lines.seconds = switch(to, default.seconds)?,
        ("wrap", to) => lines.wrap = switch(to, default.wrap)?,
        ("prompts", to) if story => lines.prompts = switch(to, default.prompts)?,
        ("echo", to) if story => lines.echo = switch(to, default.echo)?,
        ("summary", to) if kind == LinesKind::Bounty => {
            lines.summary = switch(to, default.summary)?;
        }
        (key, _) => return Err(format!("It has no setting {key}.")),
    }
    Ok(())
}

/// The Room widget's rows: each part, on or off, as `parts` says or all.
fn room_rows(parts: Option<&RoomParts>) -> Vec<Row> {
    let default = RoomParts::default();
    let now = parts.copied().unwrap_or_default();
    PARTS
        .iter()
        .map(|(key, label, help)| {
            let on = shows(now, key);
            let was = shows(default, key);
            Row {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                help: (*help).to_owned(),
                kind: RowKind::Toggle,
                value: Value::On(on),
                here: on != was,
                from: None,
                needs: None,
            }
        })
        .collect()
}

/// A story's or a stream's rows: how it draws its lines, as `lines` says or
/// as it always has; the prompts and what was typed only on the `story`.
fn lines_rows(lines: Option<&Lines>, kind: LinesKind) -> Vec<Row> {
    let story = kind == LinesKind::Story;
    let default = Lines::default();
    let now = lines.copied().unwrap_or_default();
    let row = |key: &str, label: &str, help: &str, kind: RowKind, value: Value, here: bool| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind,
        value,
        here,
        from: None,
        needs: None,
    };
    let switch = |key: &str, label: &str, help: &str, now: bool, was: bool| {
        row(
            key,
            label,
            help,
            RowKind::Toggle,
            Value::On(now),
            now != was,
        )
    };
    let stamps = STAMPS
        .iter()
        .find(|(each, ..)| *each == now.stamps)
        .map_or("", |(_, value, _)| value);
    let hours = HOURS
        .iter()
        .find(|(each, ..)| *each == now.hours)
        .map_or("", |(_, value, _)| value);
    let mut rows = vec![
        row(
            "stamps",
            "Timestamps",
            "When each line arrived, on your clock: before it, after it, or not at all.",
            choice(STAMPS.iter().map(|(_, value, called)| (*value, *called))),
            Value::Text(stamps.to_owned()),
            now.stamps != default.stamps,
        ),
        switch(
            "seconds",
            "With seconds",
            "7:08:05 rather than 7:08.",
            now.seconds,
            default.seconds,
        ),
        row(
            "hours",
            "Clock",
            "7:08 PM, or 19:08.",
            choice(HOURS.iter().map(|(_, value, called)| (*value, *called))),
            Value::Text(hours.to_owned()),
            now.hours != default.hours,
        ),
        switch(
            "wrap",
            "Word wrap",
            "A long line wraps; off, the window scrolls sideways.",
            now.wrap,
            default.wrap,
        ),
    ];
    if story {
        rows.push(switch(
            "prompts",
            "Prompts",
            "The game's prompt, >, after what it says.",
            now.prompts,
            default.prompts,
        ));
        rows.push(switch(
            "echo",
            "What you type",
            "Each line you send, after the prompt it followed.",
            now.echo,
            default.echo,
        ));
    }
    if kind == LinesKind::Bounty {
        rows.push(switch(
            "summary",
            "Summary",
            "The task in brief, up to four lines: what kind, what and how many, where.",
            now.summary,
            default.summary,
        ));
    }
    // How a time is said: nothing to set while no time is shown.
    if now.stamps == Stamps::None {
        for row in rows
            .iter_mut()
            .filter(|row| matches!(row.key.as_str(), "seconds" | "hours"))
        {
            row.needs = Some("Set Timestamps to show the time first.".to_owned());
        }
    }
    rows
}

/// A choice among `named`, each its value and what a player calls it.
fn choice<'a>(named: impl Iterator<Item = (&'a str, &'a str)>) -> RowKind {
    RowKind::Choice(
        named
            .map(|(value, called)| (value.to_owned(), called.to_owned()))
            .collect(),
    )
}

/// The overlays to choose from: none, then each image by its file's name.
fn overlay_choice(overlays: &[PathBuf]) -> RowKind {
    let mut images: Vec<(String, String)> = vec![(String::new(), "None".to_owned())];
    images.extend(overlays.iter().map(|path| {
        let mut called = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        // A pack's picture, told from the player's own of the same name.
        if path.parent().is_some_and(|folder| {
            folder.ends_with(std::path::Path::new("global").join("images").join("dolls"))
        }) {
            called.push_str(" (pack)");
        }
        (path.display().to_string(), called)
    }));
    RowKind::Choice(images)
}

/// A choice of None, each orb rim in `rims`, called as [`art_choice`]
/// calls them, and each vessel in `vessels`, called by its pack, its style
/// and itself, `pack/style/flask`.
pub(super) fn rim_or_vessel_choice(rims: &[PathBuf], vessels: &[PathBuf]) -> RowKind {
    let RowKind::Choice(mut images) = art_choice(rims) else {
        return art_choice(rims);
    };
    images.extend(vessels.iter().map(|path| {
        let name = |path: Option<&std::path::Path>| {
            path.and_then(std::path::Path::file_name)
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        };
        let style = path.parent();
        let pack = style.and_then(std::path::Path::parent);
        let vessel = path
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
        (
            path.display().to_string(),
            format!("{}/{}/{vessel}", name(pack), name(style)),
        )
    }));
    RowKind::Choice(images)
}

/// A choice of None and each of `pictures`, called by its pack's folder
/// and its name, `pack/name`, the `.png` left off; a picture loose above
/// the packs by its name alone.
pub(super) fn art_choice(pictures: &[PathBuf]) -> RowKind {
    let mut images: Vec<(String, String)> = vec![(String::new(), "None".to_owned())];
    images.extend(
        pictures
            .iter()
            .map(|path| (path.display().to_string(), art_name(path))),
    );
    RowKind::Choice(images)
}

/// What a picture or a style's folder at `path` is called on a page: its
/// name, after its pack's folder where it has one, `indicators_plain/flat`.
fn art_name(path: &std::path::Path) -> String {
    let name = path
        .file_stem()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let pack = path
        .parent()
        .and_then(std::path::Path::file_name)
        .map(|folder| folder.to_string_lossy().into_owned())
        .filter(|folder| folder != "orb" && folder != "strip");
    match pack {
        Some(pack) => format!("{pack}/{name}"),
        None => name,
    }
}

/// A room list's one row: across with commas, or down.
fn list_rows(listing: Option<Listing>) -> Vec<Row> {
    let now = listing.unwrap_or_default();
    vec![Row {
        key: "list".to_owned(),
        label: "List them".to_owned(),
        help: "On a line with commas between, or one to a line.".to_owned(),
        kind: RowKind::Choice(
            Listing::CHOICES
                .iter()
                .map(|(_, value, called)| ((*value).to_owned(), (*called).to_owned()))
                .collect(),
        ),
        value: Value::Text(now.value().to_owned()),
        here: now != Listing::default(),
        from: None,
        needs: None,
    }]
}

/// A room list's `key` set to `to`, or back to across.
fn list_set(listing: &mut Listing, key: &str, to: Option<&str>) -> Result<(), String> {
    match (key, to) {
        ("list", None) => *listing = Listing::default(),
        ("list", Some(to)) => {
            *listing = Listing::of(to).ok_or_else(|| format!("A list is not laid out `{to}`."))?;
        }
        _ => return Err(format!("A room list has no setting {key}.")),
    }
    Ok(())
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    #[test]
    fn dolls_are_listed_from_the_players_folder_then_the_pools_and_a_pack_doll_is_marked() {
        let data = std::env::temp_dir().join(format!("hydra-dolls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mine = data.join("dolls");
        let pool = Pictures::pool_dolls(&data);
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::create_dir_all(&pool).unwrap();
        std::fs::write(mine.join("ranger.png"), b"png").unwrap();
        std::fs::write(pool.join("knight.png"), b"png").unwrap();
        std::fs::write(pool.join("knight_head_injury1.png"), b"png").unwrap();
        std::fs::write(pool.join("ranger.png"), b"png").unwrap();
        let listed = Pictures::listed(&data);
        assert_eq!(
            listed.dolls,
            [
                mine.join("ranger.png"),
                pool.join("knight.png"),
                pool.join("ranger.png")
            ],
            "the player's first, then the pool's, its layers left out"
        );
        let RowKind::Choice(choices) = overlay_choice(&listed.dolls) else {
            panic!("a choice");
        };
        let names: Vec<&str> = choices.iter().map(|(_, called)| called.as_str()).collect();
        assert_eq!(
            names,
            [
                "None",
                "ranger.png",
                "knight.png (pack)",
                "ranger.png (pack)"
            ]
        );
        let _ = std::fs::remove_dir_all(&data);
    }
}
