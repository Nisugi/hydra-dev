//! A window frame: a kit of four corners and four looping runs, drawn round
//! a window, a card or the play window, flush with its edge.
//!
//! A kit is a folder under the frames folder's `kits/<pack>/<style>/`, in
//! the data folder's `global/images`, as a pack installs it: the corners
//! `tl.png`, `tr.png`, `bl.png` and `br.png`, square; the runs `top.png` and
//! `bottom.png`, looping across, and `left.png` and `right.png`, looping
//! down; and `kit.toml`, which gives the frame's thickness (`bar`), how far
//! its decoration reaches inward over the window (`overhang`), the corners'
//! side (`corner`) and a run's length before it repeats (`run`), each in the
//! pictures' pixels. A kit is named by its pack and style, `pack/style`.
//!
//! [`lay`] places the pieces round a window at a chosen thickness, every
//! measure scaled by that thickness over `bar`. Each run is `bar + overhang`
//! deep against its own side, its outer edge on the window's edge, repeated
//! along the side from its start, the last repeat cut off. The corners go
//! over the ends, each with its outer corner on the window's; a side shorter
//! than two corners cuts each at the side's middle. Nothing reaches past the
//! window's edge: the window's content keeps the thickness in from it, and
//! the overhang lies over the content, in the window's top half only: below
//! its middle nothing is drawn deeper than the thickness. The drawing is a toolkit's: this
//! module only says where each piece goes and which part of its picture it
//! shows.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The folder, under the data folder's `global/images`, that holds the
/// frames.
pub const FOLDER: &str = "frames";

/// The folder under the frames folder that holds the kits, a folder for
/// each pack and in it one for each style.
pub const KITS: &str = "kits";

/// The thinnest a frame may be drawn, in points.
pub const LEAST_THICKNESS: f32 = 4.0;

/// The thickest a frame may be drawn, in points.
pub const MOST_THICKNESS: f32 = 64.0;

/// A kit's measures, in its pictures' pixels, as its `kit.toml` gives them.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Measures {
    /// The frame's thickness: what a window's content keeps in from its
    /// edge, at the kit's own size.
    pub bar: f32,
    /// How far the runs' decoration reaches inward past `bar`, over the
    /// window's content.
    pub overhang: f32,
    /// The corner pictures' side.
    pub corner: f32,
    /// A run's length before it repeats: the run pictures' length.
    pub run: f32,
}

impl Measures {
    /// Read from `text`, a `kit.toml`.
    ///
    /// # Errors
    ///
    /// Why it does not read: a measure missing, or one not above nothing
    /// (`overhang` may be nothing).
    pub fn parse(text: &str) -> Result<Self, String> {
        let measures: Self = toml::from_str(text).map_err(|why| why.to_string())?;
        let positive = [
            ("bar", measures.bar),
            ("corner", measures.corner),
            ("run", measures.run),
        ];
        for (name, value) in positive {
            if !(value.is_finite() && value > 0.0) {
                return Err(format!("{name} = {value} is not above nothing."));
            }
        }
        if !(measures.overhang.is_finite() && measures.overhang >= 0.0) {
            return Err(format!(
                "overhang = {} is below nothing.",
                measures.overhang
            ));
        }
        Ok(measures)
    }
}

/// One of a kit's eight pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    /// The run along the top, its outer edge at the picture's top.
    Top,
    /// The run along the bottom, its outer edge at the picture's bottom.
    Bottom,
    /// The run down the left, its outer edge at the picture's left.
    Left,
    /// The run down the right, its outer edge at the picture's right.
    Right,
    /// The top left corner.
    TopLeft,
    /// The top right corner.
    TopRight,
    /// The bottom left corner.
    BottomLeft,
    /// The bottom right corner.
    BottomRight,
}

