//! Hydra's badge: the icon every one of Hydra's windows wears, the hub, a
//! play window, Settings and the rest, however Hydra was started, and the
//! tray's. Built in, and read once.

use std::sync::{Arc, OnceLock};

/// The badge, 256 pixels a side, its corners clear.
const BADGE: &[u8] = include_bytes!("../assets/hydra.png");

/// The badge as a window's icon.
pub(crate) fn icon() -> Arc<egui::IconData> {
    static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    Arc::clone(ICON.get_or_init(|| {
        let (rgba, side) = pixels(None);
        Arc::new(egui::IconData {
            rgba,
            width: side,
            height: side,
        })
    }))
}

/// The badge's pixels, RGBA, `side` pixels a side (its own 256 for none):
/// for the tray. With the badge unreadable, which a build that passed its
/// tests never is, none.
#[must_use]
pub fn pixels(side: Option<u32>) -> (Vec<u8>, u32) {
    let Ok(image) = image::load_from_memory(BADGE) else {
        return (Vec::new(), 0);
    };
    let image = match side {
        Some(side) if side != image.width() => {
            image.resize_exact(side, side, image::imageops::FilterType::Lanczos3)
        }
        _ => image,
    };
    let side = image.width();
    (image.to_rgba8().into_raw(), side)
}

#[cfg(test)]
mod tests {
    /// The badge reads, square, its corners clear and its middle solid,
    /// and the tray's size is made from it.
    #[test]
    fn the_badge_reads_square_and_round() {
        let icon = super::icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        let alpha = |x: u32, y: u32| icon.rgba[((y * 256 + x) * 4 + 3) as usize];
        assert_eq!(alpha(0, 0), 0, "a clear corner");
        assert_eq!(alpha(128, 128), 255, "a solid middle");
        let (tray, side) = super::pixels(Some(32));
        assert_eq!((tray.len(), side), (32 * 32 * 4, 32));
    }
}
