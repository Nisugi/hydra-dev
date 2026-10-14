//! A frame drawn round a window or a card: the recipe the theme names,
//! read from the images folder, and its pieces painted.
//!
//! The recipe and every picture come through the disk cache, so a recipe
//! edited or a part replaced is drawn afresh within a second. Each piece is
//! a textured quad: the edge in tiles from a run's middle outward, the rest
//! one quad each, every one turned by permuting its picture's corners. A
//! glow is a blurred copy of the part's own shape, made once per part and
//! radius and drawn tinted behind it; one that pulses asks for a repaint a
//! few times a second while it is shown.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Pos2, Rect, TextureHandle, TextureId};
use hydra_ui::frame::{Frame, Part, Piece, Run};

pub(crate) mod packs;

/// Where the data folder is kept in egui's data.
fn key() -> egui::Id {
    egui::Id::new("frames-pool")
}

/// Keep the data folder for every window to find frames in, and see that
/// the plain frame Hydra ships is in its frames folder.
pub(crate) fn keep_frames(ctx: &egui::Context, data: &Path) {
    let known = ctx.data(|data| data.get_temp::<PathBuf>(key()));
    if known.as_deref() != Some(data) {
        seed(&frames_in(data));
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

/// The plain frame Hydra ships: a flat grey edge and a grey disc on every
/// junction, for a theme to tint. Written into `frames` where a file of it
/// is missing, never over one the player changed.
fn seed(frames: &Path) {
    let parts = frames.join(hydra_ui::frame::PARTS);
    let files: [(PathBuf, &[u8]); 3] = [
        (
            parts.join("edges").join("plain.png"),
            include_bytes!("../frames/plain_edge.png"),
        ),
        (
            parts.join("stickers").join("dot.png"),
            include_bytes!("../frames/plain_dot.png"),
        ),
        (frames.join("plain.toml"), PLAIN_RECIPE.as_bytes()),
    ];
    for (path, bytes) in files {
        if path.is_file() {
            continue;
        }
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(&path, bytes);
    }
}

/// The plain recipe as shipped.
const PLAIN_RECIPE: &str = "# Hydra's plain frame: a flat grey rail and a disc on every junction.\n\
# Grey, so a theme's tint colours it; copy this file to make your own.\n\
thickness = 8\n\
\n\
[edge]\n\
image = \"plain\"\n\
\n\
[stickers]\n\
size = 14\n\
corner = \"dot\"\n\
tee = \"dot\"\n\
cross = \"dot\"\n";

/// The frame named `name`: the player's own recipe of that name, else a
/// pack's; none while it is being read, or when it does not read.
pub(crate) fn recipe(ctx: &egui::Context, name: &str) -> Option<Arc<Frame>> {
    let frames = folder(ctx)?;
    let path = listed(ctx)
        .into_iter()
        .find(|recipe| recipe.name == name)
        .map(|recipe| recipe.path)?;
    let key = path.to_string_lossy().into_owned();
    crate::pictures::kept_watching(ctx, "frame", &key, &key, move |path| {
        Frame::read_in(Path::new(path), &frames).ok().map(Arc::new)
    })
}

/// A recipe as the picker lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    /// Its name.
    pub(crate) name: String,
    /// The pack it came in, when it did.
    pub(crate) pack: Option<String>,
    /// Its file.
    pub(crate) path: PathBuf,
}

/// Every recipe in the frames folder, the player's own first: read again
/// when the folder or its packs folder changes, and when a pack lands.
pub(crate) fn listed(ctx: &egui::Context) -> Vec<Listed> {
    let Some(frames) = folder(ctx) else {
        return Vec::new();
    };
    let watched = frames.to_string_lossy().into_owned();
    let key = format!("{watched}#{}", packs::generation());
    crate::pictures::kept_watching(ctx, "frames", &key, &watched, move |_| {
        Some(
            Frame::list(&frames)
                .into_iter()
                .map(|frame| Listed {
                    name: frame.name,
                    pack: frame.pack,
                    path: frame.path,
                })
                .collect::<Vec<Listed>>(),
        )
    })
    .unwrap_or_default()
}

/// The frame the theme worn by `ctx` names, if any.
pub(crate) fn worn(ctx: &egui::Context) -> Option<Arc<Frame>> {
    let name = crate::theme::outfit(ctx).frame.clone()?;
    recipe(ctx, &name)
}

/// How far in from a window's or a card's bound the frame's runs are
/// centred, so the stickers do not clip at it.
pub(crate) fn inset(frame: &Frame) -> f32 {
    frame.sticker_size / 2.0
}

/// The room a window or a card leaves inside its bound for the frame: the
/// inset plus half the edge.
pub(crate) fn margin(frame: &Frame) -> f32 {
    inset(frame) + frame.thickness / 2.0
}

/// A rectangle as the layout takes it.
fn laid(rect: Rect) -> hydra_ui::frame::Rect {
    hydra_ui::frame::Rect {
        x: rect.min.x,
        y: rect.min.y,
        w: rect.width(),
        h: rect.height(),
    }
}

/// Paint `frame` round `cells`, touching rectangles, with `painter`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(crate) fn paint(ctx: &egui::Context, painter: &egui::Painter, frame: &Frame, cells: &[Rect]) {
    let cells: Vec<hydra_ui::frame::Rect> = cells.iter().map(|rect| laid(*rect)).collect();
    let scale = frame.scale();
    let now = ctx.input(|input| input.time) as f32;
    let mut pulsing = false;
    for piece in frame.lay(&cells) {
        let image = &frame.images[piece.image];
        let path = image.path.to_string_lossy().into_owned();
        let Some(texture) = crate::pictures::picture(ctx, &path) else {
            continue;
        };
        let tile = if piece.part == Part::Edge && frame.run == Run::Tile {
            Some(image.size.width as f32 * scale)
        } else {
            None
        };
        let wraps = piece.part == Part::Edge;
        let mut breathe = |pulse: Option<f32>| {
            pulse.map_or(1.0, |period| {
                pulsing = true;
                0.65 + 0.35 * (now / period * std::f32::consts::TAU).sin()
            })
        };
        let px = |points: f32| (points / scale).round().clamp(0.0, 256.0) as u32;
        // The glow behind the part.
        if let Some(glow) = piece.look.glow {
            let radius = px(glow.radius).max(1);
            let pads = Pads {
                along: if wraps { 0 } else { radius },
                above: radius,
                below: radius,
            };
            if let Some(blurred) = blurred(ctx, &path, (radius, pads), Mask::Alpha) {
                let strength = glow.strength * breathe(glow.pulse);
                let color = Color32::from_rgb(glow.color[0], glow.color[1], glow.color[2])
                    .gamma_multiply(strength);
                let spread = pads.points(scale);
                painter.add(quads(&piece, blurred.id(), tile, spread, color));
            }
        }
        let color = piece
            .look
            .tint
            .map_or(Color32::WHITE, |[r, g, b]| Color32::from_rgb(r, g, b));
        painter.add(quads(&piece, texture.id(), tile, Spread::NONE, color));
        // The light from inside it, added over it.
        if let Some(hot) = piece.look.emissive {
            let radius = px(hot.radius).max(1);
            let pads = Pads {
                along: if wraps { 0 } else { radius },
                above: radius,
                below: radius + px(hot.cast),
            };
            let mask = Mask::Hot {
                color: hot.color,
                tolerance: hot.tolerance,
                strength: hot.strength,
            };
            if let Some(bloom) = blurred(ctx, &path, (radius, pads), mask) {
                let level = (255.0 * breathe(hot.pulse)).round() as u8;
                // No alpha: what the texture holds is added to what is under.
                let color = Color32::from_rgba_premultiplied(level, level, level, 0);
                let spread = pads.points(scale);
                painter.add(quads(&piece, bloom.id(), tile, spread, color));
            }
        }
    }
    // A breathing glow is drawn again a few times a second, not every
    // frame, and only while it is shown.
    if pulsing {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// How far a blurred copy reaches past its part, in points: along the run
/// at each end, above (outward) and below (inward).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spread {
    along: f32,
    above: f32,
    below: f32,
}

impl Spread {
    /// The part's own bounds.
    const NONE: Spread = Spread {
        along: 0.0,
        above: 0.0,
        below: 0.0,
    };
}

/// The same reach in pixels, as a copy is padded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pads {
    along: u32,
    above: u32,
    below: u32,
}

