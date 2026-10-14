//! A frame: a picture drawn round a window, a card, or a custom window's
//! cells, composed from a library of parts by a recipe.
//!
//! The frames folder, `global/images/frames/` in the data folder, the tree
//! the studio and Hydra read alike, holds the player's own library in
//! `parts/` (`edges/`, `stickers/` and `ornaments/` of PNGs), their recipes
//! beside it, and installed packs in `packs/<pack>/`, each a library and
//! recipes of its own. A frame is a recipe, `<name>.toml`,
//! naming an edge, a sticker for each kind of junction (corner, tee, cross)
//! and any number of ornament rules, each saying which sides it goes on and
//! where along them. A recipe finds a part in its own library first, then
//! every pack's, then the player's own. Every part is authored for the top
//! run (the edge horizontal, the corner sticker top-left, the tee sticker's
//! stem pointing down) and turned for the other sides, by rotation or by
//! mirroring as the recipe says.
//!
//! [`Frame::lay`] places the pieces round a set of touching cells: a run of
//! edge along every line, drawn once where two cells share it and reaching
//! half a thickness through each junction so the runs meet under the
//! sticker; the sticker for each junction's kind, centred on it; and the
//! ornaments where their rules put them. The drawing is a toolkit's: this
//! module only says where each piece goes and which way it faces.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::theme::{Rgb, parse_hex};

/// The most a frame is thick, in points.
pub const MAX_THICKNESS: f32 = 24.0;

/// The folder, under the data folder's `global/images`, that holds the
/// recipes and the parts.
pub const FOLDER: &str = "frames";

/// The folder under the frames folder that holds the fetched packs.
pub const PACKS: &str = "packs";

/// The folder, under the frames folder or a pack's, that holds the parts.
pub const PARTS: &str = "parts";

/// How the top piece is turned for the other sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Turning {
    /// Rotated a quarter turn per side: a compass rose, a rope.
    #[default]
    Rotate,
    /// Reflected, so a handed motif keeps its hand: an arrow, a pennant.
    Mirror,
}

/// How the edge fills a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Run {
    /// Repeated from the run's middle outward.
    #[default]
    Tile,
    /// Drawn once, the run long.
    Stretch,
}

/// A side of a frame. A line between two cells counts as the top when it
/// lies across and the left when it stands up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Across the top.
    Top,
    /// Up the right.
    Right,
    /// Across the bottom.
    Bottom,
    /// Up the left.
    Left,
}

/// Where along a run an ornament goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Once, at the run's middle.
    #[default]
    Middle,
    /// Twice, one inside each sticker.
    Ends,
}

/// A kind of junction, by its arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Junction {
    /// Two arms at a right angle.
    Corner,
    /// Three arms.
    Tee,
    /// Four arms.
    Cross,
}

/// A part's size in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// Its width.
    pub width: u32,
    /// Its height.
    pub height: u32,
}

/// A glow as a recipe writes it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GlowFile {
    /// Its colour, as `#rrggbb`.
    pub color: String,
    /// How far it spreads, in points.
    pub radius: f32,
    /// How strong, 0 to 1; left out, 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<f32>,
    /// The period of a slow breathing of the strength, in seconds; left
    /// out, steady.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulse: Option<f32>,
}

/// A glow behind a part: a blurred copy of the part's own shape, tinted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// Its colour.
    pub color: Rgb,
    /// How far it spreads, in points.
    pub radius: f32,
    /// How strong, 0 to 1.
    pub strength: f32,
    /// The period of its breathing, in seconds, when it breathes.
    pub pulse: Option<f32>,
}

/// The most a glow spreads, in points.
pub const MAX_GLOW: f32 = 32.0;

/// An emission as a recipe writes it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EmissiveFile {
    /// The colour of the hot pixels, as `#rrggbb`.
    pub color: String,
    /// How far from that colour a pixel still counts, 0 to 1; left out, 0.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f32>,
    /// How far the bloom spreads, in points.
    pub radius: f32,
    /// How bright, 0 to 2; left out, 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<f32>,
    /// The period of a slow breathing, in seconds; left out, steady.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulse: Option<f32>,
    /// How far the bloom spills inward past the part, over the content, in
    /// points; left out, none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast: Option<f32>,
}

/// Light from inside a part: its pixels near a colour, bloomed outward in
/// their own colours and added over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emissive {
    /// The colour of the hot pixels.
    pub color: Rgb,
    /// How far from it a pixel still counts, 0 to 1.
    pub tolerance: f32,
    /// How far the bloom spreads, in points.
    pub radius: f32,
    /// How bright, 0 to 2.
    pub strength: f32,
    /// The period of its breathing, in seconds, when it breathes.
    pub pulse: Option<f32>,
    /// How far it spills inward over the content, in points.
    pub cast: f32,
}

/// What a slot does to its part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// A colour the part is multiplied by: a grey part recoloured.
    pub tint: Option<Rgb>,
    /// A glow behind it.
    pub glow: Option<Glow>,
    /// Light from inside it.
    pub emissive: Option<Emissive>,
}

impl Look {
    /// The look `written` in the recipe `name`, each colour read and each
    /// number within its bounds.
    fn read(name: &str, (tint, glow, emissive): Written<'_>) -> Result<Self, String> {
        let colour = |text: &str, what: &str| {
            parse_hex(text).ok_or_else(|| format!("{name}: {what} {text:?} is not a colour."))
        };
        Ok(Self {
            tint: tint.map(|text| colour(text, "tint")).transpose()?,
            glow: glow
                .map(|glow| {
                    Ok::<Glow, String>(Glow {
                        color: colour(&glow.color, "glow colour")?,
                        radius: glow.radius.clamp(0.0, MAX_GLOW),
                        strength: glow.strength.unwrap_or(1.0).clamp(0.0, 1.0),
                        pulse: glow.pulse.filter(|period| *period > 0.0),
                    })
                })
                .transpose()?,
            emissive: emissive
                .map(|hot| {
                    Ok::<Emissive, String>(Emissive {
                        color: colour(&hot.color, "emissive colour")?,
                        tolerance: hot.tolerance.unwrap_or(0.3).clamp(0.0, 1.0),
                        radius: hot.radius.clamp(0.0, MAX_GLOW),
                        strength: hot.strength.unwrap_or(1.0).clamp(0.0, 2.0),
                        pulse: hot.pulse.filter(|period| *period > 0.0),
                        cast: hot.cast.unwrap_or(0.0).clamp(0.0, MAX_GLOW),
                    })
                })
                .transpose()?,
        })
    }
}

/// A slot with its own look, as a recipe writes it in full.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SlotTable {
    /// The part's name in the library.
    pub image: String,
    /// A tint, as `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// A glow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<GlowFile>,
    /// An emission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive: Option<EmissiveFile>,
}

