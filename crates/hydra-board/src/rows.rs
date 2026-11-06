//! A widget's rows, each with a look of its own.
//!
//! A widget that draws several things -- the Resources widget's gauges and
//! lines -- gives each a name that does not change, and the player sets
//! each one's look on the widget's page: shown or not, its label said, a
//! label of the player's own, its numbers and percent, its fill, its
//! words' colour, the ground behind it, and colours by how much it holds.
//! A look for all rows stands under every row's own: a row says only what
//! differs, and what neither says is the widget's own way.
//!
//! # Colour by amount
//!
//! A row's stops are `from` a percent or an amount, each with a colour:
//! from each stop up, that colour, until a higher stop's. With blending on,
//! the colour fades from one stop's to the next between them. A stop
//! written as an amount is compared with the row's amount; one written as
//! a percent, with how full it is, which a row with no cap has none of.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A colour as red, green and blue, each 0 to 255.
pub type Rgb = [u8; 3];

/// Where a stop begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    /// At this percent full, 0 to 100.
    Percent(u8),
    /// At this amount.
    Amount(u64),
}

impl At {
    /// As the page writes it: `50%`, or `180000`.
    #[must_use]
    pub fn written(self) -> String {
        match self {
            At::Percent(percent) => format!("{percent}%"),
            At::Amount(amount) => amount.to_string(),
        }
    }

    /// What `text` says: a percent with its sign, 0 to 100, or an amount,
    /// its thousands grouped or not.
    #[must_use]
    pub fn read(text: &str) -> Option<At> {
        let text = text.trim();
        match text.strip_suffix('%') {
            Some(percent) => percent
                .trim()
                .parse::<u8>()
                .ok()
                .filter(|percent| *percent <= 100)
                .map(At::Percent),
            None => text.replace(',', "").parse::<u64>().ok().map(At::Amount),
        }
    }

    /// Where it stands on the row's own scale, 0 to 1, for a row holding
    /// `amount` of `cap`; none when it is a percent and the row has no cap.
    fn place(self, cap: Option<u64>) -> Option<f64> {
        match (self, cap) {
            (At::Percent(percent), Some(_)) => Some(f64::from(percent) / 100.0),
            (At::Percent(_), None) => None,
            #[expect(
                clippy::cast_precision_loss,
                reason = "a place on a bar: an amount past 2^52 is not told apart from its neighbour"
            )]
            (At::Amount(amount), Some(cap)) => Some(amount as f64 / (cap.max(1)) as f64),
            #[expect(
                clippy::cast_precision_loss,
                reason = "a place among amounts, compared with another made the same way"
            )]
            (At::Amount(amount), None) => Some(amount as f64),
        }
    }
}

/// From [`Self::from`] up, a row is coloured [`Self::color`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    /// Where it begins.
    pub from: At,
    /// Its colour.
    pub color: Rgb,
}

/// One row's look, or every row's: each part set, or left to what stands
/// under it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowLook {
    /// Whether the row is drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<bool>,
    /// Whether its label is said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says_label: Option<bool>,
    /// A label of the player's own, in place of the row's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Whether its amount is said: `145/200`, or the amount alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says_numbers: Option<bool>,
    /// Whether its percent is said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says_percent: Option<bool>,
    /// Its fill, a bar's; a line has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    /// Its words' colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Rgb>,
    /// The ground behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Rgb>,
    /// Colours by how much it holds, lowest first; set and empty, none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stops: Option<Vec<Stop>>,
    /// Whether the colour fades from one stop to the next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<bool>,
}

/// Each part of a look the page can set, by its key.
pub const PARTS: [&str; 10] = [
    "shown",
    "says_label",
    "label",
    "says_numbers",
    "says_percent",
    "color",
    "text_color",
    "background",
    "stops",
    "blend",
];

/// The key of every row's look, in a page key: `row:*:color`.
pub const ALL: &str = "*";

/// What begins a page key that sets a part of a row's look, before the
/// row's name: `row:weekly:color`.
pub const PREFIX: &str = "row:";

/// A widget's rows' looks: every row's, and each row's own over it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowLooks {
    /// Every row's, under each row's own.
    #[serde(default, skip_serializing_if = "is_unset")]
    pub all: RowLook,
    /// Each row's own, by the row's name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rows: BTreeMap<String, RowLook>,
}

