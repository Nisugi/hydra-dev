//! The vitals stack: a spirit orb in the centre, with health, mana and
//! stamina rings round it, stacked outward, Hydra sizing and centring them
//! in the square it is given. Fills and tracks only: no rims, no kits, no
//! words inside, so the rings read at a glance; the words are said to a
//! screen reader.
//!
//! Everything is measured in the orb's own units, its liquid [`LIQUID`]
//! across: each ring's band [`BAND`] wide, with [`GAP`] between the orb's
//! square and the first ring and between one ring and the next.

use egui::{Color32, Rect, Vec2};

use super::shape::{self, LIQUID as LIQUID_SHARE, Paint};
use super::{Amount, Background, Fills, Track};

/// The orb's liquid across, in the stack's units.
const LIQUID: f32 = 904.0;
/// A ring's band, across.
const BAND: f32 = 160.0;
/// Between the orb's square and the first ring, and between rings.
const GAP: f32 = 40.0;
/// How many rings round the orb.
const RINGS: usize = 3;

/// One of the stack's four: how full, and its colour.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// The vital, as the game gave it; none, and it draws empty.
    pub amount: Option<Amount>,
    /// Its fill's colour.
    pub color: Color32,
}

/// The stack's art, shared by its rings: a fill strip, a strip background,
/// and the track drawn with neither.
#[derive(Clone, Copy, Debug)]
pub struct Art {
    /// The rings' fill strip, read so it repeats.
    pub fill: Option<(egui::TextureId, Vec2)>,
    /// The rings' track from a pack.
    pub background: Option<Background>,
    /// What the rings show under their fill with no background.
    pub track: Track,
    /// The orb's glass.
    pub glass: egui::TextureId,
}

/// The stack as drawn: the spirit orb in the centre and, outward, the
/// health, mana and stamina rings.
pub struct Stack {
    /// Spirit, the orb.
    pub spirit: Part,
    /// Health, mana and stamina, the rings from the orb out.
    pub rings: [Part; RINGS],
    /// What they draw with.
    pub art: Art,
}

/// The stack's radius in its units: the orb's square to its edge, then
/// each ring and the gap before it.
#[allow(clippy::cast_precision_loss)]
const fn reach() -> f32 {
    LIQUID / LIQUID_SHARE / 2.0 + (GAP + BAND) * RINGS as f32
}

impl Stack {
    /// The square the stack fills in `area`: the largest centred in it.
    #[must_use]
    pub fn square(area: Rect) -> Rect {
        Rect::from_center_size(area.center(), Vec2::splat(area.width().min(area.height())))
    }

    /// Each ring's square and band, from the orb out, in `square`: the
    /// band as a share of the ring's radius, which the ring painter takes.
    fn rings_in(square: Rect) -> [(Rect, f32); RINGS] {
        let unit = square.width() / 2.0 / reach();
        let orb_edge = LIQUID / LIQUID_SHARE / 2.0;
        let mut rings = [(Rect::NOTHING, 0.0); RINGS];
        for (at, ring) in rings.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let outer = orb_edge + (GAP + BAND) * (at as f32 + 1.0);
            *ring = (
                Rect::from_center_size(square.center(), Vec2::splat(outer * 2.0 * unit)),
                BAND / outer,
            );
        }
        rings
    }

    /// The orb's square in `square`.
    fn orb_in(square: Rect) -> Rect {
        let unit = square.width() / 2.0 / reach();
        Rect::from_center_size(square.center(), Vec2::splat(LIQUID / LIQUID_SHARE * unit))
    }

    /// Paint it in `area`, centred.
    pub fn paint(&self, painter: &egui::Painter, area: Rect) {
        let square = Self::square(area);
        if !square.is_positive() {
            return;
        }
        let trough = painter.ctx().global_style().visuals.extreme_bg_color;
        let share = |part: &Part| {
            part.amount
                .map_or(0.0, |amount| shape::share(amount.percent))
        };
        let orb = Paint {
            trough,
            fill: self.spirit.color,
            background: Some(Background::Whole(self.art.glass)),
            track: Track::default(),
            kit: None,
            fill_image: None,
            ring: 0.0,
        };
        shape::paint(
            painter,
            Fills::Orb,
            Self::orb_in(square),
            share(&self.spirit),
            &orb,
        );
        for ((frame, band), part) in Self::rings_in(square).into_iter().zip(&self.rings) {
            let ring = Paint {
                trough,
                fill: part.color,
                background: self.art.background,
                track: self.art.track,
                kit: None,
                fill_image: self.art.fill,
                ring: band,
            };
            shape::paint(painter, Fills::Ring, frame, share(part), &ring);
        }
    }

    /// What it shows, for a screen reader: each vital's percent.
    #[must_use]
    pub fn words(&self) -> String {
        let say = |label: &str, part: &Part| match part.amount {
            Some(amount) => format!("{label} {}%", amount.percent),
            None => format!("{label} ?"),
        };
        [
            say("Sp", &self.spirit),
            say("HP", &self.rings[0]),
            say("MP", &self.rings[1]),
            say("SP", &self.rings[2]),
        ]
        .join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rings sit outside the orb with even gaps, each band the same
    /// width, the outermost reaching the square's edge.
    #[test]
    fn the_rings_stack_outward_with_even_gaps_to_the_edge() {
        let square = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::splat(400.0));
        let unit = 200.0 / reach();
        let orb = Stack::orb_in(square);
        assert!((orb.width() - LIQUID / LIQUID_SHARE * unit).abs() < 0.01);
        let rings = Stack::rings_in(square);
        let mut edge = orb.width() / 2.0;
        for (frame, band) in rings {
            let outer = frame.width() / 2.0;
            let inner = outer * (1.0 - band);
            assert!(
                (inner - edge - GAP * unit).abs() < 0.01,
                "a gap of {GAP} units"
            );
            assert!(
                (outer - inner - BAND * unit).abs() < 0.01,
                "a band of {BAND} units"
            );
            edge = outer;
        }
        assert!((edge - 200.0).abs() < 0.01, "to the square's edge");
    }
}
