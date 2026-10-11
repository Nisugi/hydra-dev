//! The Offline tab: the characters that ended this run, each a card as on
//! the Live tab, saying why, to reconnect or remove; then the roster's
//! characters not on the table, favourites first, each to start -- at once
//! when its password is kept, else with one typed on its card, put in the
//! keyring too when Keep is ticked.
//!
//! A roster card's star, nickname and Forget change the roster, which the
//! binary keeps.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use hydra_board::card::Custom;
use hydra_board::{Glance, Seat};
use hydra_session::State;
use hydra_ui::theme::Token;
use hydra_ui::{HubRequest, Login, RosterCard};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use super::{
    Asked, Confirm, Secret, button, buttons, enter, field, frame, game_name, letter, moved,
    nickname, roster_name, space, tiles,
};
use crate::card::{self, Kept};
use crate::edit::LineEdit;
use crate::hits::{Hits, Target};
use crate::overlay::say;
use crate::text::Piece;
use crate::theme::Colors;
use crate::wire::Key;

/// The tab's keys, as the line under the tabs says them.
pub(super) const HINT: &str = "Enter: start or show · Space: keep its password · s: star · n: nickname · f: forget · r: reconnect · x: remove";

/// The keys while a field on a card is typed in.
pub(super) const TYPING_HINT: &str = "Enter: done · Esc: stop typing";

/// The rows a roster card needs inside its frame.
const ROSTER_ROWS: u16 = 4;

/// One card of the tab.
#[derive(Clone, Copy, Debug)]
pub(super) enum Item<'g> {
    /// A character that ended this run.
    Closed(&'g Arc<Seat>),
    /// A roster character not on the table.
    Waiting(&'g RosterCard),
}

/// Whether `character` on `game` is on the table, playing or closed.
fn on_table(glance: &Glance, game: &str, character: &str) -> bool {
    glance.seats.iter().any(|seat| {
        seat.game.eq_ignore_ascii_case(game) && seat.name.eq_ignore_ascii_case(character)
    })
}

/// The tab's cards: those that ended this run, then the roster's not on
/// the table, starred first, then by name.
pub(super) fn items(glance: &Glance) -> Vec<Item<'_>> {
    let mut waiting: Vec<&RosterCard> = glance
        .roster
        .iter()
        .filter(|card| !on_table(glance, &card.game, &card.character))
        .collect();
    waiting.sort_by_key(|card| (!card.favourite, card.character.to_lowercase()));
    glance
        .seats
        .iter()
        .filter(|seat| seat.lifecycle() == State::Closed)
        .map(Item::Closed)
        .chain(waiting.into_iter().map(Item::Waiting))
        .collect()
}

/// How many cards the tab has.
pub(super) fn count(glance: &Glance) -> usize {
    items(glance).len()
}

/// The name the binary offers `card` by, when it can start it without a
/// password typed.
fn offered<'g>(glance: &'g Glance, card: &RosterCard) -> Option<&'g String> {
    let name = roster_name(&card.game, &card.character);
    glance.offered.iter().find(|offered| {
        offered.eq_ignore_ascii_case(&card.character) || offered.eq_ignore_ascii_case(&name)
    })
}

/// A password typed on a roster card, and whether to keep it.
#[derive(Debug, Default)]
struct Typed {
    password: Secret,
    keep: bool,
}

/// A field on a card being typed in.
#[derive(Debug)]
enum Editing {
    /// The password of the roster character so named.
    Password(String),
    /// The nickname of the roster character so named.
    Nickname(String, LineEdit),
}

/// What the tab is typing.
#[derive(Debug, Default)]
pub(super) struct Offline {
    /// The password typed for each roster character whose password is not
    /// kept, by its roster name.
    typed: HashMap<String, Typed>,
    /// The field being typed in.
    editing: Option<Editing>,
}

impl Offline {
    /// Whether a field is being typed in.
    pub(super) const fn editing(&self) -> bool {
        self.editing.is_some()
    }

    /// Typing stopped: the tab is left.
    pub(super) fn stop(&mut self) {
        self.editing = None;
    }

    /// `text` pasted into the field being typed in.
    pub(super) fn paste(&mut self, text: &str) {
        match &mut self.editing {
            Some(Editing::Password(name)) => {
                self.typed
                    .entry(name.clone())
                    .or_default()
                    .password
                    .0
                    .insert(text);
            }
            Some(Editing::Nickname(_, edit)) => edit.insert(text),
            None => {}
        }
    }

