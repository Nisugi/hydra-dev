//! What shows over a terminal's screen and takes its keys while it does: a
//! form, an editor, a list to choose from, the main menu. They stack: the
//! one on top has the keys and the mouse, and closing it shows the one
//! beneath. Escape closes the one on top unless it says otherwise.
//!
//! The main menu (F10, or the `≡` at the foot) opens Hydra's own:
//! the settings, the highlights, the hotbars, the theme, the keys, the web
//! page, the performance log, and Shut down.

use std::fmt::Debug;
use std::time::Duration;

use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{Block, BorderType, Borders, Clear, Widget as _};

use crate::Context;
use crate::hits::Hits;
use crate::menu::{Done, Entry, Menu};
use crate::theme::Colors;
use crate::wire::Key;

/// What an overlay asks after a key or a click.
#[derive(Debug)]
pub enum Next {
    /// It stays, as it is.
    Stay,
    /// It closes.
    Close,
    /// It stays, and this opens over it.
    Open(Box<dyn Overlay>),
    /// It closes, and this opens in its place.
    Instead(Box<dyn Overlay>),
    /// It stays, and the player is told this at the foot.
    Tell(String),
    /// It closes, and the player is told this.
    CloseTelling(String),
    /// Copy this to the terminal's clipboard.
    Copy(String),
    /// It stays, and a window of seat `seat`'s layout, named `was`, is
    /// this now: the layout kept.
    Window {
        /// The seat whose layout holds it.
        seat: u32,
        /// Its name before.
        was: String,
        /// The window now.
        def: Box<crate::layout::vellum_schema::WindowDef>,
    },
}

/// What shows over the screen while it is open.
pub trait Overlay: Debug + Send {
    /// What it is called, for its frame.
    fn title(&self) -> String;

    /// A key pressed while it is on top.
    fn key(&mut self, key: &Key, context: &Context) -> Next;

    /// Text pasted while it is on top.
    fn paste(&mut self, _text: &str, _context: &Context) -> Next {
        Next::Stay
    }

    /// A click at `col`, `row` while it is on top, inside it.
    fn click(&mut self, _col: u16, _row: u16, _context: &Context) -> Next {
        Next::Stay
    }

    /// The wheel turned over it, up toward what came before.
    fn wheel(&mut self, _up: bool) {}

    /// Draw it in `area`, the inside of its frame; where the cursor goes,
    /// when it has one.
    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        seen: (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)>;

    /// How much of the screen it takes: a part of its width and height,
    /// out of 100 each.
    fn size(&self) -> (u16, u16) {
        (80, 80)
    }

    /// How long until it needs drawing again with nothing new.
    fn due(&self) -> Option<Duration> {
        None
    }
}

/// The place an overlay asking `size` takes on `screen`: centred.
#[must_use]
pub fn place(screen: Rect, (wide, tall): (u16, u16)) -> Rect {
    let part = |of: u16, part: u16| {
        u16::try_from(u32::from(of) * u32::from(part.min(100)) / 100).unwrap_or(of)
    };
    let (width, height) = (part(screen.width, wide), part(screen.height, tall));
    let width = width.clamp(20.min(screen.width), screen.width);
    let height = height.clamp(6.min(screen.height), screen.height);
    Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    )
}

/// What the foot of an overlay's frame says: clicked, it closes.
const CLOSES: &str = " Esc closes ";

/// Whether a click at `col`, `row` is on the "Esc closes" of an overlay
/// framed at `place`.
#[must_use]
pub fn closes_at(place: Rect, col: u16, row: u16) -> bool {
    let width = u16::try_from(CLOSES.chars().count()).unwrap_or(0);
    row == place.bottom().saturating_sub(1) && col > place.x && col <= place.x.saturating_add(width)
}

/// Draw `overlay` framed over `screen`: where the cursor goes, and its
/// frame's place, for a click.
pub fn draw(
    overlay: &mut dyn Overlay,
    buf: &mut Buffer,
    screen: Rect,
    (context, colors, hits): (&Context, &Colors, &mut Hits),
) -> (Option<(u16, u16)>, Rect) {
    let area = place(screen, overlay.size());
    Clear.render(area, buf);
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(colors.border(true))
        .style(colors.canvas())
        .title(format!(" {} ", overlay.title()))
        .title_bottom(CLOSES)
        .render(area, buf);
    hits.add(area, crate::hits::Target::Button("overlay".to_owned()));
    let inside = Rect::new(
        area.x + 1,
        area.y + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    );
    let cursor = overlay.draw(buf, inside, (context, colors, hits));
    (cursor, area)
}

