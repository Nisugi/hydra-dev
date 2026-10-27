//! The keys editor, over a terminal's screen: every key a macro set binds,
//! Hydra's own among them in set 0, each with what it does, whose file says
//! so, and Hydra's default. Opened over a character's screen it is that
//! character's keys, its own file over every character's; over the hub's,
//! every character's alone.
//!
//! On the list, Enter changes what the key marked does: commands sent, `\r`
//! between two and `s1.5` a wait; the input filled; or one of Hydra's
//! actions, Tab stepping between the three. `n` binds a new key, pressed
//! rather than named, and `m` moves the marked key's macro to another key
//! pressed; a key that types is refused, as the file refuses it, and Escape
//! stops the wait. Delete unbinds the key; `r` takes its line out of its
//! file, so what is beneath does again. `0` to `9` show a macro set. Over a
//! character, `g` moves a key between its own file and every character's,
//! and `s` uses the set shown over set 0; over the hub, `p` switches
//! whether the numpad sends its keys with `NumLock` on too.
//!
//! Each change is written at once ([`crate::keys::Files`]), and the keys
//! pressed next do it.

use hydra_board::binding::{self, Action, Macro};
use hydra_board::keys::{Chord, KeyChange, KeyRow, Place, SETS, Whose};
use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::Context;
use crate::edit::LineEdit;
use crate::hits::Hits;
use crate::keys::Files;
use crate::menu::{Done, Entry, Menu};
use crate::overlay::{Next, Overlay};
use crate::theme::Colors;
use crate::wire::{Key, Mods};

/// The keys editor opened over seat `seat`'s screen or the hub's.
#[must_use]
pub fn open(seat: Option<u32>, context: &Context) -> Next {
    Next::Instead(Box::new(KeysEditor::new(seat, context)))
}

/// What a key's macro is, as the editor offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Commands sent.
    Send,
    /// The input filled.
    Fill,
    /// One of Hydra's actions.
    Act,
}

impl Kind {
    /// What the player calls it.
    const fn label(self) -> &'static str {
        match self {
            Self::Send => "sends",
            Self::Fill => "fills the input with",
            Self::Act => "does",
        }
    }

    /// The kind after it, Tab's.
    const fn next(self) -> Self {
        match self {
            Self::Send => Self::Fill,
            Self::Fill => Self::Act,
            Self::Act => Self::Send,
        }
    }

    /// The macro of this kind holding `text`, as the player typed it.
    fn with(self, text: &str) -> Macro {
        match self {
            Self::Send | Self::Act => Macro::Send(binding::typed(text.trim())),
            Self::Fill => Macro::Fill(text.trim_start().to_owned()),
        }
    }
}

/// What the editor is doing.
#[derive(Debug)]
enum Doing {
    /// Showing the list.
    Looking,
    /// Waiting for a key pressed: a new one, or one to move this key's
    /// macro to.
    Waiting {
        /// The key whose macro moves.
        moving: Option<String>,
    },
    /// What a key does, typed.
    Typing {
        /// The key.
        key: String,
        /// Where the change goes.
        place: Place,
        /// Sent, or filling the input.
        kind: Kind,
        /// What is typed.
        line: LineEdit,
    },
    /// The action a key does, chosen.
    Choosing {
        /// The key.
        key: String,
        /// Where the change goes.
        place: Place,
        /// The actions.
        menu: Menu<Action>,
    },
}

/// What a key asked of the editor.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// Nothing to be made.
    Nothing,
    /// This change made.
    Change(KeyChange),
    /// The editor closed.
    Close,
}

/// The keys editor.
#[derive(Debug)]
pub struct KeysEditor {
    files: Files,
    /// The macro set shown.
    set: u8,
    /// The row marked.
    marked: usize,
    /// The first row in sight.
    top: usize,
    /// How many rows were in sight when last drawn.
    visible: usize,
    doing: Doing,
    /// Why a key was refused.
    note: Option<String>,
    /// What the last change did, or why not.
    said: Option<String>,
    /// Where each row was drawn last, for a click.
    drawn: Vec<(u16, usize)>,
}

impl KeysEditor {
    /// The keys of seat `seat`'s character, its own file over every
    /// character's; with none, every character's.
    #[must_use]
    pub fn new(seat: Option<u32>, context: &Context) -> Self {
        let seats = context.sessions.seats();
        let character = seat.and_then(|id| crate::seat::find(&seats, id));
        let files = Files::read(
            &context.data,
            character.map(|seat| (seat.instance.as_deref(), seat.name.as_str())),
        );
        Self::of(files)
    }

