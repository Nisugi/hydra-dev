//! The text windows over a character's story: each text or tabbed text
//! window of the layout kept as a text window of its own (`text_window.rs`,
//! `tabbed_text_window.rs`) and fed the lines its streams heard since it was
//! last drawn. Wrapping, the tab bar, unread tabs, timestamps and the
//! scrollback are then the text window's.
//!
//! A line keeps the time it was said, which its stamp shows; the lines a
//! window is given as it opens mark no tab unread. Hydra's scroll keys move
//! a window back by its lines, and the links and tabs drawn are found by a
//! click as any others are.

use std::collections::HashMap;

use hydra_ui::RunLink;
use hydra_ui::story::{Hours, Stamp};
use hydra_ui::theme::Token;
use hydra_ui::widget::Widget;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use unicode_width::UnicodeWidthStr;

use super::support::{AppTheme, LinkData, SpanType};
use super::tabbed_text_window::{TabBarPosition, TabbedTextWindow};
use super::text_window::{Drawn, LineSegments, StyledText, TextWindow};
use crate::hits::{Hits, Target};
use crate::layout::Window;
use crate::layout::vellum_schema::{TimestampPosition, WindowDef};
use crate::text::{Line, Scroll};
use crate::widgets::Seen;

/// What a `<d>` link's id is: its command is its noun.
const DIRECT: &str = "_direct_";

/// What a web link's id is: its address is its noun.
const URL: &str = "_url_";

/// One window's text window, and what it was given.
struct Feed {
    /// The window it is for, by its kind and name: a window changed is fed
    /// afresh.
    key: String,
    /// The text window.
    view: View,
    /// The number each tab's next line will have.
    fed: Vec<u64>,
    /// The line Hydra's scroll last held at each tab's foot; `None`,
    /// following the newest.
    held: Vec<Option<u64>>,
}

/// A text window, or one of tabs.
enum View {
    One(Box<TextWindow>),
    Tabs(Box<TabbedTextWindow>),
}

/// Every text window of a screen, by its place in the layout.
#[derive(Default)]
pub struct Texts {
    feeds: HashMap<usize, Feed>,
}

impl std::fmt::Debug for Texts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Texts")
            .field("windows", &self.feeds.len())
            .finish()
    }
}

impl Texts {
    /// Every window forgotten: a layout taken anew.
    pub fn clear(&mut self) {
        self.feeds.clear();
    }