fn is_unset(look: &RowLook) -> bool {
    *look == RowLook::default()
}

/// A row's look with nothing left to ask: its own over every row's over
/// the widget's own way. The default is the way most rows go: shown, its
/// label and numbers said, no percent, the theme's colours.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch on the page, and reads as one"
)]
pub struct Resolved {
    /// Whether the row is drawn.
    pub shown: bool,
    /// Whether its label is said.
    pub says_label: bool,
    /// A label of the player's own.
    pub label: Option<String>,
    /// Whether its amount is said.
    pub says_numbers: bool,
    /// Whether its percent is said.
    pub says_percent: bool,
    /// Its fill; none, the theme's.
    pub color: Option<Rgb>,
    /// Its words' colour; none, the theme's.
    pub text_color: Option<Rgb>,
    /// The ground behind it; none, none.
    pub background: Option<Rgb>,
    /// Colours by how much it holds.
    pub stops: Vec<Stop>,
    /// Whether the colour fades between stops.
    pub blend: bool,
}

impl Default for Resolved {
    fn default() -> Self {
        Self {
            shown: true,
            says_label: true,
            label: None,
            says_numbers: true,
            says_percent: false,
            color: None,
            text_color: None,
            background: None,
            stops: Vec::new(),
            blend: false,
        }
    }
}

impl RowLooks {
    /// The look of the row `name`: its own over every row's, a part
    /// neither sets being the default way.
    #[must_use]
    pub fn of(&self, name: &str) -> Resolved {
        self.over(name, &Resolved::default())
    }

    /// The look of the row `name`: its own over every row's over `way`,
    /// the widget's own way with that row.
    #[must_use]
    pub fn over(&self, name: &str, way: &Resolved) -> Resolved {
        let own = self.rows.get(name);
        let pick = |part: fn(&RowLook) -> Option<bool>, default: bool| {
            own.and_then(part)
                .or_else(|| part(&self.all))
                .unwrap_or(default)
        };
        let color = |part: fn(&RowLook) -> Option<Rgb>, default: Option<Rgb>| {
            own.and_then(part).or_else(|| part(&self.all)).or(default)
        };
        Resolved {
            shown: pick(|look| look.shown, way.shown),
            says_label: pick(|look| look.says_label, way.says_label),
            label: own
                .and_then(|look| look.label.clone())
                .or_else(|| self.all.label.clone())
                .or_else(|| way.label.clone())
                .filter(|label| !label.trim().is_empty()),
            says_numbers: pick(|look| look.says_numbers, way.says_numbers),
            says_percent: pick(|look| look.says_percent, way.says_percent),
            color: color(|look| look.color, way.color),
            text_color: color(|look| look.text_color, way.text_color),
            background: color(|look| look.background, way.background),
            stops: own
                .and_then(|look| look.stops.clone())
                .or_else(|| self.all.stops.clone())
                .unwrap_or_else(|| way.stops.clone()),
            blend: pick(|look| look.blend, way.blend),
        }
    }

    /// Whether any row's look, or every row's, is set at all.
    #[must_use]
    pub fn is_unset(&self) -> bool {
        is_unset(&self.all) && self.rows.is_empty()
    }

    /// The look kept for `name`, or every row's for [`ALL`]: what the page
    /// shows as set here.
    #[must_use]
    pub fn kept(&self, name: &str) -> Option<&RowLook> {
        if name == ALL {
            Some(&self.all)
        } else {
            self.rows.get(name)
        }
    }

    /// The page key `key` (`row:<name>:<part>`) set to `to` as the page
    /// writes it, or back to what stands under it with none. `rgb` reads a
    /// colour as the page writes one.
    ///
    /// # Errors
    ///
    /// A key that is not a row's part, or a value the part does not take.
    pub fn set(
        &mut self,
        key: &str,
        to: Option<&str>,
        rgb: impl Fn(&str) -> Option<Rgb>,
    ) -> Result<(), String> {
        let (name, part) = key
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.rsplit_once(':'))
            .ok_or_else(|| format!("`{key}` is not a row's setting."))?;
        if !PARTS.contains(&part) {
            return Err(format!("A row has no setting {part}."));
        }
        let look = if name == ALL {
            &mut self.all
        } else {
            self.rows.entry(name.to_owned()).or_default()
        };
        look.set(part, to, rgb)?;
        self.rows.retain(|_, look| *look != RowLook::default());
        Ok(())
    }
}