/// Tint, glow and emission as a slot writes them.
type Written<'a> = (
    Option<&'a str>,
    Option<&'a GlowFile>,
    Option<&'a EmissiveFile>,
);

/// A slot as a recipe writes it: a bare name, or a table with its look.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum SlotFile {
    /// The part's name alone.
    Name(String),
    /// The part with its look.
    Full(SlotTable),
}

impl SlotFile {
    /// The part's name.
    #[must_use]
    pub fn image(&self) -> &str {
        match self {
            SlotFile::Name(name) => name,
            SlotFile::Full(table) => &table.image,
        }
    }

    /// Its look as written.
    fn look(&self) -> Written<'_> {
        match self {
            SlotFile::Name(_) => (None, None, None),
            SlotFile::Full(table) => (
                table.tint.as_deref(),
                table.glow.as_ref(),
                table.emissive.as_ref(),
            ),
        }
    }
}

/// The edge as a recipe writes it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeFile {
    /// The edge's name in the library.
    pub image: String,
    /// How it fills a run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<Run>,
    /// A tint, as `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// A glow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<GlowFile>,
    /// An emission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive: Option<EmissiveFile>,
}

/// The stickers as a recipe writes them: one per kind of junction, any left
/// out leaving that seam bare.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StickersFile {
    /// The square every sticker is drawn in, in points; left out, half
    /// again the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// The corner's sticker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<SlotFile>,
    /// The tee's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tee: Option<SlotFile>,
    /// The cross's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cross: Option<SlotFile>,
}

/// One ornament rule as a recipe writes it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OrnamentFile {
    /// The ornament's name in the library.
    pub image: String,
    /// The sides it goes on; left out, the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<Vec<Side>>,
    /// Where along each run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Repeated this many points apart from the middle outward; set, it
    /// takes the place of `place`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<f32>,
    /// Its height in points; the width follows the picture. Left out, the
    /// thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// Only on the outline's runs, not on the lines between cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outer: Option<bool>,
    /// A tint, as `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// A glow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<GlowFile>,
    /// An emission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive: Option<EmissiveFile>,
}

/// A recipe as written.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FrameFile {
    /// The edge's width, in points.
    pub thickness: f32,
    /// How every turned piece is turned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turning>,
    /// The edge.
    pub edge: EdgeFile,
    /// The stickers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stickers: Option<StickersFile>,
    /// The ornament rules.
    #[serde(default, rename = "ornament", skip_serializing_if = "Vec::is_empty")]
    pub ornaments: Vec<OrnamentFile>,
}

/// A part from the library, found and measured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Its name in the library.
    pub name: String,
    /// Its file.
    pub path: PathBuf,
    /// Its size in pixels.
    pub size: Size,
}

/// One ornament rule, its picture found.
#[derive(Clone, Debug, PartialEq)]
pub struct Ornament {
    /// Which picture, as an index into [`Frame::images`].
    pub image: usize,
    /// The sides it goes on.
    pub sides: Vec<Side>,
    /// Where along each run.
    pub place: Place,
    /// Repeated this far apart, when set.
    pub every: Option<f32>,
    /// Its height in points.
    pub height: f32,
    /// Only on the outline's runs.
    pub outer: bool,
    /// Its tint and glow.
    pub look: Look,
}

/// A frame read from its recipe, its parts found.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The recipe's name.
    pub name: String,
    /// The recipe file.
    pub path: PathBuf,
    /// The pack it came in, when it did.
    pub pack: Option<String>,
    /// The edge's width, in points.
    pub thickness: f32,
    /// How every turned piece is turned.
    pub turning: Turning,
    /// Every picture the frame draws; pieces point into it.
    pub images: Vec<Image>,
    /// The edge, as an index into `images`.
    pub edge: usize,
    /// How the edge fills a run.
    pub run: Run,
    /// The edge's tint and glow.
    pub edge_look: Look,
    /// The square every sticker is drawn in, in points.
    pub sticker_size: f32,
    /// The sticker for each kind of junction, as indexes into `images`.
    pub stickers: [Option<usize>; 3],
    /// Each sticker's tint and glow.
    pub sticker_looks: [Look; 3],
    /// The ornament rules.
    pub ornaments: Vec<Ornament>,
}

/// One of a frame's kinds of piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// The edge, along a run.
    Edge,
    /// A sticker on a junction.
    Sticker,
    /// An ornament on a run.
    Ornament,
}

/// A rectangle in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Its left.
    pub x: f32,
    /// Its top.
    pub y: f32,
    /// Its width.
    pub w: f32,
    /// Its height.
    pub h: f32,
}

impl Rect {
    /// A rectangle `w` by `h` centred on `(cx, cy)`.
    #[must_use]
    pub fn centred(cx: f32, cy: f32, w: f32, h: f32) -> Self {
        Self {
            x: cx - w / 2.0,
            y: cy - h / 2.0,
            w,
            h,
        }
    }
}

/// Which way a piece faces: the top piece rotated `quarters` quarter turns
/// clockwise, then reflected left to right when `flipped`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Turn {
    /// Quarter turns clockwise, 0 to 3.
    pub quarters: u8,
    /// Reflected left to right after the turn.
    pub flipped: bool,
}

impl Turn {
    /// As authored.
    pub const AS_IS: Turn = Turn {
        quarters: 0,
        flipped: false,
    };

    const fn new(quarters: u8, flipped: bool) -> Self {
        Self { quarters, flipped }
    }

    /// Whether the piece's width and height swap: an odd number of quarter
    /// turns.
    #[must_use]
    pub const fn sideways(self) -> bool {
        self.quarters % 2 == 1
    }
}

/// A piece placed: which picture, where, and facing which way. A sideways
/// turn's rectangle is already the piece's turned shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// The kind of piece.
    pub part: Part,
    /// Its picture, as an index into [`Frame::images`].
    pub image: usize,
    /// Where it is drawn.
    pub rect: Rect,
    /// Which way it faces.
    pub turn: Turn,
    /// Its slot's tint and glow.
    pub look: Look,
}

/// The arms out of a junction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
struct Arms {
    up: bool,
    right: bool,
    down: bool,
    left: bool,
}

impl Arms {
    fn count(self) -> u8 {
        u8::from(self.up) + u8::from(self.right) + u8::from(self.down) + u8::from(self.left)
    }

    /// The junction's kind and the side it faces; none where two arms run
    /// straight through.
    fn junction(self) -> Option<(Junction, Side)> {
        match self.count() {
            2 => {
                let side = match (self.right, self.down, self.left, self.up) {
                    (true, true, false, false) => Side::Top,
                    (false, true, true, false) => Side::Right,
                    (false, false, true, true) => Side::Bottom,
                    (true, false, false, true) => Side::Left,
                    _ => return None,
                };
                Some((Junction::Corner, side))
            }
            3 => {
                let side = if !self.up {
                    Side::Top
                } else if !self.right {
                    Side::Right
                } else if !self.down {
                    Side::Bottom
                } else {
                    Side::Left
                };
                Some((Junction::Tee, side))
            }
            4 => Some((Junction::Cross, Side::Top)),
            _ => None,
        }
    }
}

