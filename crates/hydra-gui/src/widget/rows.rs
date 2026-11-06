//! A widget's rows, each with a look of its own (`hydra_board::rows`): the
//! page that sets them, and how a row is drawn as its look says.
//!
//! The page is a fold a row, named for the row, and a last fold for all
//! rows: each holds the same settings in the same order, so a player who
//! has set one row knows every other. A setting a row leaves alone says
//! where its value comes from, all rows or the widget's own way.

use hydra_board::rows::{ALL, PREFIX, Resolved, RowLook, RowLooks};
use hydra_ui::settings::{Column, Row, RowKind, Value};

use crate::bar::{Amount, Bar, Says};
use crate::theme::{self, T};

/// How a row is drawn, which says what its page can set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A bar: a fill, numbers and a percent.
    Bar,
    /// A line of words: a label and numbers, no fill.
    Line,
    /// A ring of the vitals stack: a fill and nothing said.
    Ring,
}

/// A row as its widget names it, for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Named {
    /// Its name in the layout: one that does not change.
    pub(crate) key: String,
    /// What a player calls it.
    pub(crate) name: String,
    /// How it is drawn.
    pub(crate) kind: Kind,
}

/// The page's rows for `named`, a fold each, then a fold for all rows.
pub(crate) fn rows(looks: Option<&RowLooks>, named: &[Named]) -> Vec<Row> {
    let default = RowLooks::default();
    let looks = looks.unwrap_or(&default);
    let mut rows = Vec::new();
    for row in named {
        rows.extend(fold(looks, row));
    }
    if !named.is_empty() {
        rows.extend(all_fold(looks, named));
    }
    rows
}

/// The vitals stack's rows: its orb and its three rings, each a colour.
pub(crate) fn rings() -> Vec<Named> {
    [
        ("spirit", "Spirit orb"),
        ("health", "Health ring"),
        ("mana", "Mana ring"),
        ("stamina", "Stamina ring"),
    ]
    .into_iter()
    .map(|(key, name)| Named {
        key: key.to_owned(),
        name: name.to_owned(),
        kind: Kind::Ring,
    })
    .collect()
}

/// One row's fold: its name, then its settings.
pub(crate) fn fold(looks: &RowLooks, row: &Named) -> Vec<Row> {
    let mut rows = vec![Row::fold(&row.name)];
    rows.extend(parts(looks, &row.key, row.kind));
    rows
}

/// The fold for all of `named`: what every row's look can set, a bar's
/// own among them when any is a bar, a ring's alone when all are.
pub(crate) fn all_fold(looks: &RowLooks, named: &[Named]) -> Vec<Row> {
    let kind = if named.iter().all(|row| row.kind == Kind::Ring) {
        Kind::Ring
    } else if named.iter().any(|row| row.kind == Kind::Bar) {
        Kind::Bar
    } else {
        Kind::Line
    };
    let mut rows = vec![Row::fold("All rows")];
    rows.extend(parts(looks, ALL, kind));
    rows
}

/// One row's settings being listed: whose, and the looks they are read
/// from.
struct Listing<'a> {
    looks: &'a RowLooks,
    /// The row's name, or [`ALL`].
    name: &'a str,
    /// What the row sets itself, when it sets anything.
    kept: Option<&'a RowLook>,
}

impl Listing<'_> {
    fn key(&self, part: &str) -> String {
        format!("{PREFIX}{}:{part}", self.name)
    }

    /// Whether the row sets the part `set` reads itself, and where its
    /// value comes from when it does not: all rows, when they say.
    fn own<V>(&self, set: fn(&RowLook) -> Option<V>) -> (bool, Option<String>) {
        let own = self.kept.and_then(set).is_some();
        let from = (self.name != ALL && !own && set(&self.looks.all).is_some())
            .then(|| "All rows".to_owned());
        (own, from)
    }

    fn toggle(
        &self,
        (part, label, help): (&str, &str, &str),
        on: bool,
        set: fn(&RowLook) -> Option<bool>,
    ) -> Row {
        let (here, from) = self.own(set);
        Row {
            key: self.key(part),
            label: label.to_owned(),
            help: help.to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(on),
            here,
            from,
            needs: None,
        }
    }

    fn colour(
        &self,
        (part, label, help): (&str, &str, &str),
        value: Option<[u8; 3]>,
        set: fn(&RowLook) -> Option<[u8; 3]>,
    ) -> Row {
        let (here, from) = self.own(set);
        Row {
            key: self.key(part),
            label: label.to_owned(),
            help: help.to_owned(),
            kind: RowKind::Color,
            value: Value::Text(value.map(crate::menu::hex).unwrap_or_default()),
            here,
            from,
            needs: None,
        }
    }
}