    /// The editor over `files`.
    fn of(files: Files) -> Self {
        Self {
            files,
            set: 0,
            marked: 0,
            top: 0,
            visible: 10,
            doing: Doing::Looking,
            note: None,
            said: None,
            drawn: Vec::new(),
        }
    }

    /// Whether the keys are a character's.
    fn character(&self) -> bool {
        self.files.name().is_some()
    }

    /// Where a change to `row` goes: its own file, or for Hydra's default,
    /// the character's on a character's keys.
    fn place(&self, row: Option<&KeyRow>) -> Place {
        let every = match row.and_then(|row| row.from) {
            Some(whose) => whose == Whose::Every,
            None => !self.character(),
        };
        Place {
            set: self.set,
            every,
        }
    }

    /// `key` pressed: what it asks.
    fn pressed(&mut self, key: &Key) -> Asked {
        match std::mem::replace(&mut self.doing, Doing::Looking) {
            Doing::Looking => self.looking(key),
            Doing::Waiting { moving } => self.waiting(key, moving),
            Doing::Typing {
                key: bound,
                place,
                kind,
                line,
            } => self.typing(key, (bound, place, kind), line),
            Doing::Choosing {
                key: bound,
                place,
                mut menu,
            } => {
                if key.name == "Tab" {
                    self.doing = Doing::Typing {
                        key: bound,
                        place,
                        kind: Kind::Send,
                        line: LineEdit::default(),
                    };
                    return Asked::Nothing;
                }
                match menu.key(key) {
                    Done::Chose(action) => Asked::Change(KeyChange::Bind {
                        key: bound,
                        does: Macro::Act(action),
                        was: None,
                        place,
                    }),
                    Done::Closed => Asked::Nothing,
                    Done::Open => {
                        self.doing = Doing::Choosing {
                            key: bound,
                            place,
                            menu,
                        };
                        Asked::Nothing
                    }
                }
            }
        }
    }

    /// A key on the list.
    fn looking(&mut self, key: &Key) -> Asked {
        let rows = self.files.rows(self.set);
        let last = rows.len().saturating_sub(1);
        let row = rows.get(self.marked.min(last));
        match key.name.as_str() {
            "Escape" => return Asked::Close,
            "ArrowUp" => self.marked = self.marked.saturating_sub(1),
            "ArrowDown" => self.marked = (self.marked + 1).min(last),
            "PageUp" => self.marked = self.marked.saturating_sub(self.visible.max(2) - 1),
            "PageDown" => self.marked = (self.marked + self.visible.max(2) - 1).min(last),
            "Home" => self.marked = 0,
            "End" => self.marked = last,
            "Enter" | "NumpadEnter" => {
                if let Some(row) = row {
                    self.edit(row);
                }
            }
            "Delete" | "Backspace" => return self.unbind(row),
            "Insert" => self.wait(None),
            _ => {
                let typed = key.text.filter(|_| !key.mods.commands());
                return self.letter(typed, row);
            }
        }
        Asked::Nothing
    }

    /// A letter typed on the list: what it does.
    fn letter(&mut self, typed: Option<char>, row: Option<&KeyRow>) -> Asked {
        match typed {
            Some('n' | 'N') => self.wait(None),
            Some('m' | 'M') => match row {
                Some(row) if row.does.is_some() => self.wait(Some(row.key.clone())),
                _ => self.note = Some("That key does nothing: n binds a new key.".to_owned()),
            },
            Some('r' | 'R') => match row {
                Some(row) if row.from.is_some() => {
                    return Asked::Change(KeyChange::Restore {
                        key: row.key.clone(),
                        place: self.place(Some(row)),
                    });
                }
                _ => self.note = Some("That key is Hydra's own: nothing to restore.".to_owned()),
            },
            Some('g' | 'G') if self.character() => match row {
                Some(row) if row.from.is_some() => {
                    if let Some(does) = row.does.clone() {
                        return Asked::Change(KeyChange::Share {
                            key: row.key.clone(),
                            does,
                            set: self.set,
                            every: row.from != Some(Whose::Every),
                        });
                    }
                    self.note = Some("That key does nothing to share.".to_owned());
                }
                _ => {
                    self.note = Some(
                        "That key is Hydra's own: change it first, and it is this character's."
                            .to_owned(),
                    );
                }
            },
            Some('s' | 'S') if self.character() => {
                return Asked::Change(KeyChange::Choose(self.set));
            }
            Some('p' | 'P') if !self.character() => {
                return Asked::Change(KeyChange::NumpadAlways(!self.files.every.numpad_always()));
            }
            Some(digit @ '0'..='9') => {
                let set = u8::try_from(u32::from(digit) - u32::from('0')).unwrap_or(0);
                if set < SETS {
                    self.set = set;
                    self.marked = 0;
                    self.top = 0;
                }
            }
            _ => {}
        }
        Asked::Nothing
    }