impl Piece {
    /// Every piece, in the order [`lay`] draws them: the runs, then the
    /// corners over their ends.
    pub const ALL: [Piece; 8] = [
        Piece::Top,
        Piece::Bottom,
        Piece::Left,
        Piece::Right,
        Piece::TopLeft,
        Piece::TopRight,
        Piece::BottomLeft,
        Piece::BottomRight,
    ];

    /// Its picture's file in the kit's folder.
    #[must_use]
    pub const fn file(self) -> &'static str {
        match self {
            Piece::Top => "top.png",
            Piece::Bottom => "bottom.png",
            Piece::Left => "left.png",
            Piece::Right => "right.png",
            Piece::TopLeft => "tl.png",
            Piece::TopRight => "tr.png",
            Piece::BottomLeft => "bl.png",
            Piece::BottomRight => "br.png",
        }
    }
}

/// A rectangle: its top left corner, its width and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Its left edge.
    pub x: f32,
    /// Its top edge.
    pub y: f32,
    /// Its width.
    pub w: f32,
    /// Its height.
    pub h: f32,
}

impl Rect {
    /// From its top left corner and its size.
    #[must_use]
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
}

/// One piece placed: where on the window, and which part of its picture it
/// shows there, from 0 to 1 each way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    /// Which picture.
    pub piece: Piece,
    /// Where it is drawn.
    pub at: Rect,
    /// The part of the picture drawn there.
    pub uv: Rect,
}

/// The pieces of a kit measured as `measures` says, round `window` at
/// `thickness` points, in the order they are drawn: the runs, then the
/// corners over them. None for a window or a thickness of nothing.
///
/// Decoration reaches inward only in the window's top half: the top run
/// and the top corners keep it, and the side runs above the middle. Below
/// the middle nothing is drawn deeper than `thickness`: the side runs and
/// the bottom run are cut to it on their inner side, and each bottom
/// corner to an L of it, a band along the bottom and an arm up the side.
#[must_use]
pub fn lay(window: Rect, thickness: f32, measures: &Measures) -> Vec<Quad> {
    if !(window.w > 0.0 && window.h > 0.0 && thickness > 0.0 && measures.bar > 0.0) {
        return Vec::new();
    }
    let scale = thickness / measures.bar;
    let depth = (measures.bar + measures.overhang) * scale;
    let run = (measures.run * scale).max(1.0);
    let corner = (measures.corner * scale).max(1.0);
    let Rect { x, y, w, h } = window;
    let middle = h / 2.0;
    let mut quads = Vec::new();
    // Across: the top no deeper than the window's middle, the bottom only
    // the thickness; each cut on its inner side.
    let (top, bottom) = (depth.min(middle.max(thickness)).min(h), thickness.min(h));
    for (along, length) in repeats(w, run) {
        let share = length / run;
        quads.push(Quad {
            piece: Piece::Top,
            at: Rect::new(x + along, y, length, top),
            uv: Rect::new(0.0, 0.0, share, top / depth),
        });
        quads.push(Quad {
            piece: Piece::Bottom,
            at: Rect::new(x + along, y + h - bottom, length, bottom),
            uv: Rect::new(0.0, 1.0 - bottom / depth, share, bottom / depth),
        });
    }
    // Down: the left and the right, above the middle their whole depth, no
    // deeper than the window is wide; below it, only the thickness. A
    // repeat across the middle is drawn as two.
    let (upper, lower) = (depth.min(w), thickness.min(w));
    for (along, length) in repeats(h, run) {
        let end = along + length;
        for (from, to, deep) in [
            (along, end.min(middle), upper),
            (along.max(middle), end, lower),
        ] {
            if to - from <= 0.01 {
                continue;
            }
            let (v, tall, kept) = ((from - along) / run, (to - from) / run, deep / depth);
            quads.push(Quad {
                piece: Piece::Left,
                at: Rect::new(x, y + from, deep, to - from),
                uv: Rect::new(0.0, v, kept, tall),
            });
            quads.push(Quad {
                piece: Piece::Right,
                at: Rect::new(x + w - deep, y + from, deep, to - from),
                uv: Rect::new(1.0 - kept, v, kept, tall),
            });
        }
    }
    // The corners, each cut at its side's middle when two do not fit.
    let (wide, tall) = (corner.min(w / 2.0), corner.min(h / 2.0));
    let (across, down) = (wide / corner, tall / corner);
    let right = x + w - wide;
    let far_u = 1.0 - across;
    for (piece, at, u) in [(Piece::TopLeft, x, 0.0), (Piece::TopRight, right, far_u)] {
        quads.push(Quad {
            piece,
            at: Rect::new(at, y, wide, tall),
            uv: Rect::new(u, 0.0, across, down),
        });
    }
    // The bottom ones as an L the thickness wide: the band along the
    // bottom, then the arm up the side above it.
    let (band, arm) = (thickness.min(tall), thickness.min(wide));
    for (piece, band_x, band_u, arm_x, arm_u) in [
        (Piece::BottomLeft, x, 0.0, x, 0.0),
        (
            Piece::BottomRight,
            right,
            far_u,
            x + w - arm,
            1.0 - arm / corner,
        ),
    ] {
        quads.push(Quad {
            piece,
            at: Rect::new(band_x, y + h - band, wide, band),
            uv: Rect::new(band_u, 1.0 - band / corner, across, band / corner),
        });
        if tall > band {
            quads.push(Quad {
                piece,
                at: Rect::new(arm_x, y + h - tall, arm, tall - band),
                uv: Rect::new(arm_u, 1.0 - down, arm / corner, (tall - band) / corner),
            });
        }
    }
    quads
}

