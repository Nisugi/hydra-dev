//! A button's icon: a cell of a sheet of icons, or an image of its own,
//! scaled to the button; drawn grey or not, with a border of one colour or
//! two.
//!
//! **As a file writes one**, any of the ways a hotbar file written for
//! Vellum does, and Hydra's own short way for an image:
//!
//! ```toml
//! icon = { sheet = "rogue", cell = 5 }                      # a sheet's cell
//! icon = { icon = { sheet_cell = { sheet = "rogue", cell = 5 } } }
//! icon = { icon = { image = { path = "sword.png" } } }      # an image
//! icon = { image = "sword.png", grayscale = true }          # the same, short
//! icon = { sheet = "rogue", cell = 5, border = "#00ff00", border_end = "#004400",
//!          border_dir = "radial", border_width = 3 }
//! ```
//!
//! A cell is counted from 1, along each row of the sheet and then down.
//! Written back, a cell is the first way and an image the third, which
//! Vellum reads too.
//!
//! **The sheets** are named in `icons.toml` in the icons folder, each its
//! picture and its cells' size:
//!
//! ```toml
//! [sheets.rogue]
//! path = "rogue.png"    # in the icons folder, or anywhere
//! cell = 64             # its cells' edge, in pixels; 64 unless it says
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The icons manifest's name in the icons folder.
pub const SHEETS: &str = "icons.toml";

/// A sheet's cells' edge in pixels, unless it says.
pub const CELL: u32 = 64;

/// A button's face: its label, its icon, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconMode {
    /// The label alone.
    #[default]
    Text,
    /// The icon alone.
    Icon,
    /// The icon with the label under it.
    IconAndLabel,
}

impl IconMode {
    /// The label alone.
    #[must_use]
    pub fn is_text(&self) -> bool {
        *self == Self::Text
    }
}

/// The way a two-colour border runs from one colour to the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientDir {
    /// Left to right.
    #[default]
    Horizontal,
    /// Top to bottom.
    Vertical,
    /// Top left to bottom right.
    DiagonalDown,
    /// Bottom left to top right.
    DiagonalUp,
    /// The middle out.
    Radial,
    /// The middle out, square.
    Square,
}

impl GradientDir {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes a reference"
    )]
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// What an icon shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Art {
    /// A sheet's cell, counted from 1.
    Cell {
        /// The sheet's name in the manifest.
        sheet: String,
        /// The cell, counted from 1 along each row.
        cell: u32,
    },
    /// An image of its own: in the icons folder, or anywhere.
    Image(String),
    /// None: the label shows.
    None,
}

/// A button's icon.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "IconDe", into = "IconSer")]
pub struct Icon {
    /// What it shows.
    pub art: Art,
    /// Drawn grey, as it is too while dimmed.
    pub grayscale: bool,
    /// A border over it, `#rrggbb`.
    pub border: Option<String>,
    /// Its width in pixels, 1 to 10; 2 unless it says.
    pub border_width: Option<u8>,
    /// The border's other colour, run to along `border_dir`.
    pub border_end: Option<String>,
    /// The way the border runs from its colour to its other.
    pub border_dir: GradientDir,
}

impl Icon {
    /// An icon showing `art`, plain.
    #[must_use]
    pub fn of(art: Art) -> Self {
        Self {
            art,
            grayscale: false,
            border: None,
            border_width: None,
            border_end: None,
            border_dir: GradientDir::default(),
        }
    }
}

/// An icon as a file may write it.
#[derive(Deserialize)]
struct IconDe {
    #[serde(default)]
    icon: Option<RefDe>,
    #[serde(default)]
    sheet: Option<String>,
    #[serde(default)]
    cell: Option<u32>,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    grayscale: bool,
    #[serde(default)]
    border: Option<String>,
    #[serde(default)]
    border_width: Option<u8>,
    #[serde(default)]
    border_end: Option<String>,
    #[serde(default)]
    border_dir: GradientDir,
}

/// What `icon = { ... }` inside an icon names.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RefDe {
    Default,
    None,
    Image { path: String },
    SheetCell { sheet: String, cell: u32 },
}

impl TryFrom<IconDe> for Icon {
    type Error = String;