/// The settings of the row `name`, or of all rows: what it says, then its
/// colours, a bar's own among them for a bar; a ring's its colours alone.
fn parts(looks: &RowLooks, name: &str, kind: Kind) -> Vec<Row> {
    let listing = Listing {
        looks,
        name,
        kept: looks.kept(name),
    };
    let now = looks.of(name);
    let mut rows = Vec::new();
    if kind != Kind::Ring {
        rows.extend(said(&listing, &now, kind == Kind::Bar));
    }
    rows.extend(coloured(&listing, &now, kind));
    rows
}

/// What a row says: shown at all, its label, a label of the player's own,
/// its numbers, and a bar's percent.
fn said(listing: &Listing<'_>, now: &Resolved, bar: bool) -> Vec<Row> {
    let (own_label, label_from) = listing.own(|look| look.label.clone());
    let mut rows = vec![
        listing.toggle(
            ("shown", "Shown", "Whether this row is drawn at all."),
            now.shown,
            |look| look.shown,
        ),
        listing.toggle(
            (
                "says_label",
                "Says its label",
                "Its name before its amount; off, the amount alone.",
            ),
            now.says_label,
            |look| look.says_label,
        ),
        Row {
            key: listing.key("label"),
            label: "Label".to_owned(),
            help: "A label of your own in place of its name; empty, its name.".to_owned(),
            kind: RowKind::Text,
            value: Value::Text(now.label.clone().unwrap_or_default()),
            here: own_label,
            from: label_from,
            needs: None,
        },
        listing.toggle(
            (
                "says_numbers",
                "Says its numbers",
                "How much it holds, and of how many when it has a most.",
            ),
            now.says_numbers,
            |look| look.says_numbers,
        ),
    ];
    if bar {
        rows.push(listing.toggle(
            (
                "says_percent",
                "Says its percent",
                "How full it is, in percent.",
            ),
            now.says_percent,
            |look| look.says_percent,
        ));
    }
    rows
}

/// A row's colours: a bar's fill, colours by amount and whether they
/// blend, its words, and the ground behind it; a ring's the first three.
fn coloured(listing: &Listing<'_>, now: &Resolved, kind: Kind) -> Vec<Row> {
    let mut rows = Vec::new();
    if kind != Kind::Line {
        rows.push(listing.colour(
            ("color", "Colour", "Its fill; empty, the theme's."),
            now.color,
            |look| look.color,
        ));
    }
    let (own_stops, stops_from) = listing.own(|look| look.stops.clone());
    rows.push(Row {
        key: listing.key("stops"),
        label: "Colour by amount".to_owned(),
        help: "From each row's place up, that colour, until a higher row's: a bar's fill, a line's words. A place is a percent full, written 50%, or an amount, written 180000. As many rows as you like.".to_owned(),
        kind: RowKind::Table(vec![Column::words("From"), Column::colour("Colour")]),
        value: Value::Table(
            now.stops
                .iter()
                .map(|stop| vec![stop.from.written(), crate::menu::hex(stop.color)])
                .collect(),
        ),
        here: own_stops,
        from: stops_from,
        needs: None,
    });
    rows.push(listing.toggle(
        (
            "blend",
            "Blend between",
            "The colour fades from one place's to the next between them; off, it steps.",
        ),
        now.blend,
        |look| look.blend,
    ));
    if kind == Kind::Ring {
        return rows;
    }
    rows.push(listing.colour(
        (
            "text_color",
            "Text colour",
            "Its words; empty, the theme's.",
        ),
        now.text_color,
        |look| look.text_color,
    ));
    rows.push(listing.colour(
        (
            "background",
            "Background",
            "The ground behind it; empty, none.",
        ),
        now.background,
        |look| look.background,
    ));
    rows
}

