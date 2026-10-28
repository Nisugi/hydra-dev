//! A character's log, read in a terminal: its newest lines over the screen,
//! the newest at the foot, each with its time and the window it was said
//! in; scrolled with Page Up and Page Down, the arrows and the wheel; and
//! narrowed, as the find line is typed, to the lines holding what it holds.
//! F5 reads it again.
//!
//! The log is read off the drawing thread, after the character's writer
//! has put what it holds on disk, so a read is never short.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hydra_session::player_log::reader::{self, Entry, Streams};
use hydra_session::player_log::writer;
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::Context;
use crate::edit::LineEdit;
use crate::hits::Hits;
use crate::overlay::{Next, Overlay, say};
use crate::text::{Line, Piece, draw_row, wrap};
use crate::theme::Colors;
use crate::wire::Key;

/// The most lines read.
const MOST: usize = 2_000;

/// What a read answers: the lines, oldest first, or why there are none.
type Read = Result<Vec<Entry>, String>;

/// Where a read's answer lands for the overlay to take.
type Inbox = Arc<Mutex<Option<Read>>>;

/// Show seat `seat`'s log over the screen.
#[must_use]
pub fn open(seat: u32, context: &Context) -> Next {
    let seats = context.sessions.seats();
    let Some(found) = crate::seat::find(&seats, seat) else {
        return Next::Tell("That character is no longer here.".to_owned());
    };
    let character = format!("{}:{}", found.game, found.name);
    let mut log = Log::new(&found.name, writer::root(), &character);
    log.read(found.log().cloned(), &context.runtime);
    Next::Open(Box::new(log))
}

/// One character's log, shown.
#[derive(Debug)]
struct Log {
    /// Whose, by name.
    name: String,
    /// Where the logs are, and whose this is, as the log names it.
    root: PathBuf,
    character: String,
    /// The lines read, once they are.
    lines: Option<Read>,
    /// A read under way, its answer to come.
    inbox: Option<Inbox>,
    /// What the lines are narrowed to.
    find: LineEdit,
    /// Rows scrolled back from the newest.
    back: usize,
    /// A page of rows, as last drawn.
    page: usize,
}

impl Log {
    /// `name`'s log, as `character` under `root`, not yet read.
    fn new(name: &str, root: PathBuf, character: &str) -> Self {
        Self {
            name: name.to_owned(),
            root,
            character: character.to_owned(),
            lines: None,
            inbox: None,
            find: LineEdit::default(),
            back: 0,
            page: 10,
        }
    }

    /// Read the log on `runtime`, once `log` has put what it holds on disk.
    fn read(&mut self, log: Option<hydra_session::PlayerLog>, runtime: &tokio::runtime::Handle) {
        let inbox = Inbox::default();
        self.inbox = Some(Arc::clone(&inbox));
        let (root, character) = (self.root.clone(), self.character.clone());
        runtime.spawn(async move {
            if let Some(log) = log {
                log.flush().await;
            }
            let read = tokio::task::spawn_blocking(move || tail(&root, &character)).await;
            let read = read.unwrap_or_else(|why| Err(why.to_string()));
            *inbox.lock().unwrap_or_else(PoisonError::into_inner) = Some(read);
        });
    }

    /// The answer to a read under way, taken once it has come.
    fn take_answer(&mut self) {
        let answered = self
            .inbox
            .as_ref()
            .and_then(|inbox| inbox.lock().unwrap_or_else(PoisonError::into_inner).take());
        if let Some(read) = answered {
            self.lines = Some(read);
            self.inbox = None;
        }
    }

    /// The lines shown: those holding what the find line holds, either
    /// case, in their words or their window's name.
    fn shown(&self) -> Vec<&Entry> {
        let Some(Ok(lines)) = &self.lines else {
            return Vec::new();
        };
        let needle = self.find.text().trim().to_lowercase();
        lines
            .iter()
            .filter(|entry| {
                needle.is_empty()
                    || entry.text.to_lowercase().contains(&needle)
                    || entry.stream.to_lowercase().contains(&needle)
            })
            .collect()
    }
}

/// The newest of `character`'s lines under `root`.
fn tail(root: &Path, character: &str) -> Read {
    reader::tail(root, character, MOST, &Streams::all()).map_err(|why| why.to_string())
}

/// `entry` as a line: its time, its window when not the main one, its
/// words.
fn line_of(entry: &Entry, colors: &Colors) -> Line {
    let time: String = entry.at.chars().take(8).collect();
    let class = entry.stream.rsplit('/').next().unwrap_or(&entry.stream);
    let mut line = vec![Piece::new(format!("{time} "), colors.muted())];
    if !class.is_empty() && class != "main" {
        line.push(Piece::new(
            format!("[{class}] "),
            colors.text(Token::Accent),
        ));
    }
    line.push(Piece::new(entry.text.clone(), colors.canvas()));
    line
}

impl Overlay for Log {
    fn title(&self) -> String {
        format!("{}'s log", self.name)
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        let page = self.page.max(1);
        match key.name.as_str() {
            "Escape" => return Next::Close,
            "PageUp" => self.back = self.back.saturating_add(page),
            "PageDown" => self.back = self.back.saturating_sub(page),
            "ArrowUp" => self.back = self.back.saturating_add(1),
            "ArrowDown" => self.back = self.back.saturating_sub(1),
            "End" => self.back = 0,
            "Home" => self.back = usize::MAX,
            "F5" => {
                let log = context
                    .sessions
                    .seats()
                    .iter()
                    .find(|seat| format!("{}:{}", seat.game, seat.name) == self.character)
                    .and_then(|seat| seat.log().cloned());
                self.read(log, &context.runtime);
            }
            _ => {
                if self.find.key(key) == crate::edit::Edited::Changed {
                    self.back = 0;
                }
            }
        }
        Next::Stay
    }

