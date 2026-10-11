//! The theme, over a terminal's screen: every theme there is, built in and
//! in the themes folder, the one marked shown in its own colours -- a
//! line of the game's text on its ground, and a swatch of each main colour
//! -- before it is worn.
//!
//! Up and Down mark a theme. Enter makes it Hydra's: every window, the web
//! page and each terminal wear it. Over a character's screen, `c` makes it
//! that character's own, worn by its window over Hydra's, asked of the
//! binary as the character's Theme page would ask it.

use std::time::{Duration, Instant};

use hydra_ui::HubRequest;
use hydra_ui::settings::Change;
use hydra_ui::theme::{Palette, Themes, Token, hex};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

use crate::Context;
use crate::hits::Hits;
use crate::overlay::{Next, Overlay, say};
use crate::theme::{Colors, rgb};
use crate::wire::Key;

/// The colours a theme is shown by, in the order they are.
const SHOWN: [Token; 23] = [
    Token::Canvas,
    Token::Surface,
    Token::Raised,
    Token::Line,
    Token::Selection,
    Token::Text,
    Token::Muted,
    Token::Accent,
    Token::Link,
    Token::Hydra,
    Token::Warning,
    Token::Wrong,
    Token::RoomName,
    Token::Creature,
    Token::Player,
    Token::Object,
    Token::Speech,
    Token::Whisper,
    Token::Thought,
    Token::Health,
    Token::Mana,
    Token::Stamina,
    Token::Spirit,
];

/// The id of a character's *Theme* page, and its theme's key on it.
const THEME_PAGE: &str = "theme";

/// How long the binary's answer to a character's theme is shown for.
const ANSWER: Duration = Duration::from_secs(3);

/// The theme picker opened over seat `seat`'s screen or the hub's.
#[must_use]
pub fn open(seat: Option<u32>, context: &Context) -> Next {
    Next::Instead(Box::new(ThemePicker::new(seat, context)))
}

/// The theme picker.
#[derive(Debug)]
pub struct ThemePicker {
    themes: Themes,
    /// Every theme's name, the built-ins first.
    names: Vec<String>,
    /// The theme marked.
    marked: usize,
    /// The first name in sight.
    top: usize,
    /// The character whose screen it was opened over, as the roster names
    /// it (`GAME:Name`), and its name.
    whose: Option<(String, String)>,
    /// What the last choice did.
    said: Option<String>,
    /// When a character's theme was last asked of the binary.
    asked: Option<Instant>,
    /// Where each name was drawn last, for a click.
    drawn: Vec<(u16, usize)>,
}

impl ThemePicker {
    /// The themes in the data folder's themes folder, the one Hydra wears
    /// marked.
    #[must_use]
    pub fn new(seat: Option<u32>, context: &Context) -> Self {
        let themes = Themes::load(&context.data.join("themes"));
        let names = themes.names();
        let worn = context.sessions.own().theme().to_owned();
        let marked = names
            .iter()
            .position(|name| name.eq_ignore_ascii_case(&worn))
            .unwrap_or(0);
        let seats = context.sessions.seats();
        let whose = seat
            .and_then(|id| crate::seat::find(&seats, id))
            .map(|seat| (format!("{}:{}", seat.game, seat.name), seat.name.clone()));
        Self {
            themes,
            names,
            marked,
            top: 0,
            whose,
            said: None,
            asked: None,
            drawn: Vec::new(),
        }
    }

    /// The theme marked, made Hydra's.
    fn wear(&mut self, context: &Context) {
        let Some(name) = self.names.get(self.marked) else {
            return;
        };
        let said = context.sessions.own().change("theme", Some(name));
        self.said = Some(said.unwrap_or_else(|why| why));
        self.asked = None;
    }

    /// The theme marked, made the character's own.
    fn wear_theirs(&mut self, context: &Context) {
        let (Some(name), Some((roster, character))) = (self.names.get(self.marked), &self.whose)
        else {
            self.said =
                Some("Open the themes over a character's screen to give it one.".to_owned());
            return;
        };
        let change = Change {
            character: roster.clone(),
            page: THEME_PAGE.to_owned(),
            key: "theme".to_owned(),
            to: Some(name.clone()),
        };
        context
            .sessions
            .ask(HubRequest::Change(change), &context.runtime);
        self.said = Some(format!("{character}'s window is to wear {name}."));
        self.asked = Some(Instant::now());
    }

