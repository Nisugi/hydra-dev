//! The bars of buttons: the game's quick bars, and the player's hotbars.
//!
//! **Quick.** The game sends its bars as dialogs of links -- `quick`, the
//! main one, `quick-combat`, `quick-simu` -- and a Lich script opens its
//! own at `location='quickBar'`; the game says which shows. The pages are
//! named along the top, the one shown marked: a press on another asks the
//! game to switch, `_qlink change <id>`, as Wrayth does, and a script
//! listening for it answers for its own. The page shown draws its labels,
//! separators and links: a game link sends its command once checked, a
//! script's as typed, a `url:` one opens that page of play.net.
//!
//! **Hotbar.** The character's hotbars, as its files have them: every
//! character's `hotbars.toml` in the data folder, its own beside its layout
//! over it. Each button in its slot of the bar's grid, its face as its
//! state now has it -- label, colours, dimmed, the seconds it counts down
//! -- and a press sends what that state chooses, as if typed. With more
//! than one bar, their names along the top choose which shows.

use std::path::{Path, PathBuf};

use hydra_model::GameState;
use hydra_ui::RunLink;
use hydra_ui::condition::{Flags, World};
use hydra_ui::hotbar::{FILE, HotbarFile};
use hydra_ui::macros::MacroFile;
use hydra_ui::quick::{self, BarLink, BarPart, QuickLook};
use hydra_ui::theme::{Token, parse_hex};
use ratatui::style::Style;

use super::{Bit, Row, Seen, State, button, link, note, word};
use crate::theme::{Colors, rgb};

/// What parts a hotbar button's press: its bar's name, then its id.
pub const HOTBAR_APART: char = '\u{1f}';

/// The quick bar: its pages along the top, then the page shown.
pub(super) fn quick(seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        return vec![note("Not sent yet", colors)];
    };
    let look = QuickLook::default();
    let shown = quick::showing(Some(state), &look);
    let pages = quick::pages(Some(state), &look);
    let mut rows = Vec::new();
    if pages.is_empty() {
        rows.push(note("No pages yet", colors));
    } else {
        let mut top: Row = Vec::new();
        for page in &pages {
            let text = format!(" {} ", page.name);
            top.push(if page.key == shown {
                word(text, colors.chosen())
            } else if seen.own {
                button(
                    text,
                    colors.muted(),
                    format!("quiet:_qlink change {}", page.key),
                )
            } else {
                word(text, colors.muted())
            });
        }
        rows.push(top);
    }
    rows.push(parts(state, &shown, seen));
    rows
}

/// The bar `id`'s parts, the game's or a script's: its labels, its
/// separators and their words, and its links.
fn parts(state: &GameState, id: &str, seen: &Seen<'_>) -> Row {
    let colors = seen.colors;
    let Some(dialog) = state.dialogs.get(id) else {
        return note("Not sent yet", colors);
    };
    let mut row: Row = Vec::new();
    let put = |bit: Bit, row: &mut Row| {
        if !row.is_empty() {
            row.push(word(" ", colors.canvas()));
        }
        row.push(bit);
    };
    let style = colors.text(Token::Link);
    for part in quick::parts(dialog) {
        let bit = match part {
            BarPart::Label(words) => word(words, colors.canvas()),
            BarPart::Separator(words) => {
                word(words.unwrap_or_else(|| "│".to_owned()), colors.muted())
            }
            BarPart::Link {
                words,
                does: BarLink::Typed(command),
            } => {
                if seen.own {
                    button(words, style, format!("typed:{command}"))
                } else {
                    word(words, style)
                }
            }
            BarPart::Link {
                words,
                does: BarLink::Url(href),
            } => link(words, style, Some(RunLink::Url { href })),
            BarPart::Link {
                words,
                does: BarLink::Game(command),
            } => link(words, style, Some(RunLink::Command { command })),
        };
        put(bit, &mut row);
    }
    if row.is_empty() {
        return note("Nothing on it", colors);
    }
    row
}

/// A hotbars file read off the drawing thread and kept until it changes:
/// none before the first read; why it does not read, when it does not.
fn read(path: &Path) -> Result<HotbarFile, String> {
    let key = format!("tui-hotbars:{}", path.display());
    hydra_board::disk::Disk::hydras()
        .kept(&key, path, None, |path| Some(HotbarFile::load(path)))
        .map_or_else(|| Ok(HotbarFile::default()), |(_, read)| read)
}

