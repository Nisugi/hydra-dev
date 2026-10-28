//! The highlights editor, over a terminal's screen: every highlight listed
//! with its category and what it looks for, narrowed by a filter, and one
//! in a form to change, or a new one. A change is made at once to every
//! story's highlights and to the file with the next batch of saves, as the
//! windows' editor makes it; one refused says why.
//!
//! In the list the arrows choose; Enter opens the one chosen in the form;
//! `n` begins a new one; Space switches it on or off, `c` its whole
//! category; Delete takes it away once `y` says so; `/` types a filter,
//! which Enter or Escape leaves.
//!
//! In the form the arrows, Tab and Shift+Tab go between the rows; a row of
//! words is typed into; Space or the left and right arrows switch a switch
//! or turn a choice; Enter or Ctrl+S saves; Escape goes back to the list,
//! what was not saved let go. What the form does not show of a highlight --
//! what it sends, the condition it acts under, its timer, flag, status,
//! and the rest -- is kept as it was.

use hydra_ui::highlight::{HighlightFile, Rule, Say};
use hydra_ui::theme::{Token, parse_hex};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use crate::Context;
use crate::edit::{Edited, LineEdit};
use crate::hits::Hits;
use crate::overlay::{Next, Overlay, say};
use crate::text::{Piece, draw_row};
use crate::theme::{Colors, rgb};
use crate::wire::{Key, Mods};

/// The highlights editor opened over seat `seat`'s screen or the hub's:
/// the highlights are every character's, each saying whose it is.
#[must_use]
pub fn open(_seat: Option<u32>, _context: &Context) -> Next {
    Next::Instead(Box::new(Editor::default()))
}

/// The columns a row's label takes in the form.
const LABEL: usize = 24;

/// What a banner or a notification says, as the form turns it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Says {
    #[default]
    Nothing,
    Line,
    Words,
}

impl Says {
    const ALL: [Self; 3] = [Self::Nothing, Self::Line, Self::Words];

    const fn name(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Line => "the line",
            Self::Words => "its own words",
        }
    }

    /// The next choice (`forward`) or the one before.
    fn turned(self, forward: bool) -> Self {
        let at = Self::ALL.iter().position(|says| *says == self).unwrap_or(0);
        let count = Self::ALL.len();
        Self::ALL[if forward {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        }]
    }

    /// `say` as the form turns it, and its words.
    fn of(say: Option<&Say>) -> (Self, String) {
        match say {
            None | Some(Say::Line(false)) => (Self::Nothing, String::new()),
            Some(Say::Line(true)) => (Self::Line, String::new()),
            Some(Say::Words(words)) => (Self::Words, words.clone()),
        }
    }

    /// As the file keeps it, with `words`: its own words with none given
    /// are the line.
    fn say(self, words: &str) -> Option<Say> {
        match self {
            Self::Nothing => None,
            Self::Line => Some(Say::Line(true)),
            Self::Words if words.trim().is_empty() => Some(Say::Line(true)),
            Self::Words => Some(Say::Words(words.trim().to_owned())),
        }
    }
}

/// A row of the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Name,
    Category,
    Find,
    Pattern,
    WholeWord,
    CaseSensitive,
    Color,
    Background,
    Line,
    Squelch,
    Substitute,
    Redirect,
    Copy,
    Sound,
    Volume,
    Alert,
    AlertWords,
    Notify,
    NotifyWords,
    Characters,
    Off,
}

impl Row {
    /// Every row, in the form's order.
    const ALL: [Self; 21] = [
        Self::Name,
        Self::Category,
        Self::Find,
        Self::Pattern,
        Self::WholeWord,
        Self::CaseSensitive,
        Self::Color,
        Self::Background,
        Self::Line,
        Self::Squelch,
        Self::Substitute,
        Self::Redirect,
        Self::Copy,
        Self::Sound,
        Self::Volume,
        Self::Alert,
        Self::AlertWords,
        Self::Notify,
        Self::NotifyWords,
        Self::Characters,
        Self::Off,
    ];