    /// Window `at` drawn in `area`, the inside of its frame, when it is a
    /// text or tabbed text window: fed what it has not been given, scrolled
    /// as `scroll` says, its links and tabs kept in `hits`. Whether it was.
    pub fn draw(
        &mut self,
        buf: &mut Buffer,
        (at, window, area): (usize, &Window, Rect),
        (seen, hits): (&Seen<'_>, &mut Hits),
        (scroll, focused): (Scroll, bool),
    ) -> bool {
        if !matches!(
            window.def,
            WindowDef::Text { .. } | WindowDef::TabbedText { .. }
        ) {
            return false;
        }
        let key = format!("{}:{}", window.def.widget_type(), window.def.name());
        let stale = self
            .feeds
            .get(&at)
            .is_none_or(|feed| feed.key != key || feed.fed.len() != window.tabs.len());
        if stale {
            self.feeds.insert(at, fresh(key, window));
        }
        let Some(feed) = self.feeds.get_mut(&at) else {
            return false;
        };
        configure(feed, window, seen);
        fill(feed, window, seen, area.width);
        let last = lines_of(window.tabs.get(window.showing), seen)
            .last()
            .map_or(0, |(number, _, _)| *number);
        // The tab shown first, so the scroll moves it and no other.
        if let View::Tabs(view) = &mut feed.view {
            view.switch_to_tab(window.showing);
        }
        follow(feed, window.showing, scroll, last);
        let selection = hex(seen.colors.color(Token::Selection));
        let accent = seen.colors.color(Token::Accent);
        let drawn = Drawn {
            focused,
            selection: None,
            selection_bg: &selection,
            window: at,
            focused_border: accent,
        };
        let content = match &mut feed.view {
            View::One(view) => {
                view.render_with_focus(area, buf, drawn);
                view.get_visible_lines_info(usize::from(area.height)).1
            }
            View::Tabs(view) => {
                let theme = AppTheme {
                    window_border_focused: accent,
                    ..AppTheme::default()
                };
                view.render_with_focus(area, buf, drawn, &theme);
                let bar = view.tab_bar_rect(area);
                tab_hits(view, (at, bar), hits);
                let lines = view.lines_rect(area);
                view.get_visible_lines_info(usize::from(lines.height)).1
            }
        };
        let text_area = match &feed.view {
            View::Tabs(view) => view.lines_rect(area),
            View::One(_) => area,
        };
        link_hits(&content, text_area, seen, hits);
        true
    }
}

/// A window's text window, given nothing yet.
fn fresh(key: String, window: &Window) -> Feed {
    let view = match &window.def {
        WindowDef::TabbedText { data, .. } => {
            let mut view =
                TabbedTextWindow::new("", TabBarPosition::from_str(&data.tab_bar_position));
            view.set_border_config(false, None, None);
            for (tab, widget) in data.tabs.iter().zip(&window.tabs) {
                view.add_tab(
                    tab_name(widget, &tab.name),
                    data.buffer_size.max(100),
                    tab.show_timestamps.unwrap_or(false),
                    tab.ignore_activity.unwrap_or(false),
                );
            }
            View::Tabs(Box::new(view))
        }
        WindowDef::Text { data, .. } => {
            let mut view = TextWindow::new("", data.buffer_size.max(100));
            view.set_border_config(false, None, None);
            View::One(Box::new(view))
        }
        _ => View::One(Box::new(TextWindow::new("", 100))),
    };
    Feed {
        key,
        view,
        fed: vec![0; window.tabs.len()],
        held: vec![None; window.tabs.len().max(1)],
    }
}

/// A tab's name: its own, else its stream's.
fn tab_name(widget: &Widget, name: &str) -> String {
    if name.is_empty() {
        widget.name().into_owned()
    } else {
        name.to_owned()
    }
}

/// A feed's window set as its definition says: its timestamps, word wrap,
/// tab bar and colours.
fn configure(feed: &mut Feed, window: &Window, seen: &Seen<'_>) {
    let base = window.base();
    let text = base
        .text_color
        .clone()
        .or_else(|| Some(hex(seen.colors.color(Token::Text))));
    match (&mut feed.view, &window.def) {
        (View::One(view), WindowDef::Text { data, .. }) => {
            view.set_show_timestamps(data.show_timestamps);
            view.set_timestamp_position(data.timestamp_position.unwrap_or(TimestampPosition::End));
            view.set_wordwrap(data.wordwrap);
            view.set_text_color(text);
            view.set_background_color(base.background_color.clone());
        }
        (View::Tabs(view), WindowDef::TabbedText { data, .. }) => {
            view.set_tab_colors(
                data.tab_active_color
                    .clone()
                    .or_else(|| Some(hex(seen.colors.color(Token::Accent)))),
                data.tab_inactive_color
                    .clone()
                    .or_else(|| Some(hex(seen.colors.color(Token::Muted)))),
                data.tab_unread_color
                    .clone()
                    .or_else(|| Some(hex(seen.colors.color(Token::Warning)))),
            );
            if let Some(prefix) = &data.tab_unread_prefix {
                view.set_unread_prefix(prefix.clone());
            }
            view.set_tab_separator(data.tab_separator);
            view.set_background_color(base.background_color.clone());
        }
        _ => {}
    }
}

/// Each tab of `feed` given the lines its stream heard since it was last
/// fed. The lines a window is first given mark no tab unread.
fn fill(feed: &mut Feed, window: &Window, seen: &Seen<'_>, width: u16) {
    let opening = feed.fed.iter().all(|fed| *fed == 0);
    for (tab, widget) in window.tabs.iter().enumerate() {
        let lines = lines_of(Some(widget), seen);
        let Some(next) = feed.fed.get(tab).copied() else {
            continue;
        };
        let new: Vec<&(u64, Option<Stamp>, Line)> = lines
            .iter()
            .filter(|(number, _, _)| *number >= next)
            .collect();
        if new.is_empty() {
            continue;
        }
        match &mut feed.view {
            View::One(view) => {
                for (_, stamp, line) in new {
                    view.set_line_time(stamp.map(|stamp| stamp.said(false, Hours::Twelve)));
                    for piece in line {
                        view.add_text(styled(piece));
                    }
                    view.finish_line(width);
                }
            }
            View::Tabs(view) => {
                // Opening, each tab is filled while shown, so marks none.
                if opening {
                    view.switch_to_tab(tab);
                }
                let name = view.get_tab_names().get(tab).cloned().unwrap_or_default();
                for (_, stamp, line) in new {
                    if let Some(tab_window) = view.get_tab_window_mut(tab) {
                        tab_window
                            .set_line_time(stamp.map(|stamp| stamp.said(false, Hours::Twelve)));
                    }
                    for piece in line {
                        view.add_text_to_tab(&name, styled(piece));
                    }
                    view.finish_line_for_tab(&name, width);
                }
            }
        }
        if let (Some(fed), Some((number, _, _))) = (feed.fed.get_mut(tab), lines.last()) {
            *fed = number + 1;
        }
    }
    if opening && let View::Tabs(view) = &mut feed.view {
        view.switch_to_tab(window.showing);
    }
}

/// The lines of a text widget, each numbered, with the time it was said
/// when the story kept one; none for a widget that is not text.
fn lines_of(widget: Option<&Widget>, seen: &Seen<'_>) -> Vec<(u64, Option<Stamp>, Line)> {
    let Some(widget) = widget else {
        return Vec::new();
    };
    let stamps: HashMap<u64, Stamp> = match widget {
        Widget::Story => seen
            .story
            .lines
            .iter()
            .enumerate()
            .map(|(at, (stamp, _))| (seen.story.dropped + at as u64, *stamp))
            .collect(),
        Widget::Stream(id) => seen
            .story
            .streams
            .get(id)
            .map_or_else(HashMap::new, |kept| {
                let first = kept.heard.saturating_sub(kept.lines.len() as u64);
                kept.lines
                    .iter()
                    .enumerate()
                    .map(|(at, (stamp, _))| (first + at as u64, *stamp))
                    .collect()
            }),
        _ => HashMap::new(),
    };
    crate::widgets::text_lines(widget, seen)
        .unwrap_or_default()
        .into_iter()
        .map(|(number, line)| (number, stamps.get(&number).copied(), line))
        .collect()
}

/// Tab `tab`, the one shown, scrolled as Hydra's scroll asks: by as many
/// lines as the line it holds at its foot moved, or to the newest when it
/// follows it again. Each tab keeps its own place. The window keeps its place among its lines as new ones come, so lines
/// heard while it is scrolled back move nothing.
fn follow(feed: &mut Feed, tab: usize, scroll: Scroll, last: u64) {
    let Some(held) = feed.held.get_mut(tab) else {
        return;
    };
    let (up, down) = moves(*held, scroll.at, last);
    *held = scroll.at;
    match &mut feed.view {
        View::One(view) if up > 0 => view.scroll_up(up),
        View::One(view) if down > 0 => view.scroll_down(down),
        View::Tabs(view) if up > 0 => view.scroll_up(up),
        View::Tabs(view) if down > 0 => view.scroll_down(down),
        _ => {}
    }
}

/// How far a window holding line `held` at its foot is scrolled up and
/// down to hold `at`, the newest line `last`; `None` follows the newest.
fn moves(held: Option<u64>, at: Option<u64>, last: u64) -> (usize, usize) {
    let lines = |by: u64| usize::try_from(by).unwrap_or(usize::MAX);
    match (held, at) {
        (None, None) => (0, 0),
        (None, Some(at)) => (lines(last.saturating_sub(at)), 0),
        (Some(_), None) => (0, usize::MAX),
        (Some(was), Some(at)) if at < was => (lines(was - at), 0),
        (Some(was), Some(at)) => (0, lines(at - was)),
    }
}

/// One of Hydra's pieces of a line as a text window's styled text: its colours,
/// bold, and its link.
fn styled(piece: &crate::text::Piece) -> StyledText {
    let link = piece.link.as_ref().map(|link| link_data(link, &piece.text));
    StyledText {
        content: piece.text.clone(),
        fg: piece.style.fg,
        bg: piece.style.bg,
        bold: piece.style.add_modifier.contains(Modifier::BOLD),
        span_type: if link.is_some() {
            SpanType::Link
        } else {
            SpanType::Normal
        },
        link_data: link,
    }
}

/// A link of Hydra's as a widget's link data.
pub(super) fn link_data(link: &RunLink, text: &str) -> LinkData {
    match link {
        RunLink::Object { exist, noun, coord } => LinkData {
            exist_id: exist.clone(),
            noun: noun.clone(),
            text: text.to_owned(),
            coord: coord.clone(),
        },
        RunLink::Command { command } => LinkData {
            exist_id: DIRECT.to_owned(),
            noun: command.clone(),
            text: text.to_owned(),
            coord: None,
        },
        RunLink::Url { href } => LinkData {
            exist_id: URL.to_owned(),
            noun: href.clone(),
            text: text.to_owned(),
            coord: None,
        },
    }
}

/// A widget's link data as a link of Hydra's.
pub(super) fn run_link(link: &LinkData) -> RunLink {
    match link.exist_id.as_str() {
        DIRECT => RunLink::Command {
            command: link.noun.clone(),
        },
        URL => RunLink::Url {
            href: link.noun.clone(),
        },
        _ => RunLink::Object {
            exist: link.exist_id.clone(),
            noun: link.noun.clone(),
            coord: link.coord.clone(),
        },
    }
}

/// The links of the rows `lines` drawn down `area`, each found by a click,
/// on the window's own character.
fn link_hits(lines: &[LineSegments], area: Rect, seen: &Seen<'_>, hits: &mut Hits) {
    if !seen.own {
        return;
    }
    for (row, line) in lines.iter().enumerate() {
        let Ok(row) = u16::try_from(row) else {
            break;
        };
        if row >= area.height {
            break;
        }
        let mut x = area.x;
        for segment in &line.segments {
            let width = u16::try_from(segment.text.width()).unwrap_or(u16::MAX);
            if let Some(link) = &segment.link_data {
                let shown = width.min((area.x + area.width).saturating_sub(x));
                if shown > 0 {
                    hits.add(
                        Rect::new(x, area.y + row, shown, 1),
                        Target::Link {
                            seat: seen.seat,
                            link: run_link(link),
                        },
                    );
                }
            }
            x = x.saturating_add(width);
        }
    }
}

/// The tabs of a tab bar `bar`, each found by a click as window `at`'s.
fn tab_hits(view: &TabbedTextWindow, (at, bar): (usize, Rect), hits: &mut Hits) {
    let mut start: Option<(u16, usize)> = None;
    for x in bar.x..bar.x + bar.width {
        let tab = view.get_tab_at_position(x, bar);
        match (start, tab) {
            (Some((from, was)), Some(now)) if was == now => {
                let _ = from;
            }
            (Some((from, was)), _) => {
                hits.add(Rect::new(from, bar.y, x - from, 1), Target::Tab(at, was));
                start = tab.map(|now| (x, now));
            }
            (None, Some(now)) => start = Some((x, now)),
            (None, None) => {}
        }
    }
    if let Some((from, was)) = start {
        hits.add(
            Rect::new(from, bar.y, bar.x + bar.width - from, 1),
            Target::Tab(at, was),
        );
    }
}

/// A colour as the text windows take it, `#rrggbb`.
fn hex(color: Color) -> String {
    match color {
        Color::Rgb(red, green, blue) => format!("#{red:02x}{green:02x}{blue:02x}"),
        _ => "#ffffff".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tabs `A` and `B` of fifty lines each, both following the newest.
    fn two_tabs() -> Feed {
        let mut view = TabbedTextWindow::new("", TabBarPosition::Top);
        for name in ["A", "B"] {
            view.add_tab(name.to_owned(), 100, false, false);
            for n in 0..50 {
                view.add_text_to_tab(
                    name,
                    StyledText {
                        content: format!("{name} {n}"),
                        fg: None,
                        bg: None,
                        bold: false,
                        span_type: SpanType::Normal,
                        link_data: None,
                    },
                );
                view.finish_line_for_tab(name, 40);
            }
        }
        Feed {
            key: String::new(),
            view: View::Tabs(Box::new(view)),
            fed: vec![50, 50],
            held: vec![None; 2],
        }
    }

    /// The first line tab `tab` shows, ten high.
    fn top(feed: &mut Feed, tab: usize) -> String {
        let View::Tabs(view) = &mut feed.view else {
            unreachable!("made with tabs")
        };
        view.switch_to_tab(tab);
        let (_, lines) = view.get_visible_lines_info(10);
        lines
            .first()
            .map(|line| {
                line.segments
                    .iter()
                    .map(|piece| piece.text.as_str())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// One tab scrolled back keeps its place while another, following the
    /// newest, is shown and shown again.
    #[test]
    fn a_tab_scrolled_back_keeps_its_place_while_another_is_shown() {
        let mut feed = two_tabs();
        let back = Scroll { at: Some(30) };
        let newest = Scroll { at: None };
        let View::Tabs(view) = &mut feed.view else {
            unreachable!("made with tabs")
        };
        view.switch_to_tab(0);
        follow(&mut feed, 0, back, 49);
        let kept = top(&mut feed, 0);
        let View::Tabs(view) = &mut feed.view else {
            unreachable!("made with tabs")
        };
        view.switch_to_tab(1);
        follow(&mut feed, 1, newest, 49);
        let View::Tabs(view) = &mut feed.view else {
            unreachable!("made with tabs")
        };
        view.switch_to_tab(0);
        follow(&mut feed, 0, back, 49);
        assert_eq!(top(&mut feed, 0), kept, "A kept its place");
        assert_ne!(kept, top(&mut feed, 1), "A is scrolled back of B");
    }

    /// Scrolled back, the window moves only as far as the line held moves:
    /// lines heard meanwhile move nothing; following again goes to the
    /// newest.
    #[test]
    fn lines_heard_while_scrolled_back_move_nothing() {
        assert_eq!(moves(None, Some(90), 100), (10, 0), "back from the newest");
        assert_eq!(moves(Some(90), Some(90), 140), (0, 0), "forty heard since");
        assert_eq!(moves(Some(90), Some(87), 140), (3, 0));
        assert_eq!(moves(Some(87), Some(93), 140), (0, 6));
        assert_eq!(
            moves(Some(93), None, 140),
            (0, usize::MAX),
            "the newest again"
        );
        assert_eq!(moves(None, None, 140), (0, 0));
    }
}