/// One of Hydra's own windows the main menu opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    /// The settings: Hydra's own, and each character's.
    Settings,
    /// The highlights.
    Highlights,
    /// The hotbars.
    Hotbars,
    /// The theme.
    Theme,
    /// The keys.
    Keys,
    /// The web page: on or off, its address.
    WebPage,
    /// The performance log, on or off.
    Performance,
    /// Shut Hydra down.
    ShutDown,
}

impl Opens {
    /// Every one, in the menu's order.
    pub const ALL: [Self; 8] = [
        Self::Settings,
        Self::Highlights,
        Self::Hotbars,
        Self::Theme,
        Self::Keys,
        Self::WebPage,
        Self::Performance,
        Self::ShutDown,
    ];

    /// What the menu calls it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::Highlights => "Highlights",
            Self::Hotbars => "Hotbars",
            Self::Theme => "Theme",
            Self::Keys => "Keys",
            Self::WebPage => "Web page",
            Self::Performance => "Performance",
            Self::ShutDown => "Shut down",
        }
    }
}

/// The main menu, as an overlay: a list of what it opens.
#[derive(Debug)]
pub struct MainMenu {
    menu: Menu<Opens>,
    /// The character whose screen it was opened over, for what is a
    /// character's: its settings, its keys, its hotbars.
    pub seat: Option<u32>,
}

impl MainMenu {
    /// The main menu, opened over seat `seat`'s screen or the hub's.
    #[must_use]
    pub fn new(seat: Option<u32>) -> Self {
        let entries = Opens::ALL
            .into_iter()
            .map(|opens| Entry::new(opens.name(), opens))
            .collect();
        Self {
            menu: Menu::new("Hydra", entries, None),
            seat,
        }
    }

    /// What choosing `opens` does.
    fn chose(&self, opens: Opens, context: &Context) -> Next {
        crate::opens::open(opens, self.seat, context)
    }
}

impl Overlay for MainMenu {
    fn title(&self) -> String {
        "Hydra".to_owned()
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        match self.menu.key(key) {
            Done::Chose(opens) => self.chose(opens, context),
            Done::Closed => Next::Close,
            Done::Open => Next::Stay,
        }
    }

    fn click(&mut self, col: u16, row: u16, context: &Context) -> Next {
        match self.menu.click(col, row) {
            Done::Chose(opens) => self.chose(opens, context),
            Done::Closed => Next::Close,
            Done::Open => Next::Stay,
        }
    }

    fn size(&self) -> (u16, u16) {
        (30, 50)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, hits): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        self.menu.draw_list(buf, area, colors, hits);
        None
    }
}

/// A line of words on an overlay: a hint, what was done.
pub fn say(buf: &mut Buffer, area: Rect, row: u16, text: &str, colors: &Colors, token: Token) {
    if row < area.height {
        buf.set_stringn(
            area.x,
            area.y + row,
            text,
            usize::from(area.width),
            colors.text(token),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Esc closes" on the frame's foot closes; beside it does not.
    #[test]
    fn a_click_on_esc_closes_closes() {
        let place = Rect::new(10, 5, 40, 10);
        assert!(closes_at(place, 11, 14));
        assert!(closes_at(place, 22, 14));
        assert!(!closes_at(place, 23, 14), "past the words");
        assert!(!closes_at(place, 11, 13), "above the foot");
        assert!(!closes_at(place, 10, 14), "the corner");
    }

    /// An overlay is centred, as big as it asks, never bigger than the
    /// screen.
    #[test]
    fn an_overlay_is_centred_as_big_as_it_asks() {
        let screen = Rect::new(0, 0, 100, 40);
        assert_eq!(place(screen, (50, 50)), Rect::new(25, 10, 50, 20));
        let small = Rect::new(0, 0, 10, 4);
        let placed = place(small, (100, 100));
        assert!(placed.width <= 10 && placed.height <= 4);
    }
}
