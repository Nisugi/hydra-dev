//! The New login tab: a login by account -- its account, password and
//! game, and whether to keep the password -- which lists the account's
//! characters, each to play, put on the roster or star; and the passwords
//! kept, each to forget.
//!
//! The password leaves the form once the characters are asked for, held
//! where nothing prints it so a character listed can be played without
//! typing it again; Log out lets go of it. The binary keeps a password in
//! the keyring only when Keep was ticked, and only once the service has
//! proved it.

use hydra_board::Glance;
use hydra_net::GAMES;
use hydra_ui::theme::Token;
use hydra_ui::{Account, HubRequest, Listing, Login, Password, Saved};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use super::{
    Asked, Confirm, Secret, button, buttons, enter, field, game_name, letter, moved_in_list,
    roster_name, space,
};
use crate::edit::{Edited, LineEdit};
use crate::hits::{Hits, Target};
use crate::text::Piece;
use crate::theme::Colors;
use crate::wire::Key;

/// The tab's keys, as the line under the tabs says them.
pub(super) const HINT: &str = "↑↓: choose · type in a field · Enter: do it · on a character: Enter plays, a adds, s stars, f forgets";

/// The columns the form's labels take.
const LABEL: u16 = 10;

/// An account logged in: which listing is its, and the password to play
/// its characters with.
#[derive(Debug)]
struct Held {
    account: String,
    game: String,
    password: Password,
}

/// One row of the tab.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    /// The account's field.
    Account,
    /// The password's field.
    Password,
    /// The game, chosen among those offered.
    Game,
    /// Keep the password.
    Keep,
    /// Ask for the account's characters.
    List,
    /// Let go of the account logged in.
    LogOut,
    /// A character the account has, by name.
    Character(String),
    /// An account whose password is kept, to forget.
    Kept(String),
}

/// The form, and the account logged in.
#[derive(Debug, Default)]
pub(super) struct Form {
    account: LineEdit,
    password: Secret,
    /// The game, by its place among [`GAMES`]: Prime until the player picks
    /// another.
    game: usize,
    keep: bool,
    /// The account logged in, whose characters are listed; `None` before
    /// the characters are asked for and after Log out.
    held: Option<Held>,
}

/// The accounts whose passwords Hydra can read without asking.
fn kept(glance: &Glance) -> Vec<String> {
    let mut accounts: Vec<String> = glance
        .roster
        .iter()
        .filter(|card| card.kept)
        .map(|card| card.account.clone())
        .collect();
    accounts.sort_unstable_by_key(|account| account.to_lowercase());
    accounts.dedup_by_key(|account| account.to_lowercase());
    accounts
}

impl Form {
    /// The account typed.
    #[cfg(test)]
    pub(super) fn account(&self) -> &str {
        self.account.text()
    }

