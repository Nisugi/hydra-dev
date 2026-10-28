//! What shows over a terminal's screen and takes its keys while it does: a
//! form, an editor, a list to choose from, the main menu. They stack: the
//! one on top has the keys and the mouse, and closing it shows the one
//! beneath. Escape closes the one on top unless it says otherwise.
//!
//! The main menu (F10, or the `≡` at the foot) opens Hydra's own:
//! the settings, the highlights, the hotbars, the theme, the keys, the web
//! page, the performance log, and Shut down. Over a character's screen it
//! holds that screen's too: *Windows* (show or hide each, add a widget,
//! edit one, arrange) and *Layouts* (load one kept, save this one, fit it
//! to the terminal).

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
    /// It closes, and this is done on seat `seat`'s screen.
    Screen {
        /// The seat whose screen.
        seat: u32,
        /// What is done there.
        does: ScreenDoes,
    },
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

    /// The mouse moved to `col`, `row`.
    fn hover(&mut self, _col: u16, _row: u16) {}

    /// Whether `col`, `row` is its own though outside its frame: a menu it
    /// opened beside it.
    fn holds(&self, _col: u16, _row: u16) -> bool {
        false
    }

    /// Draw it in `area`, the inside of its frame; where the cursor goes,
    /// when it has one.
    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        seen: (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)>;

    /// How much of the screen it takes at the most: a part of its width
    /// and height, out of 100 each.
    fn size(&self) -> (u16, u16) {
        (80, 80)
    }

    /// Whether it is drawn only as large as what it draws: measured within
    /// [`Self::size`] and fitted to that, a line to spare. Not for one that
    /// fills whatever it is given, as a log does.
    fn fits(&self) -> bool {
        true
    }

    /// Its inside's size in cells, when it knows what it needs: taken in
    /// place of [`Self::size`], never more than the screen.
    fn cells(&self) -> Option<(u16, u16)> {
        None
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

/// The place an overlay whose inside is `cols` by `rows` takes on
/// `screen`: centred, its frame round it, no bigger than the screen.
#[must_use]
pub fn fitted(screen: Rect, (cols, rows): (u16, u16)) -> Rect {
    let width = cols.saturating_add(2).min(screen.width);
    let height = rows.saturating_add(2).min(screen.height);
    Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    )
}

/// Draw `overlay` framed over `screen`: where the cursor goes, and its
/// frame's place, for a click.
pub fn draw(
    overlay: &mut dyn Overlay,
    buf: &mut Buffer,
    screen: Rect,
    (context, colors, hits): (&Context, &Colors, &mut Hits),
) -> (Option<(u16, u16)>, Rect) {
    let area = match overlay.cells() {
        Some(cells) => fitted(screen, cells),
        None if overlay.fits() => measured(overlay, screen, (context, colors)),
        None => place(screen, overlay.size()),
    };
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

/// Where `overlay` goes on `screen`: drawn aside in the most it may take,
/// then fitted to how far its words and cursor reached, a column and a line
/// to spare, its title and "Esc closes" never cut.
fn measured(
    overlay: &mut dyn Overlay,
    screen: Rect,
    (context, colors): (&Context, &Colors),
) -> Rect {
    let most = place(screen, overlay.size());
    let inside = Rect::new(
        0,
        0,
        most.width.saturating_sub(2),
        most.height.saturating_sub(2),
    );
    let mut aside = Buffer::empty(inside);
    let cursor = overlay.draw(&mut aside, inside, (context, colors, &mut Hits::default()));
    let mut wide = cursor.map_or(0, |(x, _)| x + 1);
    let mut written = vec![false; usize::from(inside.height)];
    for y in 0..inside.height {
        for x in 0..inside.width {
            if aside.cell((x, y)).is_some_and(|cell| cell.symbol() != " ") {
                wide = wide.max(x + 1);
                written[usize::from(y)] = true;
            }
        }
    }
    if let Some((_, y)) = cursor
        && let Some(row) = written.get_mut(usize::from(y))
    {
        *row = true;
    }
    let tall = high(&written);
    let named = |text: &str| u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
    let wide = (wide + 1)
        .max(named(&overlay.title()) + 2)
        .max(named(CLOSES))
        .min(inside.width);
    let tall = tall.max(3).min(inside.height);
    fitted(screen, (wide, tall))
}

/// How many lines an overlay needs whose lines with words, top to bottom,
/// are `written`: its body, a line to spare, and its foot -- the lines with
/// words held to the bottom, as a hint is, below a gap -- kept under it.
fn high(written: &[bool]) -> u16 {
    let lines = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
    let count = written.len();
    // The foot: a run with words ending within the bottom three lines.
    let last = written.iter().rposition(|row| *row);
    let foot = last.filter(|last| last + 3 >= count).map(|last| {
        let start = written[..=last]
            .iter()
            .rposition(|row| !*row)
            .map_or(0, |gap| gap + 1);
        (start, count - start)
    });
    match foot {
        Some((start, under)) => {
            let body = written[..start].iter().rposition(|row| *row);
            match body {
                Some(body) => lines(body + 2 + under),
                // Words all the way down, no gap: all of it.
                None if start == 0 => lines(count),
                None => lines(under + 1),
            }
        }
        None => lines(last.map_or(0, |last| last + 2)),
    }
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
            Self::Highlights => "Triggers",
            Self::Hotbars => "Hotbars",
            Self::Theme => "Theme",
            Self::Keys => "Keys",
            Self::WebPage => "Web page",
            Self::Performance => "Performance",
            Self::ShutDown => "Shut down",
        }
    }
}

