//! The command wheel: a ring of slices held open with a button, one aimed
//! with a stick and fired.
//!
//! **The file.** The default wheel is `[[controller_wheel]]`, each entry a
//! slice; a named one `[[controller_wheels.<name>]]`, opened by a button
//! bound to `controller_wheel:<name>`; `[controller_wheels_meta.<name>]`
//! (`default` for the default wheel) gives a wheel the stick that aims it
//! and the angle its first slice sits at. A slice has a label and a
//! command, or `slices` of its own: a folder, opened by aiming at it. It
//! may have a colour, a width in degrees (`span`), a floor the stick must
//! be pushed past to aim it (`inner`, a percent), and how it fires
//! (`fire_type`: `release`, `edge`, `retract`, or `none` for a slice that
//! only holds its place).
//!
//! **The ring.** Slices with a width take it, at least [`MIN_SPAN`]; the
//! rest share what is left; and the whole is scaled to close at 360. The
//! first slice is centred straight up, or at the wheel's `start`, and the
//! rest follow clockwise. Inside a folder a Back slice is added last, and
//! the ring turned so Back sits where `back_slice` says (down, unless it
//! says otherwise or `none`); a folder with a slice of its own marked
//! `back` is used as it is. A folder's own `start` turns its ring, and only
//! its, that much further: the wheel's turn is the top ring's alone.
//!
//! **Aiming.** The slice under the stick, past its floor, is the
//! candidate. Held on it [`Timing::aim_ms`] a leaf is committed; held on a
//! folder or Back [`Timing::nav_ms`] the wheel goes into it or up out of
//! it, and the stick must come back to the middle before anything is aimed
//! again. A leaf fires as its fire type says: `release`, the committed one
//! when the wheel's button is let go; `edge`, the moment the stick is
//! pushed past [`Timing::edge_threshold`], with no wait; `retract`, once
//! committed, when the stick is drawn back [`Timing::retract_delta`] from
//! the furthest it reached. The stick back in the middle before the
//! release fires nothing.

use std::collections::BTreeMap;
use std::time::Instant;

/// The narrowest a slice is laid out.
pub const MIN_SPAN: f32 = 30.0;

/// The wheel bound with no name.
pub const DEFAULT: &str = "default";

/// The wheel of the room's ways out, made as it opens.
pub const PORTALS: &str = "portals";

/// One slice of a wheel.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Slice {
    /// What it shows.
    pub label: String,
    /// What it sends; empty for a folder.
    #[serde(default)]
    pub command: String,
    /// A tint, `#rrggbb`: faint at rest, strong while aimed.
    #[serde(default)]
    pub color: Option<String>,
    /// Its width in degrees; none, a share of what is left.
    #[serde(default)]
    pub span: Option<f32>,
    /// How far, in percent, the stick is pushed before it can be aimed.
    #[serde(default)]
    pub inner: Option<u8>,
    /// Its own slices: a folder.
    #[serde(default)]
    pub slices: Vec<Slice>,
    /// A folder's own turn, in degrees clockwise, on top of where its ring
    /// is placed; none, 0.
    #[serde(default)]
    pub start: Option<f32>,
    /// Aimed, it goes up out of the folder.
    #[serde(default)]
    pub back: bool,
    /// How it fires: `release`, `edge`, `retract`, or `none`.
    #[serde(default)]
    pub fire_type: Option<String>,
    /// Its command is one of Hydra's own, sent with the command symbol
    /// before it: the portals wheel's `go2` for a scripted way.
    #[serde(skip)]
    pub hydra: bool,
}

impl Slice {
    /// A folder: it has slices of its own.
    #[must_use]
    pub fn is_folder(&self) -> bool {
        !self.slices.is_empty()
    }

    /// One that only holds its place.
    #[must_use]
    pub fn is_none_type(&self) -> bool {
        self.fire_type.as_deref() == Some("none")
    }
}

