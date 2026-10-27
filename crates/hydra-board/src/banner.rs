//! Banners: a highlight's alert, and Hydra's own, shown over the play
//! window and the web page while they last. Where they float, how wide,
//! how solid, their colours and how long they stay are Hydra's to say for
//! every character, on Settings' *Banners* page: the `[banner]` table of
//! Hydra's own settings file.

use hydra_ui::settings::{Page, Row, RowKind, Value};
use hydra_ui::theme::{Rgb, hex, parse_hex};
use serde::{Deserialize, Serialize};

/// The page's id.
pub const PAGE: &str = "hydra_banners";

/// What starts each of the page's keys, so Hydra's settings send them here.
pub const KEY: &str = "banner_";

/// Across the window: where a banner sits from left to right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Across {
    /// At the left edge.
    Left,
    /// In the middle.
    #[default]
    Centre,
    /// At the right edge.
    Right,
}

/// Down the window: where a banner sits from top to bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Down {
    /// Under the top bar.
    #[default]
    Top,
    /// In the middle.
    Middle,
    /// Over the command line.
    Bottom,
}

/// How a banner is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Where across.
    pub across: Across,
    /// Where down.
    pub down: Down,
    /// Its width, a share of the window's, 0.1 to 1.
    pub width: f32,
    /// How solid it is, 0.1 to 1.
    pub opacity: f32,
    /// Its ground; none, the theme's warning colour.
    pub ground: Option<Rgb>,
    /// Its words' colour; none, whichever of black or white reads on its
    /// ground.
    pub text: Option<Rgb>,
    /// How long one stays, in seconds.
    pub seconds: u16,
}

/// The defaults a page without its own says nothing of.
const WIDTH: u8 = 60;
const OPACITY: u8 = 90;
const SECONDS: u16 = 10;

/// The `[banner]` table as the file writes it: a key left out is the
/// default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BannerFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    across: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    down: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opacity: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ground: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seconds: Option<u16>,
}

impl BannerFile {
    /// Whether it says nothing: left out of the file.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// How a banner is shown, as it says.
    #[must_use]
    pub fn look(&self) -> Look {
        let across = match self.across.as_deref() {
            Some("left") => Across::Left,
            Some("right") => Across::Right,
            _ => Across::Centre,
        };
        let down = match self.down.as_deref() {
            Some("middle") => Down::Middle,
            Some("bottom") => Down::Bottom,
            _ => Down::Top,
        };
        let share = |percent: Option<u8>, default: u8| {
            f32::from(percent.unwrap_or(default).clamp(10, 100)) / 100.0
        };
        Look {
            across,
            down,
            width: share(self.width, WIDTH),
            opacity: share(self.opacity, OPACITY),
            ground: self.ground.as_deref().and_then(parse_hex),
            text: self.text.as_deref().and_then(parse_hex),
            seconds: self.seconds.unwrap_or(SECONDS).clamp(1, 600),
        }
    }

