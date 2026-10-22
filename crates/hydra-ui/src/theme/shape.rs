//! A theme's shape: the corners of each kind of thing, the edges, how roomy
//! the controls are, the scrollbar, the shadows, the panes' spacing, the
//! bars' thickness, the title bars' height, and how a button is drawn.
//!
//! **Every default is Hydra's plain look**, so a theme that says nothing of
//! its shape changes nothing: egui's own corners for controls
//! (2) and windows (6), Hydra's 3 for its bars and panes, cells edge to
//! edge, bars filling their panes, egui's title bars, filled buttons.

use serde::{Deserialize, Serialize};

/// How roomy the controls are: the gaps between them and the padding in
/// them, as a multiple of egui's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    /// Six tenths of egui's gaps.
    Tight,
    /// egui's own.
    #[default]
    Normal,
    /// Half again egui's gaps.
    Roomy,
}

impl Density {
    /// Every density, in order.
    pub const ALL: [Density; 3] = [Density::Tight, Density::Normal, Density::Roomy];

    /// What egui's gaps and padding are multiplied by.
    #[must_use]
    pub const fn factor(self) -> f32 {
        match self {
            Density::Tight => 0.6,
            Density::Normal => 1.0,
            Density::Roomy => 1.5,
        }
    }

    /// Its name, as a theme file writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Density::Tight => "tight",
            Density::Normal => "normal",
            Density::Roomy => "roomy",
        }
    }
}

/// How a button is drawn at rest; under the pointer every style fills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Buttons {
    /// No ground and no edge: only its words, until it is pointed at.
    Flat,
    /// An edge round it, no ground.
    Outlined,
    /// A ground and an edge: egui's, and Hydra's before.
    #[default]
    Filled,
}

impl Buttons {
    /// Every style, in order.
    pub const ALL: [Buttons; 3] = [Buttons::Flat, Buttons::Outlined, Buttons::Filled];

    /// Its name, as a theme file writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Buttons::Flat => "flat",
            Buttons::Outlined => "outlined",
            Buttons::Filled => "filled",
        }
    }
}

/// How a cell's tabs are drawn, so each reads as a tab to press: the shown
/// tab always marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TabStyle {
    /// Only their words, the shown one on the selection's ground.
    Plain,
    /// Their words, a line between each two.
    Separated,
    /// An edge round each, the shown one filled.
    #[default]
    Boxed,
    /// Each on the tab ground, the shown one on its own.
    Filled,
}

impl TabStyle {
    /// Every style, in order.
    pub const ALL: [TabStyle; 4] = [
        TabStyle::Plain,
        TabStyle::Separated,
        TabStyle::Boxed,
        TabStyle::Filled,
    ];

    /// Its name, as a theme file writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            TabStyle::Plain => "plain",
            TabStyle::Separated => "separated",
            TabStyle::Boxed => "boxed",
            TabStyle::Filled => "filled",
        }
    }

    /// The style called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<TabStyle> {
        TabStyle::ALL.into_iter().find(|style| style.name() == name)
    }
}

/// Where a window's title sits in its title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleAlign {
    /// At its left.
    Left,
    /// In its middle: egui's.
    #[default]
    Center,
    /// At its right.
    Right,
}

impl TitleAlign {
    /// Every place, in order.
    pub const ALL: [TitleAlign; 3] = [TitleAlign::Left, TitleAlign::Center, TitleAlign::Right];

    /// Its name, as a theme file writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            TitleAlign::Left => "left",
            TitleAlign::Center => "center",
            TitleAlign::Right => "right",
        }
    }
}

/// The corner radius of each kind of thing, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corners {
    /// Buttons, fields, checkboxes, dropdowns, tabs: egui's controls.
    pub controls: u8,
    /// Windows, menus and popups.
    pub windows: u8,
    /// The vitals and every other bar.
    pub bars: u8,
    /// What Hydra draws in a pane: an indicator, a compass cell, a find's
    /// hit, the window in use's outline, a dragged widget.
    pub panes: u8,
}

impl Default for Corners {
    fn default() -> Self {
        Self {
            controls: 2,
            windows: 6,
            bars: 3,
            panes: 3,
        }
    }
}

