//! A frame drawn round a window or a card: the kit the theme names
//! (`hydra_ui::frame`), read from the frames folder, its pieces painted.
//!
//! The kit's measures and every picture come through the disk cache, so a
//! pack updated is drawn afresh within a second. Each piece is a textured
//! quad where `hydra_ui::frame::lay` puts it, untinted.

use std::path::{Path, PathBuf};

use egui::{Color32, Rect, TextureId, pos2};
use hydra_ui::frame::{Measures, Piece};

pub(crate) mod packs;

/// Where the data folder is kept in egui's data.
fn key() -> egui::Id {
    egui::Id::new("frames-pool")
}

/// Keep the data folder for every window to find frames in.
pub(crate) fn keep_frames(ctx: &egui::Context, data: &Path) {
    let known = ctx.data(|data| data.get_temp::<PathBuf>(key()));
    if known.as_deref() != Some(data) {
        ctx.data_mut(|data_| data_.insert_temp(key(), data.to_path_buf()));
    }
}

/// The data folder kept: the pool every pack of art goes into.
pub(crate) fn pool(ctx: &egui::Context) -> Option<PathBuf> {
    ctx.data(|data| data.get_temp::<PathBuf>(key()))
}

/// The frames folder of the data folder `data`: the studio's tree, which
/// the studio and Hydra read alike.
pub(crate) fn frames_in(data: &Path) -> PathBuf {
    data.join("global")
        .join("images")
        .join(hydra_ui::frame::FOLDER)
}

/// The frames folder kept.
pub(crate) fn folder(ctx: &egui::Context) -> Option<PathBuf> {
    pool(ctx).map(|data| frames_in(&data))
}

/// A kit read: its measures and its eight pictures, in
/// [`Piece::ALL`]'s order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Kit {
    /// Its measures, as its `kit.toml` gives them.
    pub(crate) measures: Measures,
    pictures: [TextureId; 8],
}

impl Kit {
    /// The texture of `piece`.
    fn picture(&self, piece: Piece) -> TextureId {
        let at = Piece::ALL
            .iter()
            .position(|each| *each == piece)
            .unwrap_or(0);
        self.pictures[at]
    }
}

/// The kit named `name`, `pack/style`; none while it is being read, or when
/// its measures or any of its pictures do not read.
pub(crate) fn kit(ctx: &egui::Context, name: &str) -> Option<Kit> {
    let folder = hydra_ui::frame::folder(&folder(ctx)?, name)?;
    let list = folder.join("kit.toml").to_string_lossy().into_owned();
    let measures = crate::pictures::kept_watching(ctx, "frame-kit", &list, &list, |list| {
        let text = std::fs::read_to_string(list).ok()?;
        Measures::parse(&text).ok()
    })?;
    let mut pictures = [TextureId::default(); 8];
    for (at, piece) in Piece::ALL.iter().enumerate() {
        let path = folder.join(piece.file());
        pictures[at] = crate::pictures::picture(ctx, &path.to_string_lossy())?.id();
    }
    Some(Kit { measures, pictures })
}

/// Every kit in the frames folder, by name: read again when the kits
/// folder changes, and when a pack lands.
pub(crate) fn listed(ctx: &egui::Context) -> Vec<hydra_ui::frame::Listed> {
    let Some(frames) = folder(ctx) else {
        return Vec::new();
    };
    let watched = frames
        .join(hydra_ui::frame::KITS)
        .to_string_lossy()
        .into_owned();
    let key = format!("{watched}#{}", packs::generation());
    crate::pictures::kept_watching(ctx, "frame-kits", &key, &watched, move |_| {
        Some(hydra_ui::frame::list(&frames))
    })
    .unwrap_or_default()
}

/// The frame a theme wears: its kit, and how thick it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Worn {
    /// The kit.
    pub(crate) kit: Kit,
    /// How thick, in points: what a window's content keeps in from its
    /// edge.
    pub(crate) thickness: f32,
}

impl Worn {
    /// The room a window or a card leaves inside its bound for the frame:
    /// its thickness. The kit's overhang lies over the content.
    pub(crate) fn margin(&self) -> f32 {
        self.thickness
    }

    /// Paint it round `window` with `painter`, flush with its edge.
    pub(crate) fn paint(&self, painter: &egui::Painter, window: Rect) {
        self.paint_seen(painter, window, 1.0);
    }

