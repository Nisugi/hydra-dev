//! The settings, over a terminal's screen: Hydra's own pages, and,
//! over a character's screen, that character's pages from the binary, each
//! drawn as a form (`form.rs`); and the keys, which open their own editor.
//!
//! The pages are listed down the left. Up and Down choose one; Enter or
//! Tab goes into it, and Escape or Tab comes back out to the list. A change
//! to Hydra's pages is made here, at once; a character's is asked of the
//! binary, which makes it through the writer that page's file has and
//! gives the pages again. What a change did is said at the foot.

use std::time::{Duration, Instant};

use hydra_board::Glance;
use hydra_ui::HubRequest;
use hydra_ui::settings::{Change, Page};
use hydra_ui::theme::{Themes, Token};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use unicode_width::UnicodeWidthStr;

use crate::Context;
use crate::editors::keys::KeysEditor;
use crate::form::{Did, Form};
use crate::hits::Hits;
use crate::overlay::{Next, Overlay, say};
use crate::theme::Colors;
use crate::wire::Key;

/// How often the overlay looks again while a character's pages, or the
/// answer to a change, are awaited.
const LOOK: Duration = Duration::from_millis(250);

/// How long a character's pages are waited for.
const WAIT: Duration = Duration::from_secs(10);

/// How long the binary's answer to a change is looked for.
const ANSWER: Duration = Duration::from_secs(3);

/// The settings opened over seat `seat`'s screen or the hub's.
#[must_use]
pub fn open(seat: Option<u32>, context: &Context) -> Next {
    Next::Instead(Box::new(Settings::new(seat, context)))
}

/// A page of the list, by what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    /// One of Hydra's own pages, by its id.
    Hydra(String),
    /// The keys: the character's, or every character's.
    Keys,
    /// One of the character's pages, by its id.
    Theirs(String),
}

/// A line of the list of pages.
#[derive(Clone, Debug)]
enum Item {
    /// Whose pages are under it.
    Heading(String),
    /// A page, and its title.
    Page(Pick, String),
    /// The character's pages, not come yet.
    Waiting(String),
}

/// The settings overlay.
#[derive(Debug)]
pub struct Settings {
    /// The seat whose screen it was opened over.
    seat: Option<u32>,
    /// That seat's character, as the roster names it (`GAME:Name`), and
    /// its name.
    whose: Option<(String, String)>,
    /// When the binary was last asked something: the pages, or a change.
    asked: Option<Instant>,
    /// The character's pages have come, or none were asked for.
    arrived: bool,
    /// The themes Hydra's Hub page offers, and why the one chosen is not
    /// worn.
    themes: (Vec<String>, Option<String>),
    /// The page shown.
    picked: Pick,
    /// The keys go to the page, not the list.
    in_form: bool,
    form: Form,
    /// What the last change to Hydra's pages did, or why not.
    said: Option<String>,
    /// Where each page of the list was drawn last, for a click.
    list: Vec<(u16, Pick)>,
    /// Where the page was drawn last.
    form_at: Rect,
    /// The page drawn last, for the wheel.
    shown: Option<Page>,
}

impl Settings {
    /// The settings over seat `seat`'s screen: its character's pages asked
    /// of the binary.
    #[must_use]
    pub fn new(seat: Option<u32>, context: &Context) -> Self {
        let seats = context.sessions.seats();
        let whose = seat
            .and_then(|id| crate::seat::find(&seats, id))
            .map(|seat| (format!("{}:{}", seat.game, seat.name), seat.name.clone()));
        let asked = whose.as_ref().map(|(roster, _)| {
            context
                .sessions
                .ask(HubRequest::Settings(roster.clone()), &context.runtime);
            Instant::now()
        });
        Self {
            seat,
            arrived: whose.is_none(),
            whose,
            asked,
            themes: themes(context),
            picked: Pick::Hydra(hydra_board::own::PAGE.to_owned()),
            in_form: false,
            form: Form::default(),
            said: None,
            list: Vec::new(),
            form_at: Rect::default(),
            shown: None,
        }
    }