impl Pads {
    /// In points, at `scale` points per pixel.
    #[allow(clippy::cast_precision_loss)]
    fn points(self, scale: f32) -> Spread {
        Spread {
            along: self.along as f32 * scale,
            above: self.above as f32 * scale,
            below: self.below as f32 * scale,
        }
    }
}

/// `piece` as textured quads: one per tile of `tile` points along its run
/// when tiled from the middle outward, else one; each reaching `spread`
/// past the authored piece, for a glow's or a bloom's reach.
fn quads(
    piece: &Piece,
    texture: TextureId,
    tile: Option<f32>,
    spread: Spread,
    color: Color32,
) -> Mesh {
    let Spread {
        along,
        above,
        below,
    } = spread;
    let rect = piece.rect;
    let sideways = piece.turn.sideways();
    let (length, thick) = if sideways {
        (rect.h, rect.w)
    } else {
        (rect.w, rect.h)
    };
    // Authored coordinates (x along the top run, y down it) to the screen.
    let place = |x: f32, y: f32| -> Pos2 {
        let (sx, sy) = match piece.turn.quarters {
            0 => (rect.x + x, rect.y + y),
            1 => (rect.x + (thick - y), rect.y + x),
            2 => (rect.x + (length - x), rect.y + (thick - y)),
            _ => (rect.x + y, rect.y + (length - x)),
        };
        let sx = if piece.turn.flipped {
            2.0 * (rect.x + rect.w / 2.0) - sx
        } else {
            sx
        };
        Pos2::new(sx, sy)
    };
    let mut mesh = Mesh::with_texture(texture);
    let mut quad = |x0: f32, x1: f32, u0: f32, u1: f32| {
        let at = u32::try_from(mesh.vertices.len()).unwrap_or(0);
        for (x, y, u, v) in [
            (x0, -above, u0, 0.0),
            (x1, -above, u1, 0.0),
            (x1, thick + below, u1, 1.0),
            (x0, thick + below, u0, 1.0),
        ] {
            mesh.vertices.push(Vertex {
                pos: place(x, y),
                uv: Pos2::new(u, v),
                color,
            });
        }
        mesh.add_triangle(at, at + 1, at + 2);
        mesh.add_triangle(at, at + 2, at + 3);
    };
    match tile.filter(|tile| *tile > 0.5) {
        Some(tile) => {
            for (x0, x1, u0, u1) in tiles(length, tile) {
                quad(x0, x1, u0, u1);
            }
        }
        None => quad(-along, length + along, 0.0, 1.0),
    }
    mesh
}