    fn paste(&mut self, text: &str, _context: &Context) -> Next {
        self.find.insert(text);
        self.back = 0;
        Next::Stay
    }

    fn wheel(&mut self, up: bool) {
        self.back = if up {
            self.back.saturating_add(3)
        } else {
            self.back.saturating_sub(3)
        };
    }

    fn size(&self) -> (u16, u16) {
        (90, 85)
    }

    fn fits(&self) -> bool {
        false
    }

    fn due(&self) -> Option<Duration> {
        self.inbox.as_ref().map(|_| Duration::from_millis(200))
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, hits): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        self.take_answer();
        if area.height < 3 || area.width < 10 {
            return None;
        }
        let ground = colors.color(Token::Inset);
        let label = "Find: ";
        let field = Rect::new(area.x, area.y, area.width, 1);
        buf.set_style(field, colors.text(Token::Text).bg(ground));
        buf.set_string(area.x, area.y, label, colors.muted().bg(ground));
        let room = area.width.saturating_sub(6);
        let (typed, at) = self.find.shown(usize::from(room));
        buf.set_stringn(
            area.x + 6,
            area.y,
            typed,
            usize::from(room),
            colors.text(Token::Text).bg(ground),
        );
        let cursor = (area.x + 6 + u16::try_from(at).unwrap_or(0), area.y);
        let body = Rect::new(area.x, area.y + 2, area.width, area.height - 2);
        self.page = usize::from(body.height);
        let said = match &self.lines {
            None => Some("Reading the log…".to_owned()),
            Some(Err(why)) => Some(format!("The log cannot be read: {why}")),
            Some(Ok(lines)) if lines.is_empty() => Some("Nothing logged yet.".to_owned()),
            Some(Ok(_)) => None,
        };
        if let Some(said) = said {
            say(buf, area, 1, &said, colors, Token::Muted);
            return Some(cursor);
        }
        let shown = self.shown();
        let rows: Vec<Line> = shown
            .iter()
            .flat_map(|entry| wrap(&line_of(entry, colors), body.width))
            .collect();
        let hint = format!(
            "{} of {} lines · PgUp/PgDn scroll · F5 reads again",
            shown.len(),
            self.lines
                .as_ref()
                .and_then(|lines| lines.as_ref().ok())
                .map_or(0, Vec::len)
        );
        let most = rows.len().saturating_sub(self.page);
        self.back = self.back.min(most);
        let end = rows.len() - self.back;
        let start = end.saturating_sub(self.page);
        say(buf, area, 1, &hint, colors, Token::Muted);
        for (at, row) in rows[start..end].iter().enumerate() {
            let y = body.y + u16::try_from(at).unwrap_or(0);
            draw_row(buf, (body.x, y, body.width), row, hits, None);
        }
        Some(cursor)
    }
}

#[cfg(test)]
mod tests {
    use hydra_session::player_log::LogLine;
    use hydra_session::player_log::writer::PlayerWriter;

    use super::*;

    /// A log under a folder of its own, with `lines` written to it.
    fn logged(name: &str, lines: &[(&str, &str)]) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("hydra-tui-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut writer = PlayerWriter::new(&root, "GS3:Ashryn");
        for (at, (stream, text)) in lines.iter().enumerate() {
            writer
                .write(&LogLine {
                    at: format!("10:00:{at:02}.000"),
                    stream: (*stream).to_owned(),
                    text: (*text).to_owned(),
                    links: Vec::new(),
                })
                .expect("written");
        }
        writer.flush().expect("flushed");
        root
    }

    /// The log read, drawn newest at the foot with each line's time and
    /// window; the find line narrows it.
    #[test]
    fn the_log_is_read_drawn_and_narrowed() {
        let root = logged(
            "drawn",
            &[
                ("main", "You swing a steel broadsword at a kobold!"),
                ("thoughts", "Maravel thinks, \"Nice swing.\""),
                ("main", "The kobold falls."),
            ],
        );
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let context = Context {
            sessions: hydra_board::Sessions::default(),
            runtime: runtime.handle().clone(),
            data: std::env::temp_dir(),
        };
        let mut log = Log::new("Ashryn", root.clone(), "GS3:Ashryn");
        log.lines = Some(tail(&root, "GS3:Ashryn"));
        let area = Rect::new(0, 0, 60, 8);
        let mut buf = Buffer::empty(area);
        let colors = Colors::default();
        log.draw(&mut buf, area, (&context, &colors, &mut Hits::default()));
        let text: Vec<String> = (0..8)
            .map(|y| {
                (0..60)
                    .map(|x| buf[(x, y)].symbol().to_owned())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect();
        assert_eq!(text[0], "Find:");
        assert!(text[1].starts_with("3 of 3 lines"), "{text:?}");
        assert_eq!(
            text[2],
            "10:00:00 You swing a steel broadsword at a kobold!"
        );
        assert_eq!(
            text[3],
            "10:00:01 [thoughts] Maravel thinks, \"Nice swing.\""
        );
        for c in "kobold".chars() {
            log.key(&Key::typing(c), &context);
        }
        assert_eq!(log.shown().len(), 2);
        assert!(matches!(
            log.key(&Key::named("Escape"), &context),
            Next::Close
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A read asked for lands for the overlay to take; it waits until then.
    #[test]
    fn a_read_lands_and_is_taken() {
        let root = logged("read", &[("main", "Hello.")]);
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let mut log = Log::new("Ashryn", root.clone(), "GS3:Ashryn");
        log.read(None, runtime.handle());
        assert!(log.due().is_some(), "drawn again while it reads");
        for _ in 0..200 {
            log.take_answer();
            if log.lines.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(log.shown().len(), 1);
        assert!(log.due().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