/// The page's `key` set to `to`, or back to what stands under it.
pub(crate) fn set(looks: &mut RowLooks, key: &str, to: Option<&str>) -> Result<(), String> {
    looks.set(key, to, crate::menu::rgb)
}

/// The ground behind a row, when its look has one: painted over `rect`.
fn ground(ui: &egui::Ui, look: &Resolved, rect: egui::Rect) {
    if let Some(background) = look.background {
        ui.painter().rect_filled(rect, 0.0, theme::rgb(background));
    }
}

/// A bar's amount as [`Amount`] has it, holding `amount` of `cap`.
pub(crate) fn amount_of(amount: u64, cap: u64) -> Amount {
    Amount {
        percent: hydra_ui::sheet::percent_of(amount, cap),
        current: i32::try_from(amount).ok(),
        max: i32::try_from(cap).ok(),
    }
}

/// The colour `look`'s stops give a bar holding `amount`: by its numbers
/// when it has both, else by its percent of a hundred; none with no
/// amount, or no stop reached.
pub(crate) fn fill_at(look: &Resolved, amount: Option<Amount>) -> Option<[u8; 3]> {
    let amount = amount?;
    match (amount.current, amount.max) {
        (Some(current), Some(max)) => look.stop_color(
            u64::try_from(current).unwrap_or(0),
            Some(u64::try_from(max).unwrap_or(0)),
        ),
        _ => look.stop_color(amount.percent.into(), Some(100)),
    }
}

/// A row drawn as a bar, as `look` says: `name` its own label, holding
/// `amount`, filled in the theme's `token` unless its look says. Nothing
/// when it is not shown.
pub(crate) fn gauge(
    ui: &mut egui::Ui,
    look: &Resolved,
    name: &str,
    amount: Option<Amount>,
    token: T,
) {
    if !look.shown {
        return;
    }
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), hydra_ui::widget::LINE),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ground(ui, look, ui.max_rect());
            let label = look.label.as_deref().unwrap_or(name);
            let fill = fill_at(look, amount)
                .or(look.color)
                .map_or_else(|| theme::color(ui.ctx(), token), theme::rgb);
            let bar = Bar::new(label, amount)
                .fill(fill)
                .says(Says {
                    label: look.says_label,
                    numbers: look.says_numbers,
                    percent: look.says_percent,
                    words: false,
                })
                .words_in(look.text_color.map(theme::rgb));
            ui.add(bar.fitted(ui));
        },
    );
}

