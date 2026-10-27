//! How an indicator is drawn, chosen on its page: its style's picture, an
//! icon of its own, or a pill; how big its icon is; and while it is off,
//! hidden, or how faded and whether grey. Each of the last four is the
//! indicator's own, or else what every indicator of the character follows
//! ([`EveryIndicator`]), set under *Every indicator* on any indicator's
//! page.

use hydra_ui::hotbar::Icon;
use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

/// How an indicator is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Drawn {
    /// Its picture in the indicator style the character wears.
    Style,
    /// An icon of its own.
    Icon,
    /// A pill, lit in its colour.
    Pill,
}

impl Drawn {
    /// Each, in its page's order.
    const ALL: [Drawn; 3] = [Drawn::Style, Drawn::Icon, Drawn::Pill];

    /// How its page writes it.
    fn key(self) -> &'static str {
        match self {
            Drawn::Style => "style",
            Drawn::Icon => "icon",
            Drawn::Pill => "pill",
        }
    }
}

/// An indicator's own look, chosen on its page. What it leaves unset it
/// takes from [`EveryIndicator`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct IndicatorLook {
    /// How it is drawn; none, its icon when it has one, else the style the
    /// character wears, else a pill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) drawn: Option<Drawn>,
    /// Its icon: a cell of one of the icons folder's sheets, or a picture
    /// in it. Kept while it is drawn another way, for when it is again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) icon: Option<Icon>,
    /// Its icon's edge, in points; none, every indicator's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) size: Option<u32>,
    /// Nothing is drawn while it is off; none, as every indicator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hide_off: Option<bool>,
    /// How solid its icon is drawn while off, in percent; none, every
    /// indicator's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) faded: Option<u8>,
    /// Its icon drawn grey while off; none, as every indicator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) grey: Option<bool>,
}

impl IndicatorLook {
    /// How it is drawn, `styled` whether the character wears a style for
    /// it: as chosen; else its icon when it has one, else the style, else a
    /// pill.
    pub(crate) fn drawn(&self, styled: bool) -> Drawn {
        self.drawn.unwrap_or(if self.icon.is_some() {
            Drawn::Icon
        } else if styled {
            Drawn::Style
        } else {
            Drawn::Pill
        })
    }
}

/// What every indicator of a character follows where its own page leaves
/// it unset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EveryIndicator {
    /// An icon's edge, in points; none, as big as its room lets it be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) size: Option<u32>,
    /// Nothing is drawn while it is off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) hide_off: bool,
    /// How solid an icon is drawn while off, in percent.
    #[serde(default = "faded")]
    pub(crate) faded: u8,
    /// An icon drawn grey while off.
    #[serde(default = "grey")]
    pub(crate) grey: bool,
}

/// How solid an icon is drawn while off unless a page says, in percent:
/// what every indicator drew before.
const FADED: u8 = 40;

/// [`FADED`], for a file kept before it had one.
const fn faded() -> u8 {
    FADED
}

/// Grey while off, for a file kept before it said.
const fn grey() -> bool {
    true
}

impl Default for EveryIndicator {
    /// As big as its room, shown while off, grey and [`FADED`].
    fn default() -> Self {
        Self {
            size: None,
            hide_off: false,
            faded: FADED,
            grey: true,
        }
    }
}

impl EveryIndicator {
    /// Whether it is as every indicator was before a page set it.
    pub(crate) fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// An indicator widget's look, what every indicator follows, and the
/// icons folder its icon is found in: what [`super::lamp`] draws from.
#[derive(Clone, Debug, Default)]
pub(crate) struct IndicatorShown {
    /// Its own look.
    pub(crate) look: IndicatorLook,
    /// What every indicator follows, where its own look leaves it unset.
    pub(crate) every: EveryIndicator,
    /// The icons folder and its sheets.
    pub(crate) icons: crate::widget::hotbar::Icons,
    /// Its picture in the indicator style the layout wears, when it wears
    /// one and this is a game indicator.
    pub(crate) styled: Option<String>,
}

impl IndicatorShown {
    /// How it is drawn ([`IndicatorLook::drawn`]).
    pub(crate) fn drawn(&self) -> Drawn {
        self.look.drawn(self.styled.is_some())
    }