/// A line between two junctions, in tenths of a point, with the cells on
/// its two sides counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Line {
    /// Across (constant y) or up (constant x).
    across: bool,
    /// Its constant coordinate.
    at: i64,
    /// Where it starts and ends along the other axis.
    from: i64,
    to: i64,
}

impl Line {
    /// The side the line is drawn as: the outline's own side where one cell
    /// touches it, the top or the left between two.
    fn side(self, cells: &[Rect]) -> (Side, bool) {
        let (mut before, mut after) = (false, false);
        for cell in cells {
            let (x0, x1) = (key(cell.x), key(cell.x + cell.w));
            let (y0, y1) = (key(cell.y), key(cell.y + cell.h));
            if self.across {
                if self.from >= x0 && self.to <= x1 {
                    before |= self.at == y1;
                    after |= self.at == y0;
                }
            } else if self.from >= y0 && self.to <= y1 {
                before |= self.at == x1;
                after |= self.at == x0;
            }
        }
        match (self.across, before, after) {
            (true, false, true) => (Side::Top, true),
            (true, true, false) => (Side::Bottom, true),
            (true, _, _) => (Side::Top, false),
            (false, false, true) => (Side::Left, true),
            (false, true, false) => (Side::Right, true),
            (false, _, _) => (Side::Left, false),
        }
    }
}

/// A coordinate quantised to a tenth of a point, so that cells whose sides
/// coincide within rounding meet.
#[allow(clippy::cast_possible_truncation)]
fn key(value: f32) -> i64 {
    (value * 10.0).round() as i64
}

/// A quantised coordinate back in points.
#[allow(clippy::cast_precision_loss)]
fn pt(key: i64) -> f32 {
    key as f32 / 10.0
}

/// The size of the PNG at `path`, from its header.
fn png_size(path: &Path) -> Result<Size, String> {
    let bytes =
        std::fs::read(path).map_err(|err| format!("{} unreadable: {err}", path.display()))?;
    let signature = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.len() < 24 || bytes[..8] != signature || &bytes[12..16] != b"IHDR" {
        return Err(format!("{} is not a PNG.", path.display()));
    }
    let word =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let size = Size {
        width: word(16),
        height: word(20),
    };
    if size.width == 0 || size.height == 0 {
        return Err(format!("{} is empty.", path.display()));
    }
    Ok(size)
}

/// The parts, each in its own folder of the library.
#[derive(Clone, Copy)]
enum Kind {
    Edge,
    Sticker,
    Ornament,
}

impl Kind {
    const fn folder(self) -> &'static str {
        match self {
            Kind::Edge => "edges",
            Kind::Sticker => "stickers",
            Kind::Ornament => "ornaments",
        }
    }
}

impl Frame {
    /// The recipe at `path`, its parts found in the library beside it
    /// alone.
    ///
    /// # Errors
    /// As [`Frame::read_in`].
    pub fn read(path: &Path) -> Result<Self, String> {
        Self::read_with(path, &[path.parent().unwrap_or(Path::new("")).join(PARTS)])
    }

    /// The recipe at `path` in the frames folder `frames`: its parts found
    /// in the library beside it first, then every pack's, then the player's
    /// own.
    ///
    /// # Errors
    /// The recipe unreadable or malformed, its thickness or sticker size
    /// out of bounds, or a part it names in no library.
    pub fn read_in(path: &Path, frames: &Path) -> Result<Self, String> {
        let own = path.parent().unwrap_or(Path::new("")).join(PARTS);
        let mut libraries = vec![own];
        libraries.extend(Self::packs(frames).into_iter().map(|pack| pack.join(PARTS)));
        libraries.push(frames.join(PARTS));
        libraries.dedup();
        Self::read_with(path, &libraries)
    }

    /// Every pack's folder under `frames`, by name.
    #[must_use]
    pub fn packs(frames: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(frames.join(PACKS)) else {
            return Vec::new();
        };
        let mut packs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        packs.sort();
        packs
    }

