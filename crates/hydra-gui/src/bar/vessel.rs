//! A vessel: an orb drawn as an hourglass, a flask or a lantern. The
//! vessel's picture lies on top; under it, its inside -- the fill seen
//! through the vessel's mask, the glass that shows -- faint as a ghost, and
//! below the level in the bar's colour. No glass goes under a vessel.
//!
//! The level is by **area over the mask**: the row where the mask's
//! coverage below it is the share asked of its whole, so the fill reads true
//! however the vessel narrows, and a low level is never hidden behind a
//! painted base, which the mask leaves out. The inside is one picture made
//! from the fill and the mask (`crate::pictures::vessel_inside`), its rows'
//! running coverage kept beside it.

use std::sync::Arc;

use egui::{Color32, Painter, Rect, TextureId, pos2};

/// A vessel ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Vessel {
    /// The vessel's picture, drawn whole on top.
    pub picture: TextureId,
    /// Its inside: the fill, grey, seen through the mask.
    pub inside: TextureId,
    /// The mask's coverage above each row, a share of its whole, from the
    /// top: one more than its rows, the first 0 and the last 1.
    pub rows: Arc<[f32]>,
}

/// How faint the inside's ghost is: white at this alpha, over the fill's
/// grey.
const GHOST: Color32 = Color32::from_rgba_premultiplied(70, 70, 70, 70);

/// The whole of a picture.
const WHOLE: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Where the level is for `share` full, as a share of the picture's height
/// from its top, over a mask whose running coverage is `rows`: the row
/// where what lies below holds `share` of the whole. Empty, the bottom;
/// full, the mask's top.
#[must_use]
pub fn level(rows: &[f32], share: f32) -> f32 {
    let tall = rows.len().saturating_sub(1);
    if tall == 0 {
        return 1.0;
    }
    let above = 1.0 - share.clamp(0.0, 1.0);
    // The first row edge whose coverage above passes what must stay above.
    let after = rows.partition_point(|covered| *covered <= above);
    if after == 0 {
        return 0.0;
    }
    if after > tall {
        return 1.0;
    }
    let (low, high) = (rows[after - 1], rows[after]);
    let within = if high > low {
        (above - low) / (high - low)
    } else {
        0.0
    };
    #[allow(clippy::cast_precision_loss)]
    let row = (after - 1) as f32;
    #[allow(clippy::cast_precision_loss)]
    let tall = tall as f32;
    (row + within) / tall
}

/// Paint `vessel` over `frame`, `share` full, its fill `color`. Whether the
/// fill covers the middle, where text inside sits.
pub(super) fn paint(
    painter: &Painter,
    frame: Rect,
    share: f32,
    vessel: &Vessel,
    color: Color32,
) -> bool {
    painter.image(vessel.inside, frame, WHOLE, GHOST);
    let top = level(&vessel.rows, share);
    if top < 1.0 {
        let part = Rect::from_min_max(
            pos2(frame.min.x, frame.min.y + frame.height() * top),
            frame.max,
        );
        let uv = Rect::from_min_max(pos2(0.0, top), pos2(1.0, 1.0));
        painter.image(vessel.inside, part, uv, color);
    }
    painter.image(vessel.picture, frame, WHOLE, Color32::WHITE);
    top <= 0.5
}

/// The running coverage of a mask, `width` across, from its pixels, row by
/// row from the top: one more entry than its rows, the first 0 and the
/// last 1. An empty mask is all 0: nothing of it ever fills.
#[must_use]
pub fn running(mask: &[u8], width: usize) -> Vec<f32> {
    let rows: Vec<u64> = mask
        .chunks(width.max(1))
        .map(|row| row.iter().map(|value| u64::from(*value)).sum())
        .collect();
    let whole: u64 = rows.iter().sum();
    let mut out = Vec::with_capacity(rows.len() + 1);
    let mut so_far = 0u64;
    out.push(0.0);
    for row in rows {
        so_far += row;
        #[allow(clippy::cast_precision_loss)]
        out.push(if whole == 0 {
            0.0
        } else {
            so_far as f32 / whole as f32
        });
    }
    if whole > 0
        && let Some(last) = out.last_mut()
    {
        *last = 1.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mask of ten rows, the top five empty and the bottom five full:
    /// half full is the middle of the full part, not the picture's middle.
    #[test]
    fn the_level_is_by_the_masks_area() {
        let width = 4;
        let mut mask = vec![0u8; width * 10];
        for value in &mut mask[width * 5..] {
            *value = 255;
        }
        let rows = running(&mask, width);
        assert_eq!(rows.len(), 11);
        let near = |a: f32, b: f32| (a - b).abs() < 0.001;
        assert!(near(level(&rows, 0.0), 1.0), "empty: the bottom");
        assert!(near(level(&rows, 1.0), 0.5), "full: the mask's top");
        assert!(near(level(&rows, 0.5), 0.75), "{}", level(&rows, 0.5));
        assert!(near(level(&rows, 0.2), 0.9));
    }

    /// A mask wide at the bottom and narrow at the top, a triangle: a
    /// quarter of its area lies in less than a quarter of its height.
    #[test]
    fn a_vessel_wide_below_fills_slowly_up() {
        let (width, tall) = (20usize, 20usize);
        let mut mask = vec![0u8; width * tall];
        for y in 0..tall {
            for x in 0..=y {
                mask[y * width + x] = 255;
            }
        }
        let rows = running(&mask, width);
        let top = level(&rows, 0.25);
        assert!(1.0 - top < 0.25, "a quarter of the area is under {top}");
        assert!(
            level(&running(&[0u8; 8], 4), 0.5) > 0.99,
            "an empty mask stays empty"
        );
    }
}