/// What the main menu does on a character's screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenDoes {
    /// One of the screen's own commands, as typed.
    Line(String),
    /// This put on the command line, to finish typing.
    Type(String),
    /// This widget added.
    Add(crate::arrange::Pick),
}

/// What an entry of the main menu does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// It opens one of Hydra's own.
    Opens(Opens),
    /// It does this on the character's screen.
    Screen(ScreenDoes),
}

/// What the main menu offers of a character's screen.
#[derive(Clone, Debug, Default)]
pub struct Screened {
    /// The command symbol the screen's commands are typed with.
    pub symbol: char,
    /// The layout's windows, each its name and whether it is hidden.
    pub windows: Vec<(String, bool)>,
    /// The layouts kept by name.
    pub layouts: Vec<String>,
    /// The widget catalog.
    pub catalog: Vec<Entry<crate::arrange::Pick>>,
}

impl Screened {
    /// Its *Windows* and *Layouts* menus.
    fn entries(self) -> Vec<Entry<Chosen>> {
        let line = |line: String| Chosen::Screen(ScreenDoes::Line(line));
        let symbol = self.symbol;
        let shown = self
            .windows
            .iter()
            .map(|(name, hidden)| {
                let label = if *hidden {
                    format!("{name} (hidden)")
                } else {
                    name.clone()
                };
                Entry::new(label, line(format!("{symbol}hidewindow {name}")))
            })
            .collect();
        let edited = self
            .windows
            .iter()
            .map(|(name, _)| Entry::new(name.clone(), line(format!("{symbol}editwindow {name}"))))
            .collect();
        let windows = vec![
            Entry::sub("Show/Hide windows", shown),
            Entry::sub("Add a widget", adds(self.catalog)),
            Entry::sub("Edit window", edited),
            Entry::new("Arrange", line(format!("{symbol}arrange"))),
        ];
        let mut layouts: Vec<Entry<Chosen>> = self
            .layouts
            .iter()
            .map(|name| Entry::new(name.clone(), line(format!("{symbol}loadlayout {name}"))))
            .collect();
        if layouts.is_empty() {
            layouts.push(Entry::dim("None kept yet"));
        }
        layouts.push(Entry::new(
            "Save as...",
            Chosen::Screen(ScreenDoes::Type(format!("{symbol}savelayout "))),
        ));
        layouts.push(Entry::new(
            "Fit to this terminal",
            line(format!("{symbol}resize")),
        ));
        vec![
            Entry::sub("Windows", windows),
            Entry::sub("Layouts", layouts),
        ]
    }
}

/// The widget catalog's entries, each adding its widget.
fn adds(catalog: Vec<Entry<crate::arrange::Pick>>) -> Vec<Entry<Chosen>> {
    catalog
        .into_iter()
        .map(|entry| Entry {
            label: entry.label,
            does: entry.does.map(|pick| Chosen::Screen(ScreenDoes::Add(pick))),
            heading: entry.heading,
            sub: adds(entry.sub),
        })
        .collect()
}

/// The main menu, as an overlay: a list of what it opens.
#[derive(Debug)]
pub struct MainMenu {
    menu: Menu<Chosen>,
    /// The character whose screen it was opened over, for what is a
    /// character's: its settings, its keys, its hotbars.
    pub seat: Option<u32>,
}

impl MainMenu {
    /// The main menu, opened over seat `seat`'s screen or the hub's.
    #[must_use]
    pub fn new(seat: Option<u32>) -> Self {
        Self::with_screen(seat, None)
    }

    /// The main menu over seat `seat`'s screen, with what it offers of it,
    /// `screened`, before Hydra's own.
    #[must_use]
    pub fn with_screen(seat: Option<u32>, screened: Option<Screened>) -> Self {
        let mut entries = screened.map(Screened::entries).unwrap_or_default();
        entries.extend(
            Opens::ALL
                .into_iter()
                .map(|opens| Entry::new(opens.name(), Chosen::Opens(opens))),
        );
        Self {
            menu: Menu::new("Hydra", entries, None),
            seat,
        }
    }