    /// The pack a recipe at `path` came in: the folder it is in, when that
    /// is under a `packs` folder.
    fn pack_of(path: &Path) -> Option<String> {
        let folder = path.parent()?;
        (folder.parent()?.file_name()? == PACKS)
            .then(|| {
                folder
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .flatten()
    }

    fn read_with(path: &Path, libraries: &[PathBuf]) -> Result<Self, String> {
        let name = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .ok_or_else(|| format!("{} has no name.", path.display()))?;
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("{} unreadable: {err}", path.display()))?;
        let file: FrameFile =
            toml::from_str(&text).map_err(|err| format!("{}: {err}", path.display()))?;
        if !(0.0..=MAX_THICKNESS).contains(&file.thickness) {
            return Err(format!(
                "{name}: thickness {} is not within 0 to {MAX_THICKNESS}.",
                file.thickness
            ));
        }
        let mut images: Vec<Image> = Vec::new();
        let mut find = |kind: Kind, part: &str| -> Result<usize, String> {
            let file = format!("{part}.png");
            let found = libraries
                .iter()
                .map(|library| library.join(kind.folder()).join(&file))
                .find(|path| path.is_file());
            let Some(path) = found else {
                return Err(format!(
                    "{name}: {}/{file} is in no library.",
                    kind.folder()
                ));
            };
            if let Some(at) = images.iter().position(|image| image.path == path) {
                return Ok(at);
            }
            let size = png_size(&path).map_err(|err| format!("{name}: {err}"))?;
            images.push(Image {
                name: part.to_owned(),
                path,
                size,
            });
            Ok(images.len() - 1)
        };
        let look = |written: Written<'_>| Look::read(&name, written);
        let edge = find(Kind::Edge, &file.edge.image)?;
        let edge_look = look((
            file.edge.tint.as_deref(),
            file.edge.glow.as_ref(),
            file.edge.emissive.as_ref(),
        ))?;
        let stickers_file = file.stickers.unwrap_or_default();
        let sticker_size = stickers_file.size.unwrap_or(file.thickness * 1.5);
        if sticker_size < file.thickness + 1.0 {
            return Err(format!(
                "{name}: sticker size {sticker_size} is under the thickness plus one."
            ));
        }
        let mut stickers = [None; 3];
        let mut sticker_looks = [Look::default(); 3];
        for (slot, part) in [
            stickers_file.corner.as_ref(),
            stickers_file.tee.as_ref(),
            stickers_file.cross.as_ref(),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(part) = part {
                stickers[slot] = Some(find(Kind::Sticker, part.image())?);
                sticker_looks[slot] = look(part.look())?;
            }
        }
        let mut ornaments = Vec::with_capacity(file.ornaments.len());
        for rule in &file.ornaments {
            ornaments.push(Ornament {
                image: find(Kind::Ornament, &rule.image)?,
                sides: rule.sides.clone().unwrap_or_else(|| vec![Side::Top]),
                place: rule.place.unwrap_or_default(),
                every: rule.every.filter(|every| *every > 0.0),
                height: rule.height.unwrap_or(file.thickness).clamp(1.0, 64.0),
                outer: rule.outer.unwrap_or(false),
                look: look((
                    rule.tint.as_deref(),
                    rule.glow.as_ref(),
                    rule.emissive.as_ref(),
                ))?,
            });
        }
        Ok(Self {
            name,
            path: path.to_path_buf(),
            pack: Self::pack_of(path),
            thickness: file.thickness,
            turning: file.turn.unwrap_or_default(),
            images,
            edge,
            run: file.edge.run.unwrap_or_default(),
            edge_look,
            sticker_size,
            stickers,
            sticker_looks,
            ornaments,
        })
    }

    /// Every recipe in the frames folder `frames`: the player's own, then
    /// each pack's, by name; one that does not read is left out.
    #[must_use]
    pub fn list(frames: &Path) -> Vec<Frame> {
        let recipes = |folder: &Path| -> Vec<PathBuf> {
            let Ok(entries) = std::fs::read_dir(folder) else {
                return Vec::new();
            };
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
                .filter(|path| path.file_name().is_none_or(|name| name != "pack.toml"))
                .collect();
            found.sort_by_key(|path| path.to_string_lossy().to_lowercase());
            found
        };
        let mut paths = recipes(frames);
        for pack in Self::packs(frames) {
            paths.extend(recipes(&pack));
        }
        paths
            .iter()
            .filter_map(|path| Frame::read_in(path, frames).ok())
            .collect()
    }

    /// The recipe named `name` in `frames`: the player's own before a
    /// pack's.
    #[must_use]
    pub fn find(frames: &Path, name: &str) -> Option<Frame> {
        let file = format!("{name}.toml");
        let own = frames.join(&file);
        let path = if own.is_file() {
            own
        } else {
            Self::packs(frames)
                .into_iter()
                .map(|pack| pack.join(&file))
                .find(|path| path.is_file())?
        };
        Frame::read_in(&path, frames).ok()
    }

    /// The space a framed layout leaves between its cells: the thickness.
    #[must_use]
    pub const fn gap(&self) -> f32 {
        self.thickness
    }

    /// Points per pixel of the edge: its height drawn as the thickness.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn scale(&self) -> f32 {
        self.thickness / self.images[self.edge].size.height as f32
    }

    /// A junction's slot among the stickers.
    const fn slot(junction: Junction) -> usize {
        match junction {
            Junction::Corner => 0,
            Junction::Tee => 1,
            Junction::Cross => 2,
        }
    }

    /// The sticker for `junction`.
    #[must_use]
    pub fn sticker(&self, junction: Junction) -> Option<usize> {
        self.stickers[Self::slot(junction)]
    }

    /// How a top-run piece faces on `side`.
    fn turn(&self, side: Side) -> Turn {
        match (self.turning, side) {
            (_, Side::Top) => Turn::AS_IS,
            (Turning::Rotate | Turning::Mirror, Side::Right) => Turn::new(1, false),
            (Turning::Rotate, Side::Bottom) => Turn::new(2, false),
            (Turning::Rotate, Side::Left) => Turn::new(3, false),
            (Turning::Mirror, Side::Bottom) => Turn::new(2, true),
            (Turning::Mirror, Side::Left) => Turn::new(1, true),
        }
    }

    /// How a corner sticker faces on `side`: top-left as authored, the rest
    /// round clockwise.
    fn corner_turn(&self, side: Side) -> Turn {
        match (self.turning, side) {
            (_, Side::Top) => Turn::AS_IS,
            (Turning::Rotate, Side::Right) => Turn::new(1, false),
            (_, Side::Bottom) => Turn::new(2, false),
            (Turning::Rotate, Side::Left) => Turn::new(3, false),
            (Turning::Mirror, Side::Right) => Turn::new(0, true),
            (Turning::Mirror, Side::Left) => Turn::new(2, true),
        }
    }