    /// Wait for a key pressed: a new one, or one for `moving`'s macro.
    fn wait(&mut self, moving: Option<String>) {
        self.note = None;
        self.said = None;
        self.doing = Doing::Waiting { moving };
    }

    /// `row`'s key unbound.
    fn unbind(&mut self, row: Option<&KeyRow>) -> Asked {
        match row {
            Some(row) if row.does.is_some() => Asked::Change(KeyChange::Unbind {
                key: row.key.clone(),
                place: self.place(Some(row)),
            }),
            _ => {
                self.note = Some("That key does nothing already.".to_owned());
                Asked::Nothing
            }
        }
    }

    /// What `row`'s key does, to be changed: its text typed, or its action
    /// chosen.
    fn edit(&mut self, row: &KeyRow) {
        let place = self.place(Some(row));
        let key = row.key.clone();
        self.doing = match &row.does {
            Some(Macro::Act(action)) => {
                let mut menu = actions(&key);
                menu.marked = Action::ALL.iter().position(|each| each == action);
                Doing::Choosing { key, place, menu }
            }
            Some(Macro::Fill(text)) => Doing::Typing {
                key,
                place,
                kind: Kind::Fill,
                line: LineEdit::of(text),
            },
            Some(Macro::Hotbar { bar, .. }) => {
                self.note = Some(format!(
                    "{key} presses a button of {bar}: change it on the hotbar."
                ));
                Doing::Looking
            }
            Some(Macro::Run(name)) => {
                self.note = Some(format!(
                    "{key} runs the macro {name}: change it in the windows' macro editor."
                ));
                Doing::Looking
            }
            Some(Macro::Send(text)) => Doing::Typing {
                key,
                place,
                kind: Kind::Send,
                line: LineEdit::of(&binding::shown(text)),
            },
            None => Doing::Typing {
                key,
                place,
                kind: Kind::Send,
                line: LineEdit::default(),
            },
        };
    }

    /// A key pressed while one is waited for: a new key's macro typed
    /// next, or the moving key's macro moved to it.
    fn waiting(&mut self, key: &Key, moving: Option<String>) -> Asked {
        if key.name == "Escape" && key.mods == Mods::default() {
            self.note = None;
            return Asked::Nothing;
        }
        let pressed = Chord::new(&key.name, key.mods.0);
        let chord = match pressed.refused() {
            Some(why) => Err(why),
            None => Chord::parse(&pressed.written()),
        };
        let chord = match chord {
            Ok(chord) => chord,
            Err(why) => {
                self.note = Some(why);
                self.doing = Doing::Waiting { moving };
                return Asked::Nothing;
            }
        };
        let written = chord.written();
        let rows = self.files.rows(self.set);
        let taken = rows
            .iter()
            .position(|row| row.key == written && row.does.is_some());
        match (moving, taken) {
            (Some(from), _) if from == written => {
                self.note = None;
                Asked::Nothing
            }
            (Some(_), Some(at)) => {
                self.note = Some(format!("{written} already {}.", said(&rows[at])));
                Asked::Nothing
            }
            (None, Some(at)) => {
                self.marked = at;
                self.note = Some(format!(
                    "{written} already {}: change what it does.",
                    said(&rows[at])
                ));
                self.edit(&rows[at]);
                Asked::Nothing
            }
            (None, None) => {
                self.note = None;
                self.doing = Doing::Typing {
                    key: written,
                    place: self.place(None),
                    kind: Kind::Send,
                    line: LineEdit::default(),
                };
                Asked::Nothing
            }
            (Some(from), None) => {
                let Some(row) = rows.iter().find(|row| row.key == from) else {
                    return Asked::Nothing;
                };
                let Some(does) = row.does.clone() else {
                    return Asked::Nothing;
                };
                self.note = None;
                Asked::Change(KeyChange::Bind {
                    key: written,
                    does,
                    was: Some(from),
                    place: self.place(Some(row)),
                })
            }
        }
    }

