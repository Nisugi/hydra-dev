//! One character's screen: its layout's windows, and its command line at
//! the foot. What was typed is sent as the windows send it; the keys do
//! what the keybinds say (`keys.rs`), Hydra's own by default: the arrows
//! walk the history, Page Up and Page Down scroll the window in use, Tab
//! finishes what is typed or targets the next creature.
//!
//! One window is in use, framed in the accent: what scrolls, and what the
//! tab keys turn. A click on a window puts it in use; F6 and Shift+F6 go
//! round them too. A tab with lines it has not shown is marked `*`. F2
//! arranges the windows (`arrange.rs`).
//!
//! A link clicked does what the windows do: a command link sends its
//! command; an object link whose `coord=` names a command sends that; any
//! other asks the game for the object's menu, `_menu #<id> <n>`, sent
//! without an echo, and the menu it answers with shows over the screen
//! (`hydra_ui::object_menu`); a web address is opened by the terminal.
//!
//! Ctrl+F finds words in the window in use (`find.rs`); a drag over a
//! window chooses its text and copies it (`select.rs`). The banners the
//! highlights raise show over the top of the windows while they last.
//!
//! The screen's own commands, typed with the character's command symbol:
//! `arrange` (as F2), `savelayout <name>`, `loadlayout [<name>]`, and
//! `layout import <Vellum layout file>`, `layout fit`, `layout default`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_board::Seat;
use hydra_board::binding::{Action, Macro};
use hydra_session::{Event, Notice, NoticeKind};
use hydra_ui::RunLink;
use hydra_ui::complete::Completing;
use hydra_ui::history::History;
use hydra_ui::theme::Token;
use hydra_ui::widget::Widget;
use hydra_ui::{Shown, link_command, object_menu};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::Context;
use crate::arrange::{self, Drag};
use crate::edit::{Edited, LineEdit};
use crate::find::{Find, Keyed};
use crate::hits::{Hits, Target};
use crate::layout::vellum_schema::WindowVisibility;
use crate::layout::{Border, Layout, Window};
use crate::menu::{Entry, Menu};
use crate::select::{self, Selection};
use crate::text::{Piece, Scroll, draw_row};
use crate::theme::Colors;
use crate::widgets::{Seen, text_lines};
use crate::wire::{Down, Key, Mods};

/// How long an object's menu is waited for.
const MENU_WAIT: Duration = Duration::from_secs(10);

/// An object's menu asked of the game, until it answers.
#[derive(Debug)]
struct Asking {
    /// The request's number, which the answer carries as its `id`.
    number: u32,
    /// The object's id and noun.
    exist: String,
    noun: String,
    /// Where the click was.
    at: Option<(u16, u16)>,
    /// The connection it was asked on.
    generation: Option<hydra_session::Generation>,
    /// The answers the story had heard when it was asked.
    after: Option<u64>,
    /// When it was asked.
    since: Instant,
}

/// What a character's screen asks of the app.
#[derive(Debug, Default)]
pub struct Asked {
    /// Lines for the terminal: a link to open, text to copy.
    pub down: Vec<Down>,
    /// The catalog to choose a widget from: for a new window, or a tab of
    /// the window in use (`true`).
    pub catalog: Option<bool>,
}

/// One character's screen, as one terminal keeps it.
#[derive(Debug)]
pub struct SeatScreen {
    /// The seat's number.
    pub id: u32,
    /// What is being typed.
    pub input: LineEdit,
    /// What was typed before, kept in the character's history file.
    pub history: History,
    /// The history was read from its file.
    history_read: bool,
    /// What finishes what is typed.
    completing: Completing,
    /// Its layout, once read.
    layout: Option<Layout>,
    /// Why the layout file did not read, not yet told.
    pub layout_problem: Option<String>,
    /// The window in use.
    pub focus: usize,
    /// The windows are being arranged.
    pub arranging: bool,
    /// A window dragged by the mouse.
    drag: Option<Drag>,
    /// The catalog asked for by a command, to add a window (`false`) or a
    /// tab (`true`): opened by the app, then let go.
    pub wants_catalog: Option<bool>,
    /// The main menu asked for by a command: opened by the app, then let
    /// go.
    pub wants_menu: bool,
    /// Vellum's folder asked to be imported, by the words after
    /// `vellum import`: done by the app, which knows every character.
    pub wants_vellum: Option<String>,
    /// Work mode asked for by `.work` (`crate::work`): done by the app,
    /// whose screen it covers, then let go.
    pub wants_work: Option<crate::work::Asked>,
    /// The layouts kept by name, and when they were read: for finishing
    /// what is typed.
    layout_names: Option<(Instant, Vec<String>)>,
    /// The window a command or a key asked to edit: opened by the app,
    /// then let go.
    pub wants_editor: Option<crate::layout::vellum_schema::WindowDef>,
    /// Where each window's tab is scrolled, by window and tab.
    scrolls: HashMap<(usize, usize), Scroll>,
    /// The lines each window's tab had heard when last shown.
    seen: HashMap<(usize, usize), u64>,
    /// Each window's place, as last drawn.
    placed: Vec<Rect>,
    /// The size the windows were last drawn in.
    area: (u16, u16),
    /// The row the windows were last drawn from.
    top: u16,
    /// An object's menu asked for.
    asking: Option<Asking>,
    /// Lines a key's macro sends once its wait is over, oldest first.
    later: Vec<(Instant, String)>,
    /// The find line, while it is open (`find.rs`).
    finding: Option<Find>,
    /// Text being chosen with the mouse (`select.rs`).
    selecting: Option<Selection>,
    /// Each window's text as last drawn, for choosing it.
    drawn_text: select::Shown,
    /// What each window's widget keeps between frames (`widgets.rs`).
    pub states: crate::widgets::States,
    /// When each of the character's macros last ran, and where.
    runs: hydra_ui::macros::Runs,
    /// Its text windows, Vellum's own, fed from the story.
    texts: crate::vellum::text::Texts,
}

impl SeatScreen {
    /// The screen of seat `id`.
    #[must_use]
    pub fn new(id: u32) -> Self {
        Self {
            id,
            input: LineEdit::default(),
            history: History::default(),
            history_read: false,
            completing: Completing::default(),
            layout: None,
            layout_problem: None,
            focus: 0,
            arranging: false,
            drag: None,
            wants_catalog: None,
            wants_editor: None,
            layout_names: None,
            wants_menu: false,
            wants_vellum: None,
            wants_work: None,
            scrolls: HashMap::new(),
            seen: HashMap::new(),
            placed: Vec::new(),
            area: (80, 24),
            top: 0,
            asking: None,
            later: Vec::new(),
            finding: None,
            selecting: None,
            drawn_text: select::Shown::default(),
            states: crate::widgets::States::default(),
            runs: hydra_ui::macros::Runs::default(),
            texts: crate::vellum::text::Texts::default(),
        }
    }

    /// The layout, read from `seat`'s file in `data` the first time, or
    /// Hydra's own for `size` when there is none.
    pub fn layout(&mut self, seat: &Seat, data: &Path, size: (u16, u16)) -> &mut Layout {
        if self.layout.is_none() {
            let path = crate::layout::path(data, seat.instance.as_deref(), &seat.name);
            let layout = match crate::layout::load(&path) {
                Ok(Some(layout)) => layout,
                Ok(None) => Layout::default_for(size),
                Err(why) => {
                    self.layout_problem = Some(why);
                    Layout::default_for(size)
                }
            };
            self.layout = Some(layout);
        }
        self.layout.get_or_insert_with(|| Layout::default_for(size))
    }

    /// The layout as it is now, once read.
    #[must_use]
    pub const fn layout_now(&self) -> Option<&Layout> {
        self.layout.as_ref()
    }

    /// Take `layout` as this screen's, the first window in use.
    pub fn use_layout(&mut self, layout: Layout) {
        self.layout = Some(layout);
        self.focus = 0;
        self.scrolls.clear();
        self.texts.clear();
        self.seen.clear();
        self.states = crate::widgets::States::default();
    }

    /// The layout kept in `seat`'s file in `data`.
    fn keep_layout(&self, seat: &Seat, data: &Path) {
        if let Some(layout) = &self.layout {
            let path = crate::layout::path(data, seat.instance.as_deref(), &seat.name);
            crate::layout::save(&path, layout);
        }
    }

    /// Each window's place, as last drawn.
    #[must_use]
    pub fn placed(&self) -> &[Rect] {
        &self.placed
    }

    /// The widget shown in window `at`.
    fn shown(&self, at: usize) -> Option<&Widget> {
        self.layout.as_ref()?.windows.get(at)?.shown()
    }