    /// The lines between junctions round `cells`, each once. A junction is
    /// a cell's corner, so a cell's side splits only where another cell's
    /// corner lies on it.
    fn lines(cells: &[Rect]) -> Vec<Line> {
        let mut corners: Vec<(i64, i64)> = Vec::new();
        for cell in cells {
            let (x0, x1) = (key(cell.x), key(cell.x + cell.w));
            let (y0, y1) = (key(cell.y), key(cell.y + cell.h));
            corners.extend([(x0, y0), (x1, y0), (x0, y1), (x1, y1)]);
        }
        corners.sort_unstable();
        corners.dedup();
        // The corners on a line at `at` along `axis`, between `lo` and `hi`.
        let between = |across: bool, at: i64, lo: i64, hi: i64| -> Vec<i64> {
            let mut along: Vec<i64> = corners
                .iter()
                .filter_map(|&(x, y)| {
                    let (fixed, free) = if across { (y, x) } else { (x, y) };
                    (fixed == at && free >= lo && free <= hi).then_some(free)
                })
                .collect();
            along.sort_unstable();
            along.dedup();
            along
        };
        let mut lines = Vec::new();
        for cell in cells {
            let (x0, x1) = (key(cell.x), key(cell.x + cell.w));
            let (y0, y1) = (key(cell.y), key(cell.y + cell.h));
            for at in [y0, y1] {
                for pair in between(true, at, x0, x1).windows(2) {
                    lines.push(Line {
                        across: true,
                        at,
                        from: pair[0],
                        to: pair[1],
                    });
                }
            }
            for at in [x0, x1] {
                for pair in between(false, at, y0, y1).windows(2) {
                    lines.push(Line {
                        across: false,
                        at,
                        from: pair[0],
                        to: pair[1],
                    });
                }
            }
        }
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    /// The arms at every junction of `lines`, by position, top to bottom
    /// and left to right.
    fn junctions(lines: &[Line]) -> Vec<((i64, i64), Arms)> {
        let mut arms: Vec<((i64, i64), Arms)> = Vec::new();
        let mut arm = |at: (i64, i64), set: fn(&mut Arms)| {
            if let Some((_, arms)) = arms.iter_mut().find(|(where_, _)| *where_ == at) {
                set(arms);
            } else {
                let mut new = Arms::default();
                set(&mut new);
                arms.push((at, new));
            }
        };
        for line in lines {
            if line.across {
                arm((line.from, line.at), |a| a.right = true);
                arm((line.to, line.at), |a| a.left = true);
            } else {
                arm((line.at, line.from), |a| a.down = true);
                arm((line.at, line.to), |a| a.up = true);
            }
        }
        arms.sort_by_key(|(at, _)| (at.1, at.0));
        arms
    }

    /// The ornaments of `rule` along one run of `length` points, as
    /// distances from the run's start.
    fn along(&self, rule: &Ornament, length: f32, width: f32) -> Vec<f32> {
        let clear = self.sticker_size / 2.0 + width / 2.0;
        let middle = length / 2.0;
        if let Some(every) = rule.every {
            // A point apart at the least: a run holds as many as it is long.
            let every = every.max(1.0);
            let mut spots = vec![middle];
            let mut step = every;
            while middle + step + width / 2.0 <= length - clear {
                spots.push(middle - step);
                spots.push(middle + step);
                step += every;
            }
            spots
        } else {
            match rule.place {
                Place::Middle => vec![middle],
                Place::Ends => {
                    if clear * 2.0 <= length {
                        vec![clear, length - clear]
                    } else {
                        Vec::new()
                    }
                }
            }
        }
    }

    /// The pieces round `cells`, touching rectangles: the runs, then the
    /// ornaments, then the stickers, in drawing order.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn lay(&self, cells: &[Rect]) -> Vec<Piece> {
        let lines = Self::lines(cells);
        let t = self.thickness;
        let half = t / 2.0;
        let mut pieces = Vec::new();
        for line in &lines {
            let (at, from, to) = (pt(line.at), pt(line.from), pt(line.to));
            let (side, _) = line.side(cells);
            // Through each junction by half a thickness, so the runs meet.
            let rect = if line.across {
                Rect {
                    x: from - half,
                    y: at - half,
                    w: to - from + t,
                    h: t,
                }
            } else {
                Rect {
                    x: at - half,
                    y: from - half,
                    w: t,
                    h: to - from + t,
                }
            };
            pieces.push(Piece {
                part: Part::Edge,
                image: self.edge,
                rect,
                turn: self.turn(side),
                look: self.edge_look,
            });
        }
        for rule in &self.ornaments {
            let picture = self.images[rule.image].size;
            let width = rule.height * picture.width as f32 / picture.height as f32;
            for line in &lines {
                let (side, outer) = line.side(cells);
                if !rule.sides.contains(&side) || (rule.outer && !outer) {
                    continue;
                }
                let (at, from, to) = (pt(line.at), pt(line.from), pt(line.to));
                for spot in self.along(rule, to - from, width) {
                    let rect = if line.across {
                        Rect::centred(from + spot, at, width, rule.height)
                    } else {
                        Rect::centred(at, from + spot, rule.height, width)
                    };
                    pieces.push(Piece {
                        part: Part::Ornament,
                        image: rule.image,
                        rect,
                        turn: self.turn(side),
                        look: rule.look,
                    });
                }
            }
        }
        for ((x, y), arms) in Self::junctions(&lines) {
            let Some((junction, side)) = arms.junction() else {
                continue;
            };
            let Some(image) = self.sticker(junction) else {
                continue;
            };
            let turn = match junction {
                Junction::Corner => self.corner_turn(side),
                Junction::Tee => self.turn(side),
                Junction::Cross => Turn::AS_IS,
            };
            pieces.push(Piece {
                part: Part::Sticker,
                image,
                rect: Rect::centred(pt(x), pt(y), self.sticker_size, self.sticker_size),
                turn,
                look: self.sticker_looks[Self::slot(junction)],
            });
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG's header alone: enough to be read for its size.
    fn png(path: &Path, width: u32, height: u32) {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend([0, 0, 0, 13]);
        bytes.extend(b"IHDR");
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        std::fs::write(path, bytes).unwrap();
    }

    /// A frames folder with a small library, and the path of `name`'s
    /// recipe written as `toml`.
    fn recipe(name: &str, toml: &str) -> PathBuf {
        // A folder per recipe: the tests run at once, each writing its own.
        let frames = std::env::temp_dir()
            .join(format!("hydra-frames-{}", std::process::id()))
            .join(name)
            .join(FOLDER);
        let _ = std::fs::remove_dir_all(&frames);
        let parts = frames.join(PARTS);
        for kind in ["edges", "stickers", "ornaments"] {
            std::fs::create_dir_all(parts.join(kind)).unwrap();
        }
        png(&parts.join("edges/oak.png"), 96, 48);
        png(&parts.join("stickers/compass.png"), 72, 72);
        png(&parts.join("stickers/nail.png"), 64, 64);
        png(&parts.join("ornaments/leaf.png"), 120, 60);
        png(&parts.join("ornaments/acorn.png"), 40, 40);
        let path = frames.join(format!("{name}.toml"));
        std::fs::write(&path, toml).unwrap();
        path
    }

    const FULL: &str = "thickness = 12\n[edge]\nimage = \"oak\"\n[stickers]\nsize = 18\ncorner = \"compass\"\ntee = \"nail\"\ncross = \"nail\"\n[[ornament]]\nimage = \"leaf\"\nheight = 16\n";

    /// A pack's recipe finds its own parts first, then another pack's, then
    /// the player's; and the listing says which pack each came in.
    #[test]
    fn a_packs_recipe_looks_in_its_own_library_then_the_others() {
        let own = recipe("packed", "thickness = 12\n[edge]\nimage = \"oak\"\n");
        let frames = own.parent().unwrap().to_path_buf();
        let pack = |name: &str| {
            let folder = frames.join(PACKS).join(name);
            for kind in ["edges", "stickers", "ornaments"] {
                std::fs::create_dir_all(folder.join(PARTS).join(kind)).unwrap();
            }
            std::fs::write(folder.join("pack.toml"), "name = \"x\"\nversion = \"1\"\n").unwrap();
            folder
        };
        let (ember, frost) = (pack("ember"), pack("frost"));
        png(&ember.join("parts/edges/oak.png"), 200, 50);
        png(&frost.join("parts/stickers/snow.png"), 72, 72);
        let toml = "thickness = 12\n[edge]\nimage = \"oak\"\n[stickers]\ncorner = \"snow\"\n[[ornament]]\nimage = \"leaf\"\n";
        let path = ember.join("lava.toml");
        std::fs::write(&path, toml).unwrap();

        let frame = Frame::read_in(&path, &frames).unwrap();
        assert_eq!(frame.pack.as_deref(), Some("ember"));
        assert_eq!(
            frame.images[frame.edge].size.width, 200,
            "its own oak, not the player's"
        );
        assert!(
            frame.images[frame.sticker(Junction::Corner).unwrap()]
                .path
                .starts_with(&frost),
            "frost's snow"
        );
        assert!(
            frame.images[frame.ornaments[0].image]
                .path
                .starts_with(frames.join(PARTS)),
            "the player's leaf"
        );
        assert!(
            Frame::read(&path).unwrap_err().contains("snow"),
            "alone, its own library only"
        );

        let listed = Frame::list(&frames);
        let names: Vec<(String, Option<String>)> = listed
            .iter()
            .map(|f| (f.name.clone(), f.pack.clone()))
            .collect();
        assert_eq!(
            names,
            [
                ("packed".to_owned(), None),
                ("lava".to_owned(), Some("ember".to_owned()))
            ]
        );
        assert_eq!(Frame::find(&frames, "lava").map(|f| f.path), Some(path));
    }

    fn count(pieces: &[Piece], part: Part) -> usize {
        pieces.iter().filter(|p| p.part == part).count()
    }

    #[test]
    fn a_slot_takes_a_tint_and_a_glow_and_its_pieces_carry_them() {
        let toml = "thickness = 12\n\
            [edge]\nimage = \"oak\"\ntint = \"#c8b89a\"\n\
            glow = { color = \"#4060ff\", radius = 6, strength = 0.8 }\n\
            [stickers]\nsize = 18\n\
            corner = { image = \"compass\", glow = { color = \"#ffd040\", radius = 40, pulse = 2.5 } }\n\
            tee = \"nail\"\n\
            [[ornament]]\nimage = \"leaf\"\nheight = 16\ntint = \"#ffffff\"\n";
        let frame = Frame::read(&recipe("glowing", toml)).unwrap();
        let edge = frame.edge_look;
        assert_eq!(edge.tint, Some([0xc8, 0xb8, 0x9a]));
        let glow = edge.glow.unwrap();
        assert_eq!(glow.color, [0x40, 0x60, 0xff]);
        assert!((glow.radius - 6.0).abs() < f32::EPSILON);
        assert!((glow.strength - 0.8).abs() < f32::EPSILON);
        assert_eq!(glow.pulse, None, "steady");
        let corner = frame.sticker_looks[0].glow.unwrap();
        assert!((corner.radius - MAX_GLOW).abs() < f32::EPSILON, "at most");
        assert!(
            (corner.strength - 1.0).abs() < f32::EPSILON,
            "full by default"
        );
        assert_eq!(corner.pulse, Some(2.5));
        assert_eq!(
            frame.sticker_looks[1],
            Look::default(),
            "a bare name has no look"
        );
        assert_eq!(frame.ornaments[0].look.tint, Some([0xff; 3]));

        let pieces = frame.lay(&[Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        }]);
        assert!(
            pieces
                .iter()
                .filter(|p| p.part == Part::Edge)
                .all(|p| p.look == edge)
        );
        assert!(
            pieces
                .iter()
                .filter(|p| p.part == Part::Sticker)
                .all(|p| p.look.glow == Some(corner))
        );
        assert!(
            pieces
                .iter()
                .filter(|p| p.part == Part::Ornament)
                .all(|p| p.look.tint == Some([0xff; 3]))
        );

        let bad = |name: &str, toml: &str| Frame::read(&recipe(name, toml)).unwrap_err();
        assert!(
            bad(
                "bad-tint",
                "thickness = 12\n[edge]\nimage = \"oak\"\ntint = \"wood\"\n"
            )
            .contains("tint")
        );
        assert!(
            bad(
                "bad-glow",
                "thickness = 12\n[edge]\nimage = \"oak\"\nglow = { color = \"blue\", radius = 4 }\n"
            )
            .contains("glow colour")
        );
        assert!(bad("glow-key", "thickness = 12\n[edge]\nimage = \"oak\"\nglow = { color = \"#fff\", radius = 4, blur = 1 }\n").contains("blur"));
        assert!(bad("slot-key", "thickness = 12\n[edge]\nimage = \"oak\"\n[stickers]\ncorner = { image = \"compass\", size = 3 }\n").contains("corner"));
    }

    #[test]
    fn an_emission_reads_with_its_defaults_and_bounds() {
        let toml = "thickness = 12\n\
            [edge]\nimage = \"oak\"\n\
            emissive = { color = \"#ff6a20\", radius = 8, strength = 1.2, pulse = 3 }\n\
            [[ornament]]\nimage = \"leaf\"\n\
            emissive = { color = \"#a0e0ff\", tolerance = 2, radius = 50, strength = 5, cast = 6 }\n";
        let frame = Frame::read(&recipe("lava", toml)).unwrap();
        let hot = frame.edge_look.emissive.unwrap();
        assert_eq!(hot.color, [0xff, 0x6a, 0x20]);
        assert!((hot.tolerance - 0.3).abs() < f32::EPSILON, "by default");
        assert!(
            (hot.strength - 1.2).abs() < f32::EPSILON,
            "over one is allowed"
        );
        assert_eq!(hot.pulse, Some(3.0));
        assert!((hot.cast - 0.0).abs() < f32::EPSILON, "no spill by default");
        let ice = frame.ornaments[0].look.emissive.unwrap();
        assert!((ice.tolerance - 1.0).abs() < f32::EPSILON, "at most");
        assert!((ice.radius - MAX_GLOW).abs() < f32::EPSILON, "at most");
        assert!((ice.strength - 2.0).abs() < f32::EPSILON, "at most");
        assert!((ice.cast - 6.0).abs() < f32::EPSILON);
        assert!(frame.edge_look.glow.is_none());
        let pieces = frame.lay(&[Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        }]);
        assert!(
            pieces
                .iter()
                .filter(|p| p.part == Part::Edge)
                .all(|p| p.look.emissive == Some(hot))
        );

        let bad = |name: &str, toml: &str| Frame::read(&recipe(name, toml)).unwrap_err();
        assert!(bad("hot-colour", "thickness = 12\n[edge]\nimage = \"oak\"\nemissive = { color = \"lava\", radius = 4 }\n").contains("emissive colour"));
        assert!(bad("hot-key", "thickness = 12\n[edge]\nimage = \"oak\"\nemissive = { color = \"#fff\", radius = 4, heat = 1 }\n").contains("heat"));
    }