/// A run `length` long cut into tiles `tile` long from its middle outward,
/// each as its span along the run and the part of the picture it shows.
fn tiles(length: f32, tile: f32) -> Vec<(f32, f32, f32, f32)> {
    let middle = length / 2.0;
    let mut cuts = Vec::new();
    let first = -((middle / tile) + 0.5).ceil();
    let mut k = first;
    loop {
        let start = middle + (k - 0.5) * tile;
        let end = start + tile;
        if start >= length {
            break;
        }
        if end > 0.0 {
            let (x0, x1) = (start.max(0.0), end.min(length));
            cuts.push((x0, x1, (x0 - start) / tile, (x1 - start) / tile));
        }
        k += 1.0;
    }
    cuts
}

/// What a blurred copy of a part is made from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mask {
    /// Its shape: the alpha, as a white picture to be tinted.
    Alpha,
    /// Its hot pixels: those within `tolerance` of `color`, in their own
    /// colours at `strength`, premultiplied with no alpha so they add.
    Hot {
        color: hydra_ui::theme::Rgb,
        tolerance: f32,
        strength: f32,
    },
}

impl Mask {
    /// A name for the copy, in the cache's key.
    fn key(self) -> String {
        match self {
            Mask::Alpha => "glow".to_owned(),
            Mask::Hot {
                color,
                tolerance,
                strength,
            } => format!(
                "hot{:02x}{:02x}{:02x}-{tolerance:.2}-{strength:.2}",
                color[0], color[1], color[2]
            ),
        }
    }
}