/// A wheel's own settings.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Meta {
    /// The stick that aims it, `left` or `right`; none, the one that does
    /// not walk.
    #[serde(default)]
    pub stick: Option<String>,
    /// Where its first slice sits, in degrees from straight up, clockwise.
    #[serde(default)]
    pub start: Option<f32>,
}

/// The wheels a controller file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wheels {
    /// Each by name, the default as [`DEFAULT`].
    pub rings: BTreeMap<String, Vec<Slice>>,
    /// Each wheel's own settings, by name; a wheel without any uses Hydra's.
    pub meta: BTreeMap<String, Meta>,
}

impl Wheels {
    /// The wheels in `table`, and what is wrong with them.
    pub fn read(table: &toml::Table) -> (Self, Vec<String>) {
        let mut wheels = Self::default();
        let mut problems = Vec::new();
        let mut ring = |name: &str, value: &toml::Value| match value.clone().try_into() {
            Ok(slices) => {
                wheels.rings.insert(name.to_owned(), slices);
            }
            Err(why) => problems.push(format!("the {name} wheel: {}", why.message())),
        };
        if let Some(value) = table.get("controller_wheel") {
            ring(DEFAULT, value);
        }
        if let Some(named) = table
            .get("controller_wheels")
            .and_then(toml::Value::as_table)
        {
            for (name, value) in named {
                // [[controller_wheel]] wins over a [controller_wheels.default].
                if name != DEFAULT || !table.contains_key("controller_wheel") {
                    ring(name, value);
                }
            }
        }
        if let Some(meta) = table
            .get("controller_wheels_meta")
            .and_then(toml::Value::as_table)
        {
            for (name, value) in meta {
                match value.clone().try_into() {
                    Ok(read) => {
                        wheels.meta.insert(name.clone(), read);
                    }
                    Err(why) => {
                        problems.push(format!("the {name} wheel's settings: {}", why.message()));
                    }
                }
            }
        }
        (wheels, problems)
    }

    /// `own`'s wheels over these, name by name.
    pub fn over(&mut self, own: &Self) {
        self.rings.extend(
            own.rings
                .iter()
                .map(|(name, ring)| (name.clone(), ring.clone())),
        );
        self.meta.extend(
            own.meta
                .iter()
                .map(|(name, meta)| (name.clone(), meta.clone())),
        );
    }

    /// The slices of wheel `name` at the folder `path`.
    #[must_use]
    pub fn level(&self, name: &str, path: &[usize]) -> Option<&[Slice]> {
        let mut level = self.rings.get(name)?.as_slice();
        for at in path {
            level = &level.get(*at)?.slices;
        }
        Some(level)
    }

    /// The turn of the ring at `path` of wheel `name`: the wheel's own at
    /// the top, the folder's own inside one, each the others' none of.
    #[must_use]
    pub fn start_of(&self, name: &str, path: &[usize]) -> f32 {
        match path.split_last() {
            None => self.meta.get(name).and_then(|meta| meta.start),
            Some((at, above)) => self
                .level(name, above)
                .and_then(|ring| ring.get(*at))
                .and_then(|folder| folder.start),
        }
        .unwrap_or(0.0)
    }
}

/// How a committed leaf fires.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FireMode {
    /// When the wheel's button is let go.
    #[default]
    Release,
    /// The moment the stick is pushed far enough, with no wait.
    Edge,
    /// Once committed, when the stick is drawn back from its furthest.
    Retract,
}

impl FireMode {
    /// As written; anything else is [`Self::Release`], so a slip never
    /// leaves a wheel that cannot fire.
    #[must_use]
    pub fn named(name: &str) -> Self {
        match name {
            "edge" => Self::Edge,
            "retract" => Self::Retract,
            _ => Self::Release,
        }
    }
}

/// How `slice` fires: its own fire type, else `default`; none for one that
/// only holds its place.
fn fire_mode(slice: &Slice, default: FireMode) -> Option<FireMode> {
    match slice.fire_type.as_deref() {
        Some("none") => None,
        Some(named) => Some(FireMode::named(named)),
        None => Some(default),
    }
}