    fn of(pieces: &[Piece], part: Part) -> Vec<&Piece> {
        pieces.iter().filter(|p| p.part == part).collect()
    }

    #[test]
    fn a_recipe_reads_and_each_fault_is_refused() {
        let path = recipe("rangerly", FULL);
        let frame = Frame::read(&path).unwrap();
        assert_eq!(frame.name, "rangerly");
        assert_eq!(frame.turning, Turning::Rotate);
        assert_eq!(frame.run, Run::Tile);
        assert_eq!(frame.images.len(), 4, "oak, compass, nail once, leaf");
        assert_eq!(
            frame.images[frame.edge].size,
            Size {
                width: 96,
                height: 48
            }
        );
        assert!((frame.scale() - 0.25).abs() < f32::EPSILON);
        assert!((frame.gap() - 12.0).abs() < f32::EPSILON);
        assert_eq!(frame.sticker(Junction::Tee), frame.sticker(Junction::Cross));
        assert_eq!(frame.ornaments[0].sides, vec![Side::Top]);

        let frames = path.parent().unwrap();
        let listed = Frame::list(frames);
        assert!(
            listed
                .iter()
                .any(|f| f.name == "rangerly" && f.pack.is_none())
        );
        assert_eq!(
            Frame::find(frames, "rangerly").map(|f| f.path),
            Some(path.clone())
        );
        assert!(Frame::find(frames, "nope").is_none());

        let bad = |name: &str, toml: &str| Frame::read(&recipe(name, toml)).unwrap_err();
        assert!(bad("thick", "thickness = 30\n[edge]\nimage = \"oak\"\n").contains("thickness"));
        assert!(
            bad(
                "small",
                "thickness = 12\n[edge]\nimage = \"oak\"\n[stickers]\nsize = 12\n"
            )
            .contains("sticker size")
        );
        assert!(
            bad("missing", "thickness = 12\n[edge]\nimage = \"teak\"\n").contains("edges/teak.png")
        );
        assert!(
            bad(
                "extra",
                "thickness = 12\nbevel = 1\n[edge]\nimage = \"oak\"\n"
            )
            .contains("bevel")
        );
        assert!(bad("no-edge", "thickness = 12\n").contains("edge"));

        let bare =
            Frame::read(&recipe("bare", "thickness = 12\n[edge]\nimage = \"oak\"\n")).unwrap();
        assert_eq!(bare.stickers, [None; 3]);
        assert!(bare.ornaments.is_empty());
        assert!(
            (bare.sticker_size - 18.0).abs() < f32::EPSILON,
            "half again by default"
        );
    }

