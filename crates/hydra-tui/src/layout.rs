//! A character's screen in a terminal, laid out: windows placed by row and
//! column, each holding one widget or several as tabs, with the size of the
//! terminal it was arranged for. A terminal of another size draws it
//! scaled, every edge where it falls in proportion, so windows that touched
//! still touch; a window a row or three tall keeps its height.
//!
//! Kept beside the character's other files as `<instance>_<name>.tui.toml`
//! in the data folder's `layouts`, apart from the windows' own layout; and
//! by name for any character in `layouts/tui/`. A file that does not read is
//! kept aside, not written over, and the screen starts from the default.
//!
//! ```toml
//! cols = 120
//! rows = 40
//!
//! [[window]]
//! row = 0
//! col = 0
//! rows = 33
//! cols = 88
//! tabs = ["story", { stream = "thoughts" }]
//! ```

pub mod vellum;

use std::path::{Path, PathBuf};

use hydra_ui::widget::{Category, Widget};
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

/// The most rows a window keeps however the terminal grows: a bar, or one
/// framed line.
const FIXED_ROWS: u16 = 3;

/// A window's frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Border {
    /// None: a bar or a line, the whole of its place its widget's.
    None,
    /// Square corners.
    Plain,
    /// Round corners.
    #[default]
    Rounded,
    /// Doubled lines.
    Double,
    /// Thick lines.
    Thick,
}

impl Border {
    /// Every frame, in the order offered.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Plain,
        Self::Rounded,
        Self::Double,
        Self::Thick,
    ];

    /// As a player reads it.
    #[must_use]
    pub const fn said(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Plain => "plain",
            Self::Rounded => "rounded",
            Self::Double => "double",
            Self::Thick => "thick",
        }
    }
}

/// One window of the layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// Its top row.
    pub row: u16,
    /// Its left column.
    pub col: u16,
    /// How many rows tall.
    pub rows: u16,
    /// How many columns wide.
    pub cols: u16,
    /// Its widgets: one, or several as tabs.
    pub tabs: Vec<Widget>,
    /// The tab shown.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub showing: usize,
    /// Its title, when not its widgets' names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its frame.
    #[serde(default)]
    pub border: Border,
    /// Another character it shows, by its roster name (`GAME:Name`): its
    /// widgets draw that character's state, never its story.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip test takes a reference"
)]
const fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Window {
    /// A window of `tabs` at `row`, `col`, `rows` by `cols`, framed so.
    #[must_use]
    pub fn new(
        (row, col): (u16, u16),
        (rows, cols): (u16, u16),
        tabs: Vec<Widget>,
        border: Border,
    ) -> Self {
        Self {
            row,
            col,
            rows,
            cols,
            tabs,
            showing: 0,
            title: None,
            border,
            follows: None,
        }
    }

    /// The widget shown.
    #[must_use]
    pub fn shown(&self) -> Option<&Widget> {
        self.tabs.get(self.showing).or_else(|| self.tabs.first())
    }

    /// Its place as arranged.
    #[must_use]
    pub const fn rect(&self) -> Rect {
        Rect::new(self.col, self.row, self.cols, self.rows)
    }

    /// Its place, moved and sized to `rect`.
    pub const fn place(&mut self, rect: Rect) {
        self.col = rect.x;
        self.row = rect.y;
        self.cols = rect.width;
        self.rows = rect.height;
    }
}

/// A character's screen, laid out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// The columns of the terminal it was arranged for.
    pub cols: u16,
    /// Its rows.
    pub rows: u16,
    /// Its windows, the later drawn over the earlier.
    #[serde(default, rename = "window")]
    pub windows: Vec<Window>,
}

/// An edge at `at` of `from`, as it falls in `to`.
fn scaled(at: u16, from: u16, to: u16) -> u16 {
    if from == 0 {
        return at;
    }
    let at = u32::from(at) * u32::from(to) + u32::from(from) / 2;
    u16::try_from(at / u32::from(from)).unwrap_or(u16::MAX)
}