    /// Its icon's edge, in points; none, as big as its room.
    pub(crate) fn size(&self) -> Option<u32> {
        self.look.size.or(self.every.size)
    }

    /// Whether nothing is drawn while it is off.
    pub(crate) fn hides_off(&self) -> bool {
        self.look.hide_off.unwrap_or(self.every.hide_off)
    }

    /// How solid its icon is drawn while off, 0 to 1.
    pub(crate) fn faded(&self) -> f32 {
        f32::from(self.look.faded.unwrap_or(self.every.faded).min(100)) / 100.0
    }

    /// Whether its icon is drawn grey while off.
    pub(crate) fn grey(&self) -> bool {
        self.look.grey.unwrap_or(self.every.grey)
    }
}

/// The key of an indicator's page row for how it is drawn.
pub(crate) const DRAWN: &str = "indicator_drawn";
/// The key of an indicator's page row for its icon.
pub(crate) const ICON: &str = "indicator_icon";
/// The key of an indicator's page row for its icon's look: grey, border.
pub(crate) const ICON_LOOK: &str = "indicator_icon_look";
/// The key of an indicator's page row for its icon's size.
pub(crate) const SIZE: &str = "indicator_size";
/// The key of an indicator's page row for hiding it while off.
pub(crate) const HIDE: &str = "indicator_hide";
/// The key of an indicator's page row for how faded it is while off.
pub(crate) const FADE: &str = "indicator_faded";
/// The key of an indicator's page row for grey while off.
pub(crate) const GREY: &str = "indicator_grey";

/// The keys of the *Every indicator* rows, the character's.
const EVERY_SIZE: &str = "every_indicator_size";
const EVERY_HIDE: &str = "every_indicator_hide";
const EVERY_FADE: &str = "every_indicator_faded";
const EVERY_GREY: &str = "every_indicator_grey";

/// The smallest and largest an indicator's icon may be asked to be.
const SIZES: (u32, u32) = (8, 512);

/// Where a row's value comes from when its indicator leaves it unset.
const FROM_EVERY: &str = "as every indicator";

/// An indicator widget's page rows, `look` its own and `every` what every
/// indicator follows: how it is drawn -- with `style` the style worn, by
/// name, for a game indicator, which `game` says; a custom indicator wears
/// none -- its icon and their look, its size; and, under *When off*,
/// hidden, faded and grey.
pub(crate) fn indicator_rows(
    look: Option<&IndicatorLook>,
    every: &EveryIndicator,
    (game, style): (bool, Option<&str>),
) -> Vec<Row> {
    let look = look.cloned().unwrap_or_default();
    let drawn = look.drawn(game && style.is_some());
    let choices = Drawn::ALL
        .into_iter()
        .filter(|drawn| game || *drawn != Drawn::Style)
        .map(|drawn| {
            let called = match drawn {
                Drawn::Style => match style {
                    Some(style) => format!("Its style's picture ({style})"),
                    None => "Its style's picture (no style chosen)".to_owned(),
                },
                Drawn::Icon => "An icon of its own".to_owned(),
                Drawn::Pill => "A pill".to_owned(),
            };
            (drawn.key().to_owned(), called)
        })
        .collect();
    let mut rows = vec![Row {
        key: DRAWN.to_owned(),
        label: "Drawn as".to_owned(),
        help: "What it shows: its picture in the style every indicator wears (Every \
               indicator, below), an icon of its own, or a pill lit in its colour. Unset, \
               its own icon when it has one, else the style, else a pill."
            .to_owned(),
        kind: RowKind::Choice(choices),
        value: Value::Text(drawn.key().to_owned()),
        here: look.drawn.is_some(),
        from: None,
        needs: None,
    }];
    let written = look
        .icon
        .as_ref()
        .and_then(|icon| serde_json::to_string(icon).ok());
    if drawn == Drawn::Icon {
        rows.push(Row {
            key: ICON.to_owned(),
            label: "Icon".to_owned(),
            help: "A cell of one of the sheets on the Icons page, or a picture in the icons \
                   folder. Lit, in its own colours; off, as When off says."
                .to_owned(),
            kind: RowKind::Icon,
            value: written.clone().map_or(Value::Unset, Value::Text),
            here: look.icon.is_some(),
            from: None,
            needs: None,
        });
    }
    rows.push(Row {
        key: SIZE.to_owned(),
        label: "Icon size".to_owned(),
        help: format!(
            "The icon's edge, in points, {} to {}; unset, every indicator's, or as big as \
             its window lets it be. A window smaller than it draws it smaller.",
            SIZES.0, SIZES.1
        ),
        kind: RowKind::Whole {
            min: SIZES.0,
            max: SIZES.1,
        },
        value: look
            .size
            .or(every.size)
            .map_or(Value::Unset, |size| Value::Text(size.to_string())),
        here: look.size.is_some(),
        from: (look.size.is_none() && every.size.is_some()).then(|| FROM_EVERY.to_owned()),
        needs: None,
    });
    if let (Drawn::Icon, Some(written)) = (drawn, written) {
        rows.push(Row::fold("Icon look"));
        rows.push(Row {
            key: ICON_LOOK.to_owned(),
            label: "Its look".to_owned(),
            help: "Its icon drawn grey always, and a border round it, in one colour or \
                   running into a second."
                .to_owned(),
            kind: RowKind::IconLook,
            value: Value::Text(written),
            here: false,
            from: None,
            needs: None,
        });
    }
    rows.push(Row::heading("When off"));
    rows.extend(off_rows(
        Some((look.hide_off, look.faded, look.grey)),
        every,
        [HIDE, FADE, GREY],
    ));
    rows
}

/// The *When off* rows -- hidden, faded and grey -- named `keys`: with
/// `own`, an indicator's own, each it leaves unset following `every`;
/// with none, `every`'s own, under *Every indicator*.
fn off_rows(
    own: Option<(Option<bool>, Option<u8>, Option<bool>)>,
    every: &EveryIndicator,
    [hide_key, fade_key, grey_key]: [&str; 3],
) -> Vec<Row> {
    let plain = EveryIndicator::default();
    let (hide, faded, grey) = own.unwrap_or_default();
    // An indicator's row is set here when it sets it, and says it follows
    // every indicator's when not; every indicator's is set here when it
    // differs from what Hydra draws unset.
    let here = |set: bool, differs: bool| if own.is_some() { set } else { differs };
    let from = |set: bool| (own.is_some() && !set).then(|| FROM_EVERY.to_owned());
    let shown_faded = faded.unwrap_or(every.faded);
    // Faded and grey are how it is drawn while off: nothing is, hidden.
    let hidden = hide.unwrap_or(every.hide_off).then(|| {
        "Turn off Hide when not lit first: hidden, nothing is drawn while off.".to_owned()
    });
    vec![
        Row {
            key: hide_key.to_owned(),
            label: "Hide when not lit".to_owned(),
            help: "Nothing is drawn while it is off: an icon floating in a clear window shows \
                   only while it is lit."
                .to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(hide.unwrap_or(every.hide_off)),
            here: here(hide.is_some(), every.hide_off != plain.hide_off),
            from: from(hide.is_some()),
            needs: None,
        },
        Row {
            key: fade_key.to_owned(),
            label: "Faded to".to_owned(),
            help: "How solid an icon is drawn while off, in percent: 100 is not faded at all. \
                   A pill shows its outline."
                .to_owned(),
            kind: RowKind::Slider {
                min: 0.0,
                max: 100.0,
                step: 5.0,
            },
            value: Value::Text(shown_faded.to_string()),
            here: here(faded.is_some(), every.faded != plain.faded),
            from: from(faded.is_some()),
            needs: hidden.clone(),
        },
        Row {
            key: grey_key.to_owned(),
            label: "Grey".to_owned(),
            help: "An icon drawn grey while off, rather than in its own colours.".to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(grey.unwrap_or(every.grey)),
            here: here(grey.is_some(), every.grey != plain.grey),
            from: from(grey.is_some()),
            needs: hidden,
        },
    ]
}

/// The *Every indicator* rows but the style: an icon's size, and hidden,
/// faded and grey while off, for every indicator that leaves them unset.
pub(crate) fn every_rows(every: &EveryIndicator) -> Vec<Row> {
    let mut rows = vec![Row {
        key: EVERY_SIZE.to_owned(),
        label: "Icon size".to_owned(),
        help: format!(
            "Every indicator's icon's edge, in points, {} to {}, unless its own page says; \
             unset, as big as its window lets it be.",
            SIZES.0, SIZES.1
        ),
        kind: RowKind::Whole {
            min: SIZES.0,
            max: SIZES.1,
        },
        value: every
            .size
            .map_or(Value::Unset, |size| Value::Text(size.to_string())),
        here: every.size.is_some(),
        from: None,
        needs: None,
    }];
    rows.extend(off_rows(None, every, [EVERY_HIDE, EVERY_FADE, EVERY_GREY]));
    rows
}

/// Whether `key` is one of the *Every indicator* rows but the style.
pub(crate) fn is_every(key: &str) -> bool {
    [EVERY_SIZE, EVERY_HIDE, EVERY_FADE, EVERY_GREY].contains(&key)
}

/// `key`, one of the *Every indicator* rows, set to `to` in `every`; back
/// to its default with none.
///
/// # Errors
///
/// The key is not one of them, or `to` does not read as its row's.
pub(crate) fn every_set(
    every: &mut EveryIndicator,
    key: &str,
    to: Option<&str>,
) -> Result<(), String> {
    let plain = EveryIndicator::default();
    match key {
        EVERY_SIZE => every.size = to.map(size).transpose()?,
        EVERY_HIDE => every.hide_off = to.map_or(Ok(plain.hide_off), on)?,
        EVERY_FADE => every.faded = to.map_or(Ok(plain.faded), percent)?,
        EVERY_GREY => every.grey = to.map_or(Ok(plain.grey), on)?,
        other => return Err(format!("Every indicator has no `{other}`.")),
    }
    Ok(())
}

/// `key`, one of an indicator's page rows, set to `to` in `look`; back to
/// its default, or every indicator's, with none.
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
        DRAWN => {
            look.drawn = to
                .map(|written| {
                    Drawn::ALL
                        .into_iter()
                        .find(|drawn| drawn.key() == written.trim())
                        .ok_or_else(|| format!("`{written}` is not style, icon or pill."))
                })
                .transpose()?;
        }
        // Its look's row writes the whole icon too.
        ICON | ICON_LOOK => {
            look.icon = to
                .map(|written| {
                    serde_json::from_str(written)
                        .map_err(|why| format!("That is not an icon: {why}."))
                })
                .transpose()?;
        }
        SIZE => look.size = to.map(size).transpose()?,
        HIDE => look.hide_off = to.map(on).transpose()?,
        FADE => look.faded = to.map(percent).transpose()?,
        GREY => look.grey = to.map(on).transpose()?,
        other => return Err(format!("An indicator has no `{other}`.")),
    }
    Ok(())
}