    fn try_from(de: IconDe) -> Result<Self, String> {
        let art = match (de.icon, de.sheet, de.cell, de.image) {
            (Some(RefDe::SheetCell { sheet, cell }), ..) | (None, Some(sheet), Some(cell), _) => {
                Art::Cell { sheet, cell }
            }
            (Some(RefDe::Image { path }), ..) | (None, None, None, Some(path)) => Art::Image(path),
            (Some(RefDe::Default | RefDe::None), ..) => Art::None,
            _ => return Err("an icon names a sheet and its cell, or an image".to_owned()),
        };
        if let Art::Cell { cell: 0, .. } = art {
            return Err("a sheet's cells are counted from 1".to_owned());
        }
        Ok(Self {
            art,
            grayscale: de.grayscale,
            border: de.border,
            border_width: de.border_width,
            border_end: de.border_end,
            border_dir: de.border_dir,
        })
    }
}

/// An icon as Hydra writes it.
#[derive(Serialize)]
struct IconSer {
    #[serde(skip_serializing_if = "Option::is_none")]
    sheet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cell: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<RefSer>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    grayscale: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    border: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border_width: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    border_end: Option<String>,
    #[serde(skip_serializing_if = "GradientDir::is_default")]
    border_dir: GradientDir,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum RefSer {
    None,
    Image { path: String },
}

impl From<Icon> for IconSer {
    fn from(icon: Icon) -> Self {
        let (sheet, cell, art) = match icon.art {
            Art::Cell { sheet, cell } => (Some(sheet), Some(cell), None),
            Art::Image(path) => (None, None, Some(RefSer::Image { path })),
            Art::None => (None, None, Some(RefSer::None)),
        };
        Self {
            sheet,
            cell,
            icon: art,
            grayscale: icon.grayscale,
            border: icon.border,
            border_width: icon.border_width,
            border_end: icon.border_end,
            border_dir: icon.border_dir,
        }
    }
}

/// A sheet of icons: its picture, and its cells' edge.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Sheet {
    /// Its picture: in the icons folder, or anywhere.
    pub path: String,
    /// Its cells' edge in pixels; [`CELL`] unless it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<u32>,
}

impl Sheet {
    /// Its cells' edge, in pixels.
    #[must_use]
    pub fn cell(&self) -> u32 {
        self.cell.filter(|cell| *cell > 0).unwrap_or(CELL)
    }
}

/// The icons folder's sheets, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Sheets {
    /// Each sheet, by name.
    #[serde(default)]
    pub sheets: BTreeMap<String, Sheet>,
}

impl Sheets {
    /// Read from `text`.
    ///
    /// # Errors
    ///
    /// Why it does not read.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// The manifest in the icons folder `dir`; none there, no sheets.
    ///
    /// # Errors
    ///
    /// It is there and does not read.
    pub fn load(dir: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(dir.join(SHEETS)) {
            Ok(text) => Self::parse(&text).map_err(|why| format!("{SHEETS}: {why}")),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(why) => Err(format!("{SHEETS} cannot be read: {why}")),
        }
    }
}

/// Where `art` is drawn from, the icons folder `dir` and its `sheets`
/// given: the picture's file, and for a sheet's cell, the cell's place in
/// it as counted from 1 and its edge. None for no art, or a sheet not
/// named.
#[must_use]
pub fn source(art: &Art, dir: &Path, sheets: &Sheets) -> Option<(PathBuf, Option<(u32, u32)>)> {
    match art {
        Art::None => None,
        Art::Image(path) => Some((dir.join(path), None)),
        Art::Cell { sheet, cell } => {
            let sheet = sheets.sheets.get(sheet)?;
            Some((dir.join(&sheet.path), Some((*cell, sheet.cell()))))
        }
    }
}

/// The cell `cell`, counted from 1, of a sheet `width` by `height` pixels
/// in cells of `edge`: its left, top, right and bottom, each a fraction of
/// the sheet. None for a cell past the sheet's last.
#[must_use]
pub fn cell_in(cell: u32, edge: u32, (width, height): (u32, u32)) -> Option<[f32; 4]> {
    let (across, down) = (width / edge.max(1), height / edge.max(1));
    if cell == 0 || across == 0 || cell > across * down {
        return None;
    }
    let (column, row) = ((cell - 1) % across, (cell - 1) / across);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a sheet is a few thousand pixels"
    )]
    let part = |at: u32, of: u32| (at * edge) as f32 / of as f32;
    Some([
        part(column, width),
        part(row, height),
        part(column + 1, width),
        part(row + 1, height),
    ])
}
