//! A progress bar: it fills across or upright (or as an orb, a ring, or a
//! panel under its stat's emblem), its
//! height and width adjustable, with an overlay laid over it, and text
//! inside it, outside it on any of the four sides, or none -- the text
//! numbers, a percent, a label, or any mix of them.
//!
//! An overlay may be a skin's frame painted over the bar, a nine-slice
//! ([`Overlay::framed`]). Unlike egui's own bar, an empty bar paints no
//! sliver of fill at zero.

use std::sync::Arc;

use egui::{Align2, Color32, Galley, Rect, Sense, Vec2, WidgetInfo, WidgetType};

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
    /// A panel the fill rises in from the bottom, its stat's emblem over
    /// its middle: the whole of its space, as wide and tall as it is given.
    Panel,
}

/// The track under a ring's or a bar's fill where no background picture is
/// chosen: what the empty part shows, so a ring at nothing still shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    /// A tube: the band shaded across its width, darker at the edges and
    /// lighter in the middle.
    #[default]
    Tube,
    /// A tube with a dark, dull cast of the bar's colour.
    Tinted,
    /// The fill's own strip, faint and uncoloured: the fill brings it to
    /// full brightness as it fills. With no fill strip, a tube.
    Ghost,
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
    /// Its label and the game's word above it, its numbers and percent in
    /// its lower right corner: an emblem panel's.
    Corner,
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
    /// An image laid over it, by its path: an orb's rim, a whole picture;
    /// a ring's or a bar's kit, the folder holding its rails, caps and
    /// `kit.toml`. None unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<String>,
    /// An image under its fill, in place of its trough, by its file's path:
    /// an orb's glass, or a ring's or a bar's strip background; none, and an
    /// orb wears the glass Hydra ships, a ring or a bar its [`Self::track`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// What a ring or a bar shows under its fill with no background chosen.
    #[serde(default, skip_serializing_if = "is_default_track")]
    pub track: Track,
    /// An image its fill uncovers as it fills, by its file's path: a liquid,
    /// grey art in the fill's colour.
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
    /// Its stat's second emblem, where it has one: stamina's lungs rather
    /// than its winged boot, the pulse's bell rather than its watch.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub second_emblem: bool,
    /// The stat whose emblem a panel shows, its picture's name in an
    /// emblem style (`health`, `stamina_lungs`): set as the widget is
    /// drawn, from what it shows, and never saved.
    #[serde(skip)]
    pub stat: Option<&'static str>,
}

pub use hydra_board::targets::Threshold;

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

    /// Whether it stands upright, filling up or down: a panel too.
    #[must_use]
    pub const fn upright(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Panel)
    }
}

/// Whether a track is the one a bar starts with, left out of its file.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_default_track(track: &Track) -> bool {
    *track == Track::default()
}