    /// A key while what `bound` does is typed: Enter binds it, Tab steps
    /// to the next kind, Escape stops, the rest edit it.
    fn typing(
        &mut self,
        key: &Key,
        (bound, place, kind): (String, Place, Kind),
        mut line: LineEdit,
    ) -> Asked {
        match key.name.as_str() {
            "Escape" => {
                self.note = None;
                Asked::Nothing
            }
            "Tab" => {
                self.doing = match kind.next() {
                    Kind::Act => Doing::Choosing {
                        menu: actions(&bound),
                        key: bound,
                        place,
                    },
                    next => Doing::Typing {
                        key: bound,
                        place,
                        kind: next,
                        line,
                    },
                };
                Asked::Nothing
            }
            "Enter" | "NumpadEnter" => {
                let text = line.text().to_owned();
                let does = kind.with(&text);
                let refused = if text.trim().is_empty() {
                    Some(format!("{bound} does something: Delete unbinds it."))
                } else {
                    does.check().err().map(|why| format!("{bound}: {why}."))
                };
                if let Some(why) = refused {
                    self.note = Some(why);
                    self.doing = Doing::Typing {
                        key: bound,
                        place,
                        kind,
                        line,
                    };
                    return Asked::Nothing;
                }
                self.note = None;
                let same = self
                    .files
                    .rows(self.set)
                    .iter()
                    .any(|row| row.key == bound && row.does.as_ref() == Some(&does));
                if same {
                    return Asked::Nothing;
                }
                Asked::Change(KeyChange::Bind {
                    key: bound,
                    does,
                    was: None,
                    place,
                })
            }
            _ => {
                line.key(key);
                self.doing = Doing::Typing {
                    key: bound,
                    place,
                    kind,
                    line,
                };
                Asked::Nothing
            }
        }
    }

    /// What was asked, done: a change made to its file, and what it did
    /// said.
    fn made(&mut self, asked: Asked) -> Next {
        match asked {
            Asked::Nothing => Next::Stay,
            Asked::Close => Next::Close,
            Asked::Change(change) => {
                self.said = Some(self.files.change(&change).unwrap_or_else(|why| why));
                let last = self.files.rows(self.set).len().saturating_sub(1);
                self.marked = self.marked.min(last);
                Next::Stay
            }
        }
    }

    /// The editor's heading: whose keys, which set.
    fn heading(&self) -> String {
        let set = if self.set == 0 {
            "set 0, always in use".to_owned()
        } else {
            format!("set {}", self.set)
        };
        if let (Some(name), Some(mine)) = (self.files.name(), self.files.mine()) {
            let using = match mine.chosen {
                0 => String::new(),
                chosen => format!("; set {chosen} in use over set 0"),
            };
            return format!("{name}'s own keys over every character's: {set}{using}");
        }
        let numpad = if self.files.every.numpad_always() {
            "; the numpad sends its keys with NumLock on too"
        } else {
            ""
        };
        format!("Every character's keys: {set}{numpad}")
    }

    /// How the list is changed, in a line.
    fn hint(&self) -> String {
        let mut hint =
            "Enter: what it does · n: a new key · m: move · Del: unbind · r: restore · 0-9: set"
                .to_owned();
        if self.character() {
            hint.push_str(" · g: own or everyone's · s: use this set");
        } else {
            hint.push_str(" · p: numpad with NumLock");
        }
        hint
    }