/// The character's macros, everyone's with its own over them, kept read
/// as the hotbars are: what a button that names one looks like.
fn macros(data: &Path, instance: Option<&str>, name: &str) -> MacroFile {
    let read = |path: &Path| {
        let key = format!("tui-macros:{}", path.display());
        hydra_board::disk::Disk::hydras()
            .kept(&key, path, None, |path| Some(MacroFile::load(path)))
            .and_then(|(_, read)| read.ok())
            .unwrap_or_default()
    };
    let [every, own] = hydra_board::macros::macros_paths(data, instance, name);
    read(&every).merged(read(&own))
}

/// The character's hotbars: every character's in `data`, its own over
/// them; and why either file does not read.
fn hotbars(data: &Path, instance: Option<&str>, name: &str) -> (HotbarFile, Vec<String>) {
    let [every, own]: [PathBuf; 2] = hydra_board::hotbars_paths(data, instance, name);
    let mut problems = Vec::new();
    let mut take = |read: Result<HotbarFile, String>| {
        read.unwrap_or_else(|why| {
            problems.push(why);
            HotbarFile::default()
        })
    };
    let every = take(read(&every));
    let own = take(read(&own));
    (every.merged(own), problems)
}

/// The Hotbar widget: the bars to choose from, when more than one; then
/// the bar shown, its grid a row of buttons a row of slots.
pub(super) fn hotbar(seen: &Seen<'_>, state: &State, width: u16) -> Vec<Row> {
    let colors = seen.colors;
    let Some((seat, data)) = seen.seated else {
        return vec![note(
            "No hotbars yet: hotbars.toml in the data folder holds them.",
            colors,
        )];
    };
    let (file, problems) = hotbars(data, seat.instance.as_deref(), &seat.name);
    let mut rows: Vec<Row> = problems
        .into_iter()
        .map(|why| vec![word(why, colors.text(Token::Warning))])
        .collect();
    if file.bars.is_empty() {
        rows.push(note(
            format!("No hotbars yet: {FILE} in the data folder holds them."),
            colors,
        ));
        return rows;
    }
    let page = state.page.min(file.bars.len() - 1);
    if file.bars.len() > 1 {
        let names: Row = file
            .bars
            .iter()
            .enumerate()
            .map(|(at, bar)| {
                let name = format!(" {} ", bar.title.as_deref().unwrap_or(&bar.name));
                if at == page {
                    word(name, colors.chosen())
                } else {
                    button(name, colors.muted(), format!("page:{at}"))
                }
            })
            .collect();
        rows.push(names);
    }
    let bar = &file.bars[page];
    let made = macros(data, seat.instance.as_deref(), &seat.name);
    let unknown = GameState::default();
    let none = Flags::default();
    let world = seen
        .own
        .then(|| seen.story.world())
        .flatten()
        .unwrap_or_else(|| World {
            state: seen.state().unwrap_or(&unknown),
            flags: &none,
            statuses: &none,
            unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| {
                    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
                }),
        });
    let grid = bar.grid();
    let columns = usize::from(grid.columns.max(1));
    let cell = (usize::from(width) / columns).clamp(4, 24);
    for slots in grid.slots.chunks(columns) {
        let mut row: Row = Vec::new();
        for slot in slots {
            let Some(place) = slot else {
                row.push(word(" ".repeat(cell), colors.canvas()));
                continue;
            };
            let button_of = &bar.buttons[*place];
            let look = hydra_ui::macros::button_look(button_of, &world, &made);
            // The seconds after the label, in the timer's colour.
            let counted = look.countdown.map(|seconds| format!(" {seconds}"));
            let room = cell
                .saturating_sub(1)
                .saturating_sub(counted.as_ref().map_or(0, String::len));
            let face = fitted(&look.label, room);
            let style = face_style(&look, colors);
            row.push(if seen.own {
                button(
                    face,
                    style,
                    format!("hotbar:{}{HOTBAR_APART}{}", bar.name, button_of.id),
                )
            } else {
                word(face, style)
            });
            if let Some(counted) = counted {
                let fg = look
                    .countdown_colour
                    .as_deref()
                    .and_then(parse_hex)
                    .map_or_else(|| colors.color(Token::Warning), rgb);
                row.push(word(counted, style.fg(fg)));
            }
            row.push(word(" ", colors.canvas()));
        }
        rows.push(row);
    }
    rows
}