    /// `key` pressed on the tab, the card chosen `chosen` of a grid
    /// `per_row` to a row.
    pub(super) fn key(
        &mut self,
        key: &Key,
        (chosen, per_row): (&mut usize, usize),
        glance: &Glance,
    ) -> Option<Asked> {
        let items = items(glance);
        if moved(key, chosen, (items.len(), per_row)) {
            return None;
        }
        match items.get(*chosen)? {
            Item::Closed(seat) => {
                let id = seat.id;
                if enter(key) {
                    return Some(Asked::Show(id));
                }
                match letter(key) {
                    Some('w') => Some(Asked::Show(id)),
                    Some('r') => Some(Asked::Ask(HubRequest::Reconnect(id))),
                    Some('x' | 'q') => Some(Asked::Ask(HubRequest::Remove(id))),
                    _ => None,
                }
            }
            Item::Waiting(card) => self.card_key(key, card, glance),
        }
    }

    /// `key` pressed on roster card `card`.
    fn card_key(&mut self, key: &Key, card: &RosterCard, glance: &Glance) -> Option<Asked> {
        let name = roster_name(&card.game, &card.character);
        if enter(key) {
            return self.start(card, glance);
        }
        if space(key) {
            let typed = self.typed.entry(name).or_default();
            typed.keep = !typed.keep;
            return None;
        }
        match letter(key) {
            Some('s') => Some(Asked::Ask(HubRequest::Favourite(name, !card.favourite))),
            Some('n') => {
                let now = LineEdit::of(card.nickname.as_deref().unwrap_or_default());
                self.editing = Some(Editing::Nickname(name, now));
                None
            }
            Some('f') => Some(forget(card)),
            _ => None,
        }
    }

    /// Start `card`: by the name the binary offers it by, or with the
    /// password typed for it; with none typed, its field is typed in.
    fn start(&mut self, card: &RosterCard, glance: &Glance) -> Option<Asked> {
        if let Some(offered) = offered(glance, card) {
            return Some(Asked::Ask(HubRequest::Add(offered.clone())));
        }
        let name = roster_name(&card.game, &card.character);
        let typed = self
            .typed
            .get(&name)
            .is_some_and(|typed| !typed.password.0.is_empty());
        if typed {
            return self.log_in(card);
        }
        self.editing = Some(Editing::Password(name));
        None
    }

    /// `card` logged in with the password typed for it, which leaves the
    /// card.
    fn log_in(&mut self, card: &RosterCard) -> Option<Asked> {
        let name = roster_name(&card.game, &card.character);
        if self
            .typed
            .get(&name)
            .is_none_or(|typed| typed.password.0.is_empty())
        {
            return None;
        }
        let mut typed = self.typed.remove(&name)?;
        Some(Asked::Ask(HubRequest::Login(Login {
            account: card.account.clone(),
            password: typed.password.take(),
            game: card.game.clone(),
            character: card.character.clone(),
            remember: typed.keep,
        })))
    }

    /// `key` pressed while a field on a card is typed in: Enter is done,
    /// Escape stops.
    pub(super) fn edit_key(&mut self, key: &Key, glance: &Glance) -> Option<Asked> {
        let editing = self.editing.take()?;
        if key.name == "Escape" {
            return None;
        }
        match editing {
            Editing::Password(name) => {
                if enter(key) {
                    let card = glance
                        .roster
                        .iter()
                        .find(|card| roster_name(&card.game, &card.character) == name)?;
                    return self.log_in(card);
                }
                self.typed
                    .entry(name.clone())
                    .or_default()
                    .password
                    .0
                    .key(key);
                self.editing = Some(Editing::Password(name));
                None
            }
            Editing::Nickname(name, mut edit) => {
                if enter(key) {
                    let nickname = edit.text().trim().to_owned();
                    return Some(Asked::Ask(HubRequest::Nickname(name, nickname)));
                }
                edit.key(key);
                self.editing = Some(Editing::Nickname(name, edit));
                None
            }
        }
    }

