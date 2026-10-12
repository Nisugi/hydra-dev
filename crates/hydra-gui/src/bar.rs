//! A progress bar: it fills across or upright (or as an orb or a ring), its
//! height and width adjustable, with an overlay laid over it, and text
//! inside it, outside it on any of the four sides, or none -- the text
//! numbers, a percent, a label, or any mix of them.
//!
//! An overlay may be a skin's frame painted over the bar, a nine-slice
//! ([`Overlay::framed`]). Unlike egui's own bar, an empty bar paints no
//! sliver of fill at zero.

use egui::{Align2, Color32, Sense, Vec2, WidgetInfo, WidgetType};

use crate::theme::readable_on;

/// Which way a bar fills as its value grows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fills {
    /// Horizontal, from the left edge.
    #[default]
    Right,
    /// Horizontal, from the right edge.
    Left,
    /// Vertical, from the bottom edge.
    Up,
    /// Vertical, from the top edge.
    Down,
    /// A circle, filling from the bottom as a flask fills: a health or mana
    /// orb.
    Orb,
    /// A ring, filling clockwise from the top.
    Ring,
}

/// Where a bar's text goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Over the bar, centred.
    #[default]
    Inside,
    /// Above the bar.
    Above,
    /// Below the bar.
    Below,
    /// To the bar's left.
    Left,
    /// To the bar's right.
    Right,
    /// No text at all.
    Hidden,
}

/// What a bar's text says, in this order: its label, the game's word for
/// its state, its numbers (`current/max`), its percent. Any combination;
/// none is no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "what a bar's text says: each part on or off on its own, as the player picks"
)]
pub struct Says {
    /// The bar's label: "HP".
    pub label: bool,
    /// Its value out of its most: "350/400". Left out when either is unknown.
    pub numbers: bool,
    /// Its percent: "87%".
    pub percent: bool,
    /// What the game calls its state, after the label: "offensive",
    /// "Light", "clear as a bell". Only a bar the game words has any: stance,
    /// encumbrance, the mind and the next level. With the label and the
    /// percent, any mix of the three can be shown.
    #[serde(default)]
    pub words: bool,
}

impl Default for Says {
    /// The label and the percent, as the hub's cards have them.
    fn default() -> Self {
        Self {
            label: true,
            numbers: false,
            percent: true,
            words: false,
        }
    }
}

/// How a bar widget draws its bar: which way it fills, where its text goes,
/// what the text says, its colour, and an image laid over it. The player
/// picks it on the widget's own page in the settings menu, which its
/// right-click opens, and it is kept with the layout.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Look {
    /// Which way it fills.
    pub fills: Fills,
    /// Where its text goes.
    pub place: Place,
    /// What its text says.
    pub says: Says,
    /// Its fill's colour, red, green and blue, when the player chose one;
    /// none is the theme's for its kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// An image laid over it, stretched, by its file's path; none unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<String>,
    /// An image under its fill, in place of its trough, by its file's path:
    /// an empty orb's glass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// An image its fill uncovers as it fills, in place of its colour, by its
    /// file's path: a liquid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_image: Option<String>,
    /// A ring's thickness, in percent of its radius.
    #[serde(default = "Look::default_ring")]
    pub ring: u8,
    /// A clock in place of the bar, for a bar that counts down to
    /// something: the pulse's seconds to its earliest, then below zero
    /// until it comes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clock: bool,
    /// Colours by how full it is: from each threshold's percent up, its
    /// colour, over [`Self::color`]; below them all, that one. In order,
    /// the lowest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thresholds: Vec<Threshold>,
    /// Its words' colour, red, green and blue, when the player chose one;
    /// none is black or white inside the bar, whichever reads over what is
    /// behind them, and the theme's text colour beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<[u8; 3]>,
    /// The colour of the outline round its words, when the player chose
    /// one; none is the other of black and white from the words inside the
    /// bar, and no outline beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<[u8; 3]>,
    /// The outline's width, in points: 0 none, at most [`Look::OUTLINE_MOST`].
    #[serde(
        default = "Look::default_outline",
        skip_serializing_if = "Look::is_default_outline"
    )]
    pub outline: u8,
}

/// From `from` percent up, a bar fills in `color`, until a higher
/// threshold takes over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Threshold {
    /// The percent it begins at, 0-100.
    pub from: u8,
    /// Its colour, red, green and blue.
    pub color: [u8; 3],
}

