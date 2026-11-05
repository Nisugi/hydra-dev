//! The hub's card design, as its file keeps it: a custom window's inside
//! ([`Custom`]) -- widgets in cells, each a free rect, the inside's size the
//! card's -- that every character's card is drawn from.
//!
//! A custom window is a play window's own model one level down: its widgets
//! held bare, each in a cell kept from the inside's top left, a cell one
//! widget or a tab stack of several with one showing. Its geometry is kept
//! in points as plain numbers; whatever draws it measures with them.
//!
//! The design is kept in the data folder's [`FILE`]; with no file, or one
//! that does not read, the card is Hydra's own ([`hydras`]).

use std::path::Path;

use hydra_ui::theme::Rgb;
use hydra_ui::widget::{CardPart, LINE, Widget};
use serde::{Deserialize, Serialize};

use crate::store::Later;

/// The design's file, in the data folder.
pub const FILE: &str = "cards.json";

/// The file's version.
const VERSION: u32 = 1;

/// The design as its file holds it.
#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    card: Custom,
}

/// A widget placed somewhere, with the id it was given there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    /// Its own id.
    pub id: u32,
    /// What it shows.
    pub widget: Widget,
}

/// A custom window: its title, and its widgets in cells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Custom {
    /// Its title bar's words.
    pub title: String,
    /// The inside's size the cells were laid in: width, height.
    pub inside: [f32; 2],
    /// Its cells, in the order they are drawn.
    pub cells: Vec<Cell>,
}

/// One place in a custom window: a widget, or a tab stack of several with
/// one showing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Its rect from the inside's top left: x, y, width, height.
    pub rect: [f32; 4],
    /// Its widgets: one, or a tab stack's.
    pub tabs: Vec<Placed>,
    /// Which of them shows.
    pub showing: usize,
    /// Which side its tab strip runs along.
    #[serde(default, skip_serializing_if = "Bar::is_top")]
    pub bar: Bar,
    /// How its tabs are drawn; `None`, as the theme says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<hydra_ui::theme::TabStyle>,
    /// How tall each of its tabs is, in points; `None`, the theme's title
    /// bars' height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_height: Option<u8>,
    /// The colour its words are drawn in, on a card: a Field's value;
    /// `None`, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Rgb>,
    /// The colour behind it, on a card; `None`, the card's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Rgb>,
}

/// Which side of a cell its tab strip runs along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bar {
    /// Across the top.
    #[default]
    Top,
    /// Across the bottom.
    Bottom,
    /// Down the left.
    Left,
    /// Down the right.
    Right,
}

impl Bar {
    /// Every side, in the order a page offers them.
    pub const ALL: [Bar; 4] = [Bar::Top, Bar::Bottom, Bar::Left, Bar::Right];

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if hands a reference"
    )]
    fn is_top(&self) -> bool {
        *self == Bar::Top
    }

    /// Down a side: the tabs run top to bottom.
    #[must_use]
    pub const fn vertical(self) -> bool {
        matches!(self, Bar::Left | Bar::Right)
    }

    /// Its key on a page.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Bar::Top => "top",
            Bar::Bottom => "bottom",
            Bar::Left => "left",
            Bar::Right => "right",
        }
    }

    /// What a player calls it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Bar::Top => "Top",
            Bar::Bottom => "Bottom",
            Bar::Left => "Left",
            Bar::Right => "Right",
        }
    }

    /// The side `key` names.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Bar> {
        Bar::ALL.into_iter().find(|bar| bar.key() == key.trim())
    }
}

impl Custom {
    /// A custom window titled `title` whose inside is `inside` across, its
    /// widgets in `rows`: a row's widgets side by side, sharing its width, as
    /// tall as its tallest asks, and the last row down to the bottom. When
    /// the rows ask more than the inside has, those taller than a line share
    /// what the one-line rows leave.
    #[must_use]
    pub fn rows(title: &str, rows: Vec<Vec<Placed>>, inside: [f32; 2]) -> Self {
        let [across, down] = inside;
        let asked: Vec<f32> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|placed| placed.widget.size()[1])
                    .fold(LINE, f32::max)
            })
            .collect();
        let total: f32 = asked.iter().sum();
        let heights: Vec<f32> = if total <= down {
            asked
        } else {
            let lines: f32 = asked.iter().filter(|height| **height <= LINE).sum();
            let tall = asked.iter().filter(|height| **height > LINE).count();
            let share = (down - lines) / f32::from(u16::try_from(tall.max(1)).unwrap_or(1));
            asked
                .iter()
                .map(|height| {
                    if *height <= LINE {
                        *height
                    } else {
                        share.max(LINE)
                    }
                })
                .collect()
        };
        let count = rows.len();
        let mut cells = Vec::new();
        let mut y = 0.0;
        for (at, (row, height)) in rows.into_iter().zip(heights).enumerate() {
            let height = if at + 1 == count {
                (down - y).max(height)
            } else {
                height
            };
            let width = across / f32::from(u16::try_from(row.len().max(1)).unwrap_or(1));
            let mut x = 0.0;
            for placed in row {
                cells.push(Cell {
                    rect: kept([x, y], [width, height]),
                    tabs: vec![placed],
                    showing: 0,
                    bar: Bar::default(),
                    look: None,
                    tab_height: None,
                    text: None,
                    fill: None,
                });
                x += width;
            }
            y += height;
        }
        Self {
            title: title.to_owned(),
            inside,
            cells,
        }
    }

    /// Take widget `placed` out: its cell goes, or, when the cell is a tab
    /// stack of others too, its tab.
    pub fn take(&mut self, placed: u32) -> Option<Placed> {
        let at = self
            .cells
            .iter()
            .position(|cell| cell.tabs.iter().any(|tab| tab.id == placed))?;
        let cell = &mut self.cells[at];
        let tab = cell.tabs.iter().position(|tab| tab.id == placed)?;
        let taken = cell.tabs.remove(tab);
        if cell.tabs.is_empty() {
            self.cells.remove(at);
        } else {
            cell.showing = cell.showing.min(cell.tabs.len() - 1);
        }
        Some(taken)
    }

    /// Take out the whole cell showing or stacking widget `placed`.
    pub fn take_cell(&mut self, placed: u32) -> Option<Cell> {
        let at = self
            .cells
            .iter()
            .position(|cell| cell.tabs.iter().any(|tab| tab.id == placed))?;
        Some(self.cells.remove(at))
    }
}