    /// A click on one of the tab's places: `verb` done to the roster
    /// character named `what`.
    pub(super) fn click(
        &mut self,
        (verb, what): (&str, &str),
        chosen: &mut usize,
        glance: &Glance,
    ) -> Option<Asked> {
        let items = items(glance);
        let at = items.iter().position(|item| {
            matches!(item, Item::Waiting(card) if roster_name(&card.game, &card.character) == what)
        })?;
        let Some(Item::Waiting(card)) = items.get(at).copied() else {
            return None;
        };
        let name = what.to_owned();
        *chosen = at;
        let typing_here = match &self.editing {
            Some(Editing::Password(typing) | Editing::Nickname(typing, _)) => *typing == name,
            None => false,
        };
        if !typing_here {
            self.editing = None;
        }
        match verb {
            "star" => Some(Asked::Ask(HubRequest::Favourite(name, !card.favourite))),
            "start" => self.start(card, glance),
            "password" => {
                self.editing = Some(Editing::Password(name));
                None
            }
            "keep" => {
                let typed = self.typed.entry(name).or_default();
                typed.keep = !typed.keep;
                None
            }
            "nickname" => {
                let now = LineEdit::of(card.nickname.as_deref().unwrap_or_default());
                self.editing = Some(Editing::Nickname(name, now));
                None
            }
            "forget" => Some(forget(card)),
            _ => None,
        }
    }

    /// Draw the tab in `area`: how many cards went to a row, and where the
    /// cursor goes while a field is typed in.
    pub(super) fn draw(
        &self,
        buf: &mut Buffer,
        area: Rect,
        (glance, design, data): (&Glance, &Custom, &Path),
        chosen: &mut usize,
        (colors, hits, kept, now): (&Colors, &mut Hits, &mut Kept, Instant),
    ) -> (usize, Option<(u16, u16)>) {
        let items = items(glance);
        if items.is_empty() {
            say(
                buf,
                Rect::new(area.x + 1, area.y, area.width.saturating_sub(1), 1),
                0,
                "Every character is playing. 4, New login, adds another.",
                colors,
                Token::Muted,
            );
            return (1, None);
        }
        *chosen = (*chosen).min(items.len() - 1);
        let (width, height) = card::size(design);
        let height = height.max(ROSTER_ROWS);
        let tiles = tiles(area, (width + 2, height + 2), items.len(), *chosen);
        let mut cursor = None;
        for (at, rect) in tiles.places {
            match items.get(at) {
                Some(Item::Closed(seat)) => {
                    hits.add(rect, Target::Button(format!("hub:card:{}", seat.id)));
                    let inside = frame(buf, rect, at == *chosen, colors);
                    card::draw(
                        buf,
                        inside,
                        (seat, design, nickname(glance, seat), data),
                        (colors, hits, kept, now),
                    );
                }
                Some(Item::Waiting(card)) => {
                    let name = roster_name(&card.game, &card.character);
                    hits.add(rect, Target::Button(format!("hub:roster:{name}")));
                    let inside = frame(buf, rect, at == *chosen, colors);
                    let drawn = self.roster_card(buf, inside, card, glance, (colors, hits));
                    cursor = cursor.or(drawn);
                }
                None => {}
            }
        }
        (tiles.per_row, cursor)
    }