impl Look {
    /// A ring's thickness unless the player chose: a quarter of its radius.
    pub const RING: u8 = 25;

    /// The outline round a bar's words unless the player chose: a point.
    pub const OUTLINE: u8 = 1;

    /// The widest an outline round a bar's words may be, in points.
    pub const OUTLINE_MOST: u8 = 4;

    /// A saved colour that is the one its kind had before Hydra had themes
    /// (`token.bare()`) is read as none: a layout saved then held every
    /// bar's colour whether the player chose it or not, and a theme could
    /// not have changed it.
    #[must_use]
    pub fn themed(mut self, token: hydra_ui::theme::Token) -> Self {
        if self.color == Some(token.bare()) {
            self.color = None;
        }
        self
    }

    const fn default_ring() -> u8 {
        Self::RING
    }

    const fn default_outline() -> u8 {
        Self::OUTLINE
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands a reference"
    )]
    const fn is_default_outline(outline: &u8) -> bool {
        *outline == Self::OUTLINE
    }
}

impl Fills {
    /// Whether it is round, an orb or a ring: drawn in the square in the
    /// middle of its space.
    #[must_use]
    pub const fn round(self) -> bool {
        matches!(self, Self::Orb | Self::Ring)
    }
}

/// Where a bar's words are drawn again, in the outline's colour, for an
/// outline `width` points wide: none for 0; a point each way for 1; and for
/// a wider one, each way and each corner at every point out to its width.
fn outline_offsets(width: u8) -> Vec<Vec2> {
    let ways = |out: f32| {
        [
            Vec2::new(-out, 0.0),
            Vec2::new(out, 0.0),
            Vec2::new(0.0, -out),
            Vec2::new(0.0, out),
        ]
    };
    match width {
        0 => Vec::new(),
        1 => ways(1.0).to_vec(),
        _ => (1..=width)
            .map(f32::from)
            .flat_map(|out| {
                ways(out).into_iter().chain([
                    Vec2::new(-out, -out),
                    Vec2::new(out, -out),
                    Vec2::new(-out, out),
                    Vec2::new(out, out),
                ])
            })
            .collect(),
    }
}

/// The least a bar is, either way, however little room it is given.
const LEAST: f32 = 8.0;

/// A bar's value: its percent, and its numbers when the game gave them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amount {
    /// 0-100; more is shown full.
    pub percent: u32,
    /// The value now, when known; a vital can be below zero.
    pub current: Option<i32>,
    /// The most it can be, when known.
    pub max: Option<i32>,
}

/// A progress bar: `ui.add(Bar::new("HP", Some(amount)).fill(HEALTH))`.
#[derive(Clone, Debug)]
#[must_use = "a bar draws nothing until added to a Ui"]
pub struct Bar<'a> {
    label: &'a str,
    state: Option<&'a str>,
    value: Option<Amount>,
    fill: Option<Color32>,
    fills: Fills,
    size: Option<Vec2>,
    place: Place,
    says: Says,
    overlay: Option<Overlay>,
    background: Option<egui::TextureId>,
    fill_image: Option<egui::TextureId>,
    ring: u8,
    /// Its words' colour, when chosen.
    text_color: Option<Color32>,
    /// Its words' outline's colour, when chosen.
    outline_color: Option<Color32>,
    /// Its words' outline's width, in points.
    outline: u8,
}

/// The gap between a bar and text outside it.
const GAP: f32 = 4.0;

/// `bar` no thicker than `thickness` across the way it fills, centred where
/// it was; a `thickness` of 0 leaves it as it is, and so does an orb's or a
/// ring's, which are as thick as they are wide.
fn thinned(bar: egui::Rect, fills: Fills, thickness: f32) -> egui::Rect {
    if thickness <= 0.0 {
        return bar;
    }
    let size = match fills {
        Fills::Right | Fills::Left => Vec2::new(bar.width(), bar.height().min(thickness)),
        Fills::Up | Fills::Down => Vec2::new(bar.width().min(thickness), bar.height()),
        Fills::Orb | Fills::Ring => return bar,
    };
    egui::Rect::from_center_size(bar.center(), size)
}

impl<'a> Bar<'a> {
    /// A bar labelled `label` at `value`; `None` is unknown, drawn empty
    /// with `?` for its numbers and percent, never as a guess.
    pub fn new(label: &'a str, value: Option<Amount>) -> Self {
        Self {
            label,
            state: None,
            value,
            fill: None,
            fills: Fills::default(),
            size: None,
            place: Place::default(),
            says: Says::default(),
            overlay: None,
            background: None,
            fill_image: None,
            ring: Look::RING,
            text_color: None,
            outline_color: None,
            outline: Look::OUTLINE,
        }
    }