    /// The themes' names drawn down the left of `area`, the one worn
    /// marked `●`, scrolled so the one marked shows, a line at its right:
    /// how wide it took.
    fn draw_names(&mut self, buf: &mut Buffer, area: Rect, worn: &str, colors: &Colors) -> u16 {
        let widest = self
            .names
            .iter()
            .map(|name| name.width() + 4)
            .max()
            .unwrap_or(12);
        let list_width = u16::try_from(widest)
            .unwrap_or(u16::MAX)
            .clamp(12, (area.width / 3).max(12));
        let visible = usize::from(area.height).max(1);
        if self.marked < self.top {
            self.top = self.marked;
        } else if self.marked >= self.top + visible {
            self.top = self.marked + 1 - visible;
        }
        self.drawn.clear();
        for (row, (at, name)) in self
            .names
            .iter()
            .enumerate()
            .skip(self.top)
            .take(visible)
            .enumerate()
        {
            let y = area.y + u16::try_from(row).unwrap_or(0);
            let marked = at == self.marked;
            let mut style = if marked {
                colors.chosen()
            } else {
                colors.canvas()
            };
            if marked {
                buf.set_style(Rect::new(area.x, y, list_width, 1), style);
            }
            let is_worn = name.eq_ignore_ascii_case(worn);
            if is_worn {
                style = style.add_modifier(Modifier::BOLD);
            }
            let mark = if is_worn { "● " } else { "  " };
            buf.set_stringn(
                area.x,
                y,
                format!("{mark}{name}"),
                usize::from(list_width),
                style,
            );
            self.drawn.push((y, at));
        }
        for y in area.y..area.y + area.height {
            buf.set_string(area.x + list_width, y, "│", colors.border(false));
        }
        list_width
    }

    /// The theme marked's swatches and a line of text in its colours, in
    /// `area`.
    fn preview(&self, buf: &mut Buffer, area: Rect, colors: &Colors) {
        let Some(name) = self.names.get(self.marked) else {
            return;
        };
        let palette = match self.themes.outfit(name) {
            Ok(outfit) => outfit.palette,
            Err(why) => {
                say(buf, area, 0, &why, colors, Token::Wrong);
                return;
            }
        };
        let on = |token: Token| {
            Style::new()
                .fg(rgb(palette.get(token)))
                .bg(rgb(palette.get(Token::Canvas)))
        };
        let sample = Rect::new(area.x, area.y, area.width, 4.min(area.height));
        buf.set_style(sample, Style::new().bg(rgb(palette.get(Token::Canvas))));
        let lines: [&[(&str, Token)]; 4] = [
            &[(" [Town Square, Central]", Token::RoomName)],
            &[
                (" You also see ", Token::Text),
                ("a kobold", Token::Creature),
                (" and ", Token::Text),
                ("a lump of coal", Token::Object),
                (".", Token::Text),
            ],
            &[
                (" Ashryn", Token::Player),
                (" says, ", Token::Text),
                ("\"Well met.\"", Token::Speech),
            ],
            &[
                (" Obvious paths: ", Token::Muted),
                ("north", Token::Link),
                (", ", Token::Muted),
                ("out", Token::Link),
            ],
        ];
        for (at, pieces) in lines.iter().enumerate().take(usize::from(sample.height)) {
            let y = area.y + u16::try_from(at).unwrap_or(0);
            let mut x = area.x;
            for (text, token) in *pieces {
                let left = usize::from((area.x + area.width).saturating_sub(x));
                let (end, _) = buf.set_stringn(x, y, text, left, on(*token));
                x = end;
            }
        }
        swatches(
            buf,
            Rect::new(
                area.x,
                area.y + 5,
                area.width,
                area.height.saturating_sub(5),
            ),
            &palette,
            colors,
        );
    }
}

/// A swatch of each colour [`SHOWN`], in as many columns as fit in `area`.
fn swatches(buf: &mut Buffer, area: Rect, palette: &Palette, colors: &Colors) {
    const WIDE: u16 = 26;
    if area.height == 0 {
        return;
    }
    let columns = (area.width / WIDE).max(1);
    let per = SHOWN.len().div_ceil(usize::from(columns));
    for (at, token) in SHOWN.into_iter().enumerate() {
        let (column, row) = (at / per.max(1), at % per.max(1));
        let Ok(row) = u16::try_from(row) else {
            continue;
        };
        let x = area.x + u16::try_from(column).unwrap_or(0) * WIDE;
        if row >= area.height || x + 4 > area.x + area.width {
            continue;
        }
        let y = area.y + row;
        let color = palette.get(token);
        buf.set_string(x, y, "    ", Style::new().bg(rgb(color)));
        let named = format!(" {} {}", token.name(), hex(color));
        let left =
            usize::from((area.x + area.width).saturating_sub(x + 4)).min(usize::from(WIDE - 4));
        buf.set_stringn(x + 4, y, named, left, colors.muted());
    }
}

