//! Each widget of the catalog, drawn in a terminal's cells: the story and
//! the streams as text that scrolls; the vitals and the game's other gauges
//! as bars by eighths of a cell; the clocks counting down; the hands, the
//! room and its lists as text whose links do what the windows' do; the
//! compass as a grid of arrows; an indicator lit in its colour.
//!
//! A widget following another character draws that character's state, its
//! name before what it says, and its links only show: what they would send
//! is not this character's to send.

use hydra_model::{GameState, Hand, RoomItem, Vital};
use hydra_session::Snapshot;
use hydra_ui::RunLink;
use hydra_ui::Story;
use hydra_ui::theme::Token;
use hydra_ui::widget::{Category, Indicator, Widget, clock};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::hits::Hits;
use crate::story::runs_line;
use crate::text::{Line, Piece, Scroll, draw_lines, draw_row};
use crate::theme::Colors;

/// The eighths of a cell a bar fills, from one to all.
const EIGHTHS: [&str; 8] = ["▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];

/// What a widget is drawn from.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    /// The seat whose links these are: clicked, they are done there.
    pub seat: u32,
    /// The window's own character, not one it follows: links send.
    pub own: bool,
    /// The character followed, by name, when it is another.
    pub who: Option<&'a str>,
    /// The window's own character's story.
    pub story: &'a Story,
    /// The character drawn, as last seen.
    pub snapshot: Option<&'a Snapshot>,
    /// The colours.
    pub colors: &'a Colors,
    /// The streams the layout shows in windows of their own, which the
    /// story leaves to them.
    pub open: &'a [String],
    /// The layout shows Hydra's messages in a window of their own.
    pub hydra: bool,
}

impl Seen<'_> {
    /// The state drawn, once the game has said anything.
    fn state(&self) -> Option<&GameState> {
        self.snapshot.map(|snapshot| &snapshot.state)
    }

    /// `label`, after the name of the character followed.
    fn named(&self, label: &str) -> String {
        self.who
            .map_or_else(|| label.to_owned(), |who| format!("{who} {label}"))
    }

    /// The seat whose links a click does, when they may be done.
    const fn linked(&self) -> Option<u32> {
        if self.own { Some(self.seat) } else { None }
    }
}

/// How a widget was drawn: for a text widget, how many of its lines are
/// below what is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Lines below what is shown.
    pub below: usize,
}

/// A bar `width` cells wide, `percent` full, in `token`'s colour.
#[must_use]
pub fn bar(width: u16, percent: u32, token: Token, colors: &Colors) -> Vec<Piece> {
    let width = u32::from(width);
    let eighths = (percent.min(100) * width * 8 + 50) / 100;
    let (whole, part) = (eighths / 8, eighths % 8);
    let filled = colors.text(token).bg(colors.color(Token::Inset));
    let empty = colors.text(Token::Muted).bg(colors.color(Token::Inset));
    let mut pieces = vec![Piece::new("█".repeat(whole as usize), filled)];
    let mut used = whole;
    if part > 0 && used < width {
        pieces.push(Piece::new(EIGHTHS[part as usize - 1], filled));
        used += 1;
    }
    pieces.push(Piece::new(
        " ".repeat((width - used.min(width)) as usize),
        empty,
    ));
    pieces
}

/// A gauge on one row: its label, a bar filling what is left, and what it
/// says after it -- the numbers, the game's words, the percent.
fn gauge(
    buf: &mut Buffer,
    area: Rect,
    (label, said): (&str, &str),
    percent: Option<u32>,
    (token, colors): (Token, &Colors),
) {
    let text = colors.canvas();
    let label = format!("{label} ");
    let said = format!(" {said}");
    let fixed = u16::try_from(label.chars().count() + said.chars().count()).unwrap_or(u16::MAX);
    let width = area.width.saturating_sub(fixed).max(3);
    let mut pieces = vec![Piece::new(label, colors.text(token))];
    match percent {
        Some(percent) => pieces.extend(bar(width, percent, token, colors)),
        None => pieces.push(Piece::new("·".repeat(usize::from(width)), colors.muted())),
    }
    pieces.push(Piece::new(said, text));
    draw_row(
        buf,
        (area.x, area.y, area.width),
        &pieces,
        &mut Hits::default(),
        None,
    );
}