impl RowLook {
    fn set(
        &mut self,
        part: &str,
        to: Option<&str>,
        rgb: impl Fn(&str) -> Option<Rgb>,
    ) -> Result<(), String> {
        let to = to.map(str::trim);
        let switch = |to: Option<&str>| match to {
            None | Some("") => Ok(None),
            Some("on" | "true") => Ok(Some(true)),
            Some("off" | "false") => Ok(Some(false)),
            Some(other) => Err(format!("`{other}` is neither on nor off.")),
        };
        let colour = |to: Option<&str>| match to {
            None | Some("") => Ok(None),
            Some(text) => rgb(text)
                .map(Some)
                .ok_or_else(|| format!("`{text}` is not a colour.")),
        };
        match part {
            "shown" => self.shown = switch(to)?,
            "says_label" => self.says_label = switch(to)?,
            "label" => self.label = to.filter(|label| !label.is_empty()).map(str::to_owned),
            "says_numbers" => self.says_numbers = switch(to)?,
            "says_percent" => self.says_percent = switch(to)?,
            "color" => self.color = colour(to)?,
            "text_color" => self.text_color = colour(to)?,
            "background" => self.background = colour(to)?,
            "blend" => self.blend = switch(to)?,
            "stops" => {
                self.stops = match to {
                    None => None,
                    Some(written) => Some(stops(written, &rgb)?).filter(|stops| !stops.is_empty()),
                };
            }
            other => return Err(format!("A row has no setting {other}.")),
        }
        Ok(())
    }
}

/// The stops a table `written` says, each row where it begins and its
/// colour; a row with both empty left out. Kept in the order written but
/// for that: a percent and an amount are not ordered against each other
/// until a row's cap is known.
///
/// # Errors
///
/// It is not rows of cells, or a row is not a place and a colour.
pub fn stops(written: &str, rgb: impl Fn(&str) -> Option<Rgb>) -> Result<Vec<Stop>, String> {
    let rows: Vec<Vec<String>> =
        serde_json::from_str(written).map_err(|_| "not rows of cells".to_owned())?;
    rows.into_iter()
        .filter_map(|mut cells| {
            cells.resize(2, String::new());
            let (from, color) = (cells[0].trim().to_owned(), cells[1].trim().to_owned());
            if from.is_empty() && color.is_empty() {
                return None;
            }
            Some(
                At::read(&from)
                    .ok_or_else(|| format!("{from:?} is neither a percent (50%) nor an amount"))
                    .and_then(|from| {
                        rgb(&color)
                            .map(|color| Stop { from, color })
                            .ok_or_else(|| format!("{color:?} is not a colour #rrggbb"))
                    }),
            )
        })
        .collect()
}