impl Overlay for ThemePicker {
    fn title(&self) -> String {
        "Theme".to_owned()
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        let last = self.names.len().saturating_sub(1);
        match key.name.as_str() {
            "Escape" => return Next::Close,
            "ArrowUp" => self.marked = self.marked.saturating_sub(1),
            "ArrowDown" => self.marked = (self.marked + 1).min(last),
            "Home" | "PageUp" => self.marked = 0,
            "End" | "PageDown" => self.marked = last,
            "Enter" | "NumpadEnter" => self.wear(context),
            _ if matches!(key.text, Some('c' | 'C')) => self.wear_theirs(context),
            _ => {}
        }
        Next::Stay
    }

    fn click(&mut self, _col: u16, row: u16, context: &Context) -> Next {
        if let Some(&(_, at)) = self.drawn.iter().find(|(y, _)| *y == row) {
            if at == self.marked {
                self.wear(context);
            } else {
                self.marked = at;
            }
        }
        Next::Stay
    }

    fn wheel(&mut self, up: bool) {
        let last = self.names.len().saturating_sub(1);
        self.marked = if up {
            self.marked.saturating_sub(1)
        } else {
            (self.marked + 1).min(last)
        };
    }

    fn size(&self) -> (u16, u16) {
        (80, 70)
    }

    fn due(&self) -> Option<Duration> {
        self.asked
            .filter(|at| at.elapsed() < ANSWER)
            .map(|_| Duration::from_millis(250))
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (context, colors, _): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if area.height < 4 || area.width < 20 {
            return None;
        }
        let worn = context.sessions.own().theme().to_owned();
        let body = area.height - 2;
        let list_width = self.draw_names(
            buf,
            Rect::new(area.x, area.y, area.width, body),
            &worn,
            colors,
        );
        let preview = Rect::new(
            area.x + list_width + 2,
            area.y,
            area.width.saturating_sub(list_width + 2),
            body,
        );
        self.preview(buf, preview, colors);
        let hint = if self.whose.is_some() {
            "Enter: Hydra's theme · c: this character's own · ● worn"
        } else {
            "Enter: Hydra's theme, every window and terminal · ● worn"
        };
        say(buf, area, body, hint, colors, Token::Muted);
        let foot = match (&self.said, self.themes.problems.first()) {
            (Some(said), _) => {
                let answer = self
                    .asked
                    .filter(|at| at.elapsed() < ANSWER)
                    .and(context.sessions.glance(Instant::now()).said);
                Some((answer.unwrap_or_else(|| said.clone()), Token::Hydra))
            }
            (None, Some(problem)) => Some((problem.clone(), Token::Wrong)),
            (None, None) => None,
        };
        if let Some((text, token)) = foot {
            say(buf, area, body + 1, &text, colors, token);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editors::settings::test_context;

    /// The built-in themes and one in the themes folder are listed, the one
    /// worn marked; Enter makes the one marked Hydra's.
    #[test]
    fn the_themes_are_listed_and_one_worn() {
        let dir = std::env::temp_dir().join(format!("hydra-tui-themes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("themes")).expect("made");
        std::fs::write(
            dir.join("themes").join("Ember.toml"),
            Themes::built_in()
                .get("Despana")
                .expect("built in")
                .to_toml()
                .replace("Despana", "Ember"),
        )
        .expect("written");
        let context = test_context(&dir);
        let mut picker = ThemePicker::new(None, &context);
        assert!(
            picker
                .names
                .starts_with(&["Despana".to_owned(), "Light".to_owned()])
        );
        assert!(
            picker.names.iter().any(|name| name == "Ember"),
            "{:?}",
            picker.names
        );
        assert_eq!(picker.names[picker.marked], "Despana", "the one worn");
        let _ = picker.key(&Key::named("ArrowDown"), &context);
        let _ = picker.key(&Key::named("Enter"), &context);
        assert_eq!(context.sessions.own().theme(), "Light");
        assert_eq!(picker.said.as_deref(), Some("The theme is Light."));
        let area = Rect::new(0, 0, 90, 30);
        let mut buf = Buffer::empty(area);
        picker.draw(
            &mut buf,
            area,
            (&context, &Colors::default(), &mut Hits::default()),
        );
        let row: String = (0..30).map(|x| buf[(x, 1)].symbol().to_owned()).collect();
        assert!(row.contains("● Light"), "{row:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