/// One slice's place on the ring, in degrees from straight up, clockwise:
/// its leading edge and its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    /// Its leading edge.
    pub start: f32,
    /// Its width.
    pub span: f32,
}

impl Seat {
    /// The middle of its arc.
    #[must_use]
    pub fn centre(self) -> f32 {
        self.start + self.span / 2.0
    }
}

/// The widths `spans` ask for, none a share of what is left, laid out as
/// abutting seats closing at 360, the first centred at `start`.
#[must_use]
pub fn lay_out(spans: &[Option<f32>], start: f32) -> Vec<Seat> {
    let count = spans.len();
    if count == 0 {
        return Vec::new();
    }
    let explicit: Vec<Option<f32>> = spans
        .iter()
        .map(|span| span.map(|width| width.max(MIN_SPAN)))
        .collect();
    let taken: f32 = explicit.iter().flatten().sum();
    let free = explicit.iter().filter(|span| span.is_none()).count();
    #[expect(clippy::cast_precision_loss, reason = "a few slices")]
    let share = if free > 0 {
        ((360.0 - taken) / free as f32).max(0.0)
    } else {
        0.0
    };
    let mut widths: Vec<f32> = explicit.iter().map(|span| span.unwrap_or(share)).collect();
    let total: f32 = widths.iter().sum();
    if total <= f32::EPSILON {
        #[expect(clippy::cast_precision_loss, reason = "a few slices")]
        let even = 360.0 / count as f32;
        widths = vec![even; count];
    } else if (total - 360.0).abs() > 1e-3 {
        let scale = 360.0 / total;
        for width in &mut widths {
            *width *= scale;
        }
    }
    let mut edge = start - widths[0] / 2.0;
    widths
        .into_iter()
        .map(|span| {
            let seat = Seat { start: edge, span };
            edge += span;
            seat
        })
        .collect()
}

/// The seat whose arc the stick at `(x, y)` (y up) points into, whatever
/// how far out; none with no seats.
#[must_use]
pub fn seat_at_angle(x: f32, y: f32, seats: &[Seat]) -> Option<usize> {
    let first = seats.first()?;
    let rel = (x.atan2(y).to_degrees() - first.start).rem_euclid(360.0);
    let mut reached = 0.0;
    for (at, seat) in seats.iter().enumerate() {
        reached += seat.span;
        if rel < reached {
            return Some(at);
        }
    }
    Some(seats.len() - 1)
}

/// The angle, from straight up and clockwise, of a side of the screen.
fn anchor(side: &str) -> f32 {
    match side {
        "up" => 0.0,
        "up-right" => 45.0,
        "right" => 90.0,
        "down-right" => 135.0,
        "left" => 270.0,
        "up-left" => 315.0,
        "down-left" => 225.0,
        _ => 180.0,
    }
}

/// The smallest gap between two angles, 0 to 180.
#[cfg(test)]
#[must_use]
pub fn gap(a: f32, b: f32) -> f32 {
    let between = (a - b).rem_euclid(360.0);
    between.min(360.0 - between)
}

/// What Back's slice sends: nothing a game would.
const BACK: &str = "\u{0}back";

/// A Back slice: one marked so, or the one added inside a folder.
fn is_back(slice: &Slice) -> bool {
    slice.back || slice.command == BACK
}

/// What a ring shows at a place: a real slice, by its place among them,
/// or the Back added inside a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A real slice, by its place among them.
    Real(usize),
    /// The Back added inside a folder.
    Back,
}

impl Place {
    /// The real slice's place; none for the added Back.
    #[cfg(test)]
    #[must_use]
    pub fn real(self) -> Option<usize> {
        match self {
            Self::Real(at) => Some(at),
            Self::Back => None,
        }
    }
}