impl Layout {
    /// Each window's place in an area `cols` by `rows`, in order: scaled
    /// from what it was arranged for, every edge where it falls, a short
    /// window keeping its height, and none outside the area.
    #[must_use]
    pub fn placed(&self, (cols, rows): (u16, u16)) -> Vec<Rect> {
        self.windows
            .iter()
            .map(|window| {
                let left = scaled(window.col, self.cols, cols);
                let right = scaled(window.col.saturating_add(window.cols), self.cols, cols);
                let top = scaled(window.row, self.rows, rows);
                let bottom = if window.rows <= FIXED_ROWS {
                    top.saturating_add(window.rows)
                } else {
                    scaled(window.row.saturating_add(window.rows), self.rows, rows)
                };
                let left = left.min(cols.saturating_sub(1));
                let top = top.min(rows.saturating_sub(1));
                let right = right.clamp(left + 1, cols.max(left + 1));
                let bottom = bottom.clamp(top + 1, rows.max(top + 1));
                Rect::new(
                    left,
                    top,
                    (right - left).min(cols - left),
                    (bottom - top).min(rows - top),
                )
            })
            .collect()
    }

    /// The layout fitted to an area `cols` by `rows`: every window placed
    /// as it is drawn there, and that size taken as what it is arranged for.
    pub fn fit(&mut self, (cols, rows): (u16, u16)) {
        let placed = self.placed((cols, rows));
        for (window, rect) in self.windows.iter_mut().zip(placed) {
            window.place(rect);
        }
        self.cols = cols;
        self.rows = rows;
    }

    /// Hydra's own layout for an area `cols` by `rows`: the story, and the
    /// thoughts under it, at the left; down the right, the room, the
    /// compass, the vitals, the clocks, the hands and the active spells.
    #[must_use]
    pub fn default_for((cols, rows): (u16, u16)) -> Self {
        let cols = cols.max(40);
        let rows = rows.max(20);
        let side = (cols / 4).clamp(28, 44).min(cols / 2);
        let main = cols - side;
        let streams = (rows / 5).clamp(4, 8);
        let mut windows = vec![
            Window::new(
                (0, 0),
                (rows - streams, main),
                vec![Widget::Story],
                Border::Rounded,
            ),
            Window::new(
                (rows - streams, 0),
                (streams, main),
                vec![
                    Widget::Stream("thoughts".to_owned()),
                    Widget::Stream("speech".to_owned()),
                    Widget::Stream("logons".to_owned()),
                    Widget::Stream("death".to_owned()),
                ],
                Border::Rounded,
            ),
        ];
        // Down the right, each its height, and the active spells in what
        // is left.
        let side_column = [
            (10, vec![Widget::Room], Border::Rounded),
            (5, vec![Widget::Compass], Border::Rounded),
            (1, vec![Widget::Health], Border::None),
            (1, vec![Widget::Mana], Border::None),
            (1, vec![Widget::Stamina], Border::None),
            (1, vec![Widget::Spirit], Border::None),
            (1, vec![Widget::Roundtime], Border::None),
            (1, vec![Widget::CastTime], Border::None),
            (1, vec![Widget::RightHand], Border::None),
            (1, vec![Widget::LeftHand], Border::None),
            (1, vec![Widget::Prepared], Border::None),
        ];
        let mut y = 0;
        for (height, tabs, border) in side_column {
            if y >= rows {
                break;
            }
            let height = u16::min(height, rows - y);
            windows.push(Window::new((y, main), (height, side), tabs, border));
            y += height;
        }
        let left = rows.saturating_sub(y);
        if left >= 3 {
            windows.push(Window::new(
                (y, main),
                (left, side),
                vec![
                    Widget::Effects(Category::ActiveSpells),
                    Widget::Effects(Category::Buffs),
                    Widget::Effects(Category::Debuffs),
                    Widget::Effects(Category::Cooldowns),
                ],
                Border::Rounded,
            ));
        }
        Self {
            cols,
            rows,
            windows,
        }
    }