    #[test]
    fn a_window_is_four_runs_meeting_under_four_corner_stickers() {
        let frame = Frame::read(&recipe("window", FULL)).unwrap();
        let cell = Rect {
            x: 100.0,
            y: 50.0,
            w: 300.0,
            h: 200.0,
        };
        let pieces = frame.lay(&[cell]);
        assert_eq!(count(&pieces, Part::Edge), 4);
        assert_eq!(count(&pieces, Part::Sticker), 4);
        assert_eq!(
            count(&pieces, Part::Ornament),
            1,
            "the leaf on the top only"
        );

        let edges = of(&pieces, Part::Edge);
        let top = edges
            .iter()
            .find(|p| p.rect.y < 50.0 && p.rect.w > p.rect.h)
            .unwrap();
        assert_eq!(
            top.rect,
            Rect {
                x: 94.0,
                y: 44.0,
                w: 312.0,
                h: 12.0
            },
            "through both junctions"
        );
        assert_eq!(top.turn, Turn::AS_IS);
        let left = edges
            .iter()
            .find(|p| p.rect.x < 100.0 && p.rect.h > p.rect.w)
            .unwrap();
        assert_eq!(
            left.rect,
            Rect {
                x: 94.0,
                y: 44.0,
                w: 12.0,
                h: 212.0
            }
        );
        assert_eq!(
            left.turn,
            Turn::new(3, false),
            "the top run turned anticlockwise"
        );
        let bottom = edges.iter().find(|p| p.rect.y > 200.0).unwrap();
        assert_eq!(bottom.turn, Turn::new(2, false));

        let stickers = of(&pieces, Part::Sticker);
        assert_eq!(
            stickers[0].rect,
            Rect {
                x: 91.0,
                y: 41.0,
                w: 18.0,
                h: 18.0
            },
            "centred on the junction"
        );
        assert_eq!(stickers[0].turn, Turn::AS_IS, "top-left as authored");
        assert_eq!(
            stickers[1].turn,
            Turn::new(1, false),
            "top-right a quarter turn"
        );
        assert_eq!(
            stickers[2].turn,
            Turn::new(3, false),
            "bottom-left three quarters"
        );
        assert_eq!(stickers[3].turn, Turn::new(2, false), "bottom-right a half");
        assert!(
            stickers
                .iter()
                .all(|s| s.image == frame.sticker(Junction::Corner).unwrap())
        );

        let leaf = of(&pieces, Part::Ornament)[0];
        assert_eq!(
            leaf.rect,
            Rect::centred(250.0, 50.0, 32.0, 16.0),
            "the picture's shape at its height"
        );
    }