    /// What the form calls it.
    const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Category => "Category",
            Self::Find => "Looks for",
            Self::Pattern => "A pattern, not words",
            Self::WholeWord => "Whole words only",
            Self::CaseSensitive => "Capitals count",
            Self::Color => "Colour (#rrggbb)",
            Self::Background => "Ground (#rrggbb)",
            Self::Line => "Paints the whole line",
            Self::Squelch => "Hides the line",
            Self::Substitute => "Written instead",
            Self::Redirect => "Sent to the stream",
            Self::Copy => "Kept here as well",
            Self::Sound => "Sound (a file's name)",
            Self::Volume => "Sound's loudness",
            Self::Alert => "Banner",
            Self::AlertWords => "Banner's words",
            Self::Notify => "Notification",
            Self::NotifyWords => "Notification's words",
            Self::Characters => "Whose (names, commas)",
            Self::Off => "Switched off",
        }
    }
}

/// A row's value, to change.
enum Cell<'a> {
    Text(&'a mut LineEdit),
    Switch(&'a mut bool),
    Choice(&'a mut Says),
    Percent(&'a mut u8),
}

/// One highlight as the form edits it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch is one of the highlight's, as the file keeps it"
)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Draft {
    name: LineEdit,
    category: LineEdit,
    find: LineEdit,
    pattern: bool,
    whole_word: bool,
    case_sensitive: bool,
    color: LineEdit,
    background: LineEdit,
    line: bool,
    squelch: bool,
    substitute: LineEdit,
    redirect: LineEdit,
    copy: bool,
    sound: LineEdit,
    /// How loud the sound plays, a percent.
    volume: u8,
    alert: Says,
    alert_words: LineEdit,
    notify: Says,
    notify_words: LineEdit,
    characters: LineEdit,
    off: bool,
}

impl Draft {
    /// The highlight `rule`, called `name`, in the form.
    fn of(name: &str, rule: &Rule) -> Self {
        let text = |text: Option<&String>| LineEdit::of(text.map_or("", String::as_str));
        let (find, pattern) = match (&rule.regex, &rule.text) {
            (Some(regex), _) => (regex.as_str(), true),
            (None, text) => (text.as_deref().unwrap_or_default(), false),
        };
        let (alert, alert_words) = Says::of(rule.alert.as_ref());
        let (notify, notify_words) = Says::of(rule.notify.as_ref());
        Self {
            name: LineEdit::of(name),
            category: LineEdit::of(&rule.category),
            find: LineEdit::of(find),
            pattern,
            whole_word: rule.whole_word,
            case_sensitive: rule.case_sensitive,
            color: text(rule.color.as_ref()),
            background: text(rule.background.as_ref()),
            line: rule.line,
            squelch: rule.squelch,
            substitute: text(rule.substitute.as_ref()),
            redirect: text(rule.redirect.as_ref()),
            copy: rule.copy,
            sound: text(rule.sound.as_ref()),
            volume: rule.volume.unwrap_or(100).min(100),
            alert,
            alert_words: LineEdit::of(&alert_words),
            notify,
            notify_words: LineEdit::of(&notify_words),
            characters: LineEdit::of(&rule.characters.join(", ")),
            off: rule.off,
        }
    }

    /// `rule` with what the form edits of it as this says.
    fn rule(&self, mut rule: Rule) -> Rule {
        let given = |edit: &LineEdit| {
            let text = edit.text().trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        rule.category = given(&self.category).unwrap_or_else(|| "General".to_owned());
        // What it looks for is kept as typed: a space at either end may be
        // what it looks for.
        let find = (!self.find.is_empty()).then(|| self.find.text().to_owned());
        (rule.text, rule.regex) = if self.pattern {
            (None, find)
        } else {
            (find, None)
        };
        rule.case_sensitive = self.case_sensitive;
        rule.whole_word = self.whole_word;
        rule.color = given(&self.color);
        rule.background = given(&self.background);
        rule.line = self.line;
        rule.squelch = self.squelch;
        rule.substitute = (!self.substitute.is_empty()).then(|| self.substitute.text().to_owned());
        rule.redirect = given(&self.redirect);
        rule.copy = self.copy;
        rule.sound = given(&self.sound);
        rule.volume = (self.volume != 100).then_some(self.volume);
        rule.alert = self.alert.say(self.alert_words.text());
        rule.notify = self.notify.say(self.notify_words.text());
        rule.characters = self
            .characters
            .text()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        rule.off = self.off;
        rule
    }

    /// Row `row`'s value.
    const fn cell(&mut self, row: Row) -> Cell<'_> {
        match row {
            Row::Name => Cell::Text(&mut self.name),
            Row::Category => Cell::Text(&mut self.category),
            Row::Find => Cell::Text(&mut self.find),
            Row::Pattern => Cell::Switch(&mut self.pattern),
            Row::WholeWord => Cell::Switch(&mut self.whole_word),
            Row::CaseSensitive => Cell::Switch(&mut self.case_sensitive),
            Row::Color => Cell::Text(&mut self.color),
            Row::Background => Cell::Text(&mut self.background),
            Row::Line => Cell::Switch(&mut self.line),
            Row::Squelch => Cell::Switch(&mut self.squelch),
            Row::Substitute => Cell::Text(&mut self.substitute),
            Row::Redirect => Cell::Text(&mut self.redirect),
            Row::Copy => Cell::Switch(&mut self.copy),
            Row::Sound => Cell::Text(&mut self.sound),
            Row::Volume => Cell::Percent(&mut self.volume),
            Row::Alert => Cell::Choice(&mut self.alert),
            Row::AlertWords => Cell::Text(&mut self.alert_words),
            Row::Notify => Cell::Choice(&mut self.notify),
            Row::NotifyWords => Cell::Text(&mut self.notify_words),
            Row::Characters => Cell::Text(&mut self.characters),
            Row::Off => Cell::Switch(&mut self.off),
        }
    }
}

/// The highlight in the form.
#[derive(Clone, Debug, PartialEq)]
struct Form {
    /// Its name as the file keeps it; `None` for a new one.
    was: Option<String>,
    /// The highlight as it was: what the form does not show is kept from
    /// it.
    base: Rule,
    draft: Draft,
    /// The row chosen.
    at: usize,
}

impl Form {
    /// The highlight `rule`, kept as `name`, in the form; or a new one.
    fn of(named: Option<(&str, &Rule)>) -> Self {
        let (was, base) = named.map_or_else(
            || (None, Rule::default()),
            |(name, rule)| (Some(name.to_owned()), rule.clone()),
        );
        Self {
            draft: Draft::of(was.as_deref().unwrap_or_default(), &base),
            was,
            base,
            at: 0,
        }
    }

    /// `key` done to the row chosen.
    fn edit(&mut self, key: &Key) {
        let space = key.name == "Space" || key.text == Some(' ');
        let turn = match key.name.as_str() {
            "ArrowRight" => Some(true),
            "ArrowLeft" => Some(false),
            _ => space.then_some(true),
        };
        match self.draft.cell(Row::ALL[self.at]) {
            Cell::Text(line) => {
                line.key(key);
            }
            Cell::Switch(on) => {
                if turn.is_some() {
                    *on = !*on;
                }
            }
            Cell::Choice(says) => {
                if let Some(forward) = turn {
                    *says = says.turned(forward);
                }
            }
            // By fives; Space, which turns a switch, steps up.
            Cell::Percent(volume) => match turn {
                Some(true) => *volume = volume.saturating_add(5).min(100),
                Some(false) => *volume = volume.saturating_sub(5),
                None => {}
            },
        }
    }
}

/// Whether the highlight `name` shows under `filter`, lower case: its
/// name, category or what it looks for holds it.
fn shows(name: &str, rule: &Rule, filter: &str) -> bool {
    filter.is_empty()
        || [
            Some(name),
            Some(rule.category.as_str()),
            rule.text.as_deref(),
            rule.regex.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|said| said.to_lowercase().contains(filter))
}

/// The highlights of `file` that show under `filter`, by category and then
/// name, whatever their case.
fn listed(file: &HighlightFile, filter: &str) -> Vec<(String, Rule)> {
    let filter = filter.trim().to_lowercase();
    let mut rows: Vec<(String, Rule)> = file
        .rules
        .iter()
        .filter(|(name, rule)| shows(name, rule, &filter))
        .map(|(name, rule)| (name.clone(), rule.clone()))
        .collect();
    rows.sort_by_cached_key(|(name, rule)| (rule.category.to_lowercase(), name.to_lowercase()));
    rows
}

/// The highlights editor.
#[derive(Debug, Default)]
pub struct Editor {
    /// What the list is narrowed to.
    filter: LineEdit,
    /// The filter has the keys.
    filtering: bool,
    /// The highlight chosen in the list, by its place there.
    marked: usize,
    /// The highlight in the form, while one is.
    form: Option<Form>,
    /// The highlight asked about before it is taken away.
    removing: Option<String>,
    /// What was done, or why not, in its colour.
    notice: Option<(String, Token)>,
}

impl Editor {
    /// `change` made to the highlights, at once and to the file: what it
    /// said, or why not, told; whether it was made.
    fn change<F>(&mut self, context: &Context, change: F) -> bool
    where
        F: Fn(&mut HighlightFile) -> Result<String, String> + Send + 'static,
    {
        match context.sessions.highlights().change(&context.data, change) {
            Ok(said) => {
                self.notice = Some((said, Token::Text));
                true
            }
            Err(why) => {
                self.notice = Some((why, Token::Wrong));
                false
            }
        }
    }

    /// The form's highlight kept: under its name, in place of the one it
    /// was.
    fn save(&mut self, context: &Context) {
        let Some(form) = &self.form else {
            return;
        };
        let name = form.draft.name.text().trim().to_owned();
        let rule = form.draft.rule(form.base.clone());
        let was = form.was.clone();
        let (kept_name, kept_rule) = (name.clone(), rule.clone());
        let saved = self.change(context, move |file| {
            file.put(was.as_deref(), &name, rule.clone())
                .map(|()| format!("{name} saved."))
        });
        if saved {
            if let Some(form) = &mut self.form {
                form.was = Some(kept_name);
                form.base = kept_rule;
            }
        } else if let Some((why, _)) = &mut self.notice {
            *why = format!("Not saved: {why}");
        }
    }

    /// A key in the list.
    fn list_key(&mut self, key: &Key, context: &Context) -> Next {
        let file = context.sessions.highlights().file();
        let rows = listed(&file, self.filter.text());
        let last = rows.len().saturating_sub(1);
        if self.filtering {
            match key.name.as_str() {
                "Escape" | "Enter" | "NumpadEnter" | "ArrowDown" => self.filtering = false,
                _ => {
                    if self.filter.key(key) == Edited::Changed {
                        self.marked = 0;
                    }
                }
            }
            return Next::Stay;
        }
        let marked = rows.get(self.marked.min(last));
        match key.name.as_str() {
            "Escape" => return Next::Close,
            "ArrowUp" => self.marked = self.marked.saturating_sub(1),
            "ArrowDown" => self.marked = (self.marked + 1).min(last),
            "PageUp" => self.marked = self.marked.saturating_sub(10),
            "PageDown" => self.marked = (self.marked + 10).min(last),
            "Home" => self.marked = 0,
            "End" => self.marked = last,
            "Enter" | "NumpadEnter" => {
                if let Some((name, rule)) = marked {
                    self.form = Some(Form::of(Some((name, rule))));
                    self.notice = None;
                }
            }
            "Delete" => self.removing = marked.map(|(name, _)| name.clone()),
            "Space" => {
                if let Some((name, rule)) = marked {
                    let (name, on) = (name.clone(), rule.off);
                    self.change(context, move |file| file.switch(&name, on));
                }
            }
            _ => match key.text {
                Some('/') => self.filtering = true,
                Some('n' | 'N') => {
                    self.form = Some(Form::of(None));
                    self.notice = None;
                }
                Some('c' | 'C') => {
                    if let Some((_, rule)) = marked {
                        let category = rule.category.clone();
                        let on = !file.category_on(&category);
                        self.change(context, move |file| {
                            if on {
                                file.categories.remove(&category);
                            } else {
                                file.categories.insert(category.clone(), false);
                            }
                            let word = if on { "on" } else { "off" };
                            Ok(format!("The category {category} is {word}."))
                        });
                    }
                }
                _ => {}
            },
        }
        Next::Stay
    }

    /// A key in the form.
    fn form_key(&mut self, key: &Key, context: &Context) -> Next {
        let Some(form) = &mut self.form else {
            return Next::Stay;
        };
        let count = Row::ALL.len();
        let shift = key.mods.has(Mods::SHIFT);
        let saves = (matches!(key.name.as_str(), "Enter" | "NumpadEnter") && !key.mods.commands())
            || (key.name == "KeyS" && key.mods == Mods(Mods::CTRL));
        match key.name.as_str() {
            "Escape" => {
                self.form = None;
                self.notice = None;
            }
            _ if saves => self.save(context),
            _ if key.name == "ArrowUp" || (key.name == "Tab" && shift) => {
                form.at = (form.at + count - 1) % count;
            }
            "ArrowDown" | "Tab" => form.at = (form.at + 1) % count,
            _ => form.edit(key),
        }
        Next::Stay
    }

    /// A key while asked whether to take a highlight away.
    fn remove_key(&mut self, key: &Key, name: String, context: &Context) -> Next {
        match key.text {
            Some('y' | 'Y') => {
                self.change(context, move |file| {
                    file.remove(&name).map(|name| format!("{name} taken away."))
                });
            }
            Some('n' | 'N') => {}
            _ if key.name == "Escape" => {}
            _ => self.removing = Some(name),
        }
        Next::Stay
    }

    /// The list drawn in `area`: where the cursor goes, while the filter is
    /// typed.
    fn draw_list(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (context, colors): (&Context, &Colors),
    ) -> Option<(u16, u16)> {
        let file = context.sessions.highlights().file();
        let rows = listed(&file, self.filter.text());
        self.marked = self.marked.min(rows.len().saturating_sub(1));
        let lead = "Filter: ";
        say(buf, area, 0, lead, colors, Token::Accent);
        let lead_width = u16::try_from(lead.width()).unwrap_or(0);
        let room = area.width.saturating_sub(lead_width + 1);
        let (shown, at) = self.filter.shown(usize::from(room));
        let filter_style = if self.filtering {
            colors.text(Token::Text).bg(colors.color(Token::Inset))
        } else {
            colors.canvas()
        };
        buf.set_style(
            Rect::new(area.x + lead_width, area.y, room, 1),
            filter_style,
        );
        buf.set_stringn(
            area.x + lead_width,
            area.y,
            shown,
            usize::from(room),
            filter_style,
        );
        let counted = format!("{} triggers, {} shown", file.rules.len(), rows.len());
        say(buf, area, 1, &counted, colors, Token::Muted);
        let height = usize::from(area.height.saturating_sub(3));
        let skip = (self.marked + 1).saturating_sub(height);
        for (row, (at, (name, rule))) in rows.iter().enumerate().skip(skip).take(height).enumerate()
        {
            let y = area.y + 2 + u16::try_from(row).unwrap_or(0);
            let chosen = at == self.marked;
            let pieces = list_row(
                name,
                rule,
                file.category_on(&rule.category),
                (chosen, colors),
            );
            if chosen {
                buf.set_style(Rect::new(area.x, y, area.width, 1), colors.chosen());
            }
            draw_row(
                buf,
                (area.x, y, area.width),
                &pieces,
                &mut Hits::default(),
                None,
            );
        }
        let foot = area.height.saturating_sub(1);
        match (&self.removing, &self.notice) {
            (Some(name), _) => {
                let asked = format!("Take {name} away? y: yes   n: no");
                say(buf, area, foot, &asked, colors, Token::Warning);
            }
            (None, Some((said, token))) => say(buf, area, foot, said, colors, *token),
            (None, None) => say(
                buf,
                area,
                foot,
                "Enter edits · n new · Space on/off · c category on/off · Del takes away · / filter",
                colors,
                Token::Muted,
            ),
        }
        self.filtering
            .then(|| (area.x + lead_width + u16::try_from(at).unwrap_or(0), area.y))
    }

    /// The form drawn in `area`: where the cursor goes, on a row of words.
    fn draw_form(&mut self, buf: &mut Buffer, area: Rect, colors: &Colors) -> Option<(u16, u16)> {
        let notice = self.notice.clone();
        let form = self.form.as_mut()?;
        let height = usize::from(area.height.saturating_sub(1));
        let skip = (form.at + 1).saturating_sub(height);
        let label_width = u16::try_from(LABEL).unwrap_or(u16::MAX).min(area.width);
        let room = area.width.saturating_sub(label_width + 1);
        let mut cursor = None;
        for (row, (at, which)) in Row::ALL
            .iter()
            .enumerate()
            .skip(skip)
            .take(height)
            .enumerate()
        {
            let y = area.y + u16::try_from(row).unwrap_or(0);
            let chosen = at == form.at;
            let label_style = if chosen {
                colors.chosen()
            } else {
                colors.muted()
            };
            let label = format!(" {:<width$}", which.label(), width = LABEL - 1);
            buf.set_stringn(area.x, y, label, usize::from(label_width), label_style);
            let x = area.x + label_width + 1;
            match form.draft.cell(*which) {
                Cell::Text(line) => {
                    let (shown, col) = line.shown(usize::from(room.saturating_sub(4)));
                    let style = colors.text(Token::Text).bg(colors.color(Token::Inset));
                    let width = room.saturating_sub(4);
                    buf.set_style(Rect::new(x, y, width, 1), style);
                    buf.set_stringn(x, y, &shown, usize::from(width), style);
                    let swatch = if matches!(which, Row::Color | Row::Background) {
                        parse_hex(line.text())
                    } else {
                        None
                    };
                    if let Some(color) = swatch {
                        buf.set_string(x + width + 1, y, "██", Style::new().fg(rgb(color)));
                    }
                    if chosen {
                        cursor = Some((x + u16::try_from(col).unwrap_or(0), y));
                    }
                }
                Cell::Switch(on) => {
                    let mark = if *on { "[x]" } else { "[ ]" };
                    buf.set_string(x, y, mark, colors.text(Token::Accent));
                }
                Cell::Choice(says) => {
                    let shown = format!("‹ {} ›", says.name());
                    buf.set_string(x, y, shown, colors.text(Token::Accent));
                }
                Cell::Percent(volume) => {
                    let shown = format!("‹ {volume}% ›");
                    buf.set_string(x, y, shown, colors.text(Token::Accent));
                }
            }
        }
        let foot = area.height.saturating_sub(1);
        match notice {
            Some((said, token)) => say(buf, area, foot, &said, colors, token),
            None => say(
                buf,
                area,
                foot,
                "Enter saves · arrows and Tab go between rows · Space switches · Esc back to the list",
                colors,
                Token::Muted,
            ),
        }
        cursor
    }
}

/// A highlight's row in the list: on or off, a sample of its colours, its
/// name, its category and what it looks for.
fn list_row(
    name: &str,
    rule: &Rule,
    category_on: bool,
    (chosen, colors): (bool, &Colors),
) -> Vec<Piece> {
    let ground = if chosen {
        colors.chosen()
    } else {
        colors.canvas()
    };
    let lit = !rule.off && category_on;
    let mut sample = Style::new()
        .fg(colors.color(Token::Text))
        .bg(colors.color(Token::Canvas));
    if let Some(color) = rule.color.as_deref().and_then(parse_hex) {
        sample = sample.fg(rgb(color));
    }
    if let Some(color) = rule.background.as_deref().and_then(parse_hex) {
        sample = sample.bg(rgb(color));
    }
    let looks_for = match (&rule.regex, &rule.text) {
        (Some(regex), _) => format!("/{regex}/"),
        (None, Some(text)) => text.clone(),
        (None, None) => "(a condition alone)".to_owned(),
    };
    vec![
        Piece::new(if lit { " ● " } else { " ○ " }, ground),
        Piece::new(" Aa ", sample),
        Piece::new(format!("  {name:<24} "), ground),
        Piece::new(
            format!("{:<14} ", rule.category),
            ground.fg(colors.color(Token::Muted)),
        ),
        Piece::new(looks_for, ground),
    ]
}

impl Overlay for Editor {
    fn title(&self) -> String {
        match &self.form {
            Some(Form {
                was: Some(name), ..
            }) => format!("Trigger: {name}"),
            Some(Form { was: None, .. }) => "A new trigger".to_owned(),
            None => "Triggers".to_owned(),
        }
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        if let Some(name) = self.removing.take() {
            return self.remove_key(key, name, context);
        }
        if self.form.is_some() {
            return self.form_key(key, context);
        }
        self.list_key(key, context)
    }

    fn paste(&mut self, text: &str, _context: &Context) -> Next {
        if let Some(form) = &mut self.form {
            if let Cell::Text(line) = form.draft.cell(Row::ALL[form.at]) {
                line.insert(text);
            }
        } else if self.filtering {
            self.filter.insert(text);
            self.marked = 0;
        }
        Next::Stay
    }

    fn wheel(&mut self, up: bool) {
        match &mut self.form {
            Some(form) if up => form.at = form.at.saturating_sub(1),
            Some(form) => form.at = (form.at + 1).min(Row::ALL.len() - 1),
            None if up => self.marked = self.marked.saturating_sub(1),
            None => self.marked += 1,
        }
    }

    fn size(&self) -> (u16, u16) {
        (90, 90)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (context, colors, _): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if self.form.is_some() {
            self.draw_form(buf, area, colors)
        } else {
            self.draw_list(buf, area, (context, colors))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> HighlightFile {
        HighlightFile::parse(
            "[highlight.Bob]\ncategory = 'Friends'\ntext = 'Bob'\ncolor = '#ff0000'\n\
             [highlight.stun]\nregex = 'stunned'\nsend = 'stand'\napproved = 'stand'\n\
             timer = 'stun'\nseconds = 10\nalert = true\n\
             [highlight.stun.when]\ntype = 'indicator'\nid = 'stunned'\n\
             [highlight.Kobold]\ntext = 'kobold'\n",
        )
        .expect("reads")
    }

    /// The list is by category, then name; the filter finds a name, a
    /// category or what is looked for, whatever the case.
    #[test]
    fn the_list_is_narrowed_by_the_filter() {
        let file = file();
        let names = |filter: &str| -> Vec<String> {
            listed(&file, filter)
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        };
        assert_eq!(names(""), ["Bob", "Kobold", "stun"]);
        assert_eq!(names("FRIENDS"), ["Bob"]);
        assert_eq!(names("stunned"), ["stun"]);
        assert_eq!(names(" BOB "), ["Bob"], "trimmed, whatever the case");
        assert_eq!(names("old"), ["Kobold"], "the words looked for");
        assert!(names("troll").is_empty());
    }

    /// What the form changes is kept; what it does not show -- the send,
    /// the condition, the timer -- is as it was.
    #[test]
    fn the_form_keeps_what_it_does_not_show() {
        let file = file();
        let stun = &file.rules["stun"];
        let mut draft = Draft::of("stun", stun);
        assert!(draft.pattern);
        assert_eq!(draft.find.text(), "stunned");
        assert_eq!(draft.alert, Says::Line);
        draft.color = LineEdit::of("#00ff00");
        draft.whole_word = true;
        draft.notify = Says::Words;
        draft.notify_words = LineEdit::of("Stunned!");
        draft.characters = LineEdit::of("Ashryn, GS3:Nisugi ,");
        let rule = draft.rule(stun.clone());
        assert_eq!(rule.color.as_deref(), Some("#00ff00"));
        assert!(rule.whole_word);
        assert_eq!(rule.notify, Some(Say::Words("Stunned!".to_owned())));
        assert_eq!(rule.characters, ["Ashryn", "GS3:Nisugi"]);
        assert_eq!(rule.send.as_deref(), Some("stand"), "the send kept");
        assert_eq!(rule.approved.as_deref(), Some("stand"));
        assert_eq!(rule.timer.as_deref(), Some("stun"));
        assert!(rule.when.is_some(), "the condition kept");
        assert_eq!(rule.regex.as_deref(), Some("stunned"));
        assert!(rule.text.is_none());
        assert_eq!(
            Says::Words.say("  "),
            Some(Say::Line(true)),
            "no words: the line"
        );
    }

    /// The sound's loudness steps by fives within 0 and 100; at 100 the file
    /// keeps none.
    #[test]
    fn the_volume_steps_and_is_kept() {
        let mut form = Form::of(None);
        assert_eq!(form.draft.volume, 100);
        form.at = Row::ALL
            .iter()
            .position(|row| *row == Row::Volume)
            .unwrap_or(0);
        form.edit(&Key::named("ArrowRight"));
        assert_eq!(form.draft.volume, 100, "no louder than 100");
        for _ in 0..3 {
            form.edit(&Key::named("ArrowLeft"));
        }
        assert_eq!(form.draft.volume, 85);
        assert_eq!(form.draft.rule(Rule::default()).volume, Some(85));
        form.draft.volume = 100;
        assert_eq!(form.draft.rule(Rule::default()).volume, None);
    }

    fn typed(editor: &mut Editor, text: &str, context: &Context) {
        for c in text.chars() {
            editor.key(&Key::typing(c), context);
        }
    }

    /// A new highlight typed in the form and saved is in every story's
    /// highlights and the file; one that cannot be built is refused, saying
    /// why; one taken away once asked is gone.
    #[test]
    fn a_highlight_is_saved_refused_and_taken_away() {
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let data =
            std::env::temp_dir().join(format!("hydra-tui-highlights-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("made");
        let context = Context {
            sessions: hydra_board::Sessions::default(),
            runtime: runtime.handle().clone(),
            data: data.clone(),
        };
        let mut editor = Editor::default();
        typed(&mut editor, "n", &context);
        assert_eq!(editor.title(), "A new trigger");
        typed(&mut editor, "Bob", &context);
        editor.key(&Key::named("ArrowDown"), &context);
        editor.key(&Key::named("ArrowDown"), &context);
        typed(&mut editor, "Bob", &context);
        // To the colour, a bad one first.
        for _ in 0..4 {
            editor.key(&Key::named("ArrowDown"), &context);
        }
        typed(&mut editor, "red", &context);
        editor.key(&Key::named("Enter"), &context);
        let (said, token) = editor.notice.clone().expect("told");
        assert!(said.starts_with("Not saved:"), "{said}");
        assert_eq!(token, Token::Wrong);
        assert!(context.sessions.highlights().file().rules.is_empty());
        let ctrl_u = Key {
            name: "KeyU".to_owned(),
            text: None,
            mods: Mods(Mods::CTRL),
        };
        editor.key(&ctrl_u, &context);
        typed(&mut editor, "#ecc013", &context);
        // Up to whole words only, switched on.
        editor.key(&Key::named("ArrowUp"), &context);
        editor.key(&Key::named("ArrowUp"), &context);
        editor.key(&Key::named("Space"), &context);
        editor.key(&Key::named("Enter"), &context);
        assert_eq!(
            editor.notice.as_ref().map(|(said, _)| said.as_str()),
            Some("Bob saved.")
        );
        assert_eq!(editor.title(), "Trigger: Bob");
        let kept = HighlightFile::load(&data).expect("reads");
        let bob = &kept.rules["Bob"];
        assert_eq!(bob.text.as_deref(), Some("Bob"));
        assert_eq!(bob.color.as_deref(), Some("#ecc013"));
        assert!(bob.whole_word, "the switch switched");
        assert_eq!(
            *context.sessions.highlights().file(),
            kept,
            "in the stories at once"
        );
        editor.key(&Key::named("Escape"), &context);
        editor.key(&Key::named("Delete"), &context);
        typed(&mut editor, "y", &context);
        assert!(HighlightFile::load(&data).expect("reads").rules.is_empty());
        assert!(matches!(
            editor.key(&Key::named("Escape"), &context),
            Next::Close
        ));
        let _ = std::fs::remove_dir_all(&data);
    }
}