/// A copy of the picture at `path` blurred by `radius` pixels and padded by
/// `pads`, made from `mask`: kept, and made again when the picture changes.
/// Padded along by nothing, the copy is periodic along, an edge's.
fn blurred(
    ctx: &egui::Context,
    path: &str,
    (radius, pads): (u32, Pads),
    mask: Mask,
) -> Option<TextureHandle> {
    let owned = ctx.clone();
    let key = format!(
        "{path}#{}-{radius}-{}-{}-{}",
        mask.key(),
        pads.along,
        pads.above,
        pads.below
    );
    crate::pictures::kept_watching(ctx, "blurred", &key, path, move |path| {
        read_blurred(&owned, path, (radius, pads), mask)
    })
}

/// [`blurred`]'s reading: three box blurs, near enough a Gaussian, of the
/// mask's channels.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn read_blurred(
    ctx: &egui::Context,
    path: &str,
    (radius, pads): (u32, Pads),
    mask: Mask,
) -> Option<TextureHandle> {
    let bytes = std::fs::read(Path::new(path)).ok()?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (wide, high) = (image.width() as usize, image.height() as usize);
    let wraps = pads.along == 0;
    let (pad_x, pad_top) = (pads.along as usize, pads.above as usize);
    let (width, height) = (wide + 2 * pad_x, high + pad_top + pads.below as usize);
    let mut channels: Vec<Vec<f32>> = match mask {
        Mask::Alpha => vec![vec![0.0; width * height]],
        Mask::Hot { .. } => vec![vec![0.0; width * height]; 3],
    };
    for (x, y, pixel) in image.enumerate_pixels() {
        let at = (y as usize + pad_top) * width + x as usize + pad_x;
        let [red, green, blue, alpha] = pixel.0.map(|v| f32::from(v) / 255.0);
        match mask {
            Mask::Alpha => channels[0][at] = alpha,
            Mask::Hot {
                color,
                tolerance,
                strength,
            } => {
                let lit = heat([red, green, blue], color, tolerance) * alpha * strength;
                channels[0][at] = red * lit;
                channels[1][at] = green * lit;
                channels[2][at] = blue * lit;
            }
        }
    }
    // Three passes of a box read as a Gaussian of about the radius; the box
    // is sized so the three together reach it.
    let half = ((radius as f32 / 1.8).round() as usize).max(1);
    let mut other = vec![0.0f32; width * height];
    for channel in &mut channels {
        for _ in 0..3 {
            box_blur_rows(channel, &mut other, width, height, half, wraps);
            box_blur_cols(&other, channel, width, height, half);
        }
    }
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut rgba = Vec::with_capacity(width * height * 4);
    let pixels = match mask {
        Mask::Alpha => {
            for a in &channels[0] {
                rgba.extend([255, 255, 255, byte(*a)]);
            }
            egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba)
        }
        Mask::Hot { .. } => {
            for ((red, green), blue) in channels[0].iter().zip(&channels[1]).zip(&channels[2]) {
                rgba.extend([byte(*red), byte(*green), byte(*blue), 0]);
            }
            egui::ColorImage::from_rgba_premultiplied([width, height], &rgba)
        }
    };
    let name = format!("{path}#{}-{radius}", mask.key());
    Some(ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR))
}

/// How hot a pixel of colour `rgb` (0 to 1 each) is: 1 at `hot`, falling
/// to 0 at `tolerance` of the way across the colour cube from it.
fn heat(rgb: [f32; 3], hot: hydra_ui::theme::Rgb, tolerance: f32) -> f32 {
    let hot = hot.map(|v| f32::from(v) / 255.0);
    let distance =
        ((rgb[0] - hot[0]).powi(2) + (rgb[1] - hot[1]).powi(2) + (rgb[2] - hot[2]).powi(2)).sqrt()
            / 3f32.sqrt();
    if tolerance > 0.0 {
        (1.0 - distance / tolerance).max(0.0)
    } else {
        f32::from(distance == 0.0)
    }
}