    /// The character's pages, when the binary has given them.
    fn theirs<'a>(&self, glance: &'a Glance) -> Option<&'a [Page]> {
        let (roster, _) = self.whose.as_ref()?;
        glance
            .settings
            .as_ref()
            .filter(|(whose, _)| whose.eq_ignore_ascii_case(roster))
            .map(|(_, pages)| pages.as_slice())
    }

    /// Hydra's own pages, as they are now.
    fn own_pages(&self, context: &Context) -> Vec<Page> {
        let (names, problem) = &self.themes;
        let mut pages = context.sessions.own().pages(names, problem.as_deref());
        hydra_board::lookout::with_trigger_row(&mut pages, &context.sessions.highlights());
        pages
    }

    /// The list: Hydra's pages, `own`, then the character's.
    fn items(&self, own: &[Page], theirs: Option<&[Page]>) -> Vec<Item> {
        let mut items = vec![Item::Heading("Hydra".to_owned())];
        items.extend(
            own.iter()
                .map(|page| Item::Page(Pick::Hydra(page.id.clone()), page.title.clone())),
        );
        let Some((_, name)) = &self.whose else {
            items.push(Item::Page(Pick::Keys, "Keys".to_owned()));
            return items;
        };
        items.push(Item::Heading(name.clone()));
        match theirs {
            Some(pages) => items.extend(
                pages
                    .iter()
                    .map(|page| Item::Page(Pick::Theirs(page.id.clone()), page.title.clone())),
            ),
            None => items.push(Item::Waiting(if self.waiting() {
                "Reading...".to_owned()
            } else {
                "No answer".to_owned()
            })),
        }
        items.push(Item::Page(Pick::Keys, "Keys".to_owned()));
        items
    }

    /// Whether the character's pages are still looked for.
    fn waiting(&self) -> bool {
        !self.arrived && self.asked.is_some_and(|at| at.elapsed() < WAIT)
    }

    /// The page picked, and whether it is Hydra's own; none for the keys,
    /// or a page of the character's not come yet.
    fn page(&self, context: &Context, theirs: Option<&[Page]>) -> Option<(Page, bool)> {
        match &self.picked {
            Pick::Hydra(id) => self
                .own_pages(context)
                .into_iter()
                .find(|page| page.id == *id)
                .map(|page| (page, true)),
            Pick::Theirs(id) => theirs?
                .iter()
                .find(|page| page.id == *id)
                .map(|page| (page.clone(), false)),
            Pick::Keys => None,
        }
    }

    /// `pick` shown, the list keeping the keys.
    fn pick(&mut self, pick: Pick) {
        if pick != self.picked {
            self.picked = pick;
            self.form = Form::default();
        }
        self.in_form = false;
    }

    /// Into the page picked: the keys open their editor over this.
    fn enter(&mut self, context: &Context) -> Next {
        if self.picked == Pick::Keys {
            return Next::Open(Box::new(KeysEditor::new(self.seat, context)));
        }
        self.in_form = true;
        Next::Stay
    }

    /// `change` made: to Hydra's pages here (`own`), or asked of the
    /// binary for the character's.
    fn apply(&mut self, change: Change, own: bool, context: &Context) -> Next {
        if own {
            // The lookout's trigger is the highlights', not Hydra's own.
            let said = if change.key == hydra_board::lookout::TRIGGER_KEY {
                hydra_board::lookout::set_trigger(
                    &context.data,
                    &context.sessions.highlights(),
                    change.to.as_deref() == Some("on"),
                )
            } else {
                context
                    .sessions
                    .own()
                    .change(&change.key, change.to.as_deref())
            };
            if change.key.starts_with("web") {
                let web = context.sessions.own().web();
                context.sessions.want_web(web);
            }
            if change.key.contains("theme") {
                self.themes = themes(context);
            }
            self.said = Some(said.unwrap_or_else(|why| why));
            return Next::Stay;
        }
        let Some((roster, _)) = &self.whose else {
            return Next::Stay;
        };
        let change = Change {
            character: roster.clone(),
            ..change
        };
        context
            .sessions
            .ask(HubRequest::Change(change), &context.runtime);
        self.said = None;
        self.asked = Some(Instant::now());
        Next::Stay
    }

    /// The list of pages, `items`, drawn down the left of `area`, a line
    /// at its right: how wide it took.
    fn draw_list(&mut self, buf: &mut Buffer, area: Rect, items: &[Item], colors: &Colors) -> u16 {
        let widest = items
            .iter()
            .map(|item| match item {
                Item::Heading(text) | Item::Waiting(text) | Item::Page(_, text) => text.width() + 3,
            })
            .max()
            .unwrap_or(12);
        let list_width = u16::try_from(widest)
            .unwrap_or(u16::MAX)
            .clamp(12, (area.width / 3).max(12));
        let width = usize::from(list_width);
        self.list.clear();
        for (at, item) in items.iter().enumerate().take(usize::from(area.height)) {
            let y = area.y + u16::try_from(at).unwrap_or(0);
            match item {
                Item::Heading(text) => {
                    let style = colors.text(Token::Accent).add_modifier(Modifier::BOLD);
                    buf.set_stringn(area.x, y, text, width, style);
                }
                Item::Waiting(text) => {
                    buf.set_stringn(area.x, y, format!("  {text}"), width, colors.muted());
                }
                Item::Page(pick, title) => {
                    let style = match (*pick == self.picked, self.in_form) {
                        (true, false) => colors.chosen(),
                        (true, true) => colors.text(Token::Accent),
                        (false, _) => colors.canvas(),
                    };
                    if *pick == self.picked {
                        buf.set_style(Rect::new(area.x, y, list_width, 1), style);
                    }
                    buf.set_stringn(area.x, y, format!("  {title}"), width, style);
                    self.list.push((y, pick.clone()));
                }
            }
        }
        for y in area.y..area.y + area.height {
            buf.set_string(area.x + list_width, y, "│", colors.border(false));
        }
        list_width
    }

    /// What to say at the foot: what the last change did here, or the
    /// binary's answer to one asked of it.
    fn said(&self, glance: &Glance) -> Option<String> {
        self.said.clone().or_else(|| {
            self.asked
                .filter(|at| self.arrived && at.elapsed() < WAIT)
                .and(glance.said.clone())
        })
    }
}