/// A rect as it is kept, from its corner `[x, y]` and its size: x, y,
/// width, height, the width and height measured as a rect's are, its far
/// corner less its near one.
fn kept([x, y]: [f32; 2], [width, height]: [f32; 2]) -> [f32; 4] {
    let (right, bottom) = (x + width, y + height);
    [x, y, right - x, bottom - y]
}

impl Cell {
    /// Whether every widget it holds may be a tab of a stack.
    #[must_use]
    pub fn stacks(&self) -> bool {
        stack_together(&self.tabs)
    }

    /// Tab `at` moved to `to` along the strip; the tab showing stays the
    /// one showing. Whether anything moved.
    pub fn move_tab(&mut self, at: usize, to: usize) -> bool {
        if at == to || at >= self.tabs.len() || to >= self.tabs.len() {
            return false;
        }
        let showing = self.tabs.get(self.showing).map(|tab| tab.id);
        let tab = self.tabs.remove(at);
        self.tabs.insert(to, tab);
        if let Some(showing) = showing {
            self.showing = self
                .tabs
                .iter()
                .position(|tab| tab.id == showing)
                .unwrap_or(0);
        }
        true
    }

    /// The widget showing: the only one, or the tab chosen.
    #[must_use]
    pub fn shown(&self) -> Option<&Placed> {
        self.tabs.get(self.showing).or_else(|| self.tabs.first())
    }
}

/// Whether every one of `tabs` may be a tab of a stack.
#[must_use]
pub fn stack_together(tabs: &[Placed]) -> bool {
    tabs.iter().all(|tab| tab.widget.stacks())
}

/// Hydra's own card: the name and how it is connected; the four vitals;
/// where it is and who with; its buttons.
#[must_use]
pub fn hydras() -> Custom {
    let rows = [
        vec![Widget::Card(CardPart::Name)],
        vec![
            Widget::Health,
            Widget::Mana,
            Widget::Stamina,
            Widget::Spirit,
        ],
        vec![Widget::Card(CardPart::Whereabouts)],
        vec![Widget::Card(CardPart::Buttons)],
    ];
    let mut id = 0;
    let rows = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|widget| {
                    id += 1;
                    Placed { id, widget }
                })
                .collect()
        })
        .collect();
    Custom::rows("Card", rows, [312.0, 84.0])
}

/// The design kept in `data`, the data folder; Hydra's own card with none,
/// or one that does not read.
#[must_use]
pub fn load(data: &Path) -> Custom {
    std::fs::read_to_string(data.join(FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
        .map_or_else(hydras, |kept| kept.card)
}

/// `design` written to `data`'s [`FILE`] by `later`, with the next batch of
/// saves.
pub fn save(later: &mut Later, data: &Path, design: &Custom) {
    let kept = Kept {
        version: VERSION,
        card: design.clone(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&kept) {
        // A file there that `load` could not read is kept beside, not
        // written over: a hand edit that broke it, or a later build's.
        later.write_keeping_unread(data, data.join(FILE), text.into_bytes(), reads);
    }
}

/// Whether `text` reads as the design this build keeps.
fn reads(text: &str) -> bool {
    serde_json::from_str::<Kept>(text).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cell's colours are written only once chosen, and read back; a
    /// design from before they were has none.
    #[test]
    fn a_cells_colours_are_kept_only_when_chosen() {
        let mut design = Custom::rows(
            "Card",
            vec![vec![Placed {
                id: 1,
                widget: Widget::Field(vec!["room".to_owned(), "title".to_owned()]),
            }]],
            [200.0, 20.0],
        );
        let plain = serde_json::to_string(&design).unwrap_or_else(|e| panic!("{e}"));
        assert!(!plain.contains("\"text\"") && !plain.contains("\"fill\""));
        design.cells[0].text = Some([255, 136, 0]);
        design.cells[0].fill = Some([0, 0, 0]);
        let written = serde_json::to_string(&design).unwrap_or_else(|e| panic!("{e}"));
        assert!(written.contains("\"text\":[255,136,0]"), "{written}");
        assert!(written.contains("\"fill\":[0,0,0]"), "{written}");
        let read: Custom = serde_json::from_str(&written).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read, design);
        let old: Custom = serde_json::from_str(&plain).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(old.cells[0].text, None);
        assert_eq!(old.cells[0].fill, None);
    }
}