    /// The *Banners* page.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one page's rows in order, each a few lines of words"
    )]
    pub fn page(&self, file: &str) -> Page {
        let look = self.look();
        let row =
            |key: &str, label: &str, help: &str, kind: RowKind, value: Value, here: bool| Row {
                key: format!("{KEY}{key}"),
                label: label.to_owned(),
                help: help.to_owned(),
                kind,
                value,
                here,
                from: None,
                needs: None,
            };
        let choice = |pairs: &[(&str, &str)]| {
            RowKind::Choice(
                pairs
                    .iter()
                    .map(|(value, said)| ((*value).to_owned(), (*said).to_owned()))
                    .collect(),
            )
        };
        let percent = |share: f32| format!("{}", (share * 100.0).round());
        Page {
            id: PAGE.to_owned(),
            title: "Banners".to_owned(),
            file: file.to_owned(),
            takes: "at once".to_owned(),
            problem: None,
            rows: vec![
                row(
                    "across",
                    "Across",
                    "Where a banner floats from left to right, over the windows.",
                    choice(&[("left", "Left"), ("centre", "Centre"), ("right", "Right")]),
                    Value::Text(
                        match look.across {
                            Across::Left => "left",
                            Across::Centre => "centre",
                            Across::Right => "right",
                        }
                        .to_owned(),
                    ),
                    self.across.is_some(),
                ),
                row(
                    "down",
                    "Down",
                    "Where it floats from top to bottom: under the top bar, the middle, or over \
                     the command line.",
                    choice(&[("top", "Top"), ("middle", "Middle"), ("bottom", "Bottom")]),
                    Value::Text(
                        match look.down {
                            Down::Top => "top",
                            Down::Middle => "middle",
                            Down::Bottom => "bottom",
                        }
                        .to_owned(),
                    ),
                    self.down.is_some(),
                ),
                row(
                    "width",
                    "Width",
                    "How wide, in percent of the window.",
                    RowKind::Slider {
                        min: 10.0,
                        max: 100.0,
                        step: 5.0,
                    },
                    Value::Text(percent(look.width)),
                    self.width.is_some(),
                ),
                row(
                    "opacity",
                    "Opacity",
                    "How solid, in percent: below 100 what is under it shows through.",
                    RowKind::Slider {
                        min: 10.0,
                        max: 100.0,
                        step: 5.0,
                    },
                    Value::Text(percent(look.opacity)),
                    self.opacity.is_some(),
                ),
                row(
                    "ground",
                    "Ground",
                    "Its colour; empty, the theme's warning colour.",
                    RowKind::Color,
                    Value::Text(look.ground.map(hex).unwrap_or_default()),
                    self.ground.is_some(),
                ),
                row(
                    "text",
                    "Words",
                    "Its words' colour; empty, black or white, whichever reads on its ground.",
                    RowKind::Color,
                    Value::Text(look.text.map(hex).unwrap_or_default()),
                    self.text.is_some(),
                ),
                row(
                    "seconds",
                    "Stays for",
                    "How long one stays, in seconds. A click on it takes it away sooner.",
                    RowKind::Whole { min: 1, max: 600 },
                    Value::Text(look.seconds.to_string()),
                    self.seconds.is_some(),
                ),
            ],
        }
    }

    /// `key`, without [`KEY`], set to `to`, or back to its default. What was
    /// done.
    ///
    /// # Errors
    ///
    /// No such key, or a value it does not take.
    pub fn change(&mut self, key: &str, to: Option<&str>) -> Result<String, String> {
        let to = to.map(str::trim).filter(|to| !to.is_empty());
        let percent = |typed: &str| {
            typed
                .parse::<f32>()
                .ok()
                .filter(|n| (10.0..=100.0).contains(n))
                .map(|n| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "10 to 100, checked"
                    )]
                    let n = n.round() as u8;
                    n
                })
                .ok_or_else(|| format!("A percent from 10 to 100, not {typed}."))
        };
        let colour = |typed: &str| {
            parse_hex(typed)
                .map(hex)
                .ok_or_else(|| format!("`{typed}` is not a colour: say #rrggbb."))
        };
        match key {
            "across" => {
                self.across = match to {
                    None | Some("centre") => None,
                    Some(side @ ("left" | "right")) => Some(side.to_owned()),
                    Some(other) => return Err(format!("Left, centre or right, not {other}.")),
                };
            }
            "down" => {
                self.down = match to {
                    None | Some("top") => None,
                    Some(side @ ("middle" | "bottom")) => Some(side.to_owned()),
                    Some(other) => return Err(format!("Top, middle or bottom, not {other}.")),
                };
            }
            "width" => self.width = to.map(percent).transpose()?.filter(|n| *n != WIDTH),
            "opacity" => self.opacity = to.map(percent).transpose()?.filter(|n| *n != OPACITY),
            "ground" => self.ground = to.map(colour).transpose()?,
            "text" => self.text = to.map(colour).transpose()?,
            "seconds" => {
                self.seconds = to
                    .map(|typed| {
                        typed
                            .parse::<u16>()
                            .ok()
                            .filter(|n| (1..=600).contains(n))
                            .ok_or_else(|| format!("Seconds from 1 to 600, not {typed}."))
                    })
                    .transpose()?
                    .filter(|n| *n != SECONDS);
            }
            other => return Err(format!("The Banners page has no setting {other}.")),
        }
        Ok("Banners are shown so from now.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unset, a banner floats at the top in the middle, 60% wide and 90%
    /// solid, in the theme's colours, for ten seconds; each setting changes
    /// its own part, and a default set is left out of the file.
    #[test]
    fn a_banner_looks_as_its_settings_say() {
        let mut file = BannerFile::default();
        let look = file.look();
        assert_eq!((look.across, look.down), (Across::Centre, Down::Top));
        assert!((look.width - 0.6).abs() < 0.001 && (look.opacity - 0.9).abs() < 0.001);
        assert_eq!((look.ground, look.text, look.seconds), (None, None, 10));
        file.change("across", Some("right")).unwrap();
        file.change("down", Some("bottom")).unwrap();
        file.change("width", Some("40")).unwrap();
        file.change("ground", Some("#102030")).unwrap();
        file.change("seconds", Some("4")).unwrap();
        let look = file.look();
        assert_eq!((look.across, look.down), (Across::Right, Down::Bottom));
        assert!((look.width - 0.4).abs() < 0.001);
        assert_eq!(look.ground, Some([0x10, 0x20, 0x30]));
        assert_eq!(look.seconds, 4);
        assert!(file.change("width", Some("5")).is_err());
        file.change("opacity", Some("90")).unwrap();
        assert_eq!(file.opacity, None, "the default is not written");
        file.change("width", None).unwrap();
        assert_eq!(file.width, None);
    }
}