    /// [`Self::paint`], `opacity` of the way solid: a window drawn see-through
    /// wears its frame as see-through.
    pub(crate) fn paint_seen(&self, painter: &egui::Painter, window: Rect, opacity: f32) {
        let tint = Color32::WHITE.gamma_multiply(opacity.clamp(0.0, 1.0));
        let laid =
            hydra_ui::frame::Rect::new(window.min.x, window.min.y, window.width(), window.height());
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(window));
        for quad in hydra_ui::frame::lay(laid, self.thickness, &self.kit.measures) {
            let at =
                Rect::from_min_size(pos2(quad.at.x, quad.at.y), egui::vec2(quad.at.w, quad.at.h));
            let uv =
                Rect::from_min_size(pos2(quad.uv.x, quad.uv.y), egui::vec2(quad.uv.w, quad.uv.h));
            painter.image(self.kit.picture(quad.piece), at, uv, tint);
        }
    }
}

/// The frame the theme worn by `ctx` names, at the theme's thickness, if
/// it names one that reads.
pub(crate) fn worn(ctx: &egui::Context) -> Option<Worn> {
    let outfit = crate::theme::outfit(ctx);
    let name = outfit.frame.as_deref()?;
    Some(Worn {
        kit: kit(ctx, name)?,
        thickness: outfit.shape.frame_thickness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kit made here at 8 pixels thick: runs 24 long and 12 deep, a dark
    /// rail on the outer 8 with a light tooth every repeat reaching 4
    /// further in; corners 16 a side, gold, with a dark notch on their
    /// inner corner so a cut one shows.
    fn made(ctx: &egui::Context) -> (Kit, Vec<egui::TextureHandle>) {
        let rail = Color32::from_rgb(0x40, 0x30, 0x20);
        let tooth = Color32::from_rgb(0xe0, 0xd0, 0xa0);
        let run = |across: bool, outer_first: bool| {
            let (long, deep) = (24, 12);
            let size = if across { [long, deep] } else { [deep, long] };
            let mut image = egui::ColorImage::filled(size, Color32::TRANSPARENT);
            for along in 0..long {
                for depth in 0..deep {
                    let inward = if outer_first { depth } else { deep - 1 - depth };
                    let colour = if inward < 8 {
                        Some(rail)
                    } else if along < 4 {
                        Some(tooth)
                    } else {
                        None
                    };
                    if let Some(colour) = colour {
                        let at = if across {
                            (along, depth)
                        } else {
                            (depth, along)
                        };
                        image[at] = colour;
                    }
                }
            }
            image
        };
        let corner = |notch: (usize, usize)| {
            let mut image = egui::ColorImage::filled([16, 16], Color32::from_rgb(0xd4, 0xaf, 0x37));
            for y in 0..4 {
                for x in 0..4 {
                    image[(notch.0 + x, notch.1 + y)] = rail;
                }
            }
            image
        };
        let images = [
            run(true, true),
            run(true, false),
            run(false, true),
            run(false, false),
            corner((12, 12)),
            corner((0, 12)),
            corner((12, 0)),
            corner((0, 0)),
        ];
        let textures: Vec<egui::TextureHandle> = images
            .into_iter()
            .enumerate()
            .map(|(at, image)| {
                ctx.load_texture(format!("kit-{at}"), image, egui::TextureOptions::NEAREST)
            })
            .collect();
        let mut pictures = [TextureId::default(); 8];
        for (at, texture) in textures.iter().enumerate() {
            pictures[at] = texture.id();
        }
        let measures = Measures {
            bar: 8.0,
            overhang: 4.0,
            corner: 16.0,
            run: 24.0,
        };
        (Kit { measures, pictures }, textures)
    }

    /// A kit round a window at twice its size, and round a window too
    /// narrow for two corners, cut at its middle: flush with each edge,
    /// the teeth reaching in over the content, nothing past the edge.
    #[test]
    fn a_kit_round_a_window_as_drawn() {
        let mut kept = None;
        let mut harness = egui_kittest::Harness::builder()
            .with_size((360.0, 220.0))
            .build_ui(move |ui| {
                let (kit, textures) = kept.get_or_insert_with(|| made(ui.ctx())).clone();
                let _ = &textures;
                let worn = Worn {
                    kit,
                    thickness: 16.0,
                };
                let wide = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(250.0, 200.0));
                let narrow = Rect::from_min_size(pos2(280.0, 10.0), egui::vec2(50.0, 200.0));
                for window in [wide, narrow] {
                    ui.painter()
                        .rect_filled(window, 0.0, Color32::from_rgb(0x20, 0x28, 0x38));
                    ui.painter().rect_filled(
                        window.shrink(worn.margin()),
                        0.0,
                        Color32::from_rgb(0x30, 0x40, 0x58),
                    );
                    worn.paint(ui.painter(), window);
                }
            });
        harness.run();
        crate::fixture::picture(&mut harness, "frame_kit");
    }
}