    /// The rows drawn in `area`, scrolled so the marked one shows.
    fn draw_rows(&mut self, buf: &mut Buffer, area: Rect, rows: &[KeyRow], colors: &Colors) {
        self.drawn.clear();
        self.visible = usize::from(area.height).max(1);
        if self.marked < self.top {
            self.top = self.marked;
        } else if self.marked >= self.top + self.visible {
            self.top = self.marked + 1 - self.visible;
        }
        let widths = columns(area.width);
        let character = self.character();
        for (row_y, (at, row)) in rows
            .iter()
            .enumerate()
            .skip(self.top)
            .take(self.visible)
            .enumerate()
        {
            let y = area.y + u16::try_from(row_y).unwrap_or(0);
            self.drawn.push((y, at));
            let marked = at == self.marked;
            let base = if marked {
                colors.chosen()
            } else {
                colors.canvas()
            };
            if marked {
                buf.set_style(Rect::new(area.x, y, area.width, 1), base);
            }
            let muted = if marked { base } else { colors.muted() };
            let cells = [
                (format!(" {}", row.key), base.add_modifier(Modifier::BOLD)),
                (said(row), if row.does.is_some() { base } else { muted }),
                (whose(row, character).to_owned(), muted),
                (
                    row.default
                        .as_ref()
                        .map_or_else(|| "—".to_owned(), Macro::said),
                    muted,
                ),
            ];
            let mut x = area.x;
            for ((text, style), width) in cells.into_iter().zip(widths) {
                buf.set_stringn(x, y, text, usize::from(width.saturating_sub(1)), style);
                x += width;
            }
        }
    }

    /// The line where a key is waited for or its macro typed: where the
    /// cursor goes, while it is typed.
    fn doing_line(
        &self,
        buf: &mut Buffer,
        area: Rect,
        y: u16,
        colors: &Colors,
    ) -> Option<(u16, u16)> {
        let prompt = colors.text(Token::Accent);
        match &self.doing {
            Doing::Waiting { moving: None } => {
                put(
                    buf,
                    area,
                    y,
                    "Press the key to bind (Escape stops)...",
                    prompt,
                );
                None
            }
            Doing::Waiting { moving: Some(from) } => {
                let text = format!("Press the key to move {from}'s macro to (Escape stops)...");
                put(buf, area, y, &text, prompt);
                None
            }
            Doing::Typing {
                key, kind, line, ..
            } => {
                let label = format!("{key} {}: ", kind.label());
                let took = u16::try_from(unicode_width::UnicodeWidthStr::width(label.as_str()))
                    .unwrap_or(area.width)
                    .min(area.width);
                put(buf, area, y, &label, prompt);
                let width = area.width - took;
                let field = colors.text(Token::Text).bg(colors.color(Token::Inset));
                let x = area.x + took;
                buf.set_style(Rect::new(x, area.y + y, width, 1), field);
                let (text, col) = line.shown(usize::from(width.saturating_sub(1)));
                buf.set_stringn(x, area.y + y, &text, usize::from(width), field);
                Some((x + u16::try_from(col).unwrap_or(0), area.y + y))
            }
            Doing::Looking | Doing::Choosing { .. } => None,
        }
    }
}

/// The actions to choose among, for `key`.
fn actions(key: &str) -> Menu<Action> {
    let entries = Action::ALL
        .into_iter()
        .map(|action| Entry::new(action.label(), action))
        .collect();
    Menu::new(format!("{key} does"), entries, None)
}

/// What `row`'s key does, for the player.
fn said(row: &KeyRow) -> String {
    row.does
        .as_ref()
        .map_or_else(|| "does nothing".to_owned(), Macro::said)
}

/// Whose `row`'s key is, in a word: on a character's keys (`character`),
/// its own or everyone's; else Hydra's, the player's own, or Hydra's
/// changed.
fn whose(row: &KeyRow, character: bool) -> &'static str {
    match (&row.does, row.from) {
        (None, _) => "unbound",
        (Some(_), None) => "Hydra's",
        (Some(_), Some(Whose::Character)) => "own",
        (Some(_), Some(Whose::Every)) if character => "everyone's",
        (Some(does), Some(Whose::Every)) => match &row.default {
            None => "yours",
            Some(default) if default == does => "Hydra's",
            Some(_) => "changed",
        },
    }
}

/// The columns' widths in `width`: the key, what it does, whose, and
/// Hydra's default.
fn columns(width: u16) -> [u16; 4] {
    let key = 18.min(width / 4);
    let whose = 12.min(width / 6);
    let default = (width / 4).min(32);
    let does = width.saturating_sub(key + whose + default);
    [key, does, whose, default]
}

/// `text` on line `y` of `area`, cut at its edge.
fn put(buf: &mut Buffer, area: Rect, y: u16, text: &str, style: Style) {
    if y < area.height {
        buf.set_stringn(area.x, area.y + y, text, usize::from(area.width), style);
    }
}