/// The themes Hydra's Hub page offers, and why the one Hydra wears is not,
/// when it is not.
fn themes(context: &Context) -> (Vec<String>, Option<String>) {
    let themes = Themes::load(&context.data.join("themes"));
    let worn = context.sessions.own().theme().to_owned();
    (themes.names(), themes.outfit(&worn).err())
}

/// The picks among `items`, in order.
fn picks(items: &[Item]) -> Vec<Pick> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Page(pick, _) => Some(pick.clone()),
            Item::Heading(_) | Item::Waiting(_) => None,
        })
        .collect()
}

impl Overlay for Settings {
    fn title(&self) -> String {
        match &self.whose {
            Some((_, name)) => format!("Settings: Hydra and {name}"),
            None => "Settings".to_owned(),
        }
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        let glance = context.sessions.glance(Instant::now());
        let theirs = self.theirs(&glance);
        if self.in_form {
            let Some((page, own)) = self.page(context, theirs) else {
                self.in_form = false;
                return Next::Stay;
            };
            return match self.form.key(key, &page) {
                Did::Change(change) => self.apply(change, own, context),
                Did::Took => Next::Stay,
                Did::Not => {
                    if matches!(key.name.as_str(), "Escape" | "Tab") {
                        self.in_form = false;
                    }
                    Next::Stay
                }
            };
        }
        let picks = picks(&self.items(&self.own_pages(context), theirs));
        let last = picks.len().saturating_sub(1);
        let at = picks
            .iter()
            .position(|pick| *pick == self.picked)
            .unwrap_or(0);
        let to = match key.name.as_str() {
            "Escape" => return Next::Close,
            "Enter" | "NumpadEnter" | "Tab" | "ArrowRight" => return self.enter(context),
            "ArrowUp" => at.saturating_sub(1),
            "ArrowDown" => (at + 1).min(last),
            "Home" | "PageUp" => 0,
            "End" | "PageDown" => last,
            _ => return Next::Stay,
        };
        if let Some(pick) = picks.get(to) {
            self.pick(pick.clone());
        }
        Next::Stay
    }