/// A button's face as its state has it: its colours, or the raised
/// surface's; dimmed, muted.
fn face_style(look: &hydra_ui::hotbar::Look, colors: &Colors) -> Style {
    let colour = |hex: Option<&String>| hex.and_then(|hex| parse_hex(hex)).map(rgb);
    let fg = colour(look.fg.as_ref()).unwrap_or_else(|| colors.color(Token::Text));
    let bg = colour(look.bg.as_ref()).unwrap_or_else(|| colors.color(Token::Raised));
    if look.dim {
        Style::new().fg(colors.color(Token::Muted)).bg(bg)
    } else {
        Style::new().fg(fg).bg(bg)
    }
}

/// `label` centred in `width` columns, cut when it is wider.
fn fitted(label: &str, width: usize) -> String {
    let label: String = label.chars().take(width).collect();
    let used = unicode_width::UnicodeWidthStr::width(label.as_str()).min(width);
    let before = (width - used) / 2;
    format!(
        "{}{label}{}",
        " ".repeat(before),
        " ".repeat(width - used - before)
    )
}

#[cfg(test)]
mod tests {
    use hydra_board::Seat;
    use hydra_ui::Story;
    use hydra_ui::widget::Widget;

    use super::*;
    use crate::hits::Target;
    use crate::widgets::PRESS;
    use crate::widgets::tests::{drawn, seen_of};

    /// The game's bars, as it sends them, and the second shown.
    const BARS: &str = concat!(
        "<openDialog id='quick' location='quickBar' title='main'>",
        "<dialogData id='quick' clear='true'><link id='1' value='look' cmd='look'/></dialogData></openDialog>\n",
        "<openDialog id='quick-simu' location='quickBar' title='information'>",
        "<dialogData id='quick-simu' clear='true'><link id='1' value='news' cmd='url:/gs4/news.asp'/></dialogData></openDialog>\n",
    );

    /// The pages along the top, the main one shown with its link; another
    /// page asks the game to switch.
    #[test]
    fn the_quick_bar_names_its_pages_and_shows_one() {
        let mut snapshot = hydra_ui::fixture::snapshot();
        for frame in hydra_protocol::Parser::new().push_bytes(BARS.as_bytes()) {
            snapshot.state.apply(&frame);
        }
        let story = Story::default();
        let colors = Colors::default();
        let seen = seen_of(&story, Some(&snapshot), &colors);
        let (text, hits) = drawn(&Widget::Quick, &seen, (40, 2));
        assert_eq!(text, [" Main  Information", "look"]);
        assert_eq!(
            hits.at(8, 0),
            Some(&Target::Button(format!(
                "{PRESS}quiet:_qlink change quick-simu"
            )))
        );
        assert!(matches!(
            hits.at(0, 1),
            Some(Target::Link { link: RunLink::Command { command }, .. }) if command == "look"
        ));
    }

    /// The character's hotbar, read from its file: each button in its slot,
    /// a press sending its command as typed.
    #[test]
    fn the_hotbar_draws_its_buttons() {
        let data = std::env::temp_dir().join(format!("hydra-tui-hotbar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("layouts")).expect("made");
        std::fs::write(
            data.join(FILE),
            "[[bars]]\nname = \"hunt\"\n\n[[bars.buttons]]\nid = \"a\"\nlabel = \"Hide\"\ncommand = \"hide\"\n\n[[bars.buttons]]\nid = \"b\"\nlabel = \"Stand\"\ncommand = \"stand\"\n",
        )
        .expect("written");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let story = Story::default();
        let snapshot = hydra_ui::fixture::snapshot();
        let colors = Colors::default();
        let mut seen = seen_of(&story, Some(&snapshot), &colors);
        seen.seated = Some((seat.as_ref(), data.as_path()));
        let (text, hits) = drawn(&Widget::Hotbar, &seen, (20, 2));
        assert_eq!(text[0], "  Hide      Stand");
        assert_eq!(
            hits.at(2, 0),
            Some(&Target::Button(format!(
                "{PRESS}hotbar:hunt{HOTBAR_APART}a"
            )))
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A face is centred in its cell, cut when too wide.
    #[test]
    fn a_face_fits_its_cell() {
        assert_eq!(fitted("Hide", 8), "  Hide  ");
        assert_eq!(fitted("Ambush the head", 6), "Ambush");
    }
}