/// A vital's numbers, as its bar says them.
fn vital_said(vital: Option<&Vital>) -> String {
    match vital {
        None => "?".to_owned(),
        Some(Vital {
            current: Some(current),
            max: Some(max),
            ..
        }) => format!("{current}/{max}"),
        Some(vital) => format!("{}%", vital.percent),
    }
}

/// `current` of `max` as a vital is: its percent, and the pair.
fn out_of(current: u64, max: u64) -> Option<Vital> {
    let percent = current.saturating_mul(100).checked_div(max)?;
    Some(Vital {
        percent: u32::try_from(percent.min(100)).unwrap_or(100),
        current: i32::try_from(current).ok(),
        max: i32::try_from(max).ok(),
    })
}

/// Field experience against its most.
fn field_experience(state: &GameState) -> Option<Vital> {
    let experience = &state.character.experience;
    out_of(
        experience.field_experience?.into(),
        experience.field_experience_max?.into(),
    )
}

/// The Betrayer panel's Blood Points, out of 100.
fn blood_points(state: &GameState) -> Option<Vital> {
    let panel = state.dialogs.get("BetrayerPanel")?;
    let points = panel.parts.iter().find_map(|(id, part)| match part {
        hydra_model::state::dialogs::Part::Label(text) if id == "lblBPs" => text
            .strip_prefix("Blood Points:")?
            .trim()
            .parse::<u64>()
            .ok(),
        _ => None,
    })?;
    out_of(points, 100)
}

/// The game's words for a state, its percent left to the bar.
fn worded(text: &str) -> &str {
    match text.rsplit_once(" (") {
        Some((words, rest)) if rest.ends_with("%)") => words,
        _ => text,
    }
}

/// One line, cut to fit.
fn line(buf: &mut Buffer, area: Rect, pieces: &[Piece]) {
    draw_row(
        buf,
        (area.x, area.y, area.width),
        pieces,
        &mut Hits::default(),
        None,
    );
}

/// A clock counting down in whole seconds, as many cells after it as
/// seconds left; a dash when none runs.
fn countdown(
    buf: &mut Buffer,
    area: Rect,
    label: &str,
    seconds: Option<u32>,
    (token, colors): (Token, &Colors),
) {
    match seconds.filter(|seconds| *seconds > 0) {
        Some(seconds) => {
            let said = format!("{label} {seconds}s ");
            let room = usize::from(area.width).saturating_sub(said.chars().count());
            let blocks = "▮".repeat((seconds as usize).min(room));
            line(
                buf,
                area,
                &[
                    Piece::new(said, colors.text(token)),
                    Piece::new(blocks, colors.text(token)),
                ],
            );
        }
        None => line(
            buf,
            area,
            &[Piece::new(format!("{label} —"), colors.muted())],
        ),
    }
}

/// What a hand holds, after which hand: a link to it on the window's own
/// character, as the game sends it.
fn hand(
    buf: &mut Buffer,
    area: Rect,
    label: &str,
    held: Option<&Hand>,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let colors = seen.colors;
    let mut pieces = vec![Piece::new(format!("{label}: "), colors.muted())];
    match held {
        None | Some(Hand::Unknown) => pieces.push(Piece::new("?", colors.muted())),
        Some(Hand::Empty) => pieces.push(Piece::new("empty", colors.muted())),
        Some(Hand::Holding { id, noun, name }) => {
            let link = id.as_ref().map(|id| RunLink::Object {
                exist: id.clone(),
                noun: noun.clone().unwrap_or_default(),
                coord: None,
            });
            pieces.push(Piece::linked(
                name.clone(),
                colors.text(Token::Object),
                link,
            ));
        }
    }
    draw_row(
        buf,
        (area.x, area.y, area.width),
        &pieces,
        hits,
        seen.linked(),
    );
}