    /// The game's code.
    fn game(&self) -> &'static str {
        GAMES.get(self.game).map_or(GAMES[0].0, |(code, _)| *code)
    }

    /// The listing of the account logged in, once the service has answered.
    fn listing<'g>(&self, glance: &'g Glance) -> Option<&'g Listing> {
        let held = self.held.as_ref()?;
        glance.listing.as_ref().filter(|listing| {
            listing.account.eq_ignore_ascii_case(&held.account) && listing.game == held.game
        })
    }

    /// The tab's rows, in order.
    fn rows(&self, glance: &Glance) -> Vec<Row> {
        let mut rows = vec![Row::Account, Row::Password, Row::Game, Row::Keep, Row::List];
        if self.held.is_some() {
            rows.push(Row::LogOut);
        }
        if let Some(listing) = self.listing(glance) {
            rows.extend(listing.characters.iter().cloned().map(Row::Character));
        }
        rows.extend(kept(glance).into_iter().map(Row::Kept));
        rows
    }

    /// The field of `row`, when it is one.
    fn field_of(&mut self, row: Option<&Row>) -> Option<&mut LineEdit> {
        match row {
            Some(Row::Account) => Some(&mut self.account),
            Some(Row::Password) => Some(&mut self.password.0),
            _ => None,
        }
    }

    /// `key` typed in the field chosen, when the row chosen (`chosen`) is a
    /// field and the key edits: whether it did.
    pub(super) fn typing(&mut self, key: &Key, chosen: usize, glance: &Glance) -> bool {
        if enter(key) || matches!(key.name.as_str(), "ArrowUp" | "ArrowDown" | "Escape") {
            return false;
        }
        let rows = self.rows(glance);
        self.field_of(rows.get(chosen))
            .is_some_and(|field| field.key(key) != Edited::Not)
    }

    /// `text` pasted into the field chosen.
    pub(super) fn paste(&mut self, text: &str, chosen: usize, glance: &Glance) {
        let rows = self.rows(glance);
        if let Some(field) = self.field_of(rows.get(chosen)) {
            field.insert(text);
        }
    }

    /// The account's characters asked for: the password leaves the form,
    /// held for a character listed to be played with.
    fn list(&mut self) -> Asked {
        let account = self.account.text().trim().to_owned();
        if account.is_empty() || self.password.0.is_empty() {
            return Asked::Tell("Type the account and its password first.".to_owned());
        }
        let password = self.password.take();
        let game = self.game().to_owned();
        self.held = Some(Held {
            account: account.clone(),
            game: game.clone(),
            password: password.clone(),
        });
        let remember = std::mem::take(&mut self.keep);
        Asked::Ask(HubRequest::Characters(Account {
            account,
            password,
            game,
            remember,
        }))
    }

    /// `character`, listed, played with the password held.
    fn play(&self, character: &str, glance: &Glance) -> Option<Asked> {
        let held = self.held.as_ref()?;
        let listing = self.listing(glance)?;
        let name = roster_name(&listing.game, character);
        if glance
            .seats
            .iter()
            .any(|seat| roster_name(&seat.game, &seat.name).eq_ignore_ascii_case(&name))
        {
            return Some(Asked::Tell(format!("{character} is playing.")));
        }
        Some(Asked::Ask(HubRequest::Login(Login {
            account: held.account.clone(),
            password: held.password.clone(),
            game: listing.game.clone(),
            character: character.to_owned(),
            remember: false,
        })))
    }

    /// `character`, listed, put on the roster, starred when `favourite`.
    fn remember(&self, character: &str, favourite: bool, glance: &Glance) -> Option<Asked> {
        let listing = self.listing(glance)?;
        Some(Asked::Ask(HubRequest::Remember(Saved {
            character: character.to_owned(),
            account: listing.account.clone(),
            game: listing.game.clone(),
            favourite,
        })))
    }

    /// `verb` done to `character`, listed: played, added, starred or
    /// forgotten.
    fn listed(&self, verb: &str, character: &str, glance: &Glance) -> Option<Asked> {
        let listing = self.listing(glance)?;
        let name = roster_name(&listing.game, character);
        let on_roster = glance
            .roster
            .iter()
            .find(|card| roster_name(&card.game, &card.character).eq_ignore_ascii_case(&name));
        match (verb, on_roster) {
            ("play", _) => self.play(character, glance),
            ("add", None) => self.remember(character, false, glance),
            ("star", None) => self.remember(character, true, glance),
            ("star", Some(card)) => Some(Asked::Ask(HubRequest::Favourite(name, !card.favourite))),
            ("forget", Some(_)) => Some(Asked::Ask(HubRequest::Forget(name))),
            _ => None,
        }
    }

    /// Row `row` done: Enter on it, or a click.
    fn act(&mut self, row: &Row, chosen: &mut usize, glance: &Glance) -> Option<Asked> {
        match row {
            Row::Account => {
                *chosen += 1;
                None
            }
            Row::Password | Row::List => Some(self.list()),
            Row::Game => {
                self.game = (self.game + 1) % GAMES.len();
                None
            }
            Row::Keep => {
                self.keep = !self.keep;
                None
            }
            Row::LogOut => {
                self.held = None;
                None
            }
            Row::Character(character) => self.listed("play", character, glance),
            Row::Kept(account) => Some(forget_password(account)),
        }
    }

    /// `key` pressed on the tab, the row chosen `chosen`.
    pub(super) fn key(&mut self, key: &Key, chosen: &mut usize, glance: &Glance) -> Option<Asked> {
        let rows = self.rows(glance);
        if moved_in_list(key, chosen, rows.len()) {
            return None;
        }
        let row = rows.get(*chosen)?.clone();
        if enter(key) || (space(key) && matches!(row, Row::Game | Row::Keep)) {
            return self.act(&row, chosen, glance);
        }
        match (&row, key.name.as_str(), letter(key)) {
            (Row::Game, "ArrowLeft", _) => {
                self.game = (self.game + GAMES.len() - 1) % GAMES.len();
                None
            }
            (Row::Game, "ArrowRight", _) => {
                self.game = (self.game + 1) % GAMES.len();
                None
            }
            (Row::Character(character), _, Some('p')) => self.listed("play", character, glance),
            (Row::Character(character), _, Some('a')) => self.listed("add", character, glance),
            (Row::Character(character), _, Some('s')) => self.listed("star", character, glance),
            (Row::Character(character), _, Some('f')) => self.listed("forget", character, glance),
            (Row::Kept(account), _, Some('f')) => Some(forget_password(account)),
            _ => None,
        }
    }

    /// A click on one of the tab's places: a row, or a button on one.
    pub(super) fn click(
        &mut self,
        (verb, what): (&str, &str),
        chosen: &mut usize,
        glance: &Glance,
    ) -> Option<Asked> {
        let rows = self.rows(glance);
        if verb == "row" {
            let at = what.parse::<usize>().ok()?;
            let row = rows.get(at)?.clone();
            *chosen = at;
            return match row {
                Row::Game | Row::Keep | Row::List | Row::LogOut => self.act(&row, chosen, glance),
                _ => None,
            };
        }
        if verb == "forget-password" {
            return Some(forget_password(what));
        }
        if let Some(at) = rows
            .iter()
            .position(|row| matches!(row, Row::Character(character) if character == what))
        {
            *chosen = at;
        }
        self.listed(verb.strip_suffix("-listed").unwrap_or(verb), what, glance)
    }

    /// Draw the tab in `area`, the row chosen `chosen` in sight; where the
    /// cursor goes, while a field is chosen.
    pub(super) fn draw(
        &self,
        buf: &mut Buffer,
        area: Rect,
        glance: &Glance,
        chosen: &mut usize,
        (colors, hits): (&Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        let rows = self.rows(glance);
        *chosen = (*chosen).min(rows.len() - 1);
        let lines = self.lines(glance, &rows, *chosen, colors);
        let x = area.x + 1;
        let width = area.width.saturating_sub(2);
        let chosen_line = lines
            .iter()
            .position(|line| line.row == Some(*chosen))
            .unwrap_or(0);
        let height = usize::from(area.height);
        let first = (chosen_line + 1).saturating_sub(height);
        let mut cursor = None;
        for (shown, line) in lines.into_iter().enumerate().skip(first).take(height) {
            let y = area.y + u16::try_from(shown - first).unwrap_or(0);
            if let Some(at) = line.row {
                hits.add(
                    Rect::new(area.x, y, area.width, 1),
                    Target::Button(format!("hub:row:{at}")),
                );
                if at == *chosen && line.field.is_none() {
                    buf.set_style(Rect::new(area.x, y, area.width, 1), colors.chosen());
                }
            }
            let took = buttons(buf, (x, y, width), line.pieces, hits);
            if let Some(masked) = line.field {
                let edit = if masked {
                    &self.password.0
                } else {
                    &self.account
                };
                let room = width.saturating_sub(took).min(40);
                let typing = line.row == Some(*chosen);
                cursor =
                    field(buf, (x + took, y, room), (edit, masked), (typing, colors)).or(cursor);
            }
        }
        cursor
    }

    /// What the tab shows, a line at a time.
    fn lines(&self, glance: &Glance, rows: &[Row], chosen: usize, colors: &Colors) -> Vec<Drawn> {
        let mut lines = vec![heading("Log in by account", colors)];
        for (at, row) in rows.iter().enumerate() {
            let before = rows.get(at.wrapping_sub(1));
            let line = match row {
                Row::Character(character) => {
                    if !matches!(before, Some(Row::Character(_))) {
                        lines.push(Drawn::default());
                        lines.push(heading("Characters", colors));
                    }
                    Drawn {
                        pieces: self.character(at, character, glance, chosen, colors),
                        row: Some(at),
                        field: None,
                    }
                }
                Row::Kept(account) => {
                    if !matches!(before, Some(Row::Kept(_))) {
                        self.after_characters(glance, &mut lines, colors);
                        lines.push(Drawn::default());
                        lines.push(heading("Kept passwords", colors));
                    }
                    let style = if at == chosen {
                        colors.chosen()
                    } else {
                        colors.canvas()
                    };
                    Drawn {
                        pieces: vec![
                            (Piece::new(format!("{account:<20} "), style), None),
                            (
                                button("Forget its password", colors),
                                Some(Target::Button(format!("hub:forget-password:{account}"))),
                            ),
                        ],
                        row: Some(at),
                        field: None,
                    }
                }
                row => self.form_line((at, row), chosen, colors),
            };
            lines.push(line);
        }
        if !rows.iter().any(|row| matches!(row, Row::Kept(_))) {
            self.after_characters(glance, &mut lines, colors);
            lines.push(Drawn::default());
            lines.push(heading("Kept passwords", colors));
            lines.push(muted("No password is kept.", colors));
        }
        lines
    }

    /// The line of the form's row `row`, at `at` among the rows.
    fn form_line(&self, (at, row): (usize, &Row), chosen: usize, colors: &Colors) -> Drawn {
        let label = |text: &str| {
            (
                Piece::new(
                    format!("{text:<width$}", width = usize::from(LABEL)),
                    colors.canvas(),
                ),
                None,
            )
        };
        let on = |piece: Piece| {
            if at == chosen {
                Piece {
                    style: colors.chosen(),
                    ..piece
                }
            } else {
                piece
            }
        };
        let mut line = Drawn {
            row: Some(at),
            ..Drawn::default()
        };
        match row {
            Row::Account => {
                line.pieces.push(label("Account"));
                line.field = Some(false);
            }
            Row::Password => {
                line.pieces.push(label("Password"));
                line.field = Some(true);
            }
            Row::Game => {
                line.pieces.push(label("Game"));
                let game = format!("‹ {} ›", game_name(self.game()));
                line.pieces
                    .push((on(Piece::new(game, colors.text(Token::Link))), None));
            }
            Row::Keep => {
                let ticked = if self.keep { "[x]" } else { "[ ]" };
                let said = format!("{ticked} Keep the password");
                line.pieces
                    .push((on(Piece::new(said, colors.canvas())), None));
            }
            Row::List => {
                line.pieces
                    .push((on(button("List characters", colors)), None));
            }
            Row::LogOut => {
                line.pieces.push((on(button("Log out", colors)), None));
                if let Some(held) = &self.held {
                    let said = format!(
                        "  Logged in as {} on {}.",
                        held.account,
                        game_name(&held.game)
                    );
                    line.pieces.push((Piece::new(said, colors.muted()), None));
                }
            }
            Row::Character(_) | Row::Kept(_) => {}
        }
        line
    }

    /// What follows the characters listed: why there are none.
    fn after_characters(&self, glance: &Glance, lines: &mut Vec<Drawn>, colors: &Colors) {
        if self.held.is_none() {
            return;
        }
        let why = match self.listing(glance) {
            None => "Waiting for the account's characters.",
            Some(listing) if listing.characters.is_empty() => {
                "This account has no character on this game."
            }
            Some(_) => return,
        };
        lines.push(Drawn::default());
        lines.push(muted(why, colors));
    }

    /// A listed character's line: its name, then Play, Add or Forget, and
    /// its star.
    fn character(
        &self,
        at: usize,
        character: &str,
        glance: &Glance,
        chosen: usize,
        colors: &Colors,
    ) -> Vec<(Piece, Option<Target>)> {
        let target = |verb: &str| Some(Target::Button(format!("hub:{verb}-listed:{character}")));
        let game = self
            .listing(glance)
            .map_or("", |listing| listing.game.as_str());
        let name = roster_name(game, character);
        let on_roster = glance
            .roster
            .iter()
            .find(|card| roster_name(&card.game, &card.character).eq_ignore_ascii_case(&name));
        let playing = glance
            .seats
            .iter()
            .any(|seat| roster_name(&seat.game, &seat.name).eq_ignore_ascii_case(&name));
        let style = if at == chosen {
            colors.chosen()
        } else {
            colors.canvas().add_modifier(Modifier::BOLD)
        };
        let mut pieces = vec![(Piece::new(format!("{character:<16}"), style), None)];
        let gap = || (Piece::new(" ", colors.canvas()), None);
        if playing {
            pieces.push((Piece::new("Playing", colors.muted()), None));
        } else {
            pieces.push((button("Play", colors), target("play")));
        }
        pieces.push(gap());
        if on_roster.is_some() {
            pieces.push((button("Forget", colors), target("forget")));
        } else {
            pieces.push((button("Add", colors), target("add")));
        }
        pieces.push(gap());
        let star = if on_roster.is_some_and(|card| card.favourite) {
            Piece::new("★", colors.text(Token::Accent))
        } else {
            Piece::new("☆", colors.muted())
        };
        pieces.push((star, target("star")));
        pieces
    }
}