impl Overlay for KeysEditor {
    fn title(&self) -> String {
        match self.files.name() {
            Some(name) => format!("Keys: {name}'s"),
            None => "Keys: every character's".to_owned(),
        }
    }

    fn key(&mut self, key: &Key, _context: &Context) -> Next {
        let asked = self.pressed(key);
        self.made(asked)
    }

    fn paste(&mut self, text: &str, _context: &Context) -> Next {
        if let Doing::Typing { line, .. } = &mut self.doing {
            line.insert(text);
        }
        Next::Stay
    }

    fn click(&mut self, col: u16, row: u16, context: &Context) -> Next {
        if let Doing::Choosing { menu, .. } = &mut self.doing {
            return match menu.click(col, row) {
                Done::Chose(action) => {
                    let Doing::Choosing { key, place, .. } =
                        std::mem::replace(&mut self.doing, Doing::Looking)
                    else {
                        return Next::Stay;
                    };
                    self.made(Asked::Change(KeyChange::Bind {
                        key,
                        does: Macro::Act(action),
                        was: None,
                        place,
                    }))
                }
                Done::Closed => {
                    self.doing = Doing::Looking;
                    Next::Stay
                }
                Done::Open => Next::Stay,
            };
        }
        if !matches!(self.doing, Doing::Looking) {
            return Next::Stay;
        }
        match self.drawn.iter().find(|(y, _)| *y == row) {
            Some(&(_, at)) if at == self.marked => self.key(&Key::named("Enter"), context),
            Some(&(_, at)) => {
                self.marked = at;
                Next::Stay
            }
            None => Next::Stay,
        }
    }

    fn wheel(&mut self, up: bool) {
        if matches!(self.doing, Doing::Looking) {
            let last = self.files.rows(self.set).len().saturating_sub(1);
            self.marked = if up {
                self.marked.saturating_sub(3)
            } else {
                (self.marked + 3).min(last)
            };
        }
    }