    fn paste(&mut self, text: &str, context: &Context) -> Next {
        let glance = context.sessions.glance(Instant::now());
        if self.in_form
            && let Some((page, own)) = self.page(context, self.theirs(&glance))
            && let Did::Change(change) = self.form.paste(text, &page)
        {
            return self.apply(change, own, context);
        }
        Next::Stay
    }

    fn click(&mut self, col: u16, row: u16, context: &Context) -> Next {
        if col < self.form_at.x
            && let Some((_, pick)) = self.list.iter().find(|(y, _)| *y == row).cloned()
        {
            let again = pick == self.picked;
            self.pick(pick);
            return if again {
                self.enter(context)
            } else {
                Next::Stay
            };
        }
        let glance = context.sessions.glance(Instant::now());
        let Some((page, own)) = self.page(context, self.theirs(&glance)) else {
            return Next::Stay;
        };
        self.in_form = true;
        match self.form.click(col, row, &page) {
            Did::Change(change) => self.apply(change, own, context),
            Did::Took | Did::Not => Next::Stay,
        }
    }

    fn wheel(&mut self, up: bool) {
        if let Some(page) = &self.shown {
            self.in_form = true;
            self.form.wheel(up, page);
        }
    }

    fn size(&self) -> (u16, u16) {
        (90, 90)
    }

    fn due(&self) -> Option<Duration> {
        let since = self.asked?.elapsed();
        (self.waiting() || since < ANSWER).then_some(LOOK)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (context, colors, hits): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if area.height < 4 || area.width < 20 {
            return None;
        }
        let glance = context.sessions.glance(Instant::now());
        let theirs = self.theirs(&glance);
        // The board holds one character's pages at a time: another's asked
        // for since, by the windows, these are asked for again.
        if theirs.is_none()
            && self.arrived
            && let Some((roster, _)) = &self.whose
        {
            context
                .sessions
                .ask(HubRequest::Settings(roster.clone()), &context.runtime);
            self.arrived = false;
            self.asked = Some(Instant::now());
        }
        self.arrived |= theirs.is_some();
        let items = self.items(&self.own_pages(context), theirs);
        let picks = picks(&items);
        if !picks.contains(&self.picked) {
            self.pick(Pick::Hydra(hydra_board::own::PAGE.to_owned()));
        }
        let body = area.height - 1;
        let list_width = self.draw_list(
            buf,
            Rect::new(area.x, area.y, area.width, body),
            &items,
            colors,
        );
        let form_at = Rect::new(
            area.x + list_width + 2,
            area.y,
            area.width.saturating_sub(list_width + 2),
            body,
        );
        self.form_at = form_at;
        let page = self.page(context, theirs);
        self.shown = page.as_ref().map(|(page, _)| page.clone());
        let cursor = match (&page, &self.picked) {
            (Some((page, _)), _) => self.form.draw(buf, form_at, page, (colors, hits)),
            (None, Pick::Keys) => {
                let whose = match &self.whose {
                    Some((_, name)) => format!("{name}'s keys, its own over every character's"),
                    None => "Every character's keys".to_owned(),
                };
                say(buf, form_at, 0, &whose, colors, Token::Accent);
                say(buf, form_at, 1, "Enter opens them.", colors, Token::Muted);
                None
            }
            (None, _) => {
                let name = self.whose.as_ref().map_or("", |(_, name)| name.as_str());
                let text = if self.waiting() {
                    format!("Reading {name}'s settings...")
                } else {
                    format!("{name}'s settings did not come: Hydra did not answer.")
                };
                say(buf, form_at, 0, &text, colors, Token::Muted);
                None
            }
        };
        let hint = if self.in_form {
            "Escape or Tab: back to the pages"
        } else {
            "Up and Down: a page · Enter: into it · Escape closes"
        };
        let foot = self.said(&glance);
        let (text, token) = match &foot {
            Some(said) => (said.as_str(), Token::Hydra),
            None => (hint, Token::Muted),
        };
        say(buf, area, body, text, colors, token);
        if self.in_form { cursor } else { None }
    }
}