/// Each row of `from` averaged over `half` either side into `to`, the row
/// taken as periodic when it `wraps`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
fn box_blur_rows(
    from: &[f32],
    to: &mut [f32],
    width: usize,
    height: usize,
    half: usize,
    wraps: bool,
) {
    let span = (2 * half + 1) as f32;
    for y in 0..height {
        let row = &from[y * width..(y + 1) * width];
        let out = &mut to[y * width..(y + 1) * width];
        for (x, out) in out.iter_mut().enumerate() {
            let mut sum = 0.0;
            for d in -(half as isize)..=(half as isize) {
                let at = x as isize + d;
                let at = if wraps {
                    at.rem_euclid(width as isize) as usize
                } else if at < 0 || at >= width as isize {
                    continue;
                } else {
                    at as usize
                };
                sum += row[at];
            }
            *out = sum / span;
        }
    }
}

/// Each column of `from` averaged over `half` either side into `to`.
#[allow(clippy::cast_precision_loss)]
fn box_blur_cols(from: &[f32], to: &mut [f32], width: usize, height: usize, half: usize) {
    let span = (2 * half + 1) as f32;
    for x in 0..width {
        for y in 0..height {
            let (lo, hi) = (y.saturating_sub(half), (y + half).min(height - 1));
            let sum: f32 = (lo..=hi).map(|yy| from[yy * width + x]).sum();
            to[y * width + x] = sum / span;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_ui::frame::{Look, Turn};

    #[test]
    fn tiles_run_from_the_middle_outward_with_matching_cuts_at_the_ends() {
        let cut = tiles(100.0, 30.0);
        // Middle tile 35..65; then 5..35 and 65..95; then 0..5 and 95..100.
        assert_eq!(cut.len(), 5);
        let first = cut[0];
        assert!((first.0 - 0.0).abs() < 1e-4 && (first.1 - 5.0).abs() < 1e-4);
        assert!((first.2 - (25.0 / 30.0)).abs() < 1e-4, "the tail of a tile");
        assert!((first.3 - 1.0).abs() < 1e-4);
        let last = cut[4];
        assert!((last.0 - 95.0).abs() < 1e-4 && (last.1 - 100.0).abs() < 1e-4);
        assert!(
            (last.2 - 0.0).abs() < 1e-4 && (last.3 - (5.0 / 30.0)).abs() < 1e-4,
            "the head of a tile"
        );
        let whole: f32 = cut.iter().map(|(x0, x1, _, _)| x1 - x0).sum();
        assert!((whole - 100.0).abs() < 1e-3, "the run covered once");
        assert_eq!(tiles(20.0, 30.0).len(), 1, "shorter than a tile: one cut");
    }

    fn piece(turn: Turn, rect: hydra_ui::frame::Rect) -> Piece {
        Piece {
            part: Part::Sticker,
            image: 0,
            rect,
            turn,
            look: Look::default(),
        }
    }

    /// The picture's corner shown at each screen corner, as (u, v).
    fn corners(piece: &Piece) -> Vec<(f32, f32)> {
        let mesh = quads(
            piece,
            TextureId::default(),
            None,
            Spread::NONE,
            Color32::WHITE,
        );
        let rect = piece.rect;
        let screen = [
            (rect.x, rect.y),
            (rect.x + rect.w, rect.y),
            (rect.x + rect.w, rect.y + rect.h),
            (rect.x, rect.y + rect.h),
        ];
        screen
            .iter()
            .map(|(x, y)| {
                let vertex = mesh
                    .vertices
                    .iter()
                    .find(|v| (v.pos.x - x).abs() < 1e-3 && (v.pos.y - y).abs() < 1e-3)
                    .expect("a vertex at each corner");
                (vertex.uv.x, vertex.uv.y)
            })
            .collect()
    }

    #[test]
    fn a_turn_permutes_the_pictures_corners_and_a_flip_mirrors_them() {
        let square = hydra_ui::frame::Rect {
            x: 10.0,
            y: 20.0,
            w: 18.0,
            h: 18.0,
        };
        let as_is = Turn::default();
        assert_eq!(
            corners(&piece(as_is, square)),
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
        );
        let quarter = Turn {
            quarters: 1,
            flipped: false,
        };
        assert_eq!(
            corners(&piece(quarter, square)),
            [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
            "clockwise: the picture's bottom-left comes to the top-left"
        );
        let half = Turn {
            quarters: 2,
            flipped: false,
        };
        assert_eq!(
            corners(&piece(half, square)),
            [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]
        );
        let mirrored = Turn {
            quarters: 0,
            flipped: true,
        };
        assert_eq!(
            corners(&piece(mirrored, square)),
            [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
            "left for right"
        );
        let tall = hydra_ui::frame::Rect {
            x: 0.0,
            y: 0.0,
            w: 12.0,
            h: 40.0,
        };
        let ccw = Turn {
            quarters: 3,
            flipped: false,
        };
        assert_eq!(
            corners(&piece(ccw, tall)),
            [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
            "anticlockwise: the picture's top-right comes to the top-left, its top along the left"
        );
    }

    #[test]
    fn a_glow_is_the_shape_blurred_and_padded() {
        let dir = std::env::temp_dir().join(format!("hydra-glow-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("dot.png");
        let mut image = image::RgbaImage::new(8, 8);
        image.put_pixel(4, 4, image::Rgba([0, 0, 0, 255]));
        image.save(&path).unwrap();
        let ctx = egui::Context::default();
        let at = path.to_string_lossy().into_owned();
        let all = Pads {
            along: 4,
            above: 4,
            below: 4,
        };
        let glow = read_blurred(&ctx, &at, (4, all), Mask::Alpha).unwrap();
        assert_eq!(glow.size(), [16, 16], "padded by the radius each side");
        let edge = Pads {
            along: 0,
            above: 4,
            below: 4,
        };
        let wrapped = read_blurred(&ctx, &at, (4, edge), Mask::Alpha).unwrap();
        assert_eq!(wrapped.size(), [8, 16], "an edge pads across only");
        let cast = Pads {
            along: 0,
            above: 4,
            below: 10,
        };
        let spilling = read_blurred(&ctx, &at, (4, cast), Mask::Alpha).unwrap();
        assert_eq!(spilling.size(), [8, 22], "a cast pads inward further");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_emission_keeps_the_hot_pixels_in_their_own_colours_and_adds() {
        let dir = std::env::temp_dir().join(format!("hydra-hot-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("lava.png");
        let mut image = image::RgbaImage::new(9, 1);
        image.put_pixel(1, 0, image::Rgba([0xff, 0x6a, 0x20, 255]));
        image.put_pixel(7, 0, image::Rgba([0x40, 0x40, 0x40, 255]));
        image.save(&path).unwrap();
        let at = path.to_string_lossy().into_owned();
        let mask = Mask::Hot {
            color: [0xff, 0x6a, 0x20],
            tolerance: 0.2,
            strength: 1.0,
        };
        let pads = Pads {
            along: 1,
            above: 1,
            below: 1,
        };
        let (width, height) = (11usize, 3usize);
        let (ctx, radius) = (egui::Context::default(), 1);
        let bloom = read_blurred(&ctx, &at, (radius, pads), mask).unwrap();
        assert_eq!(bloom.size(), [width, height]);
        let _ = std::fs::remove_dir_all(&dir);

        let orange = [0xff, 0x6a, 0x20];
        let of = |rgb: [u8; 3]| rgb.map(|v| f32::from(v) / 255.0);
        assert!(
            (heat(of(orange), orange, 0.2) - 1.0).abs() < 1e-6,
            "the colour itself is fully hot"
        );
        assert!(
            heat(of([0x40, 0x40, 0x40]), orange, 0.2) < 1e-6,
            "grey is cold"
        );
        let near = heat(of([0xf0, 0x70, 0x30]), orange, 0.2);
        assert!(near > 0.5 && near < 1.0, "a nearby orange is warm: {near}");
        assert!(
            (heat(of(orange), orange, 0.0) - 1.0).abs() < 1e-6,
            "no tolerance: the exact colour alone"
        );
        assert!(heat(of([0xfe, 0x6a, 0x20]), orange, 0.0) < 1e-6);
    }
}