/// A ring as it is shown: its slices, Back added inside a folder, each
/// slice's place among the real ones (none for the added Back), and the
/// seats.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The slices shown, Back among them inside a folder.
    pub slices: Vec<Slice>,
    real: Vec<Option<usize>>,
    /// Each slice's place on the ring, in the slices' order.
    pub seats: Vec<Seat>,
}

impl View {
    /// The ring of `real` slices, turned by `start`, its own turn ([`Wheels::start_of`]):
    /// at the top, laid out from it; in a folder (`in_folder`), with Back
    /// added last and the ring turned so it sits toward `back_side`, unless
    /// that is `none` or a slice is marked `back` already, and then turned
    /// by `start` further.
    #[must_use]
    pub fn build(real: &[Slice], in_folder: bool, back_side: &str, start: f32) -> Self {
        let spans: Vec<Option<f32>> = real.iter().map(|slice| slice.span).collect();
        if !in_folder || back_side == "none" || real.iter().any(|slice| slice.back) {
            return Self {
                slices: real.to_vec(),
                real: (0..real.len()).map(Some).collect(),
                seats: lay_out(&spans, start),
            };
        }
        let mut slices = real.to_vec();
        slices.push(Slice {
            label: "< Back".to_owned(),
            command: BACK.to_owned(),
            ..Slice::default()
        });
        let mut indexes: Vec<Option<usize>> = (0..real.len()).map(Some).collect();
        indexes.push(None);
        let mut spans = spans;
        spans.push(None);
        let unturned = lay_out(&spans, 0.0);
        let turn = anchor(back_side) - unturned[slices.len() - 1].centre() + start;
        Self {
            slices,
            real: indexes,
            seats: lay_out(&spans, turn),
        }
    }

    /// What is shown at `shown`: a real slice, by its place, or the added
    /// Back.
    #[must_use]
    pub fn real(&self, shown: usize) -> Option<Place> {
        self.real
            .get(shown)
            .map(|real| real.map_or(Place::Back, Place::Real))
    }

    /// The seat under the stick at `(x, y)`, past its slice's floor (its
    /// own `inner`, else `deadzone`); none for a slice that only holds its
    /// place.
    fn seat_at(&self, x: f32, y: f32, deadzone: f32) -> Option<usize> {
        let seat = seat_at_angle(x, y, &self.seats)?;
        let slice = self.slices.get(seat);
        if slice.is_some_and(Slice::is_none_type) {
            return None;
        }
        let floor = slice
            .and_then(|slice| slice.inner)
            .map_or(deadzone, |inner| f32::from(inner) / 100.0);
        (x.hypot(y) >= floor).then_some(seat)
    }

    /// What the leaf shown at `shown` sends: none for Back, a folder, a
    /// slice that only holds its place, or one with nothing to send.
    #[must_use]
    pub fn leaf(&self, shown: usize) -> Option<&Slice> {
        if !matches!(self.real(shown), Some(Place::Real(_))) {
            return None;
        }
        let slice = self.slices.get(shown)?;
        let fires = !slice.is_folder()
            && !is_back(slice)
            && !slice.is_none_type()
            && !slice.command.is_empty();
        fires.then_some(slice)
    }

    fn is_back_seat(&self, shown: usize) -> bool {
        matches!(self.real(shown), Some(Place::Back)) || self.slices.get(shown).is_some_and(is_back)
    }
}

/// The feel the wheel is aimed with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// How far out, 0 to 1, the stick is pushed before a slice is aimed.
    pub deadzone: f32,
    /// Milliseconds on a leaf before it is committed.
    pub aim_ms: u128,
    /// On a folder or Back before the wheel goes into it or out.
    pub nav_ms: u128,
    /// How a leaf with no fire type of its own fires.
    pub fire_mode: FireMode,
    /// How far out, 0 to 1, an edge leaf fires.
    pub edge_threshold: f32,
    /// How far back from its furthest, 0 to 1, a retract leaf fires.
    pub retract_delta: f32,
}