    fn size(&self) -> (u16, u16) {
        (90, 90)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, hits): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if area.height < 6 {
            return None;
        }
        put(buf, area, 0, &self.heading(), colors.text(Token::Accent));
        put(buf, area, 1, &self.hint(), colors.text(Token::Link));
        let widths = columns(area.width);
        let mut x = area.x;
        for (heading, width) in [" Key", "What it does", "Whose", "Hydra's default"]
            .into_iter()
            .zip(widths)
        {
            buf.set_stringn(
                x,
                area.y + 2,
                heading,
                usize::from(width.saturating_sub(1)),
                colors.muted().add_modifier(Modifier::BOLD),
            );
            x += width;
        }
        let rows = self.files.rows(self.set);
        self.marked = self.marked.min(rows.len().saturating_sub(1));
        let rows_at = Rect::new(area.x, area.y + 3, area.width, area.height - 5);
        self.draw_rows(buf, rows_at, &rows, colors);
        let cursor = self.doing_line(buf, area, area.height - 2, colors);
        let wrong = self.files.wrong();
        let (last, style) = match (&self.note, &self.said, wrong.first()) {
            (Some(note), _, _) => (note.clone(), colors.text(Token::Wrong)),
            (None, Some(said), _) => (said.clone(), colors.text(Token::Hydra)),
            (None, None, Some(wrong)) => (wrong.clone(), colors.text(Token::Wrong)),
            (None, None, None) => match &self.doing {
                Doing::Typing { .. } => (
                    "Enter binds · Tab: send, fill or an action · Escape stops · \\r between \
                     commands, s1.5 waits"
                        .to_owned(),
                    colors.muted(),
                ),
                _ => (String::new(), colors.muted()),
            },
        };
        put(buf, area, area.height - 1, &last, style);
        if let Doing::Choosing { menu, .. } = &mut self.doing {
            menu.draw(buf, area, colors, hits);
            return None;
        }
        cursor
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hydra-tui-keys-editor-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("layouts")).expect("made");
        dir
    }

    fn press(editor: &mut KeysEditor, keys: &[Key]) -> Asked {
        let mut asked = Asked::Nothing;
        for key in keys {
            asked = editor.pressed(key);
        }
        asked
    }

    fn typing(text: &str) -> Vec<Key> {
        text.chars().map(Key::typing).collect()
    }

    fn ctrl(name: &str) -> Key {
        Key {
            name: name.to_owned(),
            text: None,
            mods: Mods(Mods::CTRL),
        }
    }

    const EVERY: Place = Place {
        set: 0,
        every: true,
    };

    /// A new key is pressed, a key that types refused on the way, and what
    /// it sends typed: the binding asked, in every character's file.
    #[test]
    fn a_new_key_is_pressed_and_bound() {
        let dir = folder("new");
        let mut editor = KeysEditor::of(Files::read(&dir, None));
        assert_eq!(
            press(&mut editor, &[Key::typing('n'), Key::typing('a')]),
            Asked::Nothing
        );
        assert!(
            editor
                .note
                .as_deref()
                .is_some_and(|note| note.contains("types"))
        );
        assert!(
            matches!(editor.doing, Doing::Waiting { .. }),
            "still waiting"
        );
        let mut keys = vec![Key::named("F5")];
        keys.extend(typing("stance off\\rlook"));
        keys.push(Key::named("Enter"));
        assert_eq!(
            press(&mut editor, &keys),
            Asked::Change(KeyChange::Bind {
                key: "F5".to_owned(),
                does: Macro::Send("stance off\rlook".to_owned()),
                was: None,
                place: EVERY,
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Enter on a bound key edits what it does; Tab makes it an action,
    /// chosen from the list; Delete unbinds it; `m` moves it.
    #[test]
    fn a_bound_key_is_changed_unbound_and_moved() {
        let dir = folder("bound");
        let mut editor = KeysEditor::of(Files::read(&dir, None));
        let rows = editor.files.rows(0);
        editor.marked = rows
            .iter()
            .position(|row| row.key == "Numpad8")
            .expect("Hydra binds it");
        let mut keys = vec![Key::named("Enter"), ctrl("KeyU")];
        keys.extend(typing("peer north"));
        keys.push(Key::named("Enter"));
        assert_eq!(
            press(&mut editor, &keys),
            Asked::Change(KeyChange::Bind {
                key: "Numpad8".to_owned(),
                does: Macro::Send("peer north".to_owned()),
                was: None,
                place: EVERY,
            })
        );
        let keys = [
            Key::named("Enter"),
            Key::named("Tab"),
            Key::named("Tab"),
            Key::named("ArrowDown"),
            Key::named("Enter"),
        ];
        assert_eq!(
            press(&mut editor, &keys),
            Asked::Change(KeyChange::Bind {
                key: "Numpad8".to_owned(),
                does: Macro::Act(Action::ALL[1]),
                was: None,
                place: EVERY,
            })
        );
        assert_eq!(
            press(&mut editor, &[Key::named("Delete")]),
            Asked::Change(KeyChange::Unbind {
                key: "Numpad8".to_owned(),
                place: EVERY,
            })
        );
        assert_eq!(
            press(&mut editor, &[Key::typing('m'), Key::named("F6")]),
            Asked::Change(KeyChange::Bind {
                key: "F6".to_owned(),
                does: Macro::Send("north".to_owned()),
                was: Some("Numpad8".to_owned()),
                place: EVERY,
            })
        );
        assert_eq!(press(&mut editor, &[Key::named("Escape")]), Asked::Close);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Over a character, a new key is its own; a change made is written,
    /// and the list shows it.
    #[test]
    fn a_characters_key_is_its_own_and_written() {
        let dir = folder("own");
        let mut editor = KeysEditor::of(Files::read(&dir, Some((None, "Ashryn"))));
        let mut keys = vec![Key::typing('n'), Key::named("F7")];
        keys.extend(typing("hide"));
        keys.push(Key::named("Enter"));
        let Asked::Change(change) = press(&mut editor, &keys) else {
            panic!("a change");
        };
        assert_eq!(
            change,
            KeyChange::Bind {
                key: "F7".to_owned(),
                does: Macro::Send("hide".to_owned()),
                was: None,
                place: Place {
                    set: 0,
                    every: false
                },
            }
        );
        let context = crate::editors::settings::test_context(&dir);
        let mut editor = KeysEditor::of(Files::read(&dir, Some((None, "Ashryn"))));
        for key in &keys {
            let _ = Overlay::key(&mut editor, key, &context);
        }
        assert_eq!(
            editor.said.as_deref(),
            Some("Ashryn's keys: F7 sends `hide`.")
        );
        let row = editor
            .files
            .rows(0)
            .into_iter()
            .find(|row| row.key == "F7")
            .expect("listed");
        assert_eq!(whose(&row, true), "own");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