    /// One roster character's card in `inside`: its star, who and where,
    /// its password when it is not kept, and its buttons. Where the cursor
    /// goes, while one of its fields is typed in.
    fn roster_card(
        &self,
        buf: &mut Buffer,
        inside: Rect,
        card: &RosterCard,
        glance: &Glance,
        (colors, hits): (&Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        if inside.height < ROSTER_ROWS || inside.width == 0 {
            return None;
        }
        let name = roster_name(&card.game, &card.character);
        let target = |verb: &str| Some(Target::Button(format!("hub:{verb}:{name}")));
        let (x, width) = (inside.x, inside.width);
        let row = |at: u16| (x, inside.y + at, width);
        let star = if card.favourite {
            Piece::new("★ ", colors.text(Token::Accent))
        } else {
            Piece::new("☆ ", colors.muted())
        };
        let mut who = vec![
            (star, target("star")),
            (
                Piece::new(
                    card.character.clone(),
                    colors.canvas().add_modifier(Modifier::BOLD),
                ),
                None,
            ),
        ];
        if let Some(nickname) = card.nickname.as_deref().filter(|nick| !nick.is_empty()) {
            who.push((Piece::new(format!(" ({nickname})"), colors.muted()), None));
        }
        buttons(buf, row(0), who, hits);
        let mut cursor = None;
        match &self.editing {
            Some(Editing::Nickname(typing, edit)) if *typing == name => {
                let label = buttons(
                    buf,
                    row(1),
                    vec![(Piece::new("Nickname ", colors.canvas()), None)],
                    hits,
                );
                cursor = field(
                    buf,
                    (x + label, inside.y + 1, width.saturating_sub(label)),
                    (edit, false),
                    (true, colors),
                );
            }
            _ => {
                let said = format!("{} · {}", game_name(&card.game), card.account);
                buttons(
                    buf,
                    row(1),
                    vec![(Piece::new(said, colors.muted()), None)],
                    hits,
                );
            }
        }
        let start = if offered(glance, card).is_some() {
            buttons(
                buf,
                row(2),
                vec![(Piece::new("Its password is kept.", colors.muted()), None)],
                hits,
            );
            "Start"
        } else {
            cursor = cursor.or(self.password(buf, row(2), &name, (colors, hits)));
            "Log in"
        };
        let gap = || (Piece::new(" ", colors.canvas()), None);
        buttons(
            buf,
            row(3),
            vec![
                (button(start, colors), target("start")),
                gap(),
                (button("Nickname", colors), target("nickname")),
                gap(),
                (button("Forget", colors), target("forget")),
            ],
            hits,
        );
        cursor
    }

    /// The password row of the roster card named `name`, at `x`, `y`,
    /// `width` wide: its field, and Keep. Where the cursor goes, while it
    /// is typed in.
    fn password(
        &self,
        buf: &mut Buffer,
        (x, y, width): (u16, u16, u16),
        name: &str,
        (colors, hits): (&Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        let target = |verb: &str| Some(Target::Button(format!("hub:{verb}:{name}")));
        let typed = self.typed.get(name);
        let keep = if typed.is_some_and(|typed| typed.keep) {
            "[x] Keep"
        } else {
            "[ ] Keep"
        };
        let label = buttons(
            buf,
            (x, y, width),
            vec![(Piece::new("Password ", colors.canvas()), None)],
            hits,
        );
        let keep_width = u16::try_from(keep.chars().count() + 1).unwrap_or(0);
        let room = width.saturating_sub(label + keep_width);
        let typing = matches!(&self.editing, Some(Editing::Password(typing)) if typing == name);
        let empty = LineEdit::default();
        let edit = typed.map_or(&empty, |typed| &typed.password.0);
        let cursor = field(buf, (x + label, y, room), (edit, true), (typing, colors));
        if let Some(target) = target("password") {
            hits.add(Rect::new(x + label, y, room, 1), target);
        }
        buttons(
            buf,
            (x + label + room + 1, y, keep_width.saturating_sub(1)),
            vec![(Piece::new(keep, colors.text(Token::Link)), target("keep"))],
            hits,
        );
        cursor
    }
}

/// Forgetting `card`, once the player says yes.
fn forget(card: &RosterCard) -> Asked {
    Asked::Open(Box::new(Confirm::new(
        "Forget",
        format!("Take {} off the roster?", card.character),
        format!("Forget {}", card.character),
        HubRequest::Forget(roster_name(&card.game, &card.character)),
    )))
}

#[cfg(test)]
mod tests {
    use hydra_board::card::hydras;

    use super::super::tests::{card, glance};
    use super::super::{HubScreen, Tab};
    use super::*;

    /// The hub on the Offline tab over a roster of two, nobody playing:
    /// Nisugi starred, with its password kept; Nerten without.
    fn offline() -> (HubScreen, Glance) {
        let roster = vec![
            card("Nerten", "two", false, false),
            card("Nisugi", "one", true, true),
        ];
        let hub = HubScreen {
            tab: Tab::Offline,
            ..HubScreen::default()
        };
        (hub, glance(Vec::new(), roster, &["Nisugi"]))
    }

    /// A favourite first; one whose password is kept starts with Enter, by
    /// the name the binary offers it by.
    #[test]
    fn a_kept_character_starts_with_enter() {
        let (mut hub, glance) = offline();
        let asked = hub.key(&Key::named("Enter"), &glance);
        assert!(
            matches!(&asked, Some(Asked::Ask(HubRequest::Add(name))) if name == "Nisugi"),
            "{asked:?}"
        );
    }

    /// One without a kept password has it typed on its card, Keep ticked
    /// with Space; Enter logs it in with what was typed, which leaves.
    #[test]
    fn a_password_typed_logs_one_in() {
        let (mut hub, glance) = offline();
        hub.key(&Key::named("ArrowRight"), &glance);
        hub.key(&Key::named("Space"), &glance);
        assert!(hub.key(&Key::named("Enter"), &glance).is_none(), "typing");
        assert!(hub.offline.editing());
        super::super::tests::typed(&mut hub, "hunter2", &glance);
        assert!(hub.key(&Key::named("Escape"), &glance).is_none());
        assert!(!hub.offline.editing(), "stopped, the password kept");
        let asked = hub.key(&Key::named("Enter"), &glance);
        let Some(Asked::Ask(HubRequest::Login(login))) = asked else {
            panic!("a login: {asked:?}");
        };
        assert_eq!(
            (
                login.account.as_str(),
                login.game.as_str(),
                login.character.as_str()
            ),
            ("two", "GS3", "Nerten")
        );
        assert_eq!(login.password.expose(), "hunter2");
        assert!(login.remember, "Keep was ticked");
        assert!(hub.offline.typed.is_empty(), "the password left");
        assert_eq!(
            super::super::awaits(&HubRequest::Login(login)),
            Some("GS3:Nerten".to_owned())
        );
    }

    /// s stars, n names, f asks before it forgets.
    #[test]
    fn a_roster_card_is_starred_named_and_forgotten() {
        let (mut hub, glance) = offline();
        assert!(matches!(
            hub.key(&Key::typing('s'), &glance),
            Some(Asked::Ask(HubRequest::Favourite(name, false))) if name == "GS3:Nisugi"
        ));
        hub.key(&Key::typing('n'), &glance);
        super::super::tests::typed(&mut hub, "Nisu", &glance);
        assert!(matches!(
            hub.key(&Key::named("Enter"), &glance),
            Some(Asked::Ask(HubRequest::Nickname(name, nick))) if name == "GS3:Nisugi" && nick == "Nisu"
        ));
        assert!(matches!(
            hub.key(&Key::typing('f'), &glance),
            Some(Asked::Open(_))
        ));
    }

    /// A character that ended this run comes first, to reconnect or
    /// remove; one playing is not here.
    #[test]
    fn the_closed_come_first() {
        let (closed, _c) = Seat::idle(1, "Ashryn");
        closed.end();
        let (live, _l) = Seat::idle(2, "Dicate");
        let roster = vec![card("Nisugi", "one", true, true)];
        let glance = glance(vec![closed, live], roster, &["Nisugi"]);
        let names: Vec<String> = items(&glance)
            .iter()
            .map(|item| match item {
                Item::Closed(seat) => seat.name.clone(),
                Item::Waiting(card) => card.character.clone(),
            })
            .collect();
        assert_eq!(names, ["Ashryn", "Nisugi"]);
        let mut offline = Offline::default();
        let mut chosen = 0;
        assert!(matches!(
            offline.key(&Key::typing('r'), (&mut chosen, 2), &glance),
            Some(Asked::Ask(HubRequest::Reconnect(1)))
        ));
    }

    /// A roster card says who and on what account, a password to type
    /// when none is kept; its buttons are found where they are drawn.
    #[test]
    fn a_roster_card_draws_its_buttons() {
        let (mut hub, glance) = offline();
        let area = Rect::new(0, 0, 90, 8);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        let mut chosen = 1;
        hub.offline.editing = Some(Editing::Password("GS3:Nerten".to_owned()));
        let (per_row, cursor) = hub.offline.draw(
            &mut buf,
            area,
            (&glance, &hydras(), &std::env::temp_dir()),
            &mut chosen,
            (
                &Colors::default(),
                &mut hits,
                &mut Kept::default(),
                Instant::now(),
            ),
        );
        assert_eq!(per_row, 2);
        assert!(cursor.is_some(), "the password typed in");
        let row = |y: u16| -> String { (0..90).map(|x| buf[(x, y)].symbol().to_owned()).collect() };
        assert!(row(1).contains("★ Nisugi") && row(1).contains("☆ Nerten"));
        assert!(row(2).contains("Prime · two"), "{}", row(2));
        assert!(row(3).contains("Its password is kept."));
        assert!(row(3).contains("Password "));
        assert!(row(4).contains("[Start]") && row(4).contains("[Log in]"));
        let start = u16::try_from(row(4).find("[Start]").unwrap_or(0)).unwrap_or(0);
        assert_eq!(
            hits.at(start + 1, 4),
            Some(&Target::Button("hub:start:GS3:Nisugi".to_owned()))
        );
        assert!(matches!(
            hub.click("hub:start:GS3:Nisugi", &glance),
            Some(Asked::Ask(HubRequest::Add(_)))
        ));
    }
}