/// A wheel open: which, the folders gone into, and what is aimed.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    /// The wheel's name.
    pub name: String,
    /// The folders gone into, by their real places.
    pub path: Vec<usize>,
    /// The slice shown committed: what a release fires.
    pub aimed: Option<usize>,
    /// The slice shown under the stick, and since when.
    candidate: Option<usize>,
    since: Option<Instant>,
    /// Nothing is aimed until the stick is back in the middle: after the
    /// wheel went into a folder or out, or a fire.
    rearm: bool,
    /// How far out the stick has been since the leaf was committed.
    peak: f32,
}

impl Open {
    /// The wheel `name` opened; `spent`, nothing aimed until the stick is
    /// back in the middle.
    #[must_use]
    pub fn new(name: &str, spent: bool) -> Self {
        Self {
            name: name.to_owned(),
            path: Vec::new(),
            aimed: None,
            candidate: None,
            since: None,
            rearm: spent,
            peak: 0.0,
        }
    }

    /// Gone up out of a folder: whether there was one.
    pub fn up(&mut self) -> bool {
        if self.path.pop().is_none() {
            return false;
        }
        self.settled();
        true
    }

    fn settled(&mut self) {
        self.aimed = None;
        self.candidate = None;
        self.since = None;
        self.rearm = true;
        self.peak = 0.0;
    }

    /// The stick at `(x, y)` at `now`, over `view`: a folder or Back gone
    /// into or out of, a leaf committed; the leaf shown that fires now,
    /// for an edge or retract one.
    pub fn aim(
        &mut self,
        view: &View,
        timing: &Timing,
        (x, y): (f32, f32),
        now: Instant,
    ) -> Option<usize> {
        let magnitude = x.hypot(y);
        let candidate = view.seat_at(x, y, timing.deadzone);
        let centred = candidate.is_none();
        self.rearm &= !centred;
        if self.candidate != candidate {
            self.candidate = candidate;
            self.since = Some(now);
            self.aimed = None;
            self.peak = 0.0;
        }
        if self.rearm {
            return None;
        }
        let shown = candidate?;
        let dwelt = self
            .since
            .map_or(0, |since| now.saturating_duration_since(since).as_millis());
        if view.is_back_seat(shown) {
            if dwelt >= timing.nav_ms {
                self.path.pop();
                self.settled();
            }
            return None;
        }
        let Some(Place::Real(real)) = view.real(shown) else {
            return None;
        };
        let slice = view.slices.get(shown)?;
        if slice.is_folder() {
            if dwelt >= timing.nav_ms {
                self.path.push(real);
                self.settled();
            }
            return None;
        }
        match fire_mode(slice, timing.fire_mode)? {
            FireMode::Edge => (magnitude >= timing.edge_threshold).then_some(shown),
            FireMode::Retract => {
                if dwelt < timing.aim_ms {
                    return None;
                }
                if self.aimed != Some(shown) {
                    self.aimed = Some(shown);
                    self.peak = magnitude;
                }
                self.peak = self.peak.max(magnitude);
                (magnitude <= self.peak - timing.retract_delta + 1e-4).then_some(shown)
            }
            FireMode::Release => {
                if dwelt >= timing.aim_ms {
                    self.aimed = Some(shown);
                }
                None
            }
        }
    }

    /// South, while the wheel is open: on what the stick is over now, with
    /// no wait -- a leaf fired, a folder gone into, Back gone up out of.
    /// The leaf shown that fires.
    pub fn south(&mut self, view: &View) -> Option<usize> {
        let shown = self.candidate.or(self.aimed)?;
        if view.is_back_seat(shown) {
            self.up();
            return None;
        }
        let Some(Place::Real(real)) = view.real(shown) else {
            return None;
        };
        let slice = view.slices.get(shown)?;
        if slice.is_folder() {
            self.path.push(real);
            self.settled();
            return None;
        }
        view.leaf(shown).map(|_| shown)
    }
}

#[cfg(test)]
mod tests;