/// The compass: every way out as an arrow, lit and clickable where there is
/// one.
fn compass(buf: &mut Buffer, area: Rect, (seen, hits): (&Seen<'_>, &mut Hits)) {
    let colors = seen.colors;
    let exits: Vec<String> = seen
        .state()
        .and_then(|state| state.room.exits.clone())
        .unwrap_or_default();
    let has = |dir: &str| exits.iter().any(|exit| exit.eq_ignore_ascii_case(dir));
    let rows: [&[(&str, &str, &str)]; 3] = [
        &[
            ("up", "↑", "up"),
            ("nw", "↖", "northwest"),
            ("n", "▲", "north"),
            ("ne", "↗", "northeast"),
        ],
        &[
            ("", " ", ""),
            ("w", "◀", "west"),
            ("out", "o", "out"),
            ("e", "▶", "east"),
        ],
        &[
            ("down", "↓", "down"),
            ("sw", "↙", "southwest"),
            ("s", "▼", "south"),
            ("se", "↘", "southeast"),
        ],
    ];
    let left = area.x + area.width.saturating_sub(8) / 2;
    let top = area.y + area.height.saturating_sub(3) / 2;
    for (y, row) in rows.iter().enumerate() {
        let y = top + u16::try_from(y).unwrap_or(0);
        if y >= area.y + area.height {
            break;
        }
        let pieces: Vec<Piece> = row
            .iter()
            .flat_map(|(dir, glyph, command)| {
                let lit = !dir.is_empty() && has(dir);
                let style = if lit {
                    colors.text(Token::Link)
                } else {
                    colors.text(Token::Line)
                };
                let link = lit.then(|| RunLink::Command {
                    command: (*command).to_owned(),
                });
                let arrow = Piece::linked(*glyph, style, link);
                [arrow, Piece::new(" ", colors.canvas())]
            })
            .collect();
        draw_row(
            buf,
            (left, y, area.width.min(8)),
            &pieces,
            hits,
            seen.linked(),
        );
    }
}

/// An indicator: lit in its colour when on, dim when off, asking when the
/// game has not said.
fn indicator(buf: &mut Buffer, area: Rect, indicator: Indicator, seen: &Seen<'_>) {
    let colors = seen.colors;
    let known = seen.state().and_then(|state| {
        state
            .status
            .is_known(indicator.id())
            .then(|| state.status.get(indicator.id()))
    });
    let name = seen.named(indicator.name());
    let (text, style) = match known {
        Some(true) => (
            format!(" {name} "),
            ratatui::style::Style::new()
                .fg(colors.color(Token::Canvas))
                .bg(colors.color(indicator.token())),
        ),
        Some(false) => (format!(" {name} "), colors.muted()),
        None => (format!(" {name} ? "), colors.muted()),
    };
    line(buf, area, &[Piece::new(text, style)]);
}

/// A room's item as a link, in `token`'s colour; a player with what the
/// room says it is doing.
fn item(item: &RoomItem, token: Token, colors: &Colors) -> Vec<Piece> {
    let link = RunLink::Object {
        exist: item.id.clone(),
        noun: item.noun.clone(),
        coord: None,
    };
    let mut pieces = vec![Piece::linked(
        item.text.clone(),
        colors.text(token),
        Some(link),
    )];
    if let Some(status) = &item.status {
        pieces.push(Piece::new(format!(" ({status})"), colors.muted()));
    }
    pieces
}

/// `items` joined into one line after `lead`: `You also see a, b and c.`
fn joined(lead: &str, items: &[RoomItem], token: Token, colors: &Colors) -> Line {
    let mut pieces = vec![Piece::new(lead, colors.canvas())];
    for (at, thing) in items.iter().enumerate() {
        if at > 0 {
            let between = if at + 1 == items.len() { " and " } else { ", " };
            pieces.push(Piece::new(between, colors.canvas()));
        }
        pieces.extend(item(thing, token, colors));
    }
    pieces.push(Piece::new(".", colors.canvas()));
    pieces
}

/// The ways out as links: `Obvious exits: north, east.`
fn exits_line(state: &GameState, colors: &Colors) -> Option<Line> {
    let exits = state.room.exits.as_ref()?;
    let mut pieces = vec![Piece::new("Obvious exits: ", colors.canvas())];
    if exits.is_empty() {
        pieces.push(Piece::new("none", colors.muted()));
    }
    for (at, exit) in exits.iter().enumerate() {
        if at > 0 {
            pieces.push(Piece::new(", ", colors.canvas()));
        }
        let word = hydra_ui::exit_word(exit);
        let link = RunLink::Command {
            command: word.to_owned(),
        };
        pieces.push(Piece::linked(word, colors.text(Token::Link), Some(link)));
    }
    Some(pieces)
}

/// The room as the game describes it: its name, its description, what is
/// here, who else is, and the ways out.
fn room_lines(state: &GameState, colors: &Colors) -> Vec<Line> {
    let room = &state.room;
    let mut lines = Vec::new();
    if let Some(title) = &room.title {
        let mut title = title.clone();
        if let Some(id) = &room.id {
            title = format!("{title} ({id})");
        }
        lines.push(vec![Piece::new(
            title,
            colors
                .text(Token::RoomName)
                .add_modifier(ratatui::style::Modifier::BOLD),
        )]);
    }
    if let Some(description) = hydra_ui::room_description(state) {
        lines.push(runs_line(&description, colors));
    }
    let things: Vec<RoomItem> = room
        .creatures
        .iter()
        .chain(room.objects.iter())
        .cloned()
        .collect();
    if !things.is_empty() {
        lines.push(joined("You also see ", &things, Token::Object, colors));
    }
    if !room.players.is_empty() {
        lines.push(joined("Also here: ", &room.players, Token::Player, colors));
    }
    if let Some(exits) = exits_line(state, colors) {
        lines.push(exits);
    }
    lines
}

/// Lines drawn from the top of `area`, wrapped, as many as fit.
fn top_lines(buf: &mut Buffer, area: Rect, lines: &[Line], (seen, hits): (&Seen<'_>, &mut Hits)) {
    let mut y = area.y;
    for line in lines {
        for row in crate::text::wrap(line, area.width) {
            if y >= area.y + area.height {
                return;
            }
            draw_row(buf, (area.x, y, area.width), &row, hits, seen.linked());
            y += 1;
        }
    }
}

/// A list of room things, one a row, each a link.
fn things(
    buf: &mut Buffer,
    area: Rect,
    items: &[RoomItem],
    token: Token,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let lines: Vec<Line> = items
        .iter()
        .map(|thing| item(thing, token, seen.colors))
        .collect();
    if lines.is_empty() {
        line(buf, area, &[Piece::new("Nothing.", seen.colors.muted())]);
        return;
    }
    top_lines(buf, area, &lines, (seen, hits));
}

/// One of the game's lists of effects: each with how long it has left, its
/// bar filling as the game's does.
fn effects(buf: &mut Buffer, area: Rect, category: Category, seen: &Seen<'_>) {
    let colors = seen.colors;
    let Some(state) = seen.state() else {
        line(buf, area, &[Piece::new("Not yet known.", colors.muted())]);
        return;
    };
    let now = state.game_time_now();
    let shown: Vec<(String, Option<u32>, u32)> = state
        .effects
        .in_category(category.game_id())
        .map(|(_, effect)| {
            let left = effect
                .ends_at
                .zip(now)
                .map(|(ends, now)| ends.saturating_sub(now));
            (effect.text.clone(), left, effect.percent)
        })
        .collect();
    if shown.is_empty() {
        line(buf, area, &[Piece::new("None.", colors.muted())]);
        return;
    }
    for (row, (text, left, percent)) in shown.iter().enumerate().take(usize::from(area.height)) {
        let y = area.y + u16::try_from(row).unwrap_or(0);
        let said = left.map_or_else(String::new, clock);
        gauge(
            buf,
            Rect::new(area.x, y, area.width, 1),
            (text, &said),
            Some(*percent),
            (category.token(), colors),
        );
    }
}

/// The custom statuses the triggers lit, each with its time left.
fn statuses(buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let colors = seen.colors;
    let now = seen.state().and_then(GameState::game_time_now);
    let lit: Vec<(&str, Option<u32>)> = seen.story.statuses.lit(now).collect();
    if lit.is_empty() {
        line(
            buf,
            area,
            &[Piece::new("No custom status is lit.", colors.muted())],
        );
        return;
    }
    let pieces: Vec<Piece> = lit
        .iter()
        .flat_map(|(name, left)| {
            let text = match left {
                Some(left) => format!(" {name} {} ", clock(*left)),
                None => format!(" {name} "),
            };
            [
                Piece::new(
                    text,
                    ratatui::style::Style::new()
                        .fg(colors.color(Token::Canvas))
                        .bg(colors.color(Token::Accent)),
                ),
                Piece::new(" ", colors.canvas()),
            ]
        })
        .collect();
    top_lines(buf, area, &[pieces], (seen, &mut Hits::default()));
}

/// The lines of a text widget -- the story, a stream, Hydra's messages --
/// each numbered, oldest first; `None` for a widget that is not text.
#[must_use]
pub fn text_lines(widget: &Widget, seen: &Seen<'_>) -> Option<Vec<(u64, Line)>> {
    let colors = seen.colors;
    match widget {
        Widget::Story => Some(crate::story::lines(
            seen.story,
            colors,
            (seen.open, seen.hydra),
            hydra_ui::lines::Lines::default(),
        )),
        Widget::Stream(id) => {
            let kept = seen.story.streams.get(id);
            Some(kept.map_or_else(Vec::new, |kept| {
                let first = kept.heard.saturating_sub(kept.lines.len() as u64);
                kept.lines
                    .iter()
                    .enumerate()
                    .map(|(at, (_, runs))| (first + at as u64, runs_line(runs, colors)))
                    .collect()
            }))
        }
        Widget::Hydra => {
            let first = seen.story.told.saturating_sub(seen.story.said.len() as u64);
            Some(
                seen.story
                    .said
                    .iter()
                    .enumerate()
                    .map(|(at, said)| {
                        (
                            first + at as u64,
                            vec![Piece::new(said.clone(), colors.text(Token::Hydra))],
                        )
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

/// Draw `widget` in `area`, scrolled as `scroll` says when it is text; the
/// links it draws kept in `hits`.
#[allow(
    clippy::too_many_lines,
    reason = "the catalog's table: one arm per kind; split, it would hide which kind draws how"
)]
pub fn draw(
    widget: &Widget,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
    scroll: Scroll,
) -> Drawn {
    if area.width == 0 || area.height == 0 {
        return Drawn::default();
    }
    let colors = seen.colors;
    let state = seen.state();
    if let Some(lines) = text_lines(widget, seen) {
        // A followed character's story is never shown: no window mixes two
        // characters' text.
        let below = draw_lines(buf, area, &lines, scroll, hits, seen.linked());
        return Drawn { below };
    }
    let vital = |id: fn(&GameState) -> Option<Vital>| state.and_then(id);
    match widget {
        Widget::Health
        | Widget::Mana
        | Widget::Stamina
        | Widget::Spirit
        | Widget::FieldExperience
        | Widget::BloodPoints => {
            let (label, amount) = match widget {
                Widget::Health => ("HP", vital(GameState::health)),
                Widget::Mana => ("MP", vital(GameState::mana)),
                Widget::Stamina => ("SP", vital(GameState::stamina)),
                Widget::Spirit => ("Sp", vital(GameState::spirit)),
                Widget::FieldExperience => ("Field", state.and_then(field_experience)),
                _ => ("Blood", state.and_then(blood_points)),
            };
            let token = widget.bar_token().unwrap_or(Token::Accent);
            gauge(
                buf,
                area,
                (&seen.named(label), &vital_said(amount.as_ref())),
                amount.map(|amount| amount.percent),
                (token, colors),
            );
        }
        Widget::Stance | Widget::Encumbrance | Widget::Mind | Widget::NextLevel => {
            let character = state.map(|state| &state.character);
            let experience = character.map(|character| &character.experience);
            let (label, words, percent) = match widget {
                Widget::Stance => (
                    "Stance",
                    character.and_then(|c| c.stance.as_deref()),
                    character.and_then(|c| c.stance_percent),
                ),
                Widget::Encumbrance => (
                    "Encumbrance",
                    character.and_then(|c| c.encumbrance.level.as_deref()),
                    character.and_then(|c| c.encumbrance.percent),
                ),
                Widget::Mind => (
                    "Mind",
                    experience.and_then(|e| e.mind_state.as_deref()),
                    experience.and_then(|e| e.mind_percent),
                ),
                _ => (
                    "Next",
                    experience.and_then(|e| e.next_level.as_deref()),
                    experience.and_then(|e| e.next_level_percent),
                ),
            };
            let said = words.map_or_else(|| "?".to_owned(), |words| worded(words).to_owned());
            let token = widget.bar_token().unwrap_or(Token::Accent);
            gauge(
                buf,
                area,
                (&seen.named(label), &said),
                percent,
                (token, colors),
            );
        }
        Widget::Pulse => {
            let now = state.and_then(GameState::game_time_now);
            let pulse = state.and_then(|state| state.world.pulse.as_ref());
            let token = if pulse.is_some_and(|pulse| pulse.mana) {
                Token::Mana
            } else {
                Token::Pulse
            };
            let (label, percent) = hydra_ui::widget::pulse_said(pulse, now, &seen.named("Pulse"));
            gauge(buf, area, (&label, ""), percent, (token, colors));
        }
        Widget::Roundtime => countdown(
            buf,
            area,
            &seen.named("RT"),
            state.and_then(GameState::roundtime_remaining),
            (Token::Warning, colors),
        ),
        Widget::CastTime => countdown(
            buf,
            area,
            &seen.named("CT"),
            state.and_then(GameState::casttime_remaining),
            (Token::Mana, colors),
        ),
        Widget::Stun => {
            let left = state.and_then(GameState::stun_remaining).unwrap_or(0);
            if left > 0 {
                countdown(
                    buf,
                    area,
                    &seen.named("Stun"),
                    Some(left),
                    (Token::Wrong, colors),
                );
            } else if state.is_some_and(|state| state.status.get("stunned")) {
                line(
                    buf,
                    area,
                    &[Piece::new(seen.named("Stunned"), colors.text(Token::Wrong))],
                );
            } else {
                line(
                    buf,
                    area,
                    &[Piece::new(seen.named("Stun —"), colors.muted())],
                );
            }
        }
        Widget::RightHand => hand(
            buf,
            area,
            &seen.named("Right"),
            state.map(|state| &state.right_hand),
            (seen, hits),
        ),
        Widget::LeftHand => hand(
            buf,
            area,
            &seen.named("Left"),
            state.map(|state| &state.left_hand),
            (seen, hits),
        ),
        Widget::Prepared => {
            let spell = match state.map(|state| state.prepared.as_deref()) {
                None => "?",
                Some(None) => "none",
                Some(Some(spell)) if spell.eq_ignore_ascii_case("none") => "none",
                Some(Some(spell)) => spell,
            };
            let link = state
                .and_then(|state| state.prepared_id.clone())
                .map(|exist| RunLink::Object {
                    exist,
                    noun: String::new(),
                    coord: None,
                });
            let pieces = [
                Piece::new(format!("{}: ", seen.named("Spell")), colors.muted()),
                Piece::linked(spell, colors.text(Token::Mana), link),
            ];
            draw_row(
                buf,
                (area.x, area.y, area.width),
                &pieces,
                hits,
                seen.linked(),
            );
        }
        Widget::Aim => {
            let at = state
                .filter(|state| state.aim_said)
                .and_then(|state| state.aiming.as_deref());
            let text = seen.named(&format!("Aim: {}", at.unwrap_or("—")));
            line(buf, area, &[Piece::new(text, colors.text(Token::Accent))]);
        }
        Widget::Compass => compass(buf, area, (seen, hits)),
        Widget::Indicator(which) => indicator(buf, area, *which, seen),
        Widget::Statuses => statuses(buf, area, seen),
        Widget::RoomTitle => {
            let title = state
                .and_then(|state| state.room.title.as_deref())
                .unwrap_or("Room unknown");
            line(
                buf,
                area,
                &[Piece::new(seen.named(title), colors.text(Token::RoomName))],
            );
        }
        Widget::Room => match state {
            Some(state) => top_lines(buf, area, &room_lines(state, colors), (seen, hits)),
            None => line(buf, area, &[Piece::new("Room unknown", colors.muted())]),
        },
        Widget::RoomDescription => match state.and_then(hydra_ui::room_description) {
            Some(runs) => top_lines(buf, area, &[runs_line(&runs, colors)], (seen, hits)),
            None => line(buf, area, &[Piece::new("Room unknown", colors.muted())]),
        },
        Widget::Exits => match state.and_then(|state| exits_line(state, colors)) {
            Some(exits) => top_lines(buf, area, &[exits], (seen, hits)),
            None => line(buf, area, &[Piece::new("Exits unknown", colors.muted())]),
        },
        Widget::Creatures | Widget::Npcs => {
            let items = state.map_or_else(Vec::new, |state| state.room.creatures.clone());
            things(buf, area, &items, Token::Creature, (seen, hits));
        }
        Widget::Objects => {
            let items = state.map_or_else(Vec::new, |state| state.room.objects.clone());
            things(buf, area, &items, Token::Object, (seen, hits));
        }
        Widget::Players => {
            let items = state.map_or_else(Vec::new, |state| state.room.players.clone());
            things(buf, area, &items, Token::Player, (seen, hits));
        }
        Widget::Effects(category) => effects(buf, area, *category, seen),
        Widget::EncumbranceDetail => {
            let detail = state
                .and_then(|state| state.character.encumbrance.detail.as_deref())
                .unwrap_or("Encumbrance unknown");
            line(
                buf,
                area,
                &[Piece::new(seen.named(detail), colors.canvas())],
            );
        }
        Widget::Level => {
            let level = state
                .and_then(|state| state.character.experience.level.clone())
                .unwrap_or_else(|| "Level ?".to_owned());
            line(
                buf,
                area,
                &[Piece::new(seen.named(&level), colors.canvas())],
            );
        }
        Widget::Card(_) => line(
            buf,
            area,
            &[Piece::new("Drawn on the hub's cards", colors.muted())],
        ),
        Widget::Input => {}
        other => {
            let text = format!("{}: not drawn in a terminal yet", other.name());
            top_lines(
                buf,
                area,
                &[vec![Piece::new(text, colors.muted())]],
                (seen, hits),
            );
        }
    }
    Drawn::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;

    /// A bar fills its width as its percent says, by eighths of a cell.
    #[test]
    fn a_bar_fills_by_eighths() {
        let colors = Colors::default();
        assert_eq!(plain(&bar(4, 50, Token::Health, &colors)), "██  ");
        let some = plain(&bar(4, 30, Token::Health, &colors));
        assert_eq!(some.chars().count(), 4);
        assert!(some.starts_with('█'));
        assert_eq!(plain(&bar(4, 100, Token::Health, &colors)), "████");
        assert_eq!(plain(&bar(4, 0, Token::Health, &colors)), "    ");
    }

    /// The game's words lose the percent the bar shows.
    #[test]
    fn the_games_words_lose_their_percent() {
        assert_eq!(worded("defensive (100%)"), "defensive");
        assert_eq!(worded("Clear as a bell"), "Clear as a bell");
    }
}