    /// The fill's colour; the theme's selection colour otherwise.
    pub fn fill(mut self, color: Color32) -> Self {
        self.fill = Some(color);
        self
    }

    /// Which way it fills.
    pub fn fills(mut self, fills: Fills) -> Self {
        self.fills = fills;
        self
    }

    /// The bar's own width and height, text outside it not counted. Unset,
    /// 72 by 18 across and 18 by 72 upright.
    pub fn size(mut self, size: impl Into<Vec2>) -> Self {
        self.size = Some(size.into());
        self
    }

    /// Where its text goes.
    pub fn text(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    /// What the game calls its state, `words`, said when [`Says::words`]
    /// asks for it.
    pub fn state(mut self, words: Option<&'a str>) -> Self {
        self.state = words;
        self
    }

    /// What its text says.
    pub fn says(mut self, says: Says) -> Self {
        self.says = says;
        self
    }

    /// Drawn as `look` says: which way it fills, where its text goes, what
    /// the text says, its colour where the player chose one, and a ring's
    /// thickness. Its images are the caller's to load.
    pub fn look(self, look: &Look) -> Self {
        let mut drawn = self.fills(look.fills).text(look.place).says(look.says);
        // The highest threshold reached, else its own colour.
        let reached = drawn.value.and_then(|value| {
            look.thresholds
                .iter()
                .filter(|threshold| u32::from(threshold.from) <= value.percent)
                .max_by_key(|threshold| threshold.from)
        });
        if let Some(color) = reached.map(|threshold| threshold.color).or(look.color) {
            drawn = drawn.fill(crate::theme::rgb(color));
        }
        drawn.ring = look.ring;
        drawn.text_color = look.text_color.map(crate::theme::rgb);
        drawn.outline_color = look.outline_color.map(crate::theme::rgb);
        drawn.outline = look.outline.min(Look::OUTLINE_MOST);
        drawn
    }

    /// An image under the fill, in place of the trough.
    pub fn background(mut self, image: egui::TextureId) -> Self {
        self.background = Some(image);
        self
    }

    /// An image the fill uncovers as it fills, in place of its colour.
    pub fn fill_image(mut self, image: egui::TextureId) -> Self {
        self.fill_image = Some(image);
        self
    }

    /// Sized to what `ui` has left, its text outside it counted: as wide and
    /// as tall as the room, across or upright, so the space it is given is its
    /// shape: a bar filling across and made taller grows taller.
    pub fn fitted(mut self, ui: &egui::Ui) -> Self {
        let room = ui.available_size();
        let words = self.words();
        let text = if self.place == Place::Inside || self.place == Place::Hidden || words.is_empty()
        {
            Vec2::ZERO
        } else {
            ui.painter()
                .layout_no_wrap(
                    words,
                    egui::TextStyle::Body.resolve(ui.style()),
                    Color32::PLACEHOLDER,
                )
                .size()
                + Vec2::splat(GAP)
        };
        let left = match self.place {
            Place::Above | Place::Below => Vec2::new(room.x, room.y - text.y),
            Place::Left | Place::Right => Vec2::new(room.x - text.x, room.y),
            Place::Inside | Place::Hidden => room,
        };
        self.size = Some(Vec2::new(left.x.max(LEAST), left.y.max(LEAST)));
        self
    }

    /// Art painted over the bar, after its fill and before its text.
    pub fn overlay(mut self, overlay: Overlay) -> Self {
        self.overlay = Some(overlay);
        self
    }

    /// The words, in order, joined by spaces; empty for none.
    #[must_use]
    pub fn words(&self) -> String {
        let mut parts = Vec::new();
        let state = self
            .state
            .filter(|words| self.says.words && !words.is_empty());
        if self.says.label && !self.label.is_empty() {
            // `Stance: offensive`, and `Stance 80%` with no word after it.
            parts.push(match state {
                Some(_) => format!("{}:", self.label),
                None => self.label.to_owned(),
            });
        }
        if let Some(state) = state {
            parts.push(state.to_owned());
        }
        match self.value {
            Some(amount) => {
                if self.says.numbers
                    && let (Some(current), Some(max)) = (amount.current, amount.max)
                {
                    parts.push(format!("{current}/{max}"));
                }
                if self.says.percent {
                    parts.push(format!("{}%", amount.percent));
                }
            }
            None if self.says.numbers || self.says.percent => parts.push("?".to_owned()),
            None => {}
        }
        parts.join(" ")
    }

    fn bar_size(&self) -> Vec2 {
        self.size.unwrap_or(match self.fills {
            Fills::Right | Fills::Left => Vec2::new(72.0, 18.0),
            Fills::Up | Fills::Down => Vec2::new(18.0, 72.0),
            Fills::Orb | Fills::Ring => Vec2::splat(48.0),
        })
    }
}

impl egui::Widget for Bar<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let words = self.words();
        let shown = if self.place == Place::Hidden {
            String::new()
        } else {
            words.clone()
        };
        let galley = (!shown.is_empty()).then(|| {
            ui.painter().layout_no_wrap(
                shown,
                egui::TextStyle::Body.resolve(ui.style()),
                Color32::PLACEHOLDER,
            )
        });
        let bar = self.bar_size();
        let text = galley.as_ref().map_or(Vec2::ZERO, |galley| galley.size());
        let outside = galley.is_some() && self.place != Place::Inside;
        let total = match self.place {
            Place::Above | Place::Below if outside => {
                Vec2::new(bar.x.max(text.x), bar.y + GAP + text.y)
            }
            Place::Left | Place::Right if outside => {
                Vec2::new(text.x + GAP + bar.x, bar.y.max(text.y))
            }
            _ => bar,
        };
        let (rect, response) = ui.allocate_exact_size(total, Sense::hover());
        let bar_rect = match self.place {
            Place::Above if outside => Align2::CENTER_BOTTOM.align_size_within_rect(bar, rect),
            Place::Below if outside => Align2::CENTER_TOP.align_size_within_rect(bar, rect),
            Place::Left if outside => Align2::RIGHT_CENTER.align_size_within_rect(bar, rect),
            Place::Right if outside => Align2::LEFT_CENTER.align_size_within_rect(bar, rect),
            _ => rect,
        };
        let bar_rect = thinned(
            bar_rect,
            self.fills,
            crate::theme::shape(ui.ctx()).bar_thickness,
        );
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            WidgetInfo::labeled(WidgetType::ProgressIndicator, enabled, words.clone())
        });
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let visuals = ui.visuals();
        let trough = visuals.extreme_bg_color;
        let fill = self.fill.unwrap_or(visuals.selection.bg_fill);
        let painter = ui.painter();
        let share = self
            .value
            .map_or(0.0, |amount| shape::share(amount.percent));
        let paint = shape::Paint {
            trough,
            fill,
            background: self.background,
            fill_image: self.fill_image,
            ring: f32::from(self.ring) / 100.0,
        };
        let covered = shape::paint(painter, self.fills, bar_rect, share, &paint);
        if let Some(overlay) = self.overlay {
            overlay.paint(painter, shape::frame(self.fills, bar_rect));
        }
        if let Some(galley) = galley {
            let (at, color, outline) = if outside {
                let anchor = match self.place {
                    Place::Above => Align2::CENTER_TOP,
                    Place::Below => Align2::CENTER_BOTTOM,
                    Place::Left => Align2::LEFT_CENTER,
                    _ => Align2::RIGHT_CENTER,
                };
                // Beside the bar, on the window's ground: outlined only
                // when the player chose an outline's colour.
                (
                    anchor.align_size_within_rect(galley.size(), rect).min,
                    self.text_color.unwrap_or_else(|| visuals.text_color()),
                    self.outline_color,
                )
            } else {
                let at = Align2::CENTER_CENTER
                    .align_size_within_rect(galley.size(), bar_rect)
                    .min;
                // Readable over whatever is behind the text's middle.
                let behind = if covered { fill } else { trough };
                let color = self.text_color.unwrap_or_else(|| readable_on(behind));
                // An outline in the other colour, so the text still reads
                // where the fill's edge runs through it.
                (
                    at,
                    color,
                    Some(self.outline_color.unwrap_or_else(|| readable_on(color))),
                )
            };
            if let Some(outline) = outline {
                for offset in outline_offsets(self.outline) {
                    painter.galley(at + offset, galley.clone(), outline);
                }
            }
            painter.galley(at, galley, color);
        }
        response
    }
}

mod overlay;
mod shape;

pub use overlay::Overlay;

#[cfg(test)]
mod tests;