/// Where each repeat of a run `run` long starts along a side `side` long,
/// and how long it is drawn: whole, but the last, cut at the side's end.
fn repeats(side: f32, run: f32) -> Vec<(f32, f32)> {
    let mut placed = Vec::new();
    let mut along = 0.0;
    while along < side - 0.01 {
        placed.push((along, run.min(side - along)));
        along += run;
    }
    placed
}

/// A kit as the picker lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its name: its pack and its style, `pack/style`.
    pub name: String,
    /// Its folder.
    pub folder: PathBuf,
}

/// Every kit under `frames`, the frames folder: each folder two deep in its
/// `kits` holding a `kit.toml`, by name.
#[must_use]
pub fn list(frames: &Path) -> Vec<Listed> {
    let folders = |of: &Path| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(of)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir())
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        found
    };
    let name = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let mut kits = Vec::new();
    for pack in folders(&frames.join(KITS)) {
        for style in folders(&pack) {
            if style.join("kit.toml").is_file() {
                kits.push(Listed {
                    name: format!("{}/{}", name(&pack), name(&style)),
                    folder: style,
                });
            }
        }
    }
    kits.sort_by(|a, b| a.name.cmp(&b.name));
    kits
}

/// The folder of the kit named `name`, `pack/style`, under `frames`; none
/// for a name that is not a pack and a style, each a plain folder name.
#[must_use]
pub fn folder(frames: &Path, name: &str) -> Option<PathBuf> {
    let (pack, style) = name.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    (plain(pack) && plain(style)).then(|| frames.join(KITS).join(pack).join(style))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Craft pack's paper-and-ink kit, as published.
    fn paper() -> Measures {
        Measures::parse("bar = 96\noverhang = 72\ncorner = 192\nrun = 984\n").expect("reads")
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    fn rect_near(a: Rect, b: Rect) -> bool {
        near(a.x, b.x) && near(a.y, b.y) && near(a.w, b.w) && near(a.h, b.h)
    }

    #[test]
    fn a_kit_toml_reads_and_a_bad_one_does_not() {
        let measures = paper();
        assert!(near(measures.corner, 192.0) && near(measures.run, 984.0));
        assert!(Measures::parse("bar = 0\noverhang = 0\ncorner = 1\nrun = 1\n").is_err());
        assert!(Measures::parse("bar = 96\noverhang = -1\ncorner = 1\nrun = 1\n").is_err());
        assert!(Measures::parse("bar = 96\n").is_err(), "a measure missing");
        assert!(
            Measures::parse("bar = 96\noverhang = 0\ncorner = 192\nrun = 564\n").is_ok(),
            "no overhang"
        );
    }

    /// At 16 points a kit of 96 is a sixth its size: runs 28 deep and 164
    /// long, corners 32 a side. Each run lies against its own side from its
    /// start, the last repeat cut; the corners lie over the ends.
    #[test]
    fn the_runs_lie_along_their_sides_and_the_corners_over_their_ends() {
        let window = Rect::new(10.0, 20.0, 400.0, 300.0);
        let quads = lay(window, 16.0, &paper());
        let of = |piece| -> Vec<Quad> {
            quads
                .iter()
                .copied()
                .filter(|quad| quad.piece == piece)
                .collect()
        };
        let top = of(Piece::Top);
        assert_eq!(top.len(), 3, "164 + 164 + 72 across 400");
        assert!(rect_near(top[0].at, Rect::new(10.0, 20.0, 164.0, 28.0)));
        assert!(rect_near(top[0].uv, Rect::new(0.0, 0.0, 1.0, 1.0)));
        assert!(
            rect_near(top[2].at, Rect::new(338.0, 20.0, 72.0, 28.0)),
            "{:?}",
            top[2]
        );
        assert!(near(top[2].uv.w, 72.0 / 164.0), "the last repeat cut off");
        let bottom = of(Piece::Bottom);
        assert!(
            rect_near(bottom[0].at, Rect::new(10.0, 304.0, 164.0, 16.0)),
            "on the bottom edge, the thickness deep: {:?}",
            bottom[0].at
        );
        assert!(rect_near(
            bottom[0].uv,
            Rect::new(0.0, 12.0 / 28.0, 1.0, 16.0 / 28.0)
        ));
        let right = of(Piece::Right);
        assert_eq!(
            right.len(),
            3,
            "the first repeat split at the middle, 150 down"
        );
        assert!(rect_near(right[0].at, Rect::new(382.0, 20.0, 28.0, 150.0)));
        assert!(rect_near(right[1].at, Rect::new(394.0, 170.0, 16.0, 14.0)));
        assert!(
            near(right[1].uv.y, 150.0 / 164.0),
            "carrying on down the picture"
        );
        assert!(rect_near(right[2].at, Rect::new(394.0, 184.0, 16.0, 136.0)));
        assert_eq!(of(Piece::Left).len(), 3);
        let corner = of(Piece::BottomRight);
        assert_eq!(corner.len(), 2, "a band and an arm");
        assert!(rect_near(corner[0].at, Rect::new(378.0, 304.0, 32.0, 16.0)));
        assert!(rect_near(corner[0].uv, Rect::new(0.0, 0.5, 1.0, 0.5)));
        assert!(rect_near(corner[1].at, Rect::new(394.0, 288.0, 16.0, 16.0)));
        assert!(rect_near(corner[1].uv, Rect::new(0.5, 0.0, 0.5, 0.5)));
        let top_left = of(Piece::TopLeft)[0];
        assert!(
            rect_near(top_left.at, Rect::new(10.0, 20.0, 32.0, 32.0)),
            "whole"
        );
        let last = quads.len() - 6;
        assert!(
            quads[last..].iter().all(|quad| matches!(
                quad.piece,
                Piece::TopLeft | Piece::TopRight | Piece::BottomLeft | Piece::BottomRight
            )),
            "the corners drawn last, over the runs"
        );
        for quad in &quads {
            let Rect { x, y, w, h } = quad.at;
            assert!(
                x >= 10.0 - 0.001 && y >= 20.0 - 0.001 && x + w <= 410.001 && y + h <= 320.001,
                "nothing past the window's edge: {quad:?}"
            );
            if y >= 170.0 - 0.001 {
                assert!(
                    x + w <= 26.001 || x >= 393.999 || y >= 303.999,
                    "nothing below the middle deeper than the thickness: {quad:?}"
                );
            } else {
                assert!(y + h <= 170.001, "nothing across the middle: {quad:?}");
            }
        }
    }

    /// A side shorter than two corners cuts each at its middle: the left
    /// corner keeps its left half, the right its right half.
    #[test]
    fn a_short_side_cuts_each_corner_at_its_middle() {
        let window = Rect::new(0.0, 0.0, 40.0, 300.0);
        let quads = lay(window, 16.0, &paper());
        let corner = |piece| {
            *quads
                .iter()
                .find(|quad| quad.piece == piece)
                .expect("a corner")
        };
        let left = corner(Piece::TopLeft);
        let right = corner(Piece::TopRight);
        assert!(rect_near(left.at, Rect::new(0.0, 0.0, 20.0, 32.0)));
        assert!(rect_near(left.uv, Rect::new(0.0, 0.0, 20.0 / 32.0, 1.0)));
        assert!(rect_near(right.at, Rect::new(20.0, 0.0, 20.0, 32.0)));
        assert!(rect_near(
            right.uv,
            Rect::new(12.0 / 32.0, 0.0, 20.0 / 32.0, 1.0)
        ));
        let left_run = quads
            .iter()
            .find(|quad| quad.piece == Piece::Left)
            .expect("a run");
        assert!(near(left_run.at.w, 28.0), "28 deep fits 40 across");
    }

    /// A window less tall than a run is deep keeps the run's outer edge and
    /// cuts its inner side.
    #[test]
    fn a_run_deeper_than_the_window_is_cut_on_its_inner_side() {
        let quads = lay(Rect::new(0.0, 0.0, 200.0, 14.0), 16.0, &paper());
        let bottom = quads
            .iter()
            .find(|quad| quad.piece == Piece::Bottom)
            .expect("a run");
        assert!(rect_near(bottom.at, Rect::new(0.0, 0.0, 164.0, 14.0)));
        assert!(
            rect_near(bottom.uv, Rect::new(0.0, 0.5, 1.0, 0.5)),
            "{:?}",
            bottom.uv
        );
        assert!(lay(Rect::new(0.0, 0.0, 0.0, 10.0), 16.0, &paper()).is_empty());
        assert!(lay(Rect::new(0.0, 0.0, 10.0, 10.0), 0.0, &paper()).is_empty());
    }

    #[test]
    fn the_kits_are_listed_by_pack_and_style_and_named_so() {
        let frames = std::env::temp_dir().join(format!("hydra-frame-kits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&frames);
        let style = |pack: &str, style: &str, toml: bool| {
            let folder = frames.join(KITS).join(pack).join(style);
            std::fs::create_dir_all(&folder).expect("made");
            if toml {
                std::fs::write(folder.join("kit.toml"), "bar = 96\n").expect("written");
            }
        };
        style("frame_kits_wood", "oak", true);
        style("frame_kits_craft", "rope", true);
        style("frame_kits_craft", "half_made", false);
        let names: Vec<String> = list(&frames).into_iter().map(|kit| kit.name).collect();
        assert_eq!(names, ["frame_kits_craft/rope", "frame_kits_wood/oak"]);
        assert_eq!(
            folder(&frames, "frame_kits_craft/rope"),
            Some(frames.join(KITS).join("frame_kits_craft").join("rope"))
        );
        assert_eq!(folder(&frames, "rope"), None, "a pack and a style");
        assert_eq!(folder(&frames, "../x/rope"), None, "plain names only");
        assert!(list(&frames.join("nowhere")).is_empty());
        let _ = std::fs::remove_dir_all(&frames);
    }
}