/// An image under a bar's fill, in place of its trough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Background {
    /// A whole picture over the bar's frame: an orb's glass.
    Whole(egui::TextureId),
    /// A strip of `size` pixels, round a ring or along a bar: once over,
    /// stretched, when it spans; else repeated at its own scale, as a fill
    /// strip is. The texture must repeat.
    Strip {
        /// The strip, read so it repeats.
        image: egui::TextureId,
        /// Its size in pixels, which says how far one goes.
        size: Vec2,
        /// Once over, stretched, rather than repeated.
        span: bool,
    },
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
    kit: Option<Kit>,
    vessel: Option<Vessel>,
    emblem: Option<egui::TextureId>,
    background: Option<Background>,
    track: Track,
    fill_image: Option<(egui::TextureId, Vec2)>,
    ring: u8,
    /// Its words' colour, when chosen.
    text_color: Option<Color32>,
    /// Its words' outline's colour, when chosen.
    outline_color: Option<Color32>,
    /// Its words' outline's width, in points.
    outline: u8,
    /// Words at its right end, its others at its left: [`Self::end`].
    end: Option<&'a str>,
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
        Fills::Orb | Fills::Ring | Fills::Panel => return bar,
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
            kit: None,
            vessel: None,
            emblem: None,
            background: None,
            track: Track::default(),
            fill_image: None,
            ring: Look::RING,
            text_color: None,
            outline_color: None,
            outline: Look::OUTLINE,
            end: None,
        }
    }

    /// `end` written over its right end, in figures of one width so ends
    /// line up down a list, and its other words over its left, cut short
    /// with an ellipsis before they reach it: an effect's name and its time
    /// left. An empty `end` still puts its words at the left.
    pub fn end(mut self, end: &'a str) -> Self {
        self.end = Some(end);
        self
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

    /// Its words in `color`; none, readable over what is behind them.
    pub fn words_in(mut self, color: Option<Color32>) -> Self {
        self.text_color = color;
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
        drawn.track = look.track;
        drawn.text_color = look.text_color.map(crate::theme::rgb);
        drawn.outline_color = look.outline_color.map(crate::theme::rgb);
        drawn.outline = look.outline.min(Look::OUTLINE_MOST);
        drawn
    }

    /// A whole picture under the fill, over the bar's frame: an orb's glass.
    pub fn background(mut self, image: egui::TextureId) -> Self {
        self.background = Some(Background::Whole(image));
        self
    }

    /// A strip under the fill, of `size` pixels, round a ring or along a
    /// bar: once over when it spans, else repeated at its own scale.
    pub fn track_strip(mut self, image: egui::TextureId, size: Vec2, span: bool) -> Self {
        self.background = Some(Background::Strip { image, size, span });
        self
    }

    /// What a ring or a bar shows under its fill with no background.
    pub fn track(mut self, track: Track) -> Self {
        self.track = track;
        self
    }

    /// The outline round its words, `width` points wide: 0 none.
    pub fn outlined(mut self, width: u8) -> Self {
        self.outline = width.min(Look::OUTLINE_MOST);
        self
    }

    /// Its shape painted in `bar_rect`, its trough and fill the colours
    /// given, and what lies over it: as a vessel, when it is an orb that is
    /// one; else its track, fill, overlay and kit. Whether the fill covers
    /// the middle.
    fn painted(
        &self,
        painter: &egui::Painter,
        bar_rect: egui::Rect,
        (trough, fill): (Color32, Color32),
    ) -> bool {
        let share = self
            .value
            .map_or(0.0, |amount| shape::share(amount.percent));
        if let (Some(vessel), Fills::Orb) = (&self.vessel, self.fills) {
            let frame = shape::frame(self.fills, bar_rect);
            return vessel::paint(painter, frame, share, vessel, fill);
        }
        let paint = shape::Paint {
            trough,
            fill,
            background: self.glassed(painter.ctx()),
            track: self.track,
            kit: self.kit,
            fill_image: self.fill_image,
            ring: f32::from(self.ring) / 100.0,
        };
        let covered = shape::paint(painter, self.fills, bar_rect, share, &paint);
        self.dressed(painter, bar_rect, paint.ring);
        covered
    }

    /// Its overlay and its kit over the fill in `bar_rect`, those it has.
    fn dressed(&self, painter: &egui::Painter, bar_rect: egui::Rect, ring: f32) {
        let frame = shape::frame(self.fills, bar_rect);
        if let Some(overlay) = self.overlay {
            overlay.paint(painter, frame);
        }
        if let Some(kit) = &self.kit {
            shape::kit(painter, self.fills, frame, kit, ring);
        }
        if let (Some(emblem), Fills::Panel) = (self.emblem, self.fills) {
            let side = frame.width().min(frame.height());
            let square = Rect::from_center_size(frame.center(), Vec2::splat(side));
            let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(emblem, square, whole, Color32::WHITE);
        }
    }

    /// Its background: as given, or, for an orb with none chosen, the
    /// glass Hydra ships.
    fn glassed(&self, ctx: &egui::Context) -> Option<Background> {
        self.background
            .or_else(|| (self.fills == Fills::Orb).then(|| Background::Whole(orb_glass(ctx))))
    }

    /// An image the fill uncovers as it fills, in the fill's colour, of
    /// `size` pixels: a ring's or a bar's is a strip, wrapped round or laid
    /// along it at its own scale, so its size says how far one goes.
    pub fn fill_image(mut self, image: egui::TextureId, size: Vec2) -> Self {
        self.fill_image = Some((image, size));
        self
    }

    /// Sized to what `ui` has left, its text outside it counted: as wide and
    /// as tall as the room, across or upright, so the space it is given is its
    /// shape: a bar filling across and made taller grows taller.
    pub fn fitted(mut self, ui: &egui::Ui) -> Self {
        let room = ui.available_size();
        // Beside it, all its words; above a panel, those that name it.
        let words = if self.place == Place::Corner {
            self.parts().0
        } else {
            self.words()
        };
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
            Place::Above | Place::Below | Place::Corner => Vec2::new(room.x, room.y - text.y),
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

    /// A panel's emblem: drawn square over its middle, as wide as its
    /// shorter side, in its own colours, whatever the panel holds.
    pub fn emblem(mut self, emblem: egui::TextureId) -> Self {
        self.emblem = Some(emblem);
        self
    }

    /// An orb drawn as a vessel: its inside under its picture, filled to
    /// the level its mask's area says, and no glass.
    pub fn vessel(mut self, vessel: Vessel) -> Self {
        self.vessel = Some(vessel);
        self
    }

    /// A kit over a ring or a bar: its rails and caps over the fill, which
    /// keeps to the channel between them.
    pub fn kit(mut self, kit: Kit) -> Self {
        self.kit = Some(kit);
        self
    }

    /// The words, in order, joined by spaces; empty for none.
    #[must_use]
    pub fn words(&self) -> String {
        let said = self.said();
        match self.end.filter(|end| !end.is_empty()) {
            Some(end) if said.is_empty() => end.to_owned(),
            Some(end) => format!("{said} {end}"),
            None => said,
        }
    }

    /// Its words but its [`Self::end`]: what names it and what measures it.
    fn said(&self) -> String {
        let (named, measured) = self.parts();
        [named, measured]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The words in two: what names it, its label and the game's word for
    /// its state; and what measures it, its numbers and its percent.
    fn parts(&self) -> (String, String) {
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
        let named = parts.join(" ");
        let mut parts = Vec::new();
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
        (named, parts.join(" "))
    }

    fn bar_size(&self) -> Vec2 {
        self.size.unwrap_or(match self.fills {
            Fills::Right | Fills::Left => Vec2::new(72.0, 18.0),
            Fills::Up | Fills::Down => Vec2::new(18.0, 72.0),
            Fills::Orb | Fills::Ring => Vec2::splat(48.0),
            Fills::Panel => Vec2::new(56.0, 72.0),
        })
    }
}

impl egui::Widget for Bar<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let words = self.words();
        let (beside, corner) = self.texts(ui);
        let bar = self.bar_size();
        let text = beside.as_ref().map_or(Vec2::ZERO, |galley| galley.size());
        let outside = beside.is_some() && self.place != Place::Inside;
        let total = match self.place {
            Place::Above | Place::Below | Place::Corner if outside => {
                Vec2::new(bar.x.max(text.x), bar.y + GAP + text.y)
            }
            Place::Left | Place::Right if outside => {
                Vec2::new(text.x + GAP + bar.x, bar.y.max(text.y))
            }
            _ => bar,
        };
        let (rect, response) = ui.allocate_exact_size(total, Sense::hover());
        let bar_rect = match self.place {
            Place::Above | Place::Corner if outside => {
                Align2::CENTER_BOTTOM.align_size_within_rect(bar, rect)
            }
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
        let (trough, ground) = (visuals.extreme_bg_color, visuals.text_color());
        let fill = self.fill.unwrap_or(visuals.selection.bg_fill);
        let painter = ui.painter();
        let covered = self.painted(painter, bar_rect, (trough, fill));
        if let Some(galley) = beside {
            if outside {
                let anchor = match self.place {
                    Place::Above | Place::Corner => Align2::CENTER_TOP,
                    Place::Below => Align2::CENTER_BOTTOM,
                    Place::Left => Align2::LEFT_CENTER,
                    _ => Align2::RIGHT_CENTER,
                };
                let at = anchor.align_size_within_rect(galley.size(), rect).min;
                self.write(painter, galley, at, (None, ground));
            } else {
                let at = Align2::CENTER_CENTER
                    .align_size_within_rect(galley.size(), bar_rect)
                    .min;
                let behind = if covered { fill } else { trough };
                self.write(painter, galley, at, (Some(behind), ground));
            }
        }
        if let Some(galley) = corner {
            let inner = bar_rect.shrink(CORNER_INSET);
            let at = Align2::RIGHT_BOTTOM
                .align_size_within_rect(galley.size(), inner)
                .min;
            let behind = self.behind(bar_rect, inner.right_bottom(), (trough, fill));
            self.write(painter, galley, at, (Some(behind), ground));
        }
        if let Some(end) = self.end.filter(|_| self.place != Place::Hidden) {
            self.ends(ui, bar_rect, end, (trough, fill, ground));
        }
        response
    }
}

/// How far in from a bar's edge its corner words sit.
const CORNER_INSET: f32 = 3.0;

impl Bar<'_> {
    /// Its words laid out: those beside it or over it, as its place says;
    /// and, for [`Place::Corner`], its measures apart, for its corner.
    fn texts(&self, ui: &egui::Ui) -> (Option<Arc<Galley>>, Option<Arc<Galley>>) {
        // Words at its ends are laid out by `ends`, over it.
        if self.end.is_some() {
            return (None, None);
        }
        let lay = |text: String| {
            (!text.is_empty()).then(|| {
                ui.painter().layout_no_wrap(
                    text,
                    egui::TextStyle::Body.resolve(ui.style()),
                    Color32::PLACEHOLDER,
                )
            })
        };
        match self.place {
            Place::Hidden => (None, None),
            Place::Corner => {
                let (named, measured) = self.parts();
                (lay(named), lay(measured))
            }
            _ => (lay(self.words()), None),
        }
    }

    /// Its words over its left end, cut short with an ellipsis before they
    /// reach `end`, and `end` over its right in figures of one width; each
    /// readable on what lies behind it, the bar's `trough` or `fill`.
    fn ends(
        &self,
        ui: &egui::Ui,
        bar_rect: Rect,
        end: &str,
        (trough, fill, ground): (Color32, Color32, Color32),
    ) {
        let painter = ui.painter();
        let body = egui::TextStyle::Body.resolve(ui.style());
        let figures = egui::FontId::monospace(body.size);
        let inner = bar_rect.shrink2(Vec2::new(CORNER_INSET, 0.0));
        let end = painter.layout_no_wrap(end.to_owned(), figures, Color32::PLACEHOLDER);
        let end_at = Align2::RIGHT_CENTER.align_size_within_rect(end.size(), inner);
        let mut job =
            egui::text::LayoutJob::simple_singleline(self.said(), body, Color32::PLACEHOLDER);
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (end_at.min.x - GAP - inner.min.x).max(0.0),
        );
        let named = painter.layout_job(job);
        let named_at = Align2::LEFT_CENTER.align_size_within_rect(named.size(), inner);
        let behind = |at: Rect| self.behind(bar_rect, at.center(), (trough, fill));
        let over = behind(named_at);
        self.write(painter, named, named_at.min, (Some(over), ground));
        let over = behind(end_at);
        self.write(painter, end, end_at.min, (Some(over), ground));
    }

    /// What lies behind the point `at` of the bar drawn in `bar_rect`: its
    /// fill where the fill reaches, else its trough.
    fn behind(
        &self,
        bar_rect: Rect,
        at: egui::Pos2,
        (trough, fill): (Color32, Color32),
    ) -> Color32 {
        let share = self
            .value
            .map_or(0.0, |amount| shape::share(amount.percent));
        let frame = shape::frame(self.fills, bar_rect);
        if share > 0.0 && shape::filled(frame, self.fills, share).contains(at) {
            fill
        } else {
            trough
        }
    }

    /// `galley` painted at `at`: beside the bar (`over` none) in its words'
    /// colour or the window's `ground` text colour, outlined only when an
    /// outline's colour was chosen; or over the bar, readable on `over`,
    /// outlined in the other colour so it reads where the fill's edge runs
    /// through it.
    fn write(
        &self,
        painter: &egui::Painter,
        galley: Arc<Galley>,
        at: egui::Pos2,
        (over, ground): (Option<Color32>, Color32),
    ) {
        let (color, outline) = match over {
            None => (self.text_color.unwrap_or(ground), self.outline_color),
            Some(behind) => {
                let color = self.text_color.unwrap_or_else(|| readable_on(behind));
                let outline = self.outline_color.unwrap_or_else(|| readable_on(color));
                (color, Some(outline))
            }
        };
        if let Some(outline) = outline {
            for offset in outline_offsets(self.outline) {
                painter.galley(at + offset, galley.clone(), outline);
            }
        }
        painter.galley(at, galley, color);
    }
}

/// The glass every orb wears until the player chooses another: deep
/// smoked, in the orbs' shared layout.
const ORB_GLASS: (&str, &[u8]) = (
    "built-in:orb_background",
    include_bytes!("../assets/orb_background.png"),
);

/// The glass Hydra ships, as a texture.
pub(crate) fn orb_glass(ctx: &egui::Context) -> egui::TextureId {
    crate::pictures::built_in(ctx, ORB_GLASS).id()
}

mod overlay;
mod shape;
pub mod stack;
pub mod vessel;

pub use overlay::{Kit, Overlay, Picture};
pub use vessel::Vessel;

#[cfg(test)]
mod tests;