/// A theme's shape, whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Each kind of thing's corners.
    pub corners: Corners,
    /// An edge's width, in points.
    pub stroke: f32,
    /// The room inside a window's edge, round its title and what it holds,
    /// in points; egui's is 6. A window wearing a frame keeps the frame's.
    pub window_margin: u8,
    /// How roomy the controls are.
    pub density: Density,
    /// The scrollbar's width, in points.
    pub scrollbar: f32,
    /// Whether windows and menus cast shadows.
    pub shadows: bool,
    /// The gap between the cells of a custom window, in points.
    pub pane_gap: f32,
    /// The room inside a pane round its widget, in points.
    pub pane_padding: f32,
    /// The most a bar is thick, in points, centred in its pane; 0 fills
    /// the pane.
    pub bar_thickness: f32,
    /// A window's title bar's and a cell's tab strip's height, in points;
    /// 0 is egui's title bar and Hydra's strip.
    pub title_height: f32,
    /// Where a window's title sits in its title bar.
    pub title_align: TitleAlign,
    /// How a button is drawn at rest.
    pub buttons: Buttons,
    /// How a cell's tabs are drawn, unless the cell says.
    pub tabs: TabStyle,
    /// How thick the frame round a window is drawn, in points, when the
    /// theme wears one (`crate::frame`).
    pub frame_thickness: f32,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            corners: Corners::default(),
            stroke: 1.0,
            window_margin: 6,
            density: Density::Normal,
            scrollbar: 6.0,
            shadows: true,
            pane_gap: 0.0,
            pane_padding: 0.0,
            bar_thickness: 0.0,
            title_height: 0.0,
            title_align: TitleAlign::Center,
            buttons: Buttons::Filled,
            tabs: TabStyle::Boxed,
            frame_thickness: 16.0,
        }
    }
}

/// The corners as a file writes them: one left out is the base's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CornersFile {
    /// The controls' corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controls: Option<u8>,
    /// The windows' corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<u8>,
    /// The bars' corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bars: Option<u8>,
    /// The panes' corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panes: Option<u8>,
}

impl CornersFile {
    /// Whether it sets nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The shape as a file writes it: a part left out is the base's.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeFile {
    /// The corners, each kind by name.
    #[serde(default, skip_serializing_if = "CornersFile::is_empty")]
    pub corners: CornersFile,
    /// The edge width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<f32>,
    /// The room inside a window's edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_margin: Option<u8>,
    /// The density, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<Density>,
    /// The scrollbar's width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrollbar: Option<f32>,
    /// Shadows on or off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadows: Option<bool>,
    /// The gap between a custom window's cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_gap: Option<f32>,
    /// The room inside a pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_padding: Option<f32>,
    /// The most a bar is thick; 0 fills its pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_thickness: Option<f32>,
    /// The title bars' height; 0 is egui's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_height: Option<f32>,
    /// Where a title sits, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_align: Option<TitleAlign>,
    /// The button style, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttons: Option<Buttons>,
    /// The tab style, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<TabStyle>,
    /// The frame's thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_thickness: Option<f32>,
}

impl ShapeFile {
    /// Whether it sets nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// What `shape` says that `base` does not, as a file writes it.
    #[must_use]
    pub fn differing(shape: &Shape, base: &Shape) -> Self {
        let differs = |a: f32, b: f32| ((a - b).abs() > f32::EPSILON).then_some(a);
        let corner = |a: u8, b: u8| (a != b).then_some(a);
        let (mine, theirs) = (shape.corners, base.corners);
        Self {
            corners: CornersFile {
                controls: corner(mine.controls, theirs.controls),
                windows: corner(mine.windows, theirs.windows),
                bars: corner(mine.bars, theirs.bars),
                panes: corner(mine.panes, theirs.panes),
            },
            stroke: differs(shape.stroke, base.stroke),
            window_margin: (shape.window_margin != base.window_margin)
                .then_some(shape.window_margin),
            density: (shape.density != base.density).then_some(shape.density),
            scrollbar: differs(shape.scrollbar, base.scrollbar),
            shadows: (shape.shadows != base.shadows).then_some(shape.shadows),
            pane_gap: differs(shape.pane_gap, base.pane_gap),
            pane_padding: differs(shape.pane_padding, base.pane_padding),
            bar_thickness: differs(shape.bar_thickness, base.bar_thickness),
            title_height: differs(shape.title_height, base.title_height),
            title_align: (shape.title_align != base.title_align).then_some(shape.title_align),
            buttons: (shape.buttons != base.buttons).then_some(shape.buttons),
            tabs: (shape.tabs != base.tabs).then_some(shape.tabs),
            frame_thickness: differs(shape.frame_thickness, base.frame_thickness),
        }
    }