/// A row drawn as a line, as `look` says: `name` its own label, `value`
/// its amount as words, `amount` the number when it is one. Nothing when
/// it is not shown, or when it would say neither its label nor its amount.
pub(crate) fn line(
    ui: &mut egui::Ui,
    look: &Resolved,
    name: &str,
    (value, amount): (&str, Option<u64>),
) {
    if !look.shown {
        return;
    }
    let label = look.label.as_deref().unwrap_or(name);
    let text = match (look.says_label, look.says_numbers) {
        (true, true) => format!("{label}: {value}"),
        (true, false) => label.to_owned(),
        (false, true) => value.to_owned(),
        (false, false) => return,
    };
    let color = amount
        .and_then(|amount| look.stop_color(amount, None))
        .or(look.text_color)
        .map(theme::rgb);
    let mut words = egui::RichText::new(text);
    if let Some(color) = color {
        words = words.color(color);
    }
    let frame = egui::Frame::NONE.fill(
        look.background
            .map_or(egui::Color32::TRANSPARENT, theme::rgb),
    );
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(words);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named() -> Vec<Named> {
        vec![
            Named {
                key: "weekly".to_owned(),
                name: "Nature's Grace this week".to_owned(),
                kind: Kind::Bar,
            },
            Named {
                key: "suffused".to_owned(),
                name: "Suffused".to_owned(),
                kind: Kind::Line,
            },
        ]
    }

    fn keys(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| match row.kind {
                RowKind::Fold => format!("> {}", row.label),
                _ => row.key.clone(),
            })
            .collect()
    }

    /// A fold a row and one for all rows, each the same settings in one
    /// order; a line has no fill and no percent.
    #[test]
    fn the_page_is_a_fold_a_row_then_all_rows() {
        let page = rows(None, &named());
        let listed = keys(&page);
        assert_eq!(listed[0], "> Nature's Grace this week");
        assert_eq!(
            &listed[1..11],
            [
                "row:weekly:shown",
                "row:weekly:says_label",
                "row:weekly:label",
                "row:weekly:says_numbers",
                "row:weekly:says_percent",
                "row:weekly:color",
                "row:weekly:stops",
                "row:weekly:blend",
                "row:weekly:text_color",
                "row:weekly:background",
            ]
        );
        assert_eq!(listed[11], "> Suffused");
        assert!(
            !listed.contains(&"row:suffused:color".to_owned()),
            "a line has no fill"
        );
        assert!(!listed.contains(&"row:suffused:says_percent".to_owned()));
        assert!(listed.contains(&"> All rows".to_owned()));
        assert!(
            listed.contains(&"row:*:color".to_owned()),
            "a bar among them"
        );
        assert!(rows(None, &[]).is_empty(), "no rows, no page");
        let rings = rows(
            None,
            &[Named {
                key: "spirit".to_owned(),
                name: "Spirit orb".to_owned(),
                kind: Kind::Ring,
            }],
        );
        assert_eq!(
            keys(&rings),
            [
                "> Spirit orb",
                "row:spirit:color",
                "row:spirit:stops",
                "row:spirit:blend",
                "> All rows",
                "row:*:color",
                "row:*:stops",
                "row:*:blend",
            ],
            "a ring has its colours and nothing to say"
        );
    }

    /// A bar's stops are read by its numbers when it has both, else by
    /// its percent.
    #[test]
    fn a_bars_fill_is_by_its_numbers_or_its_percent() {
        let mut looks = RowLooks::default();
        set(
            &mut looks,
            "row:health:stops",
            Some(r##"[["0%","#ff0000"],["50%","#00ff00"]]"##),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let look = looks.of("health");
        assert_eq!(fill_at(&look, Some(amount_of(10, 100))), Some([255, 0, 0]));
        assert_eq!(
            fill_at(
                &look,
                Some(Amount {
                    percent: 75,
                    current: None,
                    max: None
                })
            ),
            Some([0, 255, 0]),
            "a percent alone is of a hundred"
        );
        assert_eq!(fill_at(&look, None), None);
    }

    /// A row says where a value it leaves alone comes from, and what it
    /// sets itself is its own.
    #[test]
    fn a_row_says_what_is_its_own_and_what_is_all_rows() {
        let mut looks = RowLooks::default();
        set(&mut looks, "row:*:says_label", Some("off")).unwrap_or_else(|e| panic!("{e}"));
        set(&mut looks, "row:weekly:color", Some("#ff8800")).unwrap_or_else(|e| panic!("{e}"));
        let page = rows(Some(&looks), &named());
        let row = |key: &str| {
            page.iter()
                .find(|row| row.key == key)
                .unwrap_or_else(|| panic!("{key}"))
        };
        let label = row("row:weekly:says_label");
        assert_eq!(label.value, Value::On(false));
        assert!(!label.here);
        assert_eq!(label.from.as_deref(), Some("All rows"));
        let colour = row("row:weekly:color");
        assert!(colour.here);
        assert_eq!(colour.value, Value::Text("#ff8800".to_owned()));
        let all = row("row:*:says_label");
        assert!(all.here && all.from.is_none());
        assert!(set(&mut looks, "row:weekly:colour", Some("#000000")).is_err());
    }
}
