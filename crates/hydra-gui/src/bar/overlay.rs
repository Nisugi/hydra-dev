//! Art laid over a bar, after its fill and before its text: a whole image
//! stretched, or a frame, a nine-slice; or a kit ([`Kit`]), rails along a
//! bar or round a ring with caps at a bar's ends, the fill kept to the
//! channel between the rails.

use egui::{Color32, Rect, Vec2};

/// A picture of `size` pixels, as a texture.
pub type Picture = (egui::TextureId, Vec2);

/// A bar or ring overlay kit: looping rails, and a cap for each end of a
/// bar, drawn at the scale the bar's thickness makes of the kit's height.
/// The fill and its track keep to the channel: `rail` pixels in from each
/// long side and, on a bar, `cap` pixels in from each end, at that scale.
/// A cap picture may be wider than `cap`: its ornament reaches over the
/// channel. A ring has no caps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kit {
    /// The rails, read so they repeat: along a bar, or round a ring with
    /// their top rail outside.
    pub rails: Picture,
    /// The cap at a bar's left end (its foot, upright).
    pub cap_left: Picture,
    /// The cap at a bar's right end (its head, upright).
    pub cap_right: Picture,
    /// How far in from each long side the channel starts, in the kit's
    /// pixels.
    pub rail: f32,
    /// How far in from each end of a bar the channel starts, in the kit's
    /// pixels.
    pub cap: f32,
}

impl Kit {
    /// What one of the kit's pixels is in points on a bar `thickness`
    /// points across: the kit is drawn at its height.
    #[must_use]
    pub fn scale(&self, thickness: f32) -> f32 {
        thickness / self.rails.1.y.max(1.0)
    }
}

/// Art laid over a bar: a texture of `size` pixels, stretched whole, or
/// framed -- a nine-slice, whose corners keep their size and whose edges
/// stretch only along the bar, with the centre left clear so the fill shows
/// through, as a skin's frame lies over a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overlay {
    texture: egui::TextureId,
    size: Vec2,
    /// Border widths in the texture's pixels, top, right, bottom, left; `None`
    /// for the whole image stretched.
    insets: Option<[f32; 4]>,
}

impl Overlay {
    /// The whole image, stretched over the bar: a gloss, a texture.
    #[must_use]
    pub fn stretched(texture: egui::TextureId, size: Vec2) -> Self {
        Self {
            texture,
            size,
            insets: None,
        }
    }

    /// A frame: `insets` pixels of each edge -- top, right, bottom, left --
    /// are border, drawn at their own size; the middle is left clear.
    #[must_use]
    pub fn framed(texture: egui::TextureId, size: Vec2, insets: [f32; 4]) -> Self {
        Self {
            texture,
            size,
            insets: Some(insets),
        }
    }

    pub(super) fn paint(&self, painter: &egui::Painter, bar: Rect) {
        let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let patches = match self.insets {
            None => vec![(bar, whole)],
            Some(insets) => nine_slice(self.size, insets, bar),
        };
        for (dest, uv) in patches {
            painter.image(self.texture, dest, uv, Color32::WHITE);
        }
    }
}

/// The eight border patches of a nine-slice over `rect`, each as a
/// destination and the part of the texture it shows. Insets too
/// wide for `rect` shrink in proportion, so opposite borders never overlap.
pub(super) fn nine_slice(texture: Vec2, insets: [f32; 4], rect: Rect) -> Vec<(Rect, Rect)> {
    if texture.x <= 0.0 || texture.y <= 0.0 || !rect.is_positive() {
        return Vec::new();
    }
    let [top, right, bottom, left] = insets.map(|inset| inset.max(0.0));
    let shrink = |a: f32, b: f32, room: f32| {
        if a + b > room {
            let by = room / (a + b);
            (a * by, b * by)
        } else {
            (a, b)
        }
    };
    let (dt, db) = shrink(top, bottom, rect.height());
    let (dl, dr) = shrink(left, right, rect.width());
    let dx = [rect.min.x, rect.min.x + dl, rect.max.x - dr, rect.max.x];
    let dy = [rect.min.y, rect.min.y + dt, rect.max.y - db, rect.max.y];
    let ux = [
        0.0,
        (left / texture.x).min(1.0),
        1.0 - (right / texture.x).min(1.0),
        1.0,
    ];
    let uy = [
        0.0,
        (top / texture.y).min(1.0),
        1.0 - (bottom / texture.y).min(1.0),
        1.0,
    ];
    let mut patches = Vec::with_capacity(8);
    for row in 0..3 {
        for col in 0..3 {
            if row == 1 && col == 1 {
                continue;
            }
            let dest = Rect::from_min_max(
                egui::pos2(dx[col], dy[row]),
                egui::pos2(dx[col + 1], dy[row + 1]),
            );
            let uv = Rect::from_min_max(
                egui::pos2(ux[col], uy[row]),
                egui::pos2(ux[col + 1], uy[row + 1]),
            );
            if dest.width() > 0.0 && dest.height() > 0.0 && uv.width() > 0.0 && uv.height() > 0.0 {
                patches.push((dest, uv));
            }
        }
    }
    patches
}