    #[test]
    fn mirroring_reflects_the_corners_and_the_far_sides() {
        let frame = Frame::read(&recipe("mirror", &format!("turn = \"mirror\"\n{FULL}"))).unwrap();
        let pieces = frame.lay(&[Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        }]);
        let corners: Vec<Turn> = of(&pieces, Part::Sticker).iter().map(|p| p.turn).collect();
        assert_eq!(
            corners,
            [
                Turn::AS_IS,
                Turn::new(0, true),
                Turn::new(2, true),
                Turn::new(2, false)
            ]
        );
        let edges = of(&pieces, Part::Edge);
        assert!(
            edges
                .iter()
                .any(|p| p.rect.x < 0.0 && p.turn == Turn::new(1, true)),
            "the left run is the right's reflected"
        );
        assert!(
            edges
                .iter()
                .any(|p| p.rect.y > 50.0 && p.turn == Turn::new(2, true)),
            "the bottom is the top's reflected"
        );
    }

    #[test]
    fn ornament_rules_pick_their_sides_places_and_the_outline() {
        let toml = "thickness = 12\n[edge]\nimage = \"oak\"\n[stickers]\nsize = 18\n\
            [[ornament]]\nimage = \"leaf\"\nsides = [\"top\", \"bottom\"]\nouter = true\nheight = 16\n\
            [[ornament]]\nimage = \"acorn\"\nsides = [\"left\", \"right\"]\nplace = \"ends\"\nheight = 10\n\
            [[ornament]]\nimage = \"acorn\"\nsides = [\"top\"]\nevery = 40\nheight = 8\nouter = true\n";
        let frame = Frame::read(&recipe("rules", toml)).unwrap();
        let cells = [
            Rect {
                x: 0.0,
                y: 0.0,
                w: 200.0,
                h: 100.0,
            },
            Rect {
                x: 0.0,
                y: 100.0,
                w: 200.0,
                h: 100.0,
            },
        ];
        let pieces = frame.lay(&cells);
        let leaves: Vec<&Piece> = pieces
            .iter()
            .filter(|p| p.part == Part::Ornament && (p.rect.h - 16.0).abs() < 0.01)
            .collect();
        assert_eq!(
            leaves.len(),
            2,
            "the outline's top and bottom, not the line between"
        );
        assert_eq!(leaves[0].rect, Rect::centred(100.0, 0.0, 32.0, 16.0));
        assert_eq!(leaves[1].rect, Rect::centred(100.0, 200.0, 32.0, 16.0));
        assert_eq!(leaves[1].turn, Turn::new(2, false));

        let acorns_up: Vec<&Piece> = pieces
            .iter()
            .filter(|p| p.part == Part::Ornament && p.turn.sideways())
            .collect();
        assert_eq!(acorns_up.len(), 8, "two per upright run, four runs");
        assert_eq!(
            acorns_up[0].rect,
            Rect::centred(0.0, 14.0, 10.0, 10.0),
            "inside the sticker: 9 plus half of 10"
        );
        assert_eq!(acorns_up[0].turn, Turn::new(3, false));

        let spaced: Vec<&Piece> = pieces
            .iter()
            .filter(|p| {
                p.part == Part::Ornament && (p.rect.h - 8.0).abs() < 0.01 && !p.turn.sideways()
            })
            .collect();
        let mut xs: Vec<f32> = spaced.iter().map(|p| p.rect.x + 4.0).collect();
        xs.sort_by(f32::total_cmp);
        assert_eq!(
            xs,
            vec![20.0, 60.0, 100.0, 140.0, 180.0],
            "every 40 from the middle, stopping clear of the stickers"
        );
        assert!(
            spaced.iter().all(|p| p.rect.y < 50.0),
            "the outline's top only"
        );
    }

    /// Ornaments repeated closer than a point apart are a point apart: a run
    /// holds a few hundred at most, however small `every` is.
    #[test]
    fn ornaments_are_at_least_a_point_apart() {
        let toml = "thickness = 12\n[edge]\nimage = \"oak\"\n[stickers]\nsize = 18\n\
            [[ornament]]\nimage = \"acorn\"\nsides = [\"top\"]\nevery = 0.000001\nheight = 8\nouter = true\n";
        let frame = Frame::read(&recipe("tiny-every", toml)).unwrap();
        let cell = Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 100.0,
        };
        let ornaments = frame
            .lay(&[cell])
            .into_iter()
            .filter(|p| p.part == Part::Ornament)
            .count();
        assert!(
            (2..=200).contains(&ornaments),
            "{ornaments} along a run of 200"
        );
    }

    #[test]
    fn a_row_of_two_shares_its_middle_line_and_gets_two_tees() {
        let frame = Frame::read(&recipe("row", FULL)).unwrap();
        let cells = [
            Rect {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 80.0,
            },
            Rect {
                x: 100.0,
                y: 0.0,
                w: 100.0,
                h: 80.0,
            },
        ];
        let pieces = frame.lay(&cells);
        assert_eq!(
            count(&pieces, Part::Edge),
            7,
            "four top and bottom halves, three uprights"
        );
        let stickers = of(&pieces, Part::Sticker);
        assert_eq!(stickers.len(), 6);
        let tees: Vec<&&Piece> = stickers
            .iter()
            .filter(|s| s.image == frame.sticker(Junction::Tee).unwrap())
            .collect();
        assert_eq!(tees.len(), 2);
        assert_eq!(tees[0].rect, Rect::centred(100.0, 0.0, 18.0, 18.0));
        assert_eq!(tees[0].turn, Turn::AS_IS, "the top tee's stem points down");
        assert_eq!(tees[1].turn, Turn::new(2, false), "the bottom tee's up");
        assert_eq!(
            count(&pieces, Part::Ornament),
            2,
            "the leaf on each half of the top"
        );
    }

    #[test]
    fn a_grid_of_four_gets_one_cross_and_four_tees() {
        let frame = Frame::read(&recipe("grid", FULL)).unwrap();
        let cells = [
            Rect {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0,
            },
            Rect {
                x: 100.0,
                y: 0.0,
                w: 100.0,
                h: 100.0,
            },
            Rect {
                x: 0.0,
                y: 100.0,
                w: 100.0,
                h: 100.0,
            },
            Rect {
                x: 100.0,
                y: 100.0,
                w: 100.0,
                h: 100.0,
            },
        ];
        let pieces = frame.lay(&cells);
        assert_eq!(count(&pieces, Part::Edge), 12);
        let stickers = of(&pieces, Part::Sticker);
        assert_eq!(stickers.len(), 9);
        let cross = stickers
            .iter()
            .find(|s| (s.rect.x - 91.0).abs() < 0.01 && (s.rect.y - 91.0).abs() < 0.01)
            .unwrap();
        assert_eq!(cross.image, frame.sticker(Junction::Cross).unwrap());
        assert_eq!(cross.turn, Turn::AS_IS);
        let left_tee = stickers
            .iter()
            .find(|s| (s.rect.x + 9.0).abs() < 0.01 && (s.rect.y - 91.0).abs() < 0.01)
            .unwrap();
        assert_eq!(
            left_tee.turn,
            Turn::new(3, false),
            "the left tee's stem points right"
        );
        let right_tee = stickers
            .iter()
            .find(|s| (s.rect.x - 191.0).abs() < 0.01 && (s.rect.y - 91.0).abs() < 0.01)
            .unwrap();
        assert_eq!(
            right_tee.turn,
            Turn::new(1, false),
            "the right tee's stem points left"
        );
        assert_eq!(
            count(&pieces, Part::Ornament),
            4,
            "the leaf on the top runs: two outer, two between"
        );
    }

    #[test]
    fn a_frame_without_stickers_leaves_the_junctions_to_the_edges() {
        let frame =
            Frame::read(&recipe("bare", "thickness = 12\n[edge]\nimage = \"oak\"\n")).unwrap();
        let pieces = frame.lay(&[Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        }]);
        assert_eq!(count(&pieces, Part::Edge), 4);
        assert_eq!(count(&pieces, Part::Sticker), 0);
        assert_eq!(count(&pieces, Part::Ornament), 0);
    }

    #[test]
    fn a_wide_cell_under_two_narrow_ones_splits_its_top_at_the_junction() {
        let frame = Frame::read(&recipe("stack", FULL)).unwrap();
        let cells = [
            Rect {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 50.0,
            },
            Rect {
                x: 100.0,
                y: 0.0,
                w: 100.0,
                h: 50.0,
            },
            Rect {
                x: 0.0,
                y: 50.0,
                w: 200.0,
                h: 100.0,
            },
        ];
        let pieces = frame.lay(&cells);
        assert_eq!(
            count(&pieces, Part::Edge),
            10,
            "two tops, the shared line in two, the bottom, three uprights, two lower uprights"
        );
        let tee = frame.sticker(Junction::Tee).unwrap();
        assert_eq!(
            of(&pieces, Part::Sticker)
                .iter()
                .filter(|s| s.image == tee)
                .count(),
            4,
            "the top middle, both ends of the shared line, and where the middle upright meets it"
        );
    }
}