/// An icon's size as its row writes it, within [`SIZES`].
fn size(written: &str) -> Result<u32, String> {
    let written = written.trim();
    written
        .parse::<u32>()
        .ok()
        .filter(|size| (SIZES.0..=SIZES.1).contains(size))
        .ok_or_else(|| format!("`{written}` is not a size, {} to {}.", SIZES.0, SIZES.1))
}

/// A switch as its row writes it.
fn on(written: &str) -> Result<bool, String> {
    match written {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(format!("`{other}` is not on or off.")),
    }
}

/// A percent as its slider writes it, 0 to 100, to the whole.
fn percent(written: &str) -> Result<u8, String> {
    let written = written.trim();
    let percent = written
        .parse::<f64>()
        .ok()
        .filter(|percent| (0.0..=100.0).contains(percent))
        .ok_or_else(|| format!("`{written}` is not a percent, 0 to 100."))?;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0 to 100, checked"
    )]
    Ok(percent.round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An indicator's look is set from its rows, each read as its row
    /// writes it and refused when it does not read, and put back; its
    /// icon's look writes the whole icon, as its icon's row does.
    #[test]
    fn an_indicators_look_is_set_from_its_rows() {
        let mut look = IndicatorLook::default();
        let icon = Icon::of(hydra_ui::hotbar::Art::Cell {
            sheet: "runes".to_owned(),
            cell: 2,
        });
        let json = serde_json::to_string(&icon).expect("written");
        indicator_set(&mut look, DRAWN, Some("icon")).expect("drawn");
        indicator_set(&mut look, ICON, Some(&json)).expect("an icon");
        indicator_set(&mut look, SIZE, Some("48")).expect("a size");
        indicator_set(&mut look, HIDE, Some("on")).expect("hidden");
        indicator_set(&mut look, FADE, Some("65")).expect("faded");
        indicator_set(&mut look, GREY, Some("off")).expect("in colour");
        assert_eq!(
            look,
            IndicatorLook {
                drawn: Some(Drawn::Icon),
                icon: Some(icon.clone()),
                size: Some(48),
                hide_off: Some(true),
                faded: Some(65),
                grey: Some(false),
            }
        );
        let mut bordered = icon;
        bordered.border = Some("#ff0000".to_owned());
        let json = serde_json::to_string(&bordered).expect("written");
        indicator_set(&mut look, ICON_LOOK, Some(&json)).expect("its look");
        assert_eq!(look.icon, Some(bordered), "the whole icon");
        for (key, to) in [
            (DRAWN, "round"),
            (ICON, "a sword"),
            (SIZE, "4"),
            (HIDE, "maybe"),
            (FADE, "120"),
            ("colour", "red"),
        ] {
            assert!(indicator_set(&mut look, key, Some(to)).is_err(), "{key}");
        }
        for key in [DRAWN, ICON, SIZE, HIDE, FADE, GREY] {
            indicator_set(&mut look, key, None).expect("put back");
        }
        assert_eq!(look, IndicatorLook::default(), "all put back");
    }

    /// Drawn as chosen; unset, its own icon when it has one, else the
    /// style when one is worn, else a pill. A pill chosen is a pill, the
    /// style worn or not.
    #[test]
    fn an_indicator_is_drawn_as_chosen_or_as_it_has() {
        let plain = IndicatorLook::default();
        assert_eq!(plain.drawn(false), Drawn::Pill);
        assert_eq!(plain.drawn(true), Drawn::Style);
        let iconed = IndicatorLook {
            icon: Some(Icon::of(hydra_ui::hotbar::Art::Image("a.png".to_owned()))),
            ..IndicatorLook::default()
        };
        assert_eq!(iconed.drawn(true), Drawn::Icon, "its own first");
        let pill = IndicatorLook {
            drawn: Some(Drawn::Pill),
            ..iconed
        };
        assert_eq!(pill.drawn(true), Drawn::Pill);
    }

    /// What an indicator leaves unset follows every indicator's; what it
    /// sets is its own.
    #[test]
    fn an_indicator_follows_every_indicator_where_it_leaves_unset() {
        let every = EveryIndicator {
            size: Some(32),
            hide_off: true,
            faded: 70,
            grey: false,
        };
        let follows = IndicatorShown {
            every: every.clone(),
            ..IndicatorShown::default()
        };
        assert_eq!(follows.size(), Some(32));
        assert!(follows.hides_off());
        assert!((follows.faded() - 0.7).abs() < 0.001);
        assert!(!follows.grey());
        let own = IndicatorShown {
            look: IndicatorLook {
                size: Some(20),
                hide_off: Some(false),
                faded: Some(100),
                grey: Some(true),
                ..IndicatorLook::default()
            },
            every,
            ..IndicatorShown::default()
        };
        assert_eq!(own.size(), Some(20));
        assert!(!own.hides_off());
        assert!((own.faded() - 1.0).abs() < 0.001);
        assert!(own.grey());
        let unset = IndicatorShown::default();
        assert!((unset.faded() - 0.4).abs() < 0.001, "as before");
        assert!(unset.grey() && !unset.hides_off());
    }

    /// Every indicator's rows are set and put back; a row is set here only
    /// once it differs from what Hydra draws unset. An indicator's own row
    /// unset shows every indicator's value and says so.
    #[test]
    fn every_indicators_rows_are_set_and_shown() {
        let mut every = EveryIndicator::default();
        assert!(every_rows(&every).iter().all(|row| !row.here));
        every_set(&mut every, EVERY_SIZE, Some("24")).expect("a size");
        every_set(&mut every, EVERY_HIDE, Some("on")).expect("hidden");
        every_set(&mut every, EVERY_FADE, Some("55")).expect("faded");
        every_set(&mut every, EVERY_GREY, Some("off")).expect("in colour");
        assert_eq!(
            every,
            EveryIndicator {
                size: Some(24),
                hide_off: true,
                faded: 55,
                grey: false,
            }
        );
        assert!(every_rows(&every).iter().all(|row| row.here));
        assert!(every_set(&mut every, EVERY_FADE, Some("-5")).is_err());
        assert!(every_set(&mut every, "colour", Some("red")).is_err());
        assert!(is_every(EVERY_GREY) && !is_every(GREY));

        let own = indicator_rows(None, &every, (true, None));
        let size = own.iter().find(|row| row.key == SIZE).expect("its size");
        assert_eq!(size.value, Value::Text("24".to_owned()));
        assert_eq!(size.from.as_deref(), Some(FROM_EVERY));
        let hide = own.iter().find(|row| row.key == HIDE).expect("hidden");
        assert_eq!(hide.value, Value::On(true));
        assert!(!hide.here);

        for key in [EVERY_SIZE, EVERY_HIDE, EVERY_FADE, EVERY_GREY] {
            every_set(&mut every, key, None).expect("put back");
        }
        assert!(every.is_plain());
    }

    /// A look kept before it had these reads as it was: hidden while off
    /// read as its own; every indicator's left out reads as Hydra drew.
    #[test]
    fn a_look_kept_before_reads_as_it_was() {
        let look: IndicatorLook =
            serde_json::from_str(r#"{"size":40,"hide_off":true}"#).expect("read");
        assert_eq!(look.hide_off, Some(true));
        assert_eq!(look.drawn, None);
        let every: EveryIndicator = serde_json::from_str("{}").expect("read");
        assert!(every.is_plain());
        let written = serde_json::to_string(&IndicatorLook::default()).expect("written");
        assert_eq!(written, "{}");
    }

    /// A custom indicator is offered no style: an icon of its own or a pill.
    #[test]
    fn a_custom_indicator_wears_no_style() {
        let rows = indicator_rows(None, &EveryIndicator::default(), (false, None));
        let Some(RowKind::Choice(choices)) = rows
            .iter()
            .find(|row| row.key == DRAWN)
            .map(|row| row.kind.clone())
        else {
            panic!("a choice");
        };
        let keys: Vec<&str> = choices.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["icon", "pill"]);
    }
}