/// A context over a board of its own and the data folder `data`, for a
/// test.
#[cfg(test)]
#[must_use]
pub(crate) fn test_context(data: &std::path::Path) -> Context {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    let runtime = RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("a runtime")
    });
    Context {
        sessions: hydra_board::Sessions::default(),
        runtime: runtime.handle().clone(),
        data: data.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use hydra_board::Seat;
    use hydra_ui::settings::{Row, RowKind, Value};

    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-tui-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        dir
    }

    /// Over the hub, Hydra's Hub page is Hydra's own: a theme chosen on it
    /// is worn, and what it did said.
    #[test]
    fn the_window_page_is_changed_here() {
        let dir = folder("window");
        let context = test_context(&dir);
        let mut settings = Settings::new(None, &context);
        let mut buf = Buffer::empty(Rect::new(0, 0, 100, 30));
        let colors = Colors::default();
        settings.draw(
            &mut buf,
            Rect::new(0, 0, 100, 30),
            (&context, &colors, &mut Hits::default()),
        );
        let on = |settings: &mut Settings, name: &str| {
            let _ = settings.key(&Key::named(name), &context);
        };
        settings.pick(Pick::Hydra(hydra_board::own::HUB_PAGE.to_owned()));
        on(&mut settings, "Enter");
        assert!(settings.in_form);
        let theme = context
            .sessions
            .own()
            .pages(&settings.themes.0, None)
            .iter()
            .find(|page| page.id == hydra_board::own::HUB_PAGE)
            .expect("the hub page")
            .rows
            .iter()
            .position(|row| row.key == "theme")
            .expect("a theme row");
        for _ in 0..theme {
            on(&mut settings, "ArrowDown");
        }
        on(&mut settings, "ArrowRight");
        assert_eq!(context.sessions.own().theme(), "Light");
        assert_eq!(settings.said.as_deref(), Some("The theme is Light."));
        on(&mut settings, "Escape");
        assert!(!settings.in_form, "back to the list");
        settings.pick(Pick::Keys);
        let opened = settings.key(&Key::named("Enter"), &context);
        assert!(matches!(opened, Next::Open(_)), "the keys open over it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Over a character's screen, its pages are asked of the binary and
    /// listed once they come; a change to one is asked of the binary,
    /// named as the character's.
    #[test]
    fn a_characters_page_is_asked_of_the_binary() {
        let dir = folder("theirs");
        let context = test_context(&dir);
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        context.sessions.attach(seat);
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let kept = Arc::clone(&asked);
        context.sessions.control(Arc::new(
            move |request: HubRequest| -> std::pin::Pin<
                Box<dyn std::future::Future<Output = String> + Send>,
            > {
                kept.lock().expect("held").push(format!("{request:?}"));
                Box::pin(async { String::new() })
            },
        ));
        let mut settings = Settings::new(Some(1), &context);
        let page = Page {
            id: "general".to_owned(),
            title: "General".to_owned(),
            file: "ashryn.toml".to_owned(),
            takes: "at once".to_owned(),
            problem: None,
            rows: vec![Row {
                key: "lich".to_owned(),
                label: "Lich".to_owned(),
                help: "Run Lich behind it.".to_owned(),
                kind: RowKind::Toggle,
                value: Value::On(false),
                here: false,
                from: None,
                needs: None,
            }],
        };
        context
            .sessions
            .settings("GS3:Ashryn".to_owned(), vec![page]);
        let area = Rect::new(0, 0, 100, 30);
        let mut buf = Buffer::empty(area);
        let colors = Colors::default();
        settings.draw(&mut buf, area, (&context, &colors, &mut Hits::default()));
        assert!(settings.arrived);
        settings.pick(Pick::Theirs("general".to_owned()));
        for name in ["Enter", "Space"] {
            let _ = settings.key(&Key::named(name), &context);
        }
        assert_eq!(settings.picked, Pick::Theirs("general".to_owned()));
        let until = Instant::now() + Duration::from_secs(5);
        while asked.lock().expect("held").len() < 2 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let asked = asked.lock().expect("held").clone();
        assert!(
            asked
                .iter()
                .any(|asked| asked.contains("Settings(\"GS3:Ashryn\")")),
            "{asked:?}"
        );
        assert!(
            asked
                .iter()
                .any(|asked| asked.contains("character: \"GS3:Ashryn\"")
                    && asked.contains("key: \"lich\"")
                    && asked.contains("to: Some(\"on\")")),
            "{asked:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