impl Resolved {
    /// The colour its stops give a row holding `amount` of `cap`: the
    /// highest stop reached, faded toward the next when blending; none
    /// when no stop is reached, or it has none.
    #[must_use]
    pub fn stop_color(&self, amount: u64, cap: Option<u64>) -> Option<Rgb> {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a place on a bar: an amount past 2^52 is not told apart from its neighbour"
        )]
        let here = match cap {
            Some(cap) => amount as f64 / (cap.max(1)) as f64,
            None => amount as f64,
        };
        let mut placed: Vec<(f64, Rgb)> = self
            .stops
            .iter()
            .filter_map(|stop| stop.from.place(cap).map(|at| (at, stop.color)))
            .collect();
        placed.sort_by(|a, b| a.0.total_cmp(&b.0));
        let reached = placed.iter().rposition(|(at, _)| *at <= here)?;
        let (from, color) = placed[reached];
        let Some((to, next)) = placed.get(reached + 1).copied().filter(|_| self.blend) else {
            return Some(color);
        };
        let span = to - from;
        if span <= 0.0 {
            return Some(color);
        }
        let along = ((here - from) / span).clamp(0.0, 1.0);
        Some(std::array::from_fn(|channel| {
            let (a, b) = (f64::from(color[channel]), f64::from(next[channel]));
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "between two bytes, rounded"
            )]
            let mixed = (a + (b - a) * along).round() as u8;
            mixed
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(text: &str) -> Option<Rgb> {
        let hex = text.strip_prefix('#')?;
        (hex.len() == 6).then(|| {
            std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0))
        })
    }

    #[test]
    fn a_rows_own_stands_over_every_rows_over_the_widgets_way() {
        let mut looks = RowLooks::default();
        let plain = looks.of("weekly");
        assert!(plain.shown && plain.says_label && plain.says_numbers);
        assert!(!plain.says_percent && !plain.blend);
        assert_eq!((plain.color, plain.label.clone()), (None, None));
        looks
            .set("row:*:says_label", Some("off"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        looks
            .set("row:*:color", Some("#112233"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        looks
            .set("row:covert_arts:says_label", Some("on"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        looks
            .set("row:covert_arts:label", Some("Charges"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        let weekly = looks.of("weekly");
        assert!(!weekly.says_label, "every row's");
        assert_eq!(weekly.color, Some([0x11, 0x22, 0x33]));
        let charges = looks.of("covert_arts");
        assert!(charges.says_label, "its own over every row's");
        assert_eq!(charges.label.as_deref(), Some("Charges"));
        assert_eq!(
            charges.color,
            Some([0x11, 0x22, 0x33]),
            "what it does not say"
        );
        looks
            .set("row:covert_arts:says_label", None, rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        looks
            .set("row:covert_arts:label", Some(""), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(looks.rows.is_empty(), "a row with nothing set is not kept");
        assert!(looks.set("row:weekly:size", Some("1"), rgb).is_err());
        let way = Resolved {
            says_label: false,
            says_percent: true,
            ..Resolved::default()
        };
        let over = looks.over("weekly", &way);
        assert!(!over.says_label && over.says_percent, "the widget's way");
        looks
            .set("row:weekly:says_label", Some("on"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(looks.over("weekly", &way).says_label, "its own over it");
        assert!(!looks.is_unset());
        assert!(looks.set("weekly:color", Some("#000000"), rgb).is_err());
        assert!(looks.set("row:weekly:color", Some("blue"), rgb).is_err());
    }

    #[test]
    fn stops_step_or_blend_by_percent_or_amount() {
        let mut looks = RowLooks::default();
        looks
            .set(
                "row:weekly:stops",
                Some(r##"[["0%","#ff0000"],["50%","#00ff00"],["",""]]"##),
                rgb,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        let stepped = looks.of("weekly");
        assert_eq!(stepped.stops.len(), 2, "the empty row is left out");
        assert_eq!(stepped.stop_color(10, Some(100)), Some([255, 0, 0]));
        assert_eq!(stepped.stop_color(50, Some(100)), Some([0, 255, 0]));
        assert_eq!(stepped.stop_color(10, None), None, "a percent needs a cap");
        looks
            .set("row:weekly:blend", Some("on"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        let blended = looks.of("weekly");
        assert_eq!(blended.stop_color(25, Some(100)), Some([128, 128, 0]));
        assert_eq!(
            blended.stop_color(80, Some(100)),
            Some([0, 255, 0]),
            "past the last"
        );
        looks
            .set("row:total:stops", Some(r##"[["180,000","#0000ff"]]"##), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        let amounts = looks.of("total");
        assert_eq!(
            amounts.stop_color(100_000, Some(200_000)),
            None,
            "not reached"
        );
        assert_eq!(
            amounts.stop_color(190_000, Some(200_000)),
            Some([0, 0, 255])
        );
        assert_eq!(
            amounts.stop_color(190_000, None),
            Some([0, 0, 255]),
            "an amount needs none"
        );
        assert!(
            looks
                .set("row:total:stops", Some(r##"[["lots","#000000"]]"##), rgb)
                .is_err()
        );
        looks
            .set("row:total:stops", Some("[]"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!looks.rows.contains_key("total"), "no stops is nothing set");
    }

    #[test]
    fn nothing_set_writes_nothing() {
        let looks = RowLooks::default();
        assert_eq!(serde_json::to_string(&looks).unwrap_or_default(), "{}");
        assert_eq!(At::read("50%"), Some(At::Percent(50)));
        assert_eq!(At::read("101%"), None);
        assert_eq!(At::read("1,500"), Some(At::Amount(1500)));
        assert_eq!(At::Percent(5).written(), "5%");
    }
}