/// A line the tab draws: its pieces, with what a click on each finds; the
/// row it is, when it is one; and its field, when it has one -- masked for
/// the password.
#[derive(Debug, Default)]
struct Drawn {
    pieces: Vec<(Piece, Option<Target>)>,
    row: Option<usize>,
    field: Option<bool>,
}

/// A heading over a part of the tab.
fn heading(text: &str, colors: &Colors) -> Drawn {
    Drawn {
        pieces: vec![(
            Piece::new(
                text.to_owned(),
                colors.text(Token::Accent).add_modifier(Modifier::BOLD),
            ),
            None,
        )],
        ..Drawn::default()
    }
}

/// A line of muted words.
fn muted(text: &str, colors: &Colors) -> Drawn {
    Drawn {
        pieces: vec![(Piece::new(text.to_owned(), colors.muted()), None)],
        ..Drawn::default()
    }
}

/// Forgetting the password kept for `account`, once the player says yes.
fn forget_password(account: &str) -> Asked {
    Asked::Open(Box::new(Confirm::new(
        "Forget",
        format!("Forget the password kept for {account}? Its characters then need it typed."),
        format!("Forget {account}'s password"),
        HubRequest::ForgetPassword(account.to_owned()),
    )))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{card, glance, typed};
    use super::super::{HubScreen, Tab};
    use super::*;

    /// A login by account asks for its characters; the listing that comes
    /// back offers each to play, with the password typed once.
    #[test]
    fn a_new_login_lists_the_accounts_characters_to_play() {
        let mut glance = glance(Vec::new(), Vec::new(), &[]);
        let mut hub = HubScreen {
            tab: Tab::NewLogin,
            ..HubScreen::default()
        };
        typed(&mut hub, "ashacct", &glance);
        hub.key(&Key::named("ArrowDown"), &glance);
        typed(&mut hub, "hunter2", &glance);
        hub.key(&Key::named("ArrowDown"), &glance);
        hub.key(&Key::named("ArrowRight"), &glance);
        let asked = hub.key(&Key::named("Enter"), &glance);
        assert!(asked.is_none(), "Enter on the game cycles it");
        hub.key(&Key::named("ArrowDown"), &glance);
        hub.key(&Key::named("Space"), &glance);
        hub.key(&Key::named("ArrowDown"), &glance);
        let asked = hub.key(&Key::named("Enter"), &glance);
        let Some(Asked::Ask(HubRequest::Characters(account))) = asked else {
            panic!("the characters asked for: {asked:?}");
        };
        assert_eq!(account.account, "ashacct");
        assert_eq!(account.password.expose(), "hunter2");
        assert_eq!(account.game, GAMES[2].0, "two along");
        assert!(account.remember);
        assert!(hub.form.password.0.is_empty(), "the password left the form");
        glance.listing = Some(Listing {
            account: "ashacct".to_owned(),
            game: GAMES[2].0.to_owned(),
            characters: vec!["Ashryn".to_owned()],
        });
        // Account, Password, Game, Keep, List, Log out, then Ashryn.
        hub.key(&Key::named("ArrowDown"), &glance);
        hub.key(&Key::named("ArrowDown"), &glance);
        let asked = hub.key(&Key::named("Enter"), &glance);
        let Some(Asked::Ask(HubRequest::Login(login))) = asked else {
            panic!("a login: {asked:?}");
        };
        assert_eq!(login.character, "Ashryn");
        assert_eq!(login.password.expose(), "hunter2");
        assert!(matches!(
            hub.key(&Key::typing('a'), &glance),
            Some(Asked::Ask(HubRequest::Remember(saved))) if saved.character == "Ashryn" && !saved.favourite
        ));
    }

    /// The tab draws its form, the password as dots, the cursor in the
    /// field chosen; a kept password is offered to forget.
    #[test]
    fn the_form_draws_its_fields() {
        let glance = glance(Vec::new(), vec![card("Nisugi", "one", true, false)], &[]);
        let mut form = Form::default();
        form.account.insert("one");
        form.password.0.insert("pw");
        let area = Rect::new(0, 0, 60, 14);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        let mut chosen = 1;
        let cursor = form.draw(
            &mut buf,
            area,
            &glance,
            &mut chosen,
            (&Colors::default(), &mut hits),
        );
        let row = |y: u16| -> String {
            (0..60)
                .map(|x| buf[(x, y)].symbol().to_owned())
                .collect::<String>()
                .trim_end()
                .to_owned()
        };
        assert_eq!(row(1), " Account   one");
        assert_eq!(row(2), " Password  ••");
        assert_eq!(cursor, Some((13, 2)));
        assert!(row(3).contains("‹ Prime ›"));
        assert!(row(5).contains("[List characters]"));
        assert!(row(8).contains("one") && row(8).contains("[Forget its password]"));
        assert_eq!(hits.at(1, 3), Some(&Target::Button("hub:row:2".to_owned())));
    }
}