    /// `shape` with what this file sets laid over it, each within its
    /// bounds.
    #[must_use]
    pub fn over(&self, shape: Shape) -> Shape {
        let corner = |set: Option<u8>, base: u8| set.unwrap_or(base).min(32);
        let corners = &self.corners;
        Shape {
            corners: Corners {
                controls: corner(corners.controls, shape.corners.controls),
                windows: corner(corners.windows, shape.corners.windows),
                bars: corner(corners.bars, shape.corners.bars),
                panes: corner(corners.panes, shape.corners.panes),
            },
            stroke: self.stroke.unwrap_or(shape.stroke).clamp(0.0, 8.0),
            window_margin: self.window_margin.unwrap_or(shape.window_margin).min(32),
            density: self.density.unwrap_or(shape.density),
            scrollbar: self.scrollbar.unwrap_or(shape.scrollbar).clamp(2.0, 32.0),
            shadows: self.shadows.unwrap_or(shape.shadows),
            pane_gap: self.pane_gap.unwrap_or(shape.pane_gap).clamp(0.0, 32.0),
            pane_padding: self
                .pane_padding
                .unwrap_or(shape.pane_padding)
                .clamp(0.0, 32.0),
            bar_thickness: self
                .bar_thickness
                .unwrap_or(shape.bar_thickness)
                .clamp(0.0, 200.0),
            title_height: self
                .title_height
                .unwrap_or(shape.title_height)
                .clamp(0.0, 64.0),
            title_align: self.title_align.unwrap_or(shape.title_align),
            buttons: self.buttons.unwrap_or(shape.buttons),
            tabs: self.tabs.unwrap_or(shape.tabs),
            frame_thickness: self
                .frame_thickness
                .unwrap_or(shape.frame_thickness)
                .clamp(crate::frame::LEAST_THICKNESS, crate::frame::MOST_THICKNESS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_sets_what_it_says_and_keeps_the_rest_within_bounds() {
        let file: ShapeFile = toml::from_str(
            "density = \"roomy\"\nscrollbar = 1\nbuttons = \"outlined\"\ntitle_align = \"left\"\npane_gap = 99\nwindow_margin = 40\n[corners]\nbars = 0\nwindows = 40\n",
        )
        .expect("reads");
        let shape = file.over(Shape::default());
        assert_eq!(shape.window_margin, 32, "at most");
        assert_eq!(Shape::default().window_margin, 6, "egui's");
        assert_eq!(shape.corners.bars, 0);
        assert_eq!(shape.corners.windows, 32, "at most");
        assert_eq!(shape.corners.controls, 2, "the base's");
        assert_eq!(shape.density, Density::Roomy);
        assert_eq!(shape.buttons, Buttons::Outlined);
        assert_eq!(shape.title_align, TitleAlign::Left);
        assert!((shape.scrollbar - 2.0).abs() < f32::EPSILON, "at least");
        assert!((shape.pane_gap - 32.0).abs() < f32::EPSILON, "at most");
        assert!((shape.stroke - 1.0).abs() < f32::EPSILON, "the base's");
        assert!(shape.shadows);
        assert!(toml::from_str::<ShapeFile>("density = \"loose\"\n").is_err());
        assert!(toml::from_str::<ShapeFile>("bevel = 2\n").is_err());
        assert!(toml::from_str::<ShapeFile>("[corners]\ntabs = 2\n").is_err());
        assert!(ShapeFile::default().is_empty());
    }

    /// A theme's tabs are boxed unless its file says another style, and a
    /// style chosen is written by its name.
    #[test]
    fn tabs_are_boxed_unless_the_file_says() {
        assert_eq!(Shape::default().tabs, TabStyle::Boxed);
        let file: ShapeFile = toml::from_str("tabs = \"separated\"\n").expect("reads");
        assert_eq!(file.over(Shape::default()).tabs, TabStyle::Separated);
        assert!(toml::from_str::<ShapeFile>("tabs = \"round\"\n").is_err());
        let shape = Shape {
            tabs: TabStyle::Filled,
            ..Shape::default()
        };
        let written = ShapeFile::differing(&shape, &Shape::default());
        assert_eq!(written.tabs, Some(TabStyle::Filled));
        assert_eq!(TabStyle::named("filled"), Some(TabStyle::Filled));
        assert_eq!(TabStyle::named("round"), None);
    }

    #[test]
    fn only_what_differs_is_written_and_reads_back() {
        let base = Shape::default();
        let mut shape = base;
        shape.corners.panes = 0;
        shape.bar_thickness = 14.0;
        shape.window_margin = 0;
        let file = ShapeFile::differing(&shape, &base);
        assert_eq!(file.corners.panes, Some(0));
        assert_eq!(file.window_margin, Some(0));
        assert_eq!(file.corners.controls, None);
        assert_eq!(file.bar_thickness, Some(14.0));
        assert_eq!(file.stroke, None);
        let text = toml::to_string(&file).expect("written");
        let read: ShapeFile = toml::from_str(&text).expect("read");
        assert_eq!(read.over(base), shape);
    }
}