    /// The window whose text scrolls: the one in use, when it is text,
    /// else the first story.
    fn scrolled(&self) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        let text = |at: &usize| layout.windows[*at].shown().is_some_and(Widget::has_lines);
        Some(self.focus)
            .filter(|at| *at < layout.windows.len())
            .filter(text)
            .or_else(|| {
                layout
                    .windows
                    .iter()
                    .position(|window| window.shown() == Some(&Widget::Story))
            })
    }

    /// The scroll of window `at`'s tab shown.
    fn scroll_of(&mut self, at: usize) -> &mut Scroll {
        let tab = self
            .layout
            .as_ref()
            .and_then(|layout| layout.windows.get(at))
            .map_or(0, |window| window.showing);
        self.scrolls.entry((at, tab)).or_default()
    }

    /// The first and last numbers of window `at`'s lines now.
    fn span(&self, at: usize, seat: &Seat) -> Option<(u64, u64)> {
        let widget = self.shown(at)?.clone();
        let story = seat.story();
        let colors = Colors::default();
        let (open, hydra) = self.opened();
        let seen = Seen {
            seat: self.id,
            own: true,
            who: None,
            story: &story,
            snapshot: None,
            colors: &colors,
            open: &open,
            hydra,
            seated: None,
            times: crate::layout::vellum_schema::TimeFormat::default(),
        };
        let lines = text_lines(&widget, &seen)?;
        Some((
            lines.first().map_or(0, |(n, _)| *n),
            lines.last().map_or(0, |(n, _)| *n),
        ))
    }

    /// Scroll window `at` back (`up`) or forward by `by` lines.
    fn scroll_by(&mut self, at: usize, up: bool, by: u64, seat: &Seat) {
        let Some((first, last)) = self.span(at, seat) else {
            return;
        };
        let scroll = self.scroll_of(at);
        if up {
            scroll.back(by, (first, last));
        } else {
            scroll.forward(by, last);
        }
    }

    /// How many lines a page of the window scrolled is.
    fn page(&self) -> u64 {
        self.scrolled()
            .and_then(|at| self.placed.get(at))
            .map_or(10, |rect| u64::from(rect.height.saturating_sub(3).max(1)))
    }

    /// The history read from `seat`'s file in `data`, the first time.
    fn read_history(&mut self, seat: &Seat, data: &Path) {
        if !self.history_read {
            self.history_read = true;
            self.history = hydra_board::history::load(
                &data.join("layouts"),
                seat.instance.as_deref(),
                &seat.name,
            );
        }
    }

    /// Send `line` as typed: one of the screen's own commands done here;
    /// anything else to the character, as the windows send it.
    fn send(&mut self, line: &str, seat: &Seat, data: &Path) {
        if let Some(rest) = self.screen_command(line, seat, data) {
            // A command that opens something says nothing.
            if rest.iter().all(String::is_empty) {
                return;
            }
            let kind = if rest.len() > 1 {
                NoticeKind::Warn
            } else {
                NoticeKind::Info
            };
            let mut story = seat.story();
            story.hear(&Event::Claimed(line.to_owned()));
            story.push(Shown::Said(Notice::prose(kind, rest).answering()));
            return;
        }
        // `goals` is the trainer's; `goals web`, the browser's.
        let (line, asked) = hydra_board::trainer::typed(line);
        if let Some(asked) = asked {
            seat.ask_goals(asked);
        }
        seat.send(&line);
    }

    /// Send what is typed, kept in the history and its file.
    fn enter(&mut self, seat: &Seat, data: &Path) {
        let mut typed = self.input.take();
        let Some(line) = self.history.enter(&mut typed) else {
            return;
        };
        hydra_board::history::save(
            &mut hydra_board::store::Later::default(),
            &data.join("layouts"),
            (seat.instance.as_deref(), &seat.name),
            &self.history,
        );
        if let Some(at) = self.scrolled() {
            self.scroll_of(at).bottom();
        }
        self.send(&line, seat, data);
    }

    /// `line`, when it is one of the screen's own commands with `seat`'s
    /// symbol, done: what it says.
    fn screen_command(&mut self, line: &str, seat: &Seat, data: &Path) -> Option<Vec<String>> {
        let symbol = seat.symbols(data).0;
        let rest = line.trim().strip_prefix(symbol)?.trim_start();
        let (word, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let rest = rest.trim().trim_matches('"');
        let area = self.area;
        let said = if word.eq_ignore_ascii_case("savelayout") {
            if rest.is_empty() {
                "savelayout <name>: keep this screen's layout by a name, for any character's."
                    .to_owned()
            } else {
                let layout = self.layout(seat, data, area).clone();
                crate::layout::save(&crate::layout::named_path(data, rest), &layout);
                format!("This screen's layout is kept as {rest}.")
            }
        } else if word.eq_ignore_ascii_case("loadlayout") {
            if rest.is_empty() {
                let names = crate::layout::named(data);
                if names.is_empty() {
                    "No layouts are kept by name; savelayout <name> keeps this one.".to_owned()
                } else {
                    format!(
                        "loadlayout <name> takes one of these: {}.",
                        names.join(", ")
                    )
                }
            } else {
                match crate::layout::load(&crate::layout::named_path(data, rest)) {
                    Ok(Some(layout)) => {
                        self.use_layout(layout);
                        self.keep_layout(seat, data);
                        format!("The layout {rest} is this screen's now.")
                    }
                    Ok(None) => format!("No layout is kept as {rest}."),
                    Err(why) => why,
                }
            }
        } else if word.eq_ignore_ascii_case("vellum") {
            let (verb, folder) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            if !verb.eq_ignore_ascii_case("import") {
                return Some(vec![VELLUM_HELP.to_owned()]);
            }
            self.wants_vellum = Some(folder.trim().to_owned());
            return Some(Vec::new());
        } else if word.eq_ignore_ascii_case("menu") {
            self.wants_menu = true;
            return Some(Vec::new());
        } else if word.eq_ignore_ascii_case("work") {
            match crate::work::asked(rest) {
                Ok(asked) => {
                    self.wants_work = Some(asked);
                    return Some(Vec::new());
                }
                Err(help) => help,
            }
        } else if word.eq_ignore_ascii_case("arrange") {
            self.arranging = true;
            "Arranging: the keys are at the foot; Enter or Escape is done.".to_owned()
        } else if let Some(said) = self.lock_command(word, rest, seat, data) {
            said
        } else if let Some(said) = self.window_command(word, rest, seat, data) {
            said
        } else if word.eq_ignore_ascii_case("layout") {
            return Some(self.layout_command(rest, seat, data));
        } else if word.eq_ignore_ascii_case("keys") {
            return Some(crate::keys::command(rest, seat, data));
        } else {
            return None;
        };
        Some(vec![said])
    }

    /// `lockwindows` (`lockall`), `unlockwindows` (`unlockall`), `lock
    /// <window>`, `unlock <window>` and `sharededges [on|off]`, the layout
    /// kept: what was done; none for another word.
    fn lock_command(&mut self, word: &str, rest: &str, seat: &Seat, data: &Path) -> Option<String> {
        let word = word.to_ascii_lowercase();
        let area = self.area;
        let layout = self.layout(seat, data, area);
        let said = match word.as_str() {
            "lockwindows" | "lockall" | "unlockwindows" | "unlockall" => {
                let locked = word.starts_with("lock");
                for window in &mut layout.windows {
                    window.def.base_mut().locked = locked;
                }
                if locked {
                    "Every window is locked: the mouse no longer moves or sizes them.".to_owned()
                } else {
                    "Every window is unlocked: drag an edge to size it, its top to move it."
                        .to_owned()
                }
            }
            "lock" | "unlock" => {
                let locked = word == "lock";
                if rest.is_empty() {
                    return Some(format!("{word} <window>: the window named, by its name."));
                }
                let Some(window) = layout
                    .windows
                    .iter_mut()
                    .find(|window| window.def.name().eq_ignore_ascii_case(rest))
                else {
                    return Some(format!("No window is named {rest}."));
                };
                window.def.base_mut().locked = locked;
                format!("{rest} is {word}ed.")
            }
            "sharededges" => {
                match rest.to_ascii_lowercase().as_str() {
                    "on" => layout.kept.shared_edges = true,
                    "off" => layout.kept.shared_edges = false,
                    "" => {}
                    _ => return Some("sharededges on, or off.".to_owned()),
                }
                if layout.kept.shared_edges {
                    "Shared edges are on: a window sized by the mouse sizes those it meets."
                        .to_owned()
                } else {
                    "Shared edges are off: a window sized by the mouse is sized alone.".to_owned()
                }
            }
            _ => return None,
        };
        self.keep_layout(seat, data);
        Some(said)
    }

    /// The window commands: `windows`, `addwindow`, `deletewindow`
    /// (`delwindow`), `hidewindow` (`hidewin`), `resize`, `rename`,
    /// `border` and `layouts`, the layout kept when changed: what was done;
    /// none for another word.
    fn window_command(
        &mut self,
        word: &str,
        rest: &str,
        seat: &Seat,
        data: &Path,
    ) -> Option<String> {
        let word = word.to_ascii_lowercase();
        let (area, focus) = (self.area, self.focus);
        let words: Vec<&str> = rest.split_whitespace().collect();
        let layout = self.layout(seat, data, area);
        let said = match word.as_str() {
            "windows" => return Some(windows_said(layout)),
            "layouts" => {
                let names = crate::layout::named(data);
                return Some(if names.is_empty() {
                    "No layouts are kept by name; savelayout <name> keeps this one.".to_owned()
                } else {
                    format!("Layouts kept: {}.", names.join(", "))
                });
            }
            "addwindow" | "addwidget" if words.is_empty() => {
                self.wants_catalog = Some(false);
                return Some(String::new());
            }
            "addwindow" | "addwidget" => add_window(layout, &words, area),
            "deletewindow" | "delwindow" => {
                let Some(at) = window_named(layout, rest) else {
                    return Some(format!(
                        "deletewindow <window>: no window is named {rest:?}."
                    ));
                };
                let gone = layout.windows.remove(at);
                layout.kept.deleted_windows.push(gone.def);
                format!("{rest} is taken away.")
            }
            "hidewindow" | "hidewin" => {
                let at = if rest.is_empty() {
                    Some(focus)
                } else {
                    window_named(layout, rest)
                };
                let Some(window) = at.and_then(|at| layout.windows.get_mut(at)) else {
                    return Some(format!("hidewindow <window>: no window is named {rest:?}."));
                };
                let base = window.def.base_mut();
                let hidden = base.visibility == WindowVisibility::Hidden;
                base.visibility = if hidden {
                    WindowVisibility::Shown
                } else {
                    WindowVisibility::Hidden
                };
                let name = base.name.clone();
                format!("{name} is {}.", if hidden { "shown" } else { "hidden" })
            }
            "editwindow" | "editwin" => {
                let at = if rest.is_empty() {
                    Some(focus)
                } else {
                    window_named(layout, rest)
                };
                let Some(window) = at.and_then(|at| layout.windows.get(at)) else {
                    return Some(format!("editwindow <window>: no window is named {rest:?}."));
                };
                let name = window.def.name().to_owned();
                self.wants_editor = Some(window.def.clone());
                return Some(format!("Editing {name}."));
            }
            "resize" => {
                layout.fit(area);
                format!(
                    "The layout is fitted to this terminal, {} by {}.",
                    area.0, area.1
                )
            }
            "rename" => rename(layout, &words),
            "border" => border(layout, &words),
            _ => return None,
        };
        self.focus = self.focus.min(
            self.layout_now()
                .map_or(0, |layout| layout.windows.len().saturating_sub(1)),
        );
        self.keep_layout(seat, data);
        Some(said)
    }

    /// `lines` told on `seat`'s story, as the screen's own commands answer.
    pub fn tell(seat: &Seat, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        let kind = if lines.len() > 1 {
            NoticeKind::Warn
        } else {
            NoticeKind::Info
        };
        seat.story()
            .push(Shown::Said(Notice::prose(kind, lines).answering()));
    }

    /// The layout read again from its file the next time it is drawn.
    pub fn reread_layout(&mut self) {
        self.layout = None;
        self.focus = 0;
        self.scrolls.clear();
    }

    /// `line` done as if typed: one of the screen's own commands, or sent.
    pub fn command(&mut self, line: &str, seat: &Seat, data: &Path) {
        self.send(line, seat, data);
    }

    /// The menu of window `at` when it was pressed with the right button on
    /// its top row, `row` on the screen: each entry one of the screen's own
    /// commands on it. None for a press elsewhere, or a window inside a
    /// custom window.
    #[must_use]
    pub fn window_menu(
        &self,
        at: usize,
        row: u16,
        seat: &Seat,
        data: &Path,
    ) -> Option<Vec<crate::menu::Entry<String>>> {
        use crate::menu::Entry;
        let rect = self.placed.get(at)?;
        let window = self.layout.as_ref()?.windows.get(at)?;
        if row != rect.y {
            return None;
        }
        let symbol = seat.symbols(data).0;
        let name = window.def.name();
        let line = |command: &str| format!("{symbol}{command} {name}");
        let mut entries = vec![Entry::new("Edit window...", line("editwindow"))];
        // The story and the command line are never hidden from here.
        let needed = matches!(
            window.def,
            crate::layout::vellum_schema::WindowDef::CommandInput { .. }
        ) || window.tabs.contains(&Widget::Story);
        if !needed {
            entries.push(Entry::new("Hide window", line("hidewindow")));
        }
        entries.push(if window.base().locked {
            Entry::new("Unlock", line("unlock"))
        } else {
            Entry::new("Lock", line("lock"))
        });
        entries.push(Entry::new("Add a widget...", format!("{symbol}addwidget")));
        entries.push(Entry::new("Arrange", format!("{symbol}arrange")));
        entries.push(Entry::new("Main menu", format!("{symbol}menu")));
        Some(entries)
    }

    /// The window of the layout named `was` made `def`, its tab shown
    /// kept, and the layout kept.
    pub fn replace_window(
        &mut self,
        was: &str,
        def: crate::layout::vellum_schema::WindowDef,
        seat: &Seat,
        data: &Path,
    ) {
        let area = self.area;
        let layout = self.layout(seat, data, area);
        if let Some(window) = layout
            .windows
            .iter_mut()
            .find(|window| window.def.name() == was)
        {
            let showing = window.showing;
            *window = Window::of(def);
            window.showing = showing.min(window.tabs.len().saturating_sub(1));
        }
        self.keep_layout(seat, data);
    }

    /// `layout import <file>`, `layout fit`, `layout default`: what was
    /// done.
    fn layout_command(&mut self, rest: &str, seat: &Seat, data: &Path) -> Vec<String> {
        let (verb, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let area = self.area;
        match verb.to_ascii_lowercase().as_str() {
            "import" if !after.trim().is_empty() => {
                let file = Path::new(after.trim().trim_matches('"'));
                let text = match std::fs::read_to_string(file) {
                    Ok(text) => text,
                    Err(why) => return vec![format!("{} cannot be read: {why}", file.display())],
                };
                match Layout::parse(&text) {
                    Ok(layout) => {
                        // What a terminal draws nothing of here, said.
                        let mut left: Vec<String> = layout
                            .windows
                            .iter()
                            .filter(|window| window.tabs.is_empty())
                            .map(|window| {
                                format!("{} ({})", window.def.name(), window.def.widget_type())
                            })
                            .collect();
                        left.extend(layout.kept.unknown_windows.iter().map(|window| {
                            let kind = window
                                .get("widget_type")
                                .and_then(toml::Value::as_str)
                                .unwrap_or("unknown");
                            format!("a window of a kind Hydra does not know ({kind})")
                        }));
                        self.use_layout(layout);
                        self.keep_layout(seat, data);
                        let mut said = vec![format!(
                            "The Vellum layout {} is this screen's now.",
                            file.display()
                        )];
                        if !left.is_empty() {
                            said.push("Kept, but not drawn in a terminal:".to_owned());
                            said.extend(left);
                        }
                        said
                    }
                    Err(why) => vec![format!("{} is not brought: {why}", file.display())],
                }
            }
            "fit" => {
                self.layout(seat, data, area).fit(area);
                self.keep_layout(seat, data);
                vec!["The layout is fitted to this terminal.".to_owned()]
            }
            "default" => {
                self.use_layout(Layout::default_for(area));
                self.keep_layout(seat, data);
                vec!["The layout is Hydra's own again.".to_owned()]
            }
            _ => vec![
                "layout import <Vellum layout file>: take a Vellum layout as this screen's; \
                 layout fit: fit it to this terminal; layout default: Hydra's own again."
                    .to_owned(),
            ],
        }
    }

    /// The tab of the window in use after (`forward`) or before the one
    /// shown.
    fn step_tab(&mut self, forward: bool) {
        let focus = self.focus;
        if let Some(window) = self
            .layout
            .as_mut()
            .and_then(|layout| layout.windows.get_mut(focus))
        {
            let count = window.tabs.len().max(1);
            window.showing = if forward {
                (window.showing + 1) % count
            } else {
                (window.showing + count - 1) % count
            };
        }
    }

    /// The window after (`forward`) or before put in use.
    fn step_focus(&mut self, forward: bool) {
        let count = self
            .layout
            .as_ref()
            .map_or(0, |layout| layout.windows.len());
        if count == 0 {
            return;
        }
        self.focus = if forward {
            (self.focus + 1) % count
        } else {
            (self.focus + count - 1) % count
        };
    }

    /// How many windows have a tab with lines it has not shown.
    #[must_use]
    pub fn unread(&self, seat: &Seat) -> usize {
        let story = seat.story();
        let Some(layout) = &self.layout else {
            return 0;
        };
        layout
            .windows
            .iter()
            .enumerate()
            .filter(|(at, window)| {
                window.tabs.iter().enumerate().any(|(tab, widget)| {
                    tab != window.showing
                        && Self::heard(widget, &story).is_some_and(|heard| {
                            self.seen.get(&(*at, tab)).is_some_and(|seen| heard > *seen)
                        })
                })
            })
            .count()
    }

    /// The first tab with lines it has not shown, shown and in use.
    fn unread_tab(&mut self, seat: &Seat) {
        let story = seat.story();
        let Some(layout) = &self.layout else {
            return;
        };
        let found = layout.windows.iter().enumerate().find_map(|(at, window)| {
            window.tabs.iter().enumerate().find_map(|(tab, widget)| {
                let fresh = tab != window.showing
                    && Self::heard(widget, &story).is_some_and(|heard| {
                        self.seen.get(&(at, tab)).is_some_and(|seen| heard > *seen)
                    });
                fresh.then_some((at, tab))
            })
        });
        drop(story);
        if let Some((at, tab)) = found {
            self.show_tab(at, tab);
        }
    }

    /// Do `action` on this screen: the line it sends, when it sends one.
    pub fn act(&mut self, action: Action, seat: &Seat, data: &Path) -> Option<String> {
        let page = self.page();
        let scroll = |screen: &mut Self, up: bool, by: u64| {
            if let Some(at) = screen.scrolled() {
                screen.scroll_by(at, up, by, seat);
            }
        };
        match action {
            Action::SendOrRepeat if self.input.text().trim().is_empty() => {
                return self.history.ago(1);
            }
            Action::SendOrRepeat => self.enter(seat, data),
            Action::RepeatLast => return self.history.ago(1),
            Action::RepeatSecondLast => return self.history.ago(2),
            Action::HistoryBack => self.input.change(|text| self.history.walk(true, text)),
            Action::HistoryForward => self.input.change(|text| self.history.walk(false, text)),
            Action::ClearInput => {
                let held = self
                    .scrolled()
                    .map(|at| (at, self.scroll_of(at).following()));
                if let Some((at, false)) = held {
                    self.scroll_of(at).bottom();
                } else {
                    self.input.take();
                    self.history.reset();
                }
            }
            Action::ScrollPageUp => scroll(self, true, page),
            Action::ScrollPageDown => scroll(self, false, page),
            Action::ScrollLineUp => scroll(self, true, 1),
            Action::ScrollLineDown => scroll(self, false, 1),
            Action::ScrollTop => {
                if let Some(at) = self.scrolled()
                    && let Some((first, _)) = self.span(at, seat)
                {
                    self.scroll_of(at).top(first);
                }
            }
            Action::ScrollBottom => {
                if let Some(at) = self.scrolled() {
                    self.scroll_of(at).bottom();
                }
            }
            Action::NextWindow => self.step_focus(true),
            Action::PreviousWindow => self.step_focus(false),
            Action::NextTab => self.step_tab(true),
            Action::PreviousTab => self.step_tab(false),
            Action::NextUnreadTab => self.unread_tab(seat),
            Action::TargetNext | Action::TargetPrevious => {
                if action == Action::TargetNext {
                    let mut typed = self.input.text().to_owned();
                    if self.completing.tab(&mut typed, &self.history) {
                        self.input.set(&typed);
                        return None;
                    }
                }
                let snapshot = seat.snapshot()?;
                let targeting = &snapshot.state.targeting;
                return hydra_ui::widget::target(
                    targeting.ids(),
                    targeting.current(),
                    action == Action::TargetNext,
                );
            }
            Action::TargetClear => return Some("target clear".to_owned()),
            Action::Arrange => self.arranging = !self.arranging,
            Action::Find => {
                if self.finding.is_none() {
                    self.finding = self.scrolled().map(Find::new);
                }
            }
            Action::FindNext | Action::FindPrevious => {
                if let Some(find) = &mut self.finding {
                    find.step(action == Action::FindNext);
                }
            }
            Action::DrawerTop
            | Action::DrawerBottom
            | Action::DrawerLeft
            | Action::DrawerRight
            | Action::Lock
            | Action::Set(_)
            | Action::Character(_) => {}
        }
        None
    }

    /// `made`, a key's macro, done on `seat`: its lines sent, a wait
    /// between them kept for later; its text put in the command line; its
    /// action done; its hotbar button pressed.
    pub fn macro_done(&mut self, made: &Macro, seat: &Seat, data: &Path) {
        match made {
            // Run on the session, its waits and roundtimes kept there.
            Macro::Send(_) => {
                if let Ok(steps) = made.steps() {
                    seat.run_steps(steps);
                }
            }
            Macro::Fill(text) => self.input.set(text),
            Macro::Act(action) => {
                if let Some(line) = self.act(*action, seat, data) {
                    self.send(&line, seat, data);
                }
            }
            Macro::Hotbar { bar, button } => self.press_hotbar((bar, button), seat, data),
            Macro::Run(name) => self.run_macro(name, seat, data),
        }
    }

    /// The button `button` of the hotbar `bar` pressed: the chain it runs,
    /// run; why not, said in the story.
    pub fn press_hotbar(&mut self, (bar, button): (&str, &str), seat: &Seat, data: &Path) {
        let symbol = seat.symbols(data).0;
        let instance = seat.instance.as_deref();
        let (file, _) = hydra_board::hotbars::hotbars_for(data, instance, &seat.name);
        let (macros, _) = hydra_board::macros::macros_for(data, instance, &seat.name);
        let pressed = {
            let story = seat.story();
            match story.world() {
                Some(world) => hydra_board::hotbars::hotbar_command(
                    &file,
                    (&macros, &mut self.runs),
                    (bar, button),
                    &world,
                    symbol,
                ),
                None => Err("Not yet: the character is not known yet.".to_owned()),
            }
        };
        run_chain(pressed, seat);
    }

    /// The macro `name` run: its chain; why not, said in the story.
    fn run_macro(&mut self, name: &str, seat: &Seat, data: &Path) {
        let (macros, _) =
            hydra_board::macros::macros_for(data, seat.instance.as_deref(), &seat.name);
        let chain = {
            let story = seat.story();
            match story.world() {
                Some(world) => hydra_board::macro_chain(
                    &macros,
                    name,
                    &world,
                    (&mut self.runs, Instant::now()),
                ),
                None => Err("Not yet: the character is not known yet.".to_owned()),
            }
        };
        run_chain(chain, seat);
    }

    /// The lines whose wait is over by `now`, sent; how long until the next
    /// is due.
    pub fn send_due(&mut self, seat: &Seat, data: &Path, now: Instant) -> Option<Duration> {
        let (due, kept): (Vec<_>, Vec<_>) = self.later.drain(..).partition(|(at, _)| *at <= now);
        self.later = kept;
        for (_, line) in due {
            self.send(&line, seat, data);
        }
        self.later
            .iter()
            .map(|(at, _)| at.saturating_duration_since(now))
            .min()
    }

    /// `key` pressed on this screen, bound to nothing: whether it was
    /// taken.
    pub fn key(&mut self, key: &Key, seat: &Seat, data: &Path) -> Option<Asked> {
        if self.arranging {
            return Some(self.arrange_key(key, seat, data));
        }
        if key.name == "KeyC"
            && key.mods == Mods(Mods::CTRL)
            && let Some(chosen) = self.input.chosen()
        {
            return Some(Asked {
                down: vec![Down::Copy(chosen.to_owned())],
                ..Asked::default()
            });
        }
        match key.name.as_str() {
            "Enter" if !key.mods.commands() => self.enter(seat, data),
            "ArrowLeft" if key.mods == Mods(Mods::ALT) => self.step_tab(false),
            "ArrowRight" if key.mods == Mods(Mods::ALT) => self.step_tab(true),
            "F6" => self.step_focus(!key.mods.has(Mods::SHIFT)),
            "F2" => self.arranging = true,
            _ => {
                return match self.input.key(key) {
                    Edited::Changed => {
                        self.history.reset();
                        Some(Asked::default())
                    }
                    Edited::Moved => Some(Asked::default()),
                    Edited::Not => None,
                };
            }
        }
        Some(Asked::default())
    }

    /// `key` pressed while arranging.
    fn arrange_key(&mut self, key: &Key, seat: &Seat, data: &Path) -> Asked {
        let area = self.area;
        let mut focus = self.focus;
        let layout = self.layout(seat, data, area);
        let asked = arrange::key(layout, &mut focus, key, area);
        self.focus = focus;
        match asked {
            arrange::Asked::Done => {
                self.arranging = false;
                self.keep_layout(seat, data);
                Asked::default()
            }
            arrange::Asked::AddWindow => Asked {
                catalog: Some(false),
                ..Asked::default()
            },
            arrange::Asked::AddTab => Asked {
                catalog: Some(true),
                ..Asked::default()
            },
            arrange::Asked::Edit => {
                self.wants_editor = self
                    .layout_now()
                    .and_then(|layout| layout.windows.get(self.focus))
                    .map(|window| window.def.clone());
                Asked::default()
            }
            arrange::Asked::Nothing => Asked::default(),
        }
    }

    /// `widget`, chosen from the catalog: a tab of the window in use
    /// (`tab`), when both are text, which alone has tabs; else a window of
    /// its own beside it.
    /// Out of arranging, the layout is kept at once.
    pub fn add(&mut self, pick: arrange::Pick, tab: bool, seat: &Seat, data: &Path) {
        self.add_to_layout(pick, tab, seat, data);
        if !self.arranging {
            self.keep_layout(seat, data);
        }
    }

    /// [`Self::add`], the layout not yet kept.
    fn add_to_layout(
        &mut self,
        (widget, whose): arrange::Pick,
        tab: bool,
        seat: &Seat,
        data: &Path,
    ) {
        let area = self.area;
        let focus = self.focus;
        let layout = self.layout(seat, data, area);
        let text = |widget: &Widget| matches!(widget, Widget::Story | Widget::Stream(_));
        if tab
            && whose.is_none()
            && text(&widget)
            && let Some(window) = layout.windows.get_mut(focus)
            && window.tabs.iter().all(text)
        {
            window.push_tab(widget);
            return;
        }
        let at = layout.windows.get(focus).map_or((0, 0), |window| {
            let at = window.rect();
            (at.x + 2, at.y + 1)
        });
        let mut window = arrange::new_window(widget, at, area);
        window.def.base_mut().follows = whose;
        layout.windows.push(window);
        self.focus = layout.windows.len() - 1;
    }

    /// The widgets the layout's windows show, for the catalog to mark.
    #[must_use]
    pub fn widgets_shown(&self) -> Vec<Widget> {
        self.layout
            .iter()
            .flat_map(|layout| layout.drawn())
            .filter(|window| window.follows().is_none())
            .flat_map(|window| window.tabs.iter().cloned())
            .collect()
    }

    /// The streams the character has heard, for the catalog.
    #[must_use]
    pub fn streams(seat: &Seat) -> Vec<String> {
        seat.story().streams.ids().map(str::to_owned).collect()
    }

    /// The mouse pressed at `at` while arranging, on window `window`: a drag
    /// begun when on its edges; the window put in use.
    pub fn press(&mut self, window: usize, at: (u16, u16)) {
        self.focus = window;
        if self.arranging
            && let Some(rect) = self.placed.get(window)
        {
            let rect = Rect::new(
                rect.x,
                rect.y.saturating_sub(self.top),
                rect.width,
                rect.height,
            );
            self.drag = arrange::drag_from(window, rect, (at.0, at.1.saturating_sub(self.top)));
        }
    }

    /// The mouse pressed at `at` out of arranging: a drag begun on a drawn
    /// edge of the window on top there, unless it is locked, the layout
    /// first fitted to the terminal so a cell moved is a cell on the
    /// screen. Whether one was.
    pub fn grab(&mut self, at: (u16, u16), seat: &Seat, data: &Path) -> bool {
        if self.arranging {
            return false;
        }
        let area = self.area;
        let at = (at.0, at.1.saturating_sub(self.top));
        let layout = self.layout(seat, data, area);
        let placed = layout.fitted(area);
        let found = layout
            .windows
            .iter()
            .zip(&placed)
            .enumerate()
            .rev()
            .filter(|(_, (window, _))| window.drawn())
            .find(|(_, (_, rect))| rect.contains(ratatui::layout::Position::new(at.0, at.1)))
            .map(|(number, (window, rect))| (number, *rect, window.base().locked, window.sides()));
        let Some((number, rect, locked, sides)) = found else {
            return false;
        };
        if locked {
            return false;
        }
        let Some(mut drag) = arrange::grab(number, rect, at, sides) else {
            return false;
        };
        if (layout.cols, layout.rows) != area {
            layout.fit(area);
        }
        if layout.kept.shared_edges && drag.edges.any() {
            drag.sharing = arrange::sharing(layout, number, drag.edges);
        }
        self.focus = number;
        self.drag = Some(drag);
        true
    }

    /// The mouse dragged to `at`, a drag under way.
    pub fn dragged(&mut self, at: (u16, u16)) {
        let (Some(drag), Some(layout)) = (self.drag.as_ref(), self.layout.as_mut()) else {
            return;
        };
        arrange::drag(
            layout,
            drag,
            (at.0, at.1.saturating_sub(self.top)),
            self.area,
        );
    }

    /// The mouse let go: a drag ended, and out of arranging the layout
    /// kept.
    pub fn released(&mut self, seat: &Seat, data: &Path) {
        if self.drag.take().is_some() && !self.arranging {
            self.keep_layout(seat, data);
        }
    }

    /// Whether a drag is under way.
    #[must_use]
    pub const fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The wheel turned over window `at`: back (`up`) or forward three
    /// lines, or three rows of a widget taller than its window.
    pub fn wheel(&mut self, at: usize, up: bool, seat: &Seat) {
        if self.shown(at).is_some_and(Widget::has_lines) {
            self.scroll_by(at, up, 3, seat);
        } else if let Some(window) = self
            .layout
            .as_ref()
            .and_then(|layout| layout.windows.get(at))
        {
            let tab = window.showing;
            self.states.state((at, tab)).wheel(up);
        }
    }

    /// A button of a widget's own pressed in window `at` (the one in use
    /// when none is known): what it changed done, its line sent; what it
    /// asks of the app, when it opens something over the screen.
    pub fn pressed(
        &mut self,
        at: Option<usize>,
        button: &str,
        seat: &Seat,
        context: &Context,
    ) -> Option<crate::overlay::Next> {
        use crate::widgets::Pressed;
        let press = button.strip_prefix(crate::widgets::PRESS)?;
        let at = at.unwrap_or(self.focus);
        self.focus = at;
        let tab = self
            .layout
            .as_ref()
            .and_then(|layout| layout.windows.get(at))
            .map_or(0, |window| window.showing);
        let state = self.states.state((at, tab));
        match crate::widgets::press(press, state, (seat, context)) {
            Pressed::Done => {}
            Pressed::Typed(line) => self.send(&line, seat, &context.data),
            Pressed::Hotbar(bar, button) => {
                self.press_hotbar((&bar, &button), seat, &context.data);
            }
            Pressed::Hydra(command) => {
                let symbol = seat.symbols(&context.data).0;
                seat.send(&format!("{symbol}{command}"));
            }
            Pressed::Quietly(line) => seat.send(&line),
            Pressed::Copy(text) => return Some(crate::overlay::Next::Copy(text)),
            Pressed::Open(overlay) => return Some(crate::overlay::Next::Open(overlay)),
        }
        None
    }

    /// A click on window `at`: put in use.
    pub const fn focus_on(&mut self, at: usize) {
        self.focus = at;
    }

    /// A click on window `at`'s tab `tab`: shown, the window in use.
    pub fn show_tab(&mut self, at: usize, tab: usize) {
        if let Some(window) = self
            .layout
            .as_mut()
            .and_then(|layout| layout.windows.get_mut(at))
            && tab < window.tabs.len()
        {
            window.showing = tab;
        }
        self.focus = at;
    }

    /// Text pasted: typed into the find line while it is open, else the
    /// command line, each line break a space.
    pub fn paste(&mut self, text: &str) {
        match &mut self.finding {
            Some(find) => find.paste(text),
            None => self.input.insert(text),
        }
    }

    /// Every mode a key is held in let go, as work mode covers the screen:
    /// the find line shut, the arranging kept and ended, a drag, a choice
    /// and an object's menu dropped. Keys then reach the command line.
    pub fn settle(&mut self, seat: &Seat, data: &Path) {
        self.finding = None;
        self.drag = None;
        self.selecting = None;
        self.asking = None;
        if self.arranging {
            self.arranging = false;
            self.keep_layout(seat, data);
        }
    }

    /// `key` offered to the find line while it is open: whether it took
    /// it.
    pub fn find_key(&mut self, key: &Key) -> bool {
        let Some(find) = &mut self.finding else {
            return false;
        };
        match find.key(key) {
            Keyed::Took => true,
            Keyed::Closed => {
                self.finding = None;
                true
            }
            Keyed::Not => false,
        }
    }

    /// The find line, while it is open.
    #[must_use]
    pub const fn finding(&self) -> Option<&Find> {
        self.finding.as_ref()
    }

    /// The left button pressed at `at`, not on a link: text begun being
    /// chosen when it is inside a window.
    pub fn select_from(&mut self, at: (u16, u16)) {
        self.selecting = self
            .drawn_text
            .window_at(at)
            .map(|(window, area)| Selection::new(window, area, at));
    }

    /// The mouse dragged to `at`: the text chosen reaches it.
    pub fn select_to(&mut self, at: (u16, u16)) {
        if let Some(selection) = &mut self.selecting {
            selection.reach(at);
        }
    }

    /// The left button let go at `at`: the text chosen, when the mouse was
    /// dragged over any.
    pub fn select_end(&mut self, at: (u16, u16)) -> Option<String> {
        let mut selection = self.selecting.take()?;
        selection.reach(at);
        if !selection.dragged() {
            return None;
        }
        Some(self.drawn_text.text(&selection)).filter(|text| !text.trim().is_empty())
    }

    /// `link`, clicked at `at` in this character's text, done.
    pub fn clicked(
        &mut self,
        link: RunLink,
        at: Option<(u16, u16)>,
        seat: &Seat,
        context: &Context,
        remote: bool,
    ) -> Asked {
        let snapshot = seat.snapshot();
        let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
        let mut asked = Asked::default();
        match link {
            RunLink::Command { command } => from_game(seat, &command, context),
            RunLink::Url { href } => {
                if remote {
                    let said = Notice::line(
                        NoticeKind::Info,
                        format!("A link, to open on your own computer: {href}"),
                    );
                    seat.story().push(Shown::Said(said.answering()));
                } else {
                    asked.down.push(Down::OpenUrl(href));
                }
            }
            RunLink::Object { exist, noun, coord } => {
                if let Some(command) = coord
                    .as_deref()
                    .and_then(|coord| link_command(coord, (&exist, &noun), state))
                {
                    from_game(seat, &command, context);
                    return asked;
                }
                let number = seat.next_menu();
                seat.send(&format!("_menu #{exist} {number}"));
                self.asking = Some(Asking {
                    number,
                    exist,
                    noun,
                    at,
                    generation: snapshot.as_ref().map(|snapshot| snapshot.generation),
                    after: seat.story().menu.as_ref().map(|(count, _)| *count),
                    since: Instant::now(),
                });
            }
        }
        asked
    }

    /// An object's menu the game has answered since it was asked, to show;
    /// one never answered is given up.
    pub fn answered(&mut self, seat: &Seat, now: Instant) -> Option<Menu<String>> {
        let asking = self.asking.as_ref()?;
        let snapshot = seat.snapshot();
        if snapshot.as_ref().map(|snapshot| snapshot.generation) != asking.generation
            || now.saturating_duration_since(asking.since) > MENU_WAIT
        {
            self.asking = None;
            return None;
        }
        let number = asking.number.to_string();
        let story = seat.story();
        let (_, menu) = story
            .menu
            .as_ref()
            .filter(|(count, menu)| Some(*count) > asking.after && menu.id == number)?;
        let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
        let groups = object_menu(menu, (&asking.exist, &asking.noun), state);
        let entries = menu_entries(hydra_ui::menu_tree(&groups));
        let shown = Menu::new(asking.noun.clone(), entries, asking.at);
        drop(story);
        self.asking = None;
        Some(shown)
    }

    /// Whether an object's menu is waited for.
    #[must_use]
    pub const fn waiting(&self) -> bool {
        self.asking.is_some()
    }

    /// The streams the layout shows in windows of their own, and whether
    /// it shows Hydra's messages in one.
    fn opened(&self) -> (Vec<String>, bool) {
        let tabs = self
            .layout
            .iter()
            .flat_map(|layout| &layout.windows)
            .flat_map(|window| &window.tabs);
        let mut open = Vec::new();
        let mut hydra = false;
        for widget in tabs {
            match widget {
                Widget::Stream(id) => open.push(id.clone()),
                Widget::Hydra => hydra = true,
                _ => {}
            }
        }
        (open, hydra)
    }

    /// How many lines `widget`, a text widget, has heard; `None` for one
    /// that is not text.
    fn heard(widget: &Widget, story: &hydra_ui::Story) -> Option<u64> {
        match widget {
            Widget::Story => Some(story.heard),
            Widget::Hydra => Some(story.told),
            Widget::Stream(id) => Some(story.streams.get(id).map_or(0, |kept| kept.heard)),
            _ => None,
        }
    }

    /// Draw the screen in `area`: the layout's windows, and the command
    /// line at the foot; `others` the characters a window may follow.
    /// Where the cursor goes.
    pub fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (seat, others, data): (&Seat, &[Arc<Seat>], &Path),
        (colors, hits): (&Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if area.height < 2 {
            return None;
        }
        let windows_area = self.ready(seat, data, area);
        let mut input_area = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
        let mut line_look = None;
        self.area = (windows_area.width, windows_area.height);
        self.top = windows_area.y;
        let size = self.area;
        let arranging = self.arranging;
        let layout = self.layout(seat, data, size);
        if arranging && (layout.cols, layout.rows) != size {
            layout.fit(size);
        }
        let layout = layout.clone();
        let placed: Vec<Rect> = layout
            .placed(size)
            .into_iter()
            .map(|rect| {
                Rect::new(
                    rect.x + windows_area.x,
                    rect.y + windows_area.y,
                    rect.width,
                    rect.height,
                )
            })
            .collect();
        if self.focus >= placed.len() {
            self.focus = 0;
        }
        let story = seat.story();
        let own_snapshot = seat.snapshot();
        let (open, hydra) = self.opened();
        self.drawn_text.clear();
        self.forget_lost_find(placed.len());
        let mut find_cursor = None;
        for (at, (window, rect)) in layout.drawn().into_iter().zip(&placed).enumerate() {
            if !window.drawn() {
                continue;
            }
            let followed = followed(window, others);
            let snapshot = followed.map_or_else(|| own_snapshot.clone(), |other| other.snapshot());
            let seen = Seen {
                seat: self.id,
                own: followed.is_none(),
                who: followed.map(|other| other.name.as_str()),
                story: &story,
                snapshot: snapshot.as_deref(),
                colors,
                open: &open,
                hydra,
                seated: Some((followed.map_or(seat, |other| other.as_ref()), data)),
                times: window.times(),
            };
            hits.add(*rect, Target::Window(at));
            let inside = self.frame(buf, *rect, (at, window), (&seen, hits));
            if let crate::layout::vellum_schema::WindowDef::CommandInput { base, data } =
                &window.def
            {
                input_area = line_place(*rect, inside);
                line_look = Some(LineLook::of(base, data));
                continue;
            }
            if self.drawn_whole(buf, (at, window, inside), (&seen, hits)) {
                continue;
            }
            let Some(widget) = window.shown() else {
                continue;
            };
            if let Some(heard) = Self::heard(widget, &story) {
                self.seen.insert((at, window.showing), heard);
            }
            let drawn = self.draw_widget(buf, (at, window, *rect, inside), (&seen, hits));
            find_cursor = drawn.or(find_cursor);
        }
        let alerts: Vec<String> = story
            .alerts_at(Instant::now())
            .into_iter()
            .map(|(_, text)| text.to_owned())
            .collect();
        drop(story);
        if let Some(selection) = self.selecting.filter(Selection::dragged) {
            selection.paint(buf, colors);
        }
        alerts_bar(buf, windows_area, &alerts, colors);
        if self.arranging {
            arranging_marks(buf, &placed, self.focus, colors);
        }
        self.placed = placed;
        if self.arranging {
            arranging_help(buf, input_area, colors);
            return None;
        }
        let typing = self.input_line(buf, input_area, seat, (colors, line_look.as_ref()));
        Some(find_cursor.unwrap_or(typing))
    }

    /// The find line let go when the window it looks through is no longer
    /// one of the `count` drawn.
    fn forget_lost_find(&mut self, count: usize) {
        if self
            .finding
            .as_ref()
            .is_some_and(|find| find.window >= count)
        {
            self.finding = None;
        }
    }

    /// Made ready to draw `seat` in `area`: its history and completions
    /// read, its layout loaded. Where the windows go: all of `area` when a
    /// command line window holds the line, else all but its foot.
    fn ready(&mut self, seat: &Seat, data: &Path, area: Rect) -> Rect {
        self.read_history(seat, data);
        self.completing.symbol = seat.symbol();
        let mut words = seat.command_words();
        for own in SCREEN_WORDS {
            if !words.iter().any(|word| word.eq_ignore_ascii_case(own)) {
                words.push((*own).to_owned());
            }
        }
        if self.completing.words != words {
            self.completing.words = words;
        }
        let layout = self.layout(seat, data, (area.width, area.height));
        let lined = layout.has_command_line();
        let windows: Vec<String> = layout
            .windows
            .iter()
            .map(|window| window.def.name().to_owned())
            .collect();
        let arguments = self.arguments(&windows, data);
        if self.completing.arguments != arguments {
            self.completing.arguments = arguments;
        }
        Rect::new(area.x, area.y, area.width, area.height - u16::from(!lined))
    }

    /// The words that may follow the screen's commands: `windows`, the
    /// layout's window names, after those that take one; the layouts kept
    /// by name, read from `data` at most every few seconds; and the choices
    /// of `sharededges` and `border`.
    fn arguments(&mut self, windows: &[String], data: &Path) -> Vec<(String, usize, Vec<String>)> {
        let now = Instant::now();
        if self
            .layout_names
            .as_ref()
            .is_none_or(|(read, _)| now.saturating_duration_since(*read) > NAMES_READ)
        {
            self.layout_names = Some((now, crate::layout::named(data)));
        }
        let layouts = self
            .layout_names
            .as_ref()
            .map(|(_, names)| names.clone())
            .unwrap_or_default();
        let one = |command: &str, at: usize, words: Vec<String>| (command.to_owned(), at, words);
        let mut arguments: Vec<(String, usize, Vec<String>)> = WINDOW_TAKERS
            .iter()
            .map(|command| one(command, 0, windows.to_vec()))
            .collect();
        arguments.push(one("loadlayout", 0, layouts));
        arguments.push(one("vellum", 0, vec!["import".to_owned()]));
        arguments.push(one(
            "sharededges",
            0,
            vec!["on".to_owned(), "off".to_owned()],
        ));
        arguments.push(one(
            "border",
            1,
            ["none", "single", "rounded", "double", "thick"]
                .map(str::to_owned)
                .to_vec(),
        ));
        arguments
    }

    /// Window `at` drawn whole in `inside` when Vellum's own widget draws
    /// its kind (`vellum::feed`), or its widgets go side by side. Whether it
    /// was.
    fn drawn_whole(
        &mut self,
        buf: &mut Buffer,
        (at, window, inside): (usize, &crate::layout::Window, Rect),
        (seen, hits): (&Seen<'_>, &mut Hits),
    ) -> bool {
        if crate::vellum::feed::draw(&window.def, buf, inside, (seen, hits)) {
            return true;
        }
        // A text window is Vellum's, but while it is looked through by the
        // find line, which draws it.
        let finding = self.finding.as_ref().is_some_and(|find| find.window == at);
        let scroll = self
            .scrolls
            .get(&(at, window.showing))
            .copied()
            .unwrap_or_default();
        if !finding
            && self.texts.draw(
                buf,
                (at, window, inside),
                (seen, hits),
                (scroll, at == self.focus),
            )
        {
            // What it drew, kept for choosing.
            self.drawn_text.keep(at, inside, buf);
            return true;
        }
        if window.across() {
            self.across(buf, (at, inside), &window.tabs, (seen, hits));
            return true;
        }
        false
    }

    /// Window `at`'s `widgets` side by side in `area`, each its share of the
    /// width: a dashboard of indicators, or the four vitals in one.
    fn across(
        &mut self,
        buf: &mut Buffer,
        (at, area): (usize, Rect),
        widgets: &[Widget],
        (seen, hits): (&Seen<'_>, &mut Hits),
    ) {
        let count = u16::try_from(widgets.len()).unwrap_or(u16::MAX).max(1);
        let share = area.width / count;
        let mut x = area.x;
        for (tab, widget) in widgets.iter().enumerate() {
            // The last takes what the shares leave.
            let width = if tab + 1 == widgets.len() {
                area.x + area.width - x
            } else {
                share
            };
            let cell = Rect::new(x, area.y, width, area.height);
            let kept = self.states.of((at, tab));
            crate::widgets::draw(widget, buf, cell, (seen, hits), (Scroll::default(), kept));
            x += width;
        }
    }

    /// Window `at`'s widget drawn in `inside`, its frame `rect`: through
    /// the find line when it looks through this window, the text drawn
    /// kept for choosing, and over the frame's foot the find line or how
    /// many lines are below. Where the find line's cursor goes, when it is
    /// drawn.
    fn draw_widget(
        &mut self,
        buf: &mut Buffer,
        (at, window, rect, inside): (usize, &crate::layout::Window, Rect, Rect),
        (seen, hits): (&Seen<'_>, &mut Hits),
    ) -> Option<(u16, u16)> {
        let widget = window.shown()?;
        let found = match self.finding.as_mut().filter(|find| find.window == at) {
            Some(find) => {
                let scroll = self.scrolls.entry((at, window.showing)).or_default();
                find.draw(widget, buf, inside, (seen, hits), scroll)
            }
            None => None,
        };
        let drawn = found.unwrap_or_else(|| {
            let scroll = self
                .scrolls
                .get(&(at, window.showing))
                .copied()
                .unwrap_or_default();
            let kept = self.states.of((at, window.showing));
            crate::widgets::draw(widget, buf, inside, (seen, hits), (scroll, kept))
        });
        self.drawn_text.keep(at, inside, buf);
        if rect.height == 0 {
            return None;
        }
        let foot = rect.y + rect.height - 1;
        let framed = window.border() != Border::None;
        if let Some(find) = self.finding.as_ref().filter(|find| find.window == at) {
            let edge = u16::from(framed);
            let line = (rect.x + edge, foot, rect.width.saturating_sub(2 * edge));
            return Some(find.draw_line(buf, line, seen.colors));
        }
        if drawn.below > 0 && framed && rect.height > 1 {
            let note = format!(" ↓{} ", drawn.below);
            let width = u16::try_from(note.chars().count()).unwrap_or(0);
            let x = rect.x + rect.width.saturating_sub(width + 1);
            buf.set_string(x, foot, note, seen.colors.text(Token::Warning));
        }
        None
    }

    /// Window `at`'s chrome as its layout sets it (`chrome.rs`), its title
    /// or, with none, its tabs named on its top edge: the inside left for
    /// its widget.
    fn frame(
        &self,
        buf: &mut Buffer,
        rect: Rect,
        (at, window): (usize, &crate::layout::Window),
        (seen, hits): (&Seen<'_>, &mut Hits),
    ) -> Rect {
        let colors = seen.colors;
        // Only the windows keys go to show it: lit on any other, a window
        // drawn without some of its edges to join its neighbours would light
        // in part.
        let focused = at == self.focus
            && matches!(
                window.def,
                crate::layout::vellum_schema::WindowDef::Text { .. }
                    | crate::layout::vellum_schema::WindowDef::TabbedText { .. }
            );
        let base = window.base();
        // A room window is titled by the room it shows.
        let room = matches!(
            window.def,
            crate::layout::vellum_schema::WindowDef::Room { .. }
        )
        .then(|| {
            seen.state()
                .map(|state| hydra_ui::room::heading(&state.room))
        })
        .flatten()
        .filter(|heading| !heading.is_empty());
        let title = room.as_deref().or_else(|| window.title());
        let inside = crate::chrome::frame(
            buf,
            rect,
            base,
            (title.unwrap_or_default(), colors.border(focused)),
            colors,
        );
        // Named by its tabs only with no title of its own, a top edge to
        // name them on, and a title shown or tabs to choose between.
        let named = title.is_none()
            && !matches!(
                window.def,
                crate::layout::vellum_schema::WindowDef::TabbedText { .. }
            )
            && base.show_border
            && base.border_sides.top
            && (base.show_title || window.tabs.len() > 1);
        if !named {
            return inside;
        }
        let mut x = rect.x + 2;
        let right = rect.x + rect.width.saturating_sub(2);
        let mut put = |buf: &mut Buffer, text: &str, style, target: Option<Target>| {
            if x >= right {
                return;
            }
            let (end, _) = buf.set_stringn(x, rect.y, text, usize::from(right - x), style);
            if let Some(target) = target {
                hits.add(Rect::new(x, rect.y, end - x, 1), target);
            }
            x = end;
        };
        // The tabs, the one shown marked and those with new lines starred.
        for (tab, widget) in window.tabs.iter().enumerate() {
            let showing = tab == window.showing;
            let mut name = widget.name().into_owned();
            if let Some(who) = seen.who {
                name = format!("{who}: {name}");
            }
            let fresh = !showing
                && Self::heard(widget, seen.story).is_some_and(|heard| {
                    self.seen.get(&(at, tab)).is_some_and(|seen| heard > *seen)
                });
            if fresh {
                name.push('*');
            }
            let style = if showing && window.tabs.len() > 1 {
                colors.chosen()
            } else if showing {
                colors.border(focused)
            } else if fresh {
                colors.text(Token::Warning)
            } else {
                colors.muted()
            };
            put(buf, &format!(" {name} "), style, Some(Target::Tab(at, tab)));
        }
        inside
    }

    /// The command line: its prompt, what is typed, and the ghost of the
    /// rest of a line sent before. Where the cursor goes.
    fn input_line(
        &self,
        buf: &mut Buffer,
        area: Rect,
        seat: &Seat,
        (colors, look): (&Colors, Option<&LineLook>),
    ) -> (u16, u16) {
        let look = look.cloned().unwrap_or_default();
        let ground = look.ground.unwrap_or_else(|| colors.color(Token::Inset));
        let typed_color = look.typed.unwrap_or_else(|| colors.color(Token::Text));
        buf.set_style(area, Style::default().fg(typed_color).bg(ground));
        let prompt = look
            .prompt
            .clone()
            .unwrap_or_else(|| format!("{} › ", seat.name));
        let prompt_color = look
            .prompt_color
            .unwrap_or_else(|| colors.color(Token::Accent));
        let took = draw_row(
            buf,
            (area.x, area.y, area.width),
            &[Piece::new(
                prompt,
                Style::default().fg(prompt_color).bg(ground),
            )],
            &mut Hits::default(),
            None,
        );
        let width = area.width.saturating_sub(took + 1);
        let (shown, at) = self.input.shown(usize::from(width));
        // The whole line chosen is drawn so.
        let typed_style = if self.input.chosen().is_some() {
            colors.chosen()
        } else {
            Style::default().fg(typed_color).bg(ground)
        };
        let typed = draw_row(
            buf,
            (area.x + took, area.y, width),
            &[Piece::new(shown, typed_style)],
            &mut Hits::default(),
            None,
        );
        if self.input.at_end()
            && let Some(rest) = self.completing.ghost(self.input.text(), &self.history)
        {
            draw_row(
                buf,
                (area.x + took + typed, area.y, width.saturating_sub(typed)),
                &[Piece::new(
                    rest,
                    Style::default()
                        .fg(look.offered.unwrap_or_else(|| colors.color(Token::Muted)))
                        .bg(ground),
                )],
                &mut Hits::default(),
                None,
            );
        }
        let at = u16::try_from(at).unwrap_or(0);
        (area.x + took + at, area.y)
    }

    /// When the screen needs drawing again with nothing new from the game:
    /// soon in roundtime, whose bar runs; at the next whole second, for the
    /// clocks; while a menu is waited for; when a macro's next line is due;
    /// or when the oldest banner goes.
    #[must_use]
    pub fn due(&self, seat: &Seat) -> Duration {
        let snapshot = seat.snapshot();
        let state = snapshot.as_ref().map(|snapshot| &snapshot.state);
        let now = Instant::now();
        let banner = seat.story().alerts_at(now).first().map(|(at, _)| {
            hydra_ui::story::ALERT_FOR.saturating_sub(now.saturating_duration_since(*at))
        });
        let later = self
            .later
            .iter()
            .map(|(at, _)| at.saturating_duration_since(now))
            .chain(banner)
            .min();
        let clock = if state.and_then(hydra_model::GameState::in_roundtime) == Some(true)
            || self.waiting()
        {
            Duration::from_millis(200)
        } else {
            state
                .and_then(hydra_model::GameState::until_next_second)
                .unwrap_or(Duration::from_secs(1))
        };
        later.map_or(clock, |later| later.min(clock))
    }
}

/// While arranging: the window in use marked with its size, each window's
/// corner handle shown.
fn arranging_marks(buf: &mut Buffer, placed: &[Rect], focus: usize, colors: &Colors) {
    let mark = colors.text(Token::Canvas).bg(colors.color(Token::Accent));
    for (at, rect) in placed.iter().enumerate() {
        if rect.width == 0 || rect.height == 0 {
            continue;
        }
        let corner = (rect.x + rect.width - 1, rect.y + rect.height - 1);
        buf.set_string(corner.0, corner.1, "◢", mark);
        if at == focus {
            let said = format!(" {}×{} at {},{} ", rect.width, rect.height, rect.x, rect.y);
            buf.set_stringn(rect.x, rect.y, said, usize::from(rect.width), mark);
        }
    }
}

/// The banners the highlights raised, over the top of the windows in
/// `area`: one a row, newest last, on the warning colour.
fn alerts_bar(buf: &mut Buffer, area: Rect, alerts: &[String], colors: &Colors) {
    let style = colors
        .text(Token::Canvas)
        .bg(colors.color(Token::Warning))
        .add_modifier(ratatui::style::Modifier::BOLD);
    for (row, alert) in alerts.iter().enumerate() {
        let Some(y) = u16::try_from(row)
            .ok()
            .map(|row| area.y + row)
            .filter(|y| *y < area.y + area.height)
        else {
            break;
        };
        let text = format!(" {} ", alert.replace(['\n', '\r'], " "));
        buf.set_style(Rect::new(area.x, y, area.width, 1), style);
        draw_row(
            buf,
            (area.x, y, area.width),
            &[Piece::new(text, style)],
            &mut Hits::default(),
            None,
        );
    }
}

/// The window of `layout` named `name`, by its place.
fn window_named(layout: &Layout, name: &str) -> Option<usize> {
    (!name.is_empty())
        .then(|| {
            layout
                .windows
                .iter()
                .position(|window| window.def.name().eq_ignore_ascii_case(name))
        })
        .flatten()
}

/// Every window of `layout`: its name, kind, place and size, and whether
/// it is hidden or locked.
fn windows_said(layout: &Layout) -> String {
    let mut said = format!("{} windows:", layout.windows.len());
    for window in &layout.windows {
        let base = window.base();
        let rect = window.rect();
        let _ = write!(
            said,
            "\n  {} ({}) at {},{} {}x{}",
            base.name,
            window.def.widget_type(),
            rect.x,
            rect.y,
            rect.width,
            rect.height
        );
        if base.visibility == WindowVisibility::Hidden {
            said.push_str(", hidden");
        }
        if base.locked {
            said.push_str(", locked");
        }
    }
    said
}

/// `addwindow <name> <kind> <col> <row> <width> [height]`: the window
/// added, said; a word on how, when it is not that.
fn add_window(layout: &mut Layout, words: &[&str], (cols, rows): (u16, u16)) -> String {
    let number = |at: usize, or: u16| {
        words
            .get(at)
            .and_then(|word| word.parse().ok())
            .unwrap_or(or)
    };
    let (Some(name), Some(kind)) = (words.first(), words.get(1)) else {
        return "addwindow <name> <kind> <col> <row> <width> [height], or addwindow \
                alone to choose from the catalog."
            .to_owned();
    };
    if window_named(layout, name).is_some() {
        return format!("A window is named {name} already.");
    }
    let (col, row) = (
        number(2, 0).min(cols.saturating_sub(1)),
        number(3, 0).min(rows.saturating_sub(1)),
    );
    let width = number(4, 40).clamp(1, cols.saturating_sub(col).max(1));
    let height = number(5, 10).clamp(1, rows.saturating_sub(row).max(1));
    let Some(window) = Window::of_kind(kind, name, Rect::new(col, row, width, height)) else {
        return format!(
            "No window is of the kind {kind}: text, tabbedtext, progress, countdown, compass, \
             hand, room, indicator, dashboard, targets, players, items, quickbar, and more."
        );
    };
    layout.windows.push(window);
    format!("{name} is added at {col},{row}, {width} by {height}.")
}

/// `rename <window> <title>`: its title set and shown, said.
fn rename(layout: &mut Layout, words: &[&str]) -> String {
    let (Some(name), true) = (words.first(), words.len() > 1) else {
        return "rename <window> <title>".to_owned();
    };
    let Some(at) = window_named(layout, name) else {
        return format!("No window is named {name}.");
    };
    let title = words[1..].join(" ");
    let base = layout.windows[at].def.base_mut();
    base.title = Some(title.clone());
    base.show_title = true;
    format!("{name} is titled {title}.")
}

/// `border <window> <style> [colour]`: its frame set, said. The styles are
/// none, single (plain), rounded, double and thick; the colour `#rrggbb`.
fn border(layout: &mut Layout, words: &[&str]) -> String {
    let (Some(name), Some(style)) = (words.first(), words.get(1)) else {
        return "border <window> <none|single|rounded|double|thick> [#rrggbb]".to_owned();
    };
    let Some(at) = window_named(layout, name) else {
        return format!("No window is named {name}.");
    };
    let frame = match style.to_ascii_lowercase().as_str() {
        "none" => crate::layout::Border::None,
        "single" | "plain" => crate::layout::Border::Plain,
        "rounded" => crate::layout::Border::Rounded,
        "double" => crate::layout::Border::Double,
        "thick" => crate::layout::Border::Thick,
        _ => {
            return format!("No border is {style}: none, single, rounded, double, thick.");
        }
    };
    let window = &mut layout.windows[at];
    window.set_border(frame);
    if let Some(color) = words.get(2) {
        window.def.base_mut().border_color = Some((*color).to_owned());
    }
    format!("{name}'s border is {}.", frame.said())
}

/// An object's menu as the game nests it, as entries: each category a
/// menu of its own within.
fn menu_entries(items: Vec<hydra_ui::MenuItem>) -> Vec<Entry<String>> {
    items
        .into_iter()
        .map(|item| match item {
            hydra_ui::MenuItem::Entry(entry) => match entry.command {
                Some(command) => Entry::new(entry.label, command),
                None => Entry::dim(entry.label),
            },
            hydra_ui::MenuItem::Sub { label, items } => Entry::sub(label, menu_entries(items)),
        })
        .collect()
}

/// What `.vellum` says when it is not given `import`.
const VELLUM_HELP: &str = "vellum import [folder]: Vellum's folder, .vellum-fe in the home folder \
                           unless named, into Hydra: keys and highlights, every character's \
                           and each character's own; terminal layouts; the hotbars and the \
                           controller when Hydra has none; each character's history.";

/// The screen's own commands, finished by Tab as the session's are.
const SCREEN_WORDS: &[&str] = &[
    "vellum",
    "menu",
    "arrange",
    "savelayout",
    "loadlayout",
    "layout",
    "layouts",
    "keys",
    "windows",
    "addwindow",
    "addwidget",
    "deletewindow",
    "delwindow",
    "hidewindow",
    "hidewin",
    "editwindow",
    "editwin",
    "resize",
    "rename",
    "border",
    "lockwindows",
    "lockall",
    "unlockwindows",
    "unlockall",
    "lock",
    "unlock",
    "sharededges",
];

/// The screen's commands whose first word after them is a window's name.
const WINDOW_TAKERS: &[&str] = &[
    "editwindow",
    "editwin",
    "hidewindow",
    "hidewin",
    "deletewindow",
    "delwindow",
    "lock",
    "unlock",
    "rename",
    "border",
];

/// How long the layouts kept by name are taken as read.
const NAMES_READ: Duration = Duration::from_secs(3);

/// Where the command line goes in its window at `rect`, `inside` its
/// frame: the inside's top row, or the window's foot when squeezed to its
/// frame.
fn line_place(rect: Rect, inside: Rect) -> Rect {
    if inside.is_empty() {
        Rect::new(rect.x, rect.bottom().saturating_sub(1), rect.width, 1)
    } else {
        Rect::new(inside.x, inside.y, inside.width, 1)
    }
}

/// How a command line window draws the line, as its layout sets it; what
/// it leaves unset is the theme's.
#[derive(Clone, Debug, Default)]
struct LineLook {
    /// The mark before what is typed.
    prompt: Option<String>,
    /// That mark's colour.
    prompt_color: Option<Color>,
    /// What is typed's colour.
    typed: Option<Color>,
    /// The colour of the rest of a command offered.
    offered: Option<Color>,
    /// The colour behind the line.
    ground: Option<Color>,
}

impl LineLook {
    /// As window `base` of `data` sets it.
    fn of(
        base: &crate::layout::vellum_schema::WindowBase,
        data: &crate::layout::vellum_schema::CommandInputWidgetData,
    ) -> Self {
        let color = |written: Option<&String>| crate::chrome::color_of(written.map(String::as_str));
        Self {
            prompt: data
                .prompt_icon
                .as_deref()
                .filter(|icon| !icon.is_empty() && *icon != "-")
                .map(|icon| format!("{icon} ")),
            prompt_color: color(data.prompt_icon_color.as_ref()),
            typed: color(data.input_text_color.as_ref()),
            offered: color(data.completion_color.as_ref()),
            ground: color(base.background_color.as_ref()),
        }
    }
}

/// The foot while arranging: what the keys do.
fn arranging_help(buf: &mut Buffer, area: Rect, colors: &Colors) {
    let help = " Arranging: arrows move · Shift+arrows size · Tab next · a add · t tab · x drop tab · d delete · e edit · b frame · f fit · r afresh · Enter done ";
    let style = colors.text(Token::Canvas).bg(colors.color(Token::Accent));
    buf.set_style(area, style);
    buf.set_stringn(area.x, area.y, help, usize::from(area.width), style);
}

/// The character among `others` that `window` follows, while it plays.
fn followed<'a>(window: &crate::layout::Window, others: &'a [Arc<Seat>]) -> Option<&'a Arc<Seat>> {
    let name = window.follows()?;
    others
        .iter()
        .find(|other| crate::hub::roster_name(&other.game, &other.name).eq_ignore_ascii_case(name))
}

/// A line from the game -- a link's command -- checked and sent: never one
/// marked as Hydra's or Lich's.
fn from_game(seat: &Seat, line: &str, context: &Context) {
    let symbols = seat.symbols(&context.data);
    match hydra_ui::game_line(line, symbols) {
        Ok(line) => seat.send(line),
        Err(why) => {
            let said = Notice::line(NoticeKind::Warn, format!("Not sent: {why}"));
            seat.story().push(Shown::Said(said.answering()));
        }
    }
}

/// The seat of number `id` among `seats`.
#[must_use]
pub fn find(seats: &[Arc<Seat>], id: u32) -> Option<&Arc<Seat>> {
    seats.iter().find(|seat| seat.id == id)
}

/// The chain `pressed` runs on `seat`, through its session; why not, said in
/// its story.
fn run_chain(pressed: Result<String, String>, seat: &Seat) {
    let steps = pressed.and_then(|chain| {
        hydra_session::steps::steps(&chain).map_err(|why| format!("Not run: {why}."))
    });
    match steps {
        Ok(steps) => seat.run_steps(steps),
        Err(why) => {
            let said = Notice::line(NoticeKind::Warn, why).answering();
            seat.story().push(Shown::Said(said));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-tui-seat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("layouts")).expect("made");
        dir
    }

    /// What is typed is sent and kept in the history; walking it back
    /// brings it again.
    #[test]
    fn what_is_typed_is_sent_and_walked() {
        let dir = folder("typed");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        for c in "look".chars() {
            screen.key(&Key::typing(c), &seat, &dir);
        }
        screen.key(&Key::named("Enter"), &seat, &dir);
        assert_eq!(typed.try_recv().ok().as_deref(), Some("look"));
        assert!(screen.input.is_empty());
        screen.act(Action::HistoryBack, &seat, &dir);
        assert_eq!(screen.input.text(), "look");
        assert_eq!(
            screen.act(Action::RepeatLast, &seat, &dir).as_deref(),
            Some("look")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A macro's lines are run on the session, its waits kept there (a
    /// seat with no session sends each line); its text fills the command
    /// line.
    #[test]
    fn a_macro_runs_on_the_session() {
        let dir = folder("macro");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.macro_done(&Macro::Send("stand\rs0.05\rhide".to_owned()), &seat, &dir);
        assert_eq!(typed.try_recv().ok().as_deref(), Some("stand"));
        assert_eq!(typed.try_recv().ok().as_deref(), Some("hide"));
        screen.macro_done(&Macro::Fill("cast at ".to_owned()), &seat, &dir);
        assert_eq!(screen.input.text(), "cast at ");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `.work` asks the app for work mode, on, off or the other way; a
    /// word it does not know is answered with the help, not sent.
    #[test]
    fn work_is_asked_of_the_app() {
        let dir = folder("work");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.command(".work", &seat, &dir);
        assert_eq!(screen.wants_work.take(), Some(crate::work::Asked::Toggle));
        screen.command(".work on", &seat, &dir);
        assert_eq!(screen.wants_work.take(), Some(crate::work::Asked::On));
        screen.command(".work OFF", &seat, &dir);
        assert_eq!(screen.wants_work.take(), Some(crate::work::Asked::Off));
        screen.command(".work two words", &seat, &dir);
        assert_eq!(screen.wants_work, None);
        assert!(typed.try_recv().is_err(), "nothing was sent to the game");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The screen's own commands keep a layout by name and take it back.
    #[test]
    fn a_layout_is_kept_by_name_and_taken_back() {
        let dir = folder("named");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        let mut wide = Layout::default_for((100, 40));
        wide.fit((100, 40));
        screen.use_layout(wide);
        screen.send(".savelayout hunting", &seat, &dir);
        hydra_board::store::flush();
        assert!(typed.try_recv().is_err(), "the screen's own, not sent");
        assert_eq!(crate::layout::named(&dir), ["hunting"]);
        screen.use_layout(Layout::default_for((60, 20)));
        screen.send(".loadlayout hunting", &seat, &dir);
        assert_eq!(screen.layout_now().map(|layout| layout.cols), Some(100));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The arrange command starts arranging, as F2 does, and is not sent.
    #[test]
    fn the_arrange_command_starts_arranging() {
        let dir = folder("arrange");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.send(".arrange", &seat, &dir);
        assert!(screen.arranging);
        assert!(typed.try_recv().is_err(), "the screen's own, not sent");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The lock commands lock every window or one, and shared edges turn
    /// on and off; none is sent.
    #[test]
    fn windows_are_locked_and_edges_shared_by_command() {
        let dir = folder("locks");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((122, 69)));
        let locked = |screen: &SeatScreen| {
            screen
                .layout_now()
                .expect("laid out")
                .windows
                .iter()
                .filter(|window| window.base().locked)
                .count()
        };
        screen.send(".lockwindows", &seat, &dir);
        let all = screen.layout_now().expect("laid out").windows.len();
        assert_eq!(locked(&screen), all);
        screen.send(".unlock room", &seat, &dir);
        assert_eq!(locked(&screen), all - 1);
        screen.send(".unlockall", &seat, &dir);
        assert_eq!(locked(&screen), 0);
        screen.send(".sharededges on", &seat, &dir);
        assert!(screen.layout_now().expect("laid out").kept.shared_edges);
        assert!(typed.try_recv().is_err(), "the screen's own, not sent");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The window commands add, hide, rename, frame and take away windows,
    /// and `addwindow` alone asks for the catalog; none is sent.
    #[test]
    fn windows_are_changed_by_command() {
        let dir = folder("window-commands");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((122, 69)));
        let count = |screen: &SeatScreen| screen.layout_now().expect("laid out").windows.len();
        let named = |screen: &SeatScreen, name: &str| {
            screen
                .layout_now()
                .expect("laid out")
                .windows
                .iter()
                .find(|window| window.def.name() == name)
                .cloned()
        };
        let before = count(&screen);
        screen.send(".addwindow notes text 30 10 40 12", &seat, &dir);
        assert_eq!(count(&screen), before + 1);
        assert_eq!(
            named(&screen, "notes").expect("added").rect(),
            Rect::new(30, 10, 40, 12)
        );
        screen.send(".rename notes My Notes", &seat, &dir);
        assert_eq!(
            named(&screen, "notes").expect("kept").title(),
            Some("My Notes")
        );
        screen.send(".border notes double", &seat, &dir);
        assert_eq!(
            named(&screen, "notes").expect("kept").border(),
            Border::Double
        );
        screen.send(".hidewindow notes", &seat, &dir);
        assert!(!named(&screen, "notes").expect("kept").drawn());
        screen.send(".hidewin notes", &seat, &dir);
        assert!(named(&screen, "notes").expect("kept").drawn());
        screen.send(".delwindow notes", &seat, &dir);
        assert_eq!(count(&screen), before);
        assert_eq!(
            screen
                .layout_now()
                .expect("laid out")
                .kept
                .deleted_windows
                .len(),
            1
        );
        screen.send(".addwindow", &seat, &dir);
        assert_eq!(screen.wants_catalog, Some(false));
        assert!(typed.try_recv().is_err(), "the screen's own, not sent");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What is typed is finished with the screen's own commands and, after
    /// those that take one, the layout's window names.
    #[test]
    fn the_screens_commands_and_window_names_are_finished() {
        let dir = folder("finishing");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((122, 69)));
        let _ = drawn(&mut screen, &seat, &dir);
        assert!(
            screen
                .completing
                .words
                .iter()
                .any(|word| word == "editwindow")
        );
        let windows = screen
            .completing
            .arguments
            .iter()
            .find(|(command, at, _)| command == "editwindow" && *at == 0)
            .map(|(_, _, words)| words.clone())
            .expect("window names");
        assert!(windows.iter().any(|name| name == "room"));
        let mut completing = screen.completing.clone();
        completing.symbol = Some('.');
        let history = hydra_ui::History::default();
        assert_eq!(
            completing.ghost(".editwindow roo", &history).as_deref(),
            Some("m")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A window's top row, pressed with the right button, offers its
    /// commands; the story is never offered to hide; elsewhere, nothing.
    #[test]
    fn a_windows_top_row_offers_its_menu() {
        let dir = folder("window-menu");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((122, 69)));
        let _ = drawn(&mut screen, &seat, &dir);
        let layout = screen.layout_now().expect("laid out").clone();
        let at = |name: &str| {
            layout
                .windows
                .iter()
                .position(|window| window.def.name() == name)
                .expect("a window")
        };
        let room = at("room");
        let top = screen.placed()[room].y;
        let labels = |entries: Vec<crate::menu::Entry<String>>| {
            entries
                .into_iter()
                .map(|entry| (entry.label, entry.does.unwrap_or_default()))
                .collect::<Vec<_>>()
        };
        let menu = labels(screen.window_menu(room, top, &seat, &dir).expect("a menu"));
        assert!(menu.contains(&("Hide window".to_owned(), ".hidewindow room".to_owned())));
        assert!(menu.iter().any(|(label, _)| label == "Main menu"));
        assert!(screen.window_menu(room, top + 1, &seat, &dir).is_none());
        let story = at("primary");
        let top = screen.placed()[story].y;
        let menu = labels(screen.window_menu(story, top, &seat, &dir).expect("a menu"));
        assert!(!menu.iter().any(|(label, _)| label == "Hide window"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The rows of `buf`, as text.
    fn rows(buf: &Buffer) -> Vec<String> {
        let area = buf.area;
        (area.y..area.y + area.height)
            .map(|y| {
                (area.x..area.x + area.width)
                    .map(|x| buf[(x, y)].symbol().to_owned())
                    .collect()
            })
            .collect()
    }

    /// A screen of `seat` in Hydra's own layout, drawn 100 by 40.
    fn drawn(screen: &mut SeatScreen, seat: &Seat, dir: &Path) -> Buffer {
        let area = Rect::new(0, 0, 100, 40);
        let mut buf = Buffer::empty(area);
        screen.draw(
            &mut buf,
            area,
            (seat, &[], dir),
            (&Colors::default(), &mut Hits::default()),
        );
        buf
    }

    /// Ctrl+F's action opens the find line over the story, which takes
    /// what is typed rather than the command line; F3's action goes back to
    /// the one found before; Escape closes it.
    #[test]
    fn the_find_line_takes_the_keys_while_it_is_open() {
        let dir = folder("find");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        for n in 0..5 {
            seat.story()
                .push(Shown::Game(vec![hydra_ui::StyledRun::plain(&format!(
                    "A kobold {n} growls."
                ))]));
        }
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((100, 39)));
        assert!(!screen.find_key(&Key::typing('k')), "not open");
        screen.act(Action::Find, &seat, &dir);
        for c in "KOBOLD".chars() {
            assert!(screen.find_key(&Key::typing(c)));
        }
        assert!(screen.input.is_empty(), "the command line has none of it");
        let buf = drawn(&mut screen, &seat, &dir);
        assert!(rows(&buf).iter().any(|row| row.contains("1 of 5")));
        screen.act(Action::FindNext, &seat, &dir);
        let buf = drawn(&mut screen, &seat, &dir);
        assert!(rows(&buf).iter().any(|row| row.contains("2 of 5")));
        assert!(screen.find_key(&Key::named("Escape")));
        assert!(screen.finding().is_none());
        assert!(
            !screen.find_key(&Key::typing('x')),
            "the command line's again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A drag over the story chooses its text, drawn on the selection
    /// colour; let go, the text is what was drawn there.
    #[test]
    fn a_drag_chooses_the_text_drawn() {
        let dir = folder("select");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        seat.story()
            .push(Shown::Game(vec![hydra_ui::StyledRun::plain(
                "A kobold growls.",
            )]));
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((100, 39)));
        let buf = drawn(&mut screen, &seat, &dir);
        let rows = rows(&buf);
        let y = rows
            .iter()
            .position(|row| row.contains("A kobold growls."))
            .expect("drawn");
        // The column, not the byte: the frame's lines are wider in bytes.
        let x = rows[y][..rows[y].find("A kobold").expect("there")]
            .chars()
            .count();
        let (x, y) = (
            u16::try_from(x).expect("fits"),
            u16::try_from(y).expect("fits"),
        );
        screen.select_from((x + 2, y));
        assert_eq!(
            screen.select_end((x + 2, y)),
            None,
            "a click chooses nothing"
        );
        screen.select_from((x + 2, y));
        screen.select_to((x + 6, y));
        let buf = drawn(&mut screen, &seat, &dir);
        let ground = Colors::default().color(Token::Selection);
        assert_eq!(buf[(x + 4, y)].bg, ground);
        assert_eq!(
            screen.select_end((x + 7, y)).as_deref(),
            Some("kobold"),
            "to where it was let go"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The highlights' banners show over the top of the windows, a row
    /// each, on the warning colour.
    #[test]
    fn the_banners_show_over_the_top_of_the_windows() {
        let colors = Colors::default();
        let area = Rect::new(0, 0, 30, 5);
        let mut buf = Buffer::empty(area);
        let alerts = ["Bob waves.".to_owned(), "Stunned!\nStand".to_owned()];
        alerts_bar(&mut buf, area, &alerts, &colors);
        let rows = rows(&buf);
        assert_eq!(rows[0].trim_end(), " Bob waves.");
        assert_eq!(rows[1].trim_end(), " Stunned! Stand");
        assert_eq!(
            buf[(29, 0)].bg,
            colors.color(Token::Warning),
            "the whole row"
        );
        assert_eq!(rows[2].trim(), "", "nothing below");
    }

    /// A tab scrolled back keeps its place while another tab of its window,
    /// following the newest, is shown, and is as it was when shown again.
    #[test]
    fn a_tab_scrolled_back_keeps_its_place_while_another_is_shown() {
        let dir = folder("tabs");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let mut wire = String::new();
        for n in 0..80 {
            wire.push_str("A kobold ");
            wire.push_str(&n.to_string());
            wire.push_str(" growls.\n<pushStream id=\"familiar\"/>Your familiar sees ");
            wire.push_str(&n.to_string());
            wire.push_str(".\n<popStream/>");
        }
        wire.push_str("<prompt time=\"1\">&gt;</prompt>\n");
        let mut parser = hydra_protocol::Parser::new();
        for frame in parser.push_bytes(wire.as_bytes()) {
            seat.story()
                .hear(&hydra_session::Event::Frame(Box::new(frame)));
        }
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((100, 40)));
        let at = screen
            .layout_now()
            .expect("laid out")
            .windows
            .iter()
            .position(|window| window.def.name() == "primary")
            .expect("the story's window");
        let kobolds = |buf: &Buffer| -> Vec<String> {
            rows(buf)
                .into_iter()
                .filter(|row| row.contains("kobold"))
                .collect()
        };
        screen.show_tab(at, 0);
        drawn(&mut screen, &seat, &dir);
        screen.scroll_by(at, true, 30, &seat);
        let kept = kobolds(&drawn(&mut screen, &seat, &dir));
        assert!(!kept.is_empty(), "the story is drawn");
        assert!(
            !kept.iter().any(|row| row.contains("kobold 79")),
            "scrolled back: {kept:?}"
        );
        screen.show_tab(at, 1);
        let familiar = rows(&drawn(&mut screen, &seat, &dir));
        assert!(
            familiar.iter().any(|row| row.contains("familiar sees 79")),
            "the familiar's tab follows the newest"
        );
        screen.show_tab(at, 0);
        assert_eq!(
            kobolds(&drawn(&mut screen, &seat, &dir)),
            kept,
            "the story's tab kept its place"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two terminals on one character each ask an object's menu before the
    /// game answers either: they ask by different numbers, and the game's
    /// answer to one is taken by that one alone.
    #[test]
    fn two_screens_on_one_character_take_only_their_own_menus() {
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let dir = folder("menus");
        let (seat, mut typed) = Seat::idle(1, "Ashryn");
        let context = Context {
            sessions: hydra_board::Sessions::default(),
            runtime: runtime.handle().clone(),
            data: dir.clone(),
        };
        let object = |exist: &str, noun: &str| RunLink::Object {
            exist: exist.to_owned(),
            noun: noun.to_owned(),
            coord: None,
        };
        let (mut first, mut second) = (SeatScreen::new(1), SeatScreen::new(1));
        first.clicked(object("101", "gem"), Some((5, 5)), &seat, &context, false);
        second.clicked(object("202", "box"), Some((5, 5)), &seat, &context, false);
        let asked: Vec<String> = std::iter::from_fn(|| typed.try_recv().ok()).collect();
        assert_eq!(
            asked,
            ["_menu #101 1", "_menu #202 2"],
            "numbers of their own"
        );
        let mut parser = hydra_protocol::Parser::new();
        for frame in
            parser.push_bytes(b"<menu id='2' path=''><mi coord='1,2' noun='box'/></menu>\n")
        {
            seat.story()
                .hear(&hydra_session::Event::Frame(Box::new(frame)));
        }
        let now = Instant::now();
        assert!(first.answered(&seat, now).is_none(), "not the gem's answer");
        let menu = second.answered(&seat, now).expect("the box's answer");
        assert_eq!(menu.title, "box");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F6 moves the window in use round them; Alt+arrows step its tabs.
    #[test]
    fn the_window_in_use_and_its_tabs_step() {
        let dir = folder("focus");
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let mut screen = SeatScreen::new(1);
        screen.use_layout(Layout::default_for((100, 40)));
        screen.key(&Key::named("F6"), &seat, &dir);
        assert_eq!(screen.focus, 1);
        let alt_right = Key {
            name: "ArrowRight".to_owned(),
            text: None,
            mods: Mods(Mods::ALT),
        };
        screen.key(&alt_right, &seat, &dir);
        assert_eq!(screen.layout_now().expect("laid out").windows[1].showing, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