    /// What choosing `chosen` does.
    fn chose(&self, chosen: Chosen, context: &Context) -> Next {
        match (chosen, self.seat) {
            (Chosen::Opens(opens), seat) => crate::opens::open(opens, seat, context),
            (Chosen::Screen(does), Some(seat)) => Next::Screen { seat, does },
            (Chosen::Screen(_), None) => Next::Close,
        }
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

    fn cells(&self) -> Option<(u16, u16)> {
        let widest = self
            .menu
            .entries
            .iter()
            .map(|entry| entry.label.chars().count() + if entry.sub.is_empty() { 0 } else { 2 })
            .chain([CLOSES.chars().count(), self.title().chars().count() + 2])
            .max()
            .unwrap_or(0);
        let wide = u16::try_from(widest + 2).unwrap_or(u16::MAX);
        let tall = u16::try_from(self.menu.entries.len()).unwrap_or(u16::MAX);
        Some((wide, tall))
    }

    fn hover(&mut self, col: u16, row: u16) {
        self.menu.hover(col, row);
    }

    fn holds(&self, col: u16, row: u16) -> bool {
        self.menu.contains(col, row)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, hits): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        self.menu.draw_list(buf, area, colors, hits);
        if let Some(open) = &mut self.menu.open {
            open.draw(buf, buf.area, colors, hits);
        }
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

    /// The main menu takes what its entries need, framed and centred, not
    /// a share of the screen.
    #[test]
    fn the_main_menu_is_as_big_as_its_entries() {
        let menu = MainMenu::new(None);
        let (wide, tall) = menu.cells().expect("its own size");
        assert_eq!(usize::from(tall), Opens::ALL.len());
        let over = MainMenu::with_screen(
            Some(1),
            Some(Screened {
                symbol: '.',
                windows: vec![("room".to_owned(), false), ("chat".to_owned(), true)],
                layouts: Vec::new(),
                catalog: Vec::new(),
            }),
        );
        let labels: Vec<&str> = over
            .menu
            .entries
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        assert_eq!(labels[..3], ["Windows", "Layouts", "Settings"]);
        let shown = &over.menu.entries[0].sub[0].sub;
        assert_eq!(shown[1].label, "chat (hidden)");
        assert_eq!(
            shown[1].does,
            Some(Chosen::Screen(ScreenDoes::Line(
                ".hidewindow chat".to_owned()
            )))
        );
        assert!(wide < 20, "{wide} across");
        let screen = Rect::new(0, 0, 120, 60);
        let place = fitted(screen, (wide, tall));
        assert_eq!((place.width, place.height), (wide + 2, tall + 2));
        assert_eq!(place.x, (120 - place.width) / 2);
        assert_eq!(fitted(Rect::new(0, 0, 10, 5), (wide, tall)).height, 5);
    }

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

    /// Two lines of words, drawn in the most it may take.
    #[derive(Debug)]
    struct Short;

    impl Overlay for Short {
        fn title(&self) -> String {
            "Short".to_owned()
        }

        fn key(&mut self, _key: &Key, _context: &Context) -> Next {
            Next::Stay
        }

        fn draw(
            &mut self,
            buf: &mut Buffer,
            area: Rect,
            (_, colors, _): (&Context, &Colors, &mut Hits),
        ) -> Option<(u16, u16)> {
            say(
                buf,
                area,
                0,
                "Thirty letters of words, here.",
                colors,
                Token::Text,
            );
            say(buf, area, 1, "And a second line.", colors, Token::Muted);
            None
        }
    }

    /// A hint held to the bottom is a foot: the overlay is its body, a line
    /// to spare and the foot, not the whole height between.
    #[test]
    fn a_foot_is_kept_under_the_body() {
        let rows = |shape: &str| -> Vec<bool> { shape.chars().map(|c| c == '#').collect() };
        // Three lines of list, a gap, the hint on the last line.
        assert_eq!(high(&rows("###......#")), 3 + 1 + 1);
        // A hint, then a blank last line under it.
        assert_eq!(high(&rows("##.......#.")), 2 + 1 + 2);
        // No foot: the body and a line to spare.
        assert_eq!(high(&rows("##........")), 3);
        // Words all the way down: all of it.
        assert_eq!(high(&rows("##########")), 10);
        assert_eq!(high(&rows("..........")), 0);
    }

    /// An overlay is as large as what it draws, a column and a line to
    /// spare, not the most it may take.
    #[test]
    fn an_overlay_is_fitted_to_what_it_draws() {
        let dir = std::env::temp_dir().join(format!("hydra-tui-fitted-{}", std::process::id()));
        let context = crate::editors::settings::test_context(&dir);
        let screen = Rect::new(0, 0, 120, 40);
        let mut buf = Buffer::empty(screen);
        let (_, area) = draw(
            &mut Short,
            &mut buf,
            screen,
            (&context, &Colors::default(), &mut Hits::default()),
        );
        assert_eq!((area.width, area.height), (31 + 2, 3 + 2));
        assert_eq!((area.x, area.y), ((120 - 33) / 2, (40 - 5) / 2), "centred");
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