    /// Read from `text`.
    ///
    /// # Errors
    ///
    /// It is not a layout.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// As its file holds it.
    #[must_use]
    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }
}

/// The layout file of the character `name` on `instance`, under the data
/// folder `data`.
#[must_use]
pub fn path(data: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    hydra_board::kept::file(&data.join("layouts"), instance, name).with_extension("tui.toml")
}

/// Where layouts kept by name are, under the data folder `data`.
#[must_use]
pub fn named_dir(data: &Path) -> PathBuf {
    data.join("layouts").join("tui")
}

/// The file of the layout named `name`, under the data folder `data`: its
/// name in lower case, letters, digits and dashes only.
#[must_use]
pub fn named_path(data: &Path, name: &str) -> PathBuf {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    named_dir(data).join(format!("{}.toml", clean.trim_matches('-')))
}

/// The names of the layouts kept by name, in order.
#[must_use]
pub fn named(data: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(named_dir(data))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
                .filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The layout in the file at `path`: `None` for no file.
///
/// # Errors
///
/// Why it does not read, the file kept aside so it is not written over.
pub fn load(path: &Path) -> Result<Option<Layout>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("{} cannot be read: {why}", path.display())),
    };
    match Layout::parse(&text) {
        Ok(layout) => Ok(Some(layout)),
        Err(why) => {
            let kept = hydra_board::kept::keep_unread(path, |text| Layout::parse(text).is_ok());
            Err(match kept {
                Ok(()) => format!(
                    "{} does not read, and is kept as {}: {why}",
                    path.display(),
                    hydra_board::kept::unread(path).display()
                ),
                Err(moved) => format!("{} does not read ({why}); {moved}", path.display()),
            })
        }
    }
}

/// `layout` written to `path` with the next batch of saves.
pub fn save(path: &Path, layout: &Layout) {
    if let Some(dir) = path.parent() {
        hydra_board::store::whole(dir, path, layout.to_toml().into_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default fills the area: the story widest, the side column down
    /// the right, nothing outside.
    #[test]
    fn the_default_fills_the_area() {
        let layout = Layout::default_for((120, 40));
        let placed = layout.placed((120, 40));
        assert_eq!(layout.windows[0].tabs, [Widget::Story]);
        for rect in &placed {
            assert!(rect.right() <= 120 && rect.bottom() <= 40, "{rect:?}");
        }
        assert!(placed[0].width > 80);
    }

    /// Drawn in another size, edges fall in proportion and windows that
    /// touched still touch; a bar keeps its row.
    #[test]
    fn another_size_scales_every_edge() {
        let layout = Layout {
            cols: 100,
            rows: 40,
            windows: vec![
                Window::new((0, 0), (30, 70), vec![Widget::Story], Border::Rounded),
                Window::new((0, 70), (30, 30), vec![Widget::Room], Border::Rounded),
                Window::new((30, 0), (1, 100), vec![Widget::Health], Border::None),
            ],
        };
        let placed = layout.placed((150, 60));
        assert_eq!(placed[0].right(), placed[1].left(), "still touching");
        assert_eq!(placed[1].right(), 150);
        assert_eq!(placed[2].height, 1, "a bar keeps its row");
        assert_eq!(placed[2].y, 45);
    }

    /// A layout goes to its file and comes back as it was, the streams'
    /// tabs among its widgets.
    #[test]
    fn a_layout_reads_back_as_written() {
        let layout = Layout::default_for((100, 30));
        let text = layout.to_toml();
        assert!(text.contains("stream = \"thoughts\""), "{text}");
        assert_eq!(Layout::parse(&text), Ok(layout));
    }

    /// A name kept is a file name anywhere.
    #[test]
    fn a_kept_name_is_a_plain_file_name() {
        let path = named_path(Path::new("data"), "Hunting: Wide!");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("hunting--wide.toml")
        );
    }
}
