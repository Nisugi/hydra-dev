//! The Teams tab: the teams kept, each launched with Enter, and the editor
//! that makes and changes them, over the hub.
//!
//! A team is roster characters started together, each of its windows kept
//! where it was put for that team. One character per account, since an
//! account plays one at a time: once one is ticked, the others on its
//! account cannot be. Each team starts its characters in its own mode:
//! their play windows, headless, or for the web page.

use hydra_board::Glance;
use hydra_ui::theme::Token;
use hydra_ui::{HubRequest, RosterCard, TeamCard, TeamMode};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};

use super::{
    Asked, Confirm, button, buttons, enter, field, game_name, letter, moved_in_list, roster_name,
    space,
};
use crate::Context;
use crate::edit::LineEdit;
use crate::hits::{Hits, Target};
use crate::overlay::{Next, Overlay, say};
use crate::text::Piece;
use crate::theme::Colors;
use crate::wire::{Key, Mods};

/// The tab's keys, as the line under the tabs says them.
pub(super) const HINT: &str =
    "↑↓: choose · Enter or l: launch · e: edit · n: new team · f: forget · Tab or 1-4: tabs";

/// The rows each team takes on the tab: its name, its characters, its
/// buttons, and a row between.
const TEAM_ROWS: u16 = 4;

/// `member` (`GAME:Name`) as the hub says it: its name alone.
fn said(member: &str) -> &str {
    member.split_once(':').map_or(member, |(_, name)| name)
}

/// Whether `member` (`GAME:Name`) is on the table.
fn playing(glance: &Glance, member: &str) -> bool {
    glance
        .seats
        .iter()
        .any(|seat| roster_name(&seat.game, &seat.name).eq_ignore_ascii_case(member))
}

/// Launching, editing or forgetting team `team`, as `verb` says.
fn does(verb: &str, team: &TeamCard, roster: &[RosterCard]) -> Option<Asked> {
    match verb {
        "launch" => Some(Asked::Ask(HubRequest::LaunchTeam(team.name.clone()))),
        "edit" => Some(Asked::Open(Box::new(TeamEditor::new(Some(team), roster)))),
        "forget" => Some(Asked::Open(Box::new(Confirm::new(
            "Forget",
            format!(
                "Forget the team {}? Its characters stay on the roster.",
                team.name
            ),
            format!("Forget {}", team.name),
            HubRequest::ForgetTeam(team.name.clone()),
        )))),
        _ => None,
    }
}

/// `key` pressed on the tab, the team chosen `chosen`.
pub(super) fn key(key: &Key, chosen: &mut usize, glance: &Glance) -> Option<Asked> {
    if letter(key) == Some('n') {
        return Some(Asked::Open(Box::new(TeamEditor::new(None, &glance.roster))));
    }
    if moved_in_list(key, chosen, glance.teams.len()) {
        return None;
    }
    let team = glance.teams.get(*chosen)?;
    let verb = if enter(key) {
        "launch"
    } else {
        match letter(key) {
            Some('l') => "launch",
            Some('e') => "edit",
            Some('f') => "forget",
            _ => return None,
        }
    };
    does(verb, team, &glance.roster)
}

/// A click on one of the tab's places: `verb` done to the team at `what`.
pub(super) fn click(
    (verb, what): (&str, &str),
    chosen: &mut usize,
    glance: &Glance,
) -> Option<Asked> {
    if verb == "new-team" {
        return Some(Asked::Open(Box::new(TeamEditor::new(None, &glance.roster))));
    }
    let at = what.parse::<usize>().ok()?;
    let team = glance.teams.get(at)?;
    *chosen = at;
    match verb {
        "launch" => does("launch", team, &glance.roster),
        "edit-team" => does("edit", team, &glance.roster),
        "forget-team" => does("forget", team, &glance.roster),
        _ => None,
    }
}

/// Draw the tab in `area`: New team, then each team, scrolled so the one
/// chosen shows.
pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    glance: &Glance,
    chosen: &mut usize,
    (colors, hits): (&Colors, &mut Hits),
) {
    let x = area.x + 1;
    let width = area.width.saturating_sub(2);
    buttons(
        buf,
        (x, area.y, width),
        vec![(
            button("New team", colors),
            Some(Target::Button("hub:new-team:".to_owned())),
        )],
        hits,
    );
    let list = Rect::new(
        area.x,
        area.y + 2,
        area.width,
        area.height.saturating_sub(2),
    );
    if glance.teams.is_empty() {
        say(
            buf,
            Rect::new(x, list.y, width, list.height),
            0,
            "No team yet. A team starts its characters together, each window where you put it for that team.",
            colors,
            Token::Muted,
        );
        return;
    }
    *chosen = (*chosen).min(glance.teams.len() - 1);
    let fit = usize::from((list.height / TEAM_ROWS).max(1));
    let first = (*chosen + 1).saturating_sub(fit);
    for (row, (at, team)) in glance
        .teams
        .iter()
        .enumerate()
        .skip(first)
        .take(fit)
        .enumerate()
    {
        let y = list.y + u16::try_from(row).unwrap_or(0) * TEAM_ROWS;
        if y + 2 >= list.y + list.height {
            break;
        }
        let place = Rect::new(area.x, y, area.width, 3);
        team_rows(
            buf,
            place,
            (at, team, at == *chosen),
            glance,
            (colors, hits),
        );
    }
}

/// Team `team`, at `at` among the teams, in `place`: its name, its
/// characters and how it starts, and its buttons.
fn team_rows(
    buf: &mut Buffer,
    place: Rect,
    (at, team, chosen): (usize, &TeamCard, bool),
    glance: &Glance,
    (colors, hits): (&Colors, &mut Hits),
) {
    let (x, y) = (place.x + 1, place.y);
    let width = place.width.saturating_sub(2);
    let target = |verb: &str| Some(Target::Button(format!("hub:{verb}:{at}")));
    let name_style = if chosen {
        buf.set_style(Rect::new(place.x, y, place.width, 1), colors.chosen());
        colors.chosen().add_modifier(Modifier::BOLD)
    } else {
        colors.canvas().add_modifier(Modifier::BOLD)
    };
    hits.add(place, Target::Button(format!("hub:team:{at}")));
    buttons(
        buf,
        (x, y, width),
        vec![(Piece::new(team.name.clone(), name_style), None)],
        hits,
    );
    let members: Vec<String> = team
        .members
        .iter()
        .map(|member| {
            if playing(glance, member) {
                format!("{} (playing)", said(member))
            } else {
                said(member).to_owned()
            }
        })
        .collect();
    let line = format!("{} · {}", members.join(", "), team.mode.said());
    buttons(
        buf,
        (x, y + 1, width),
        vec![(Piece::new(line, colors.muted()), None)],
        hits,
    );
    let gap = || (Piece::new(" ", colors.canvas()), None);
    buttons(
        buf,
        (x, y + 2, width),
        vec![
            (button("Launch", colors), target("launch")),
            gap(),
            (button("Edit", colors), target("edit-team")),
            gap(),
            (button("Forget", colors), target("forget-team")),
        ],
        hits,
    );
}

/// One row of the team editor.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    /// The team's name.
    Name,
    /// How it starts.
    Mode,
    /// The roster's character at this place in the editor's roster.
    Member(usize),
    /// A character the team keeps that the roster has forgotten.
    Gone(String),
    /// Keep the team.
    Save,
    /// Leave it as it was.
    Cancel,
}

/// The team editor, over the hub: the team's name, how it starts, and the
/// roster to tick its characters from, one per account; then Save team.
#[derive(Debug)]
pub(super) struct TeamEditor {
    /// The name of the team it changes; `None` for a new one.
    was: Option<String>,
    name: LineEdit,
    /// The characters ticked, each as the roster names it.
    members: Vec<String>,
    mode: TeamMode,
    /// The roster, starred first, then by name.
    roster: Vec<RosterCard>,
    /// The row chosen.
    chosen: usize,
    /// Where each row was drawn, for a click.
    drawn: Vec<(Rect, Row)>,
}

impl TeamEditor {
    /// The editor on `team`, or on a new one, ticking from `roster`.
    pub(super) fn new(team: Option<&TeamCard>, roster: &[RosterCard]) -> Self {
        let mut roster = roster.to_vec();
        roster.sort_by_key(|card| (!card.favourite, card.character.to_lowercase()));
        Self {
            was: team.map(|team| team.name.clone()),
            name: LineEdit::of(team.map_or("", |team| team.name.as_str())),
            members: team.map_or_else(Vec::new, |team| team.members.clone()),
            mode: team.map_or_else(TeamMode::default, |team| team.mode),
            roster,
            chosen: 0,
            drawn: Vec::new(),
        }
    }

    /// Its rows, in order.
    fn rows(&self) -> Vec<Row> {
        let mut rows = vec![Row::Name, Row::Mode];
        rows.extend((0..self.roster.len()).map(Row::Member));
        rows.extend(self.gone().into_iter().map(Row::Gone));
        rows.extend([Row::Save, Row::Cancel]);
        rows
    }

    /// The characters ticked that the roster no longer has.
    fn gone(&self) -> Vec<String> {
        self.members
            .iter()
            .filter(|member| self.card_of(member).is_none())
            .cloned()
            .collect()
    }

    /// The roster card `member` (`GAME:Name`) is, while on the roster.
    fn card_of(&self, member: &str) -> Option<&RosterCard> {
        self.roster
            .iter()
            .find(|card| roster_name(&card.game, &card.character).eq_ignore_ascii_case(member))
    }

    /// Whether `member` is ticked.
    fn has(&self, member: &str) -> bool {
        self.members
            .iter()
            .any(|ticked| ticked.eq_ignore_ascii_case(member))
    }

    /// Another ticked character on `card`'s account, which `card` cannot
    /// join.
    fn taken(&self, card: &RosterCard) -> Option<&RosterCard> {
        let name = roster_name(&card.game, &card.character);
        self.members
            .iter()
            .filter(|member| !member.eq_ignore_ascii_case(&name))
            .filter_map(|member| self.card_of(member))
            .find(|other| other.account.eq_ignore_ascii_case(&card.account))
    }

    /// The roster's character at `at` ticked, or unticked: refused, with
    /// why, when another on its account is ticked.
    fn toggle(&mut self, at: usize) -> Result<(), String> {
        let Some(card) = self.roster.get(at) else {
            return Ok(());
        };
        let name = roster_name(&card.game, &card.character);
        if self.has(&name) {
            self.members
                .retain(|member| !member.eq_ignore_ascii_case(&name));
            return Ok(());
        }
        if let Some(other) = self.taken(card) {
            return Err(format!(
                "{} is on this account already: an account plays one at a time.",
                other.character
            ));
        }
        self.members.push(name);
        Ok(())
    }

    /// The mode after the one chosen (`forward`), or before it, round.
    fn cycle(&mut self, forward: bool) {
        let count = TeamMode::ALL.len();
        let at = TeamMode::ALL
            .iter()
            .position(|mode| *mode == self.mode)
            .unwrap_or(0);
        let at = if forward {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        self.mode = TeamMode::ALL[at];
    }

    /// The team as it is to be kept; why not, when it cannot be.
    fn request(&self) -> Result<HubRequest, &'static str> {
        let name = self.name.text().trim();
        if name.is_empty() {
            return Err("A team needs a name.");
        }
        if name.contains(':') {
            return Err("A team's name cannot hold a colon.");
        }
        if self.members.is_empty() {
            return Err("A team needs a character: tick one with Space.");
        }
        Ok(HubRequest::SaveTeam {
            was: self.was.clone(),
            team: TeamCard {
                name: name.to_owned(),
                members: self.members.clone(),
                mode: self.mode,
            },
        })
    }

    /// The team kept, when it can be.
    fn save(&self, context: &Context) -> Next {
        match self.request() {
            Ok(request) => {
                context.sessions.ask(request, &context.runtime);
                Next::Close
            }
            Err(why) => Next::Tell(why.to_owned()),
        }
    }

    /// Row `row` done: Enter, Space or a click on it.
    fn act(&mut self, row: &Row, context: &Context) -> Next {
        match row {
            Row::Name => Next::Stay,
            Row::Mode => {
                self.cycle(true);
                Next::Stay
            }
            Row::Member(at) => match self.toggle(*at) {
                Ok(()) => Next::Stay,
                Err(why) => Next::Tell(why),
            },
            Row::Gone(member) => {
                self.members.retain(|kept| kept != member);
                Next::Stay
            }
            Row::Save => self.save(context),
            Row::Cancel => Next::Close,
        }
    }

    /// What the editor shows, a line at a time: what each says, and the
    /// row it is, when it is one; `chosen` marked.
    fn lines(&self, chosen: Option<&Row>, colors: &Colors) -> Vec<(Vec<Piece>, Option<Row>)> {
        let style = |row: &Row, base: Style| {
            if chosen == Some(row) {
                colors.chosen()
            } else {
                base
            }
        };
        // Each line: what it says, and the row it is, when it is one.
        let mut lines: Vec<(Vec<Piece>, Option<Row>)> = Vec::new();
        lines.push((Vec::new(), Some(Row::Name)));
        lines.push((
            if self.name.text().contains(':') {
                vec![Piece::new(
                    "A team's name cannot hold a colon.",
                    colors.text(Token::Wrong),
                )]
            } else {
                Vec::new()
            },
            None,
        ));
        lines.push((
            vec![
                Piece::new("Starts with ", colors.canvas()),
                Piece::new(
                    format!("‹ {} ›", self.mode.said()),
                    style(&Row::Mode, colors.text(Token::Link)),
                ),
            ],
            Some(Row::Mode),
        ));
        lines.push((vec![Piece::new(self.mode.help(), colors.muted())], None));
        lines.push((
            vec![Piece::new(
                "One character per account: an account plays one at a time. Space ticks.",
                colors.muted(),
            )],
            None,
        ));
        for (at, card) in self.roster.iter().enumerate() {
            let name = roster_name(&card.game, &card.character);
            let ticked = self.has(&name);
            let taken = if ticked { None } else { self.taken(card) };
            let base = if taken.is_some() {
                colors.muted()
            } else {
                colors.canvas()
            };
            let mut pieces = vec![Piece::new(
                format!(
                    "{} {} — {} · {}",
                    if ticked { "[x]" } else { "[ ]" },
                    card.character,
                    game_name(&card.game),
                    card.account
                ),
                style(&Row::Member(at), base),
            )];
            if let Some(other) = taken {
                pieces.push(Piece::new(
                    format!("  {} is on this account already", other.character),
                    colors.muted(),
                ));
            }
            lines.push((pieces, Some(Row::Member(at))));
        }
        for member in self.gone() {
            let row = Row::Gone(member.clone());
            lines.push((
                vec![Piece::new(
                    format!("[x] {} — not on the roster", said(&member)),
                    style(&row, colors.canvas()),
                )],
                Some(row),
            ));
        }
        lines.push((Vec::new(), None));
        lines.push((Vec::new(), Some(Row::Save)));
        lines
    }
}

impl Overlay for TeamEditor {
    fn title(&self) -> String {
        if self.was.is_some() {
            "Change the team".to_owned()
        } else {
            "A new team".to_owned()
        }
    }

    fn key(&mut self, key: &Key, context: &Context) -> Next {
        let rows = self.rows();
        self.chosen = self.chosen.min(rows.len() - 1);
        if key.name == "Escape" {
            return Next::Close;
        }
        if key.name == "KeyS" && key.mods == Mods(Mods::CTRL) {
            return self.save(context);
        }
        let back = key.mods.has(Mods::SHIFT);
        match key.name.as_str() {
            "ArrowUp" | "Numpad8" => {
                self.chosen = self.chosen.saturating_sub(1);
                return Next::Stay;
            }
            "ArrowDown" | "Numpad2" => {
                self.chosen = (self.chosen + 1).min(rows.len() - 1);
                return Next::Stay;
            }
            "Tab" => {
                self.chosen = if back {
                    (self.chosen + rows.len() - 1) % rows.len()
                } else {
                    (self.chosen + 1) % rows.len()
                };
                return Next::Stay;
            }
            _ => {}
        }
        let row = rows[self.chosen].clone();
        match row {
            Row::Name if enter(key) => {
                self.chosen += 1;
                Next::Stay
            }
            Row::Name => {
                self.name.key(key);
                Next::Stay
            }
            Row::Mode if matches!(key.name.as_str(), "ArrowLeft" | "ArrowRight") => {
                self.cycle(key.name == "ArrowRight");
                Next::Stay
            }
            _ if enter(key) || space(key) => self.act(&row, context),
            _ => Next::Stay,
        }
    }

    fn paste(&mut self, text: &str, _context: &Context) -> Next {
        if self.rows().get(self.chosen) == Some(&Row::Name) {
            self.name.insert(text);
        }
        Next::Stay
    }

    fn click(&mut self, col: u16, row: u16, context: &Context) -> Next {
        let found = self
            .drawn
            .iter()
            .find(|(rect, _)| rect.contains(Position::new(col, row)))
            .map(|(_, row)| row.clone());
        let Some(found) = found else {
            return Next::Stay;
        };
        if let Some(at) = self.rows().iter().position(|row| *row == found) {
            self.chosen = at;
        }
        self.act(&found, context)
    }

    fn size(&self) -> (u16, u16) {
        (70, 80)
    }

    fn draw(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        (_, colors, _): (&Context, &Colors, &mut Hits),
    ) -> Option<(u16, u16)> {
        let rows = self.rows();
        self.chosen = self.chosen.min(rows.len() - 1);
        let chosen = rows.get(self.chosen).cloned();
        let lines = self.lines(chosen.as_ref(), colors);
        let at_save = lines.len() - 1;
        // In sight: the chosen row's line, the name at the top when it fits.
        let chosen_line = lines
            .iter()
            .position(|(_, row)| row.is_some() && row.as_ref() == chosen.as_ref())
            .unwrap_or(at_save);
        let height = usize::from(area.height);
        let first = (chosen_line + 1).saturating_sub(height);
        self.drawn.clear();
        let mut cursor = None;
        for (shown, (pieces, row)) in lines.iter().enumerate().skip(first).take(height) {
            let y = area.y + u16::try_from(shown - first).unwrap_or(0);
            let line = Rect::new(area.x, y, area.width, 1);
            match row {
                Some(Row::Name) => {
                    let label = buttons(
                        buf,
                        (area.x, y, area.width),
                        vec![(Piece::new("Name        ", colors.canvas()), None)],
                        &mut Hits::default(),
                    );
                    let width = area.width.saturating_sub(label).min(40);
                    cursor = field(
                        buf,
                        (area.x + label, y, width),
                        (&self.name, false),
                        (chosen == Some(Row::Name), colors),
                    )
                    .or(cursor);
                    self.drawn.push((line, Row::Name));
                }
                Some(Row::Save) => {
                    let save = button("Save team", colors);
                    let save_width = u16::try_from(save.text.chars().count()).unwrap_or(0);
                    let mark = |row: &Row, mut piece: Piece| {
                        if chosen.as_ref() == Some(row) {
                            piece.style = colors.chosen();
                        }
                        piece
                    };
                    let took = buttons(
                        buf,
                        (area.x, y, area.width),
                        vec![
                            (mark(&Row::Save, save), None),
                            (Piece::new("  ", colors.canvas()), None),
                            (mark(&Row::Cancel, button("Cancel", colors)), None),
                        ],
                        &mut Hits::default(),
                    );
                    self.drawn
                        .push((Rect::new(area.x, y, save_width, 1), Row::Save));
                    self.drawn.push((
                        Rect::new(
                            area.x + save_width + 2,
                            y,
                            took.saturating_sub(save_width + 2),
                            1,
                        ),
                        Row::Cancel,
                    ));
                }
                _ => {
                    buttons(
                        buf,
                        (area.x, y, area.width),
                        pieces.iter().cloned().map(|piece| (piece, None)).collect(),
                        &mut Hits::default(),
                    );
                    if let Some(row) = row {
                        self.drawn.push((line, row.clone()));
                    }
                }
            }
        }
        cursor
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{card, glance};
    use super::*;

    /// Nisugi and Nerten share an account; Ashryn has her own.
    fn roster() -> Vec<RosterCard> {
        vec![
            card("Nisugi", "one", true, false),
            card("Nerten", "one", true, false),
            card("Ashryn", "two", true, false),
        ]
    }

    /// The roster's place of `character` in the editor's order.
    fn at(editor: &TeamEditor, character: &str) -> usize {
        editor
            .roster
            .iter()
            .position(|card| card.character == character)
            .unwrap_or(usize::MAX)
    }

    /// Once Nisugi is ticked, Nerten on the same account cannot be; Ashryn
    /// can, and the team is kept with the two, headless as chosen.
    #[test]
    fn a_team_takes_one_character_per_account() {
        let mut editor = TeamEditor::new(None, &roster());
        assert_eq!(editor.request(), Err("A team needs a name."));
        editor.name.insert("Hunt");
        assert!(editor.toggle(at(&editor, "Nisugi")).is_ok());
        let refused = editor.toggle(at(&editor, "Nerten"));
        assert!(
            matches!(&refused, Err(why) if why.starts_with("Nisugi is on this account already")),
            "{refused:?}"
        );
        assert!(editor.toggle(at(&editor, "Ashryn")).is_ok());
        editor.cycle(true);
        assert_eq!(editor.mode, TeamMode::Headless);
        assert_eq!(
            editor.request(),
            Ok(HubRequest::SaveTeam {
                was: None,
                team: TeamCard {
                    name: "Hunt".to_owned(),
                    members: vec!["GS3:Nisugi".to_owned(), "GS3:Ashryn".to_owned()],
                    mode: TeamMode::Headless,
                },
            })
        );
        assert!(editor.toggle(at(&editor, "Nisugi")).is_ok(), "unticked");
        assert!(editor.toggle(at(&editor, "Nerten")).is_ok(), "now free");
    }

    /// A team kept is changed under its old name; one the roster forgot is
    /// offered to untick; a colon is refused.
    #[test]
    fn a_kept_team_is_changed() {
        let team = TeamCard {
            name: "Hunt".to_owned(),
            members: vec!["GS3:Nisugi".to_owned(), "GS3:Dicate".to_owned()],
            mode: TeamMode::Web,
        };
        let mut editor = TeamEditor::new(Some(&team), &roster());
        assert_eq!(editor.title(), "Change the team");
        assert!(editor.rows().contains(&Row::Gone("GS3:Dicate".to_owned())));
        editor.name.set("Hunt:2");
        assert_eq!(editor.request(), Err("A team's name cannot hold a colon."));
        editor.name.set("Hunting");
        let Ok(HubRequest::SaveTeam { was, team }) = editor.request() else {
            panic!("kept");
        };
        assert_eq!(was.as_deref(), Some("Hunt"));
        assert_eq!(team.name, "Hunting");
        assert_eq!(team.mode, TeamMode::Web);
    }

    /// Enter launches the team chosen; e opens its editor; n a new one.
    #[test]
    fn a_kept_team_launches_with_enter() {
        let mut glance = glance(Vec::new(), roster(), &[]);
        glance.teams = vec![TeamCard {
            name: "Hunt".to_owned(),
            members: vec!["GS3:Nisugi".to_owned()],
            mode: TeamMode::Gui,
        }];
        let mut chosen = 0;
        assert!(matches!(
            key(&Key::named("Enter"), &mut chosen, &glance),
            Some(Asked::Ask(HubRequest::LaunchTeam(name))) if name == "Hunt"
        ));
        assert!(matches!(
            key(&Key::typing('e'), &mut chosen, &glance),
            Some(Asked::Open(_))
        ));
        assert!(matches!(
            key(&Key::typing('n'), &mut chosen, &glance),
            Some(Asked::Open(_))
        ));
        let area = Rect::new(0, 0, 60, 10);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        draw(
            &mut buf,
            area,
            &glance,
            &mut chosen,
            (&Colors::default(), &mut hits),
        );
        let row = |y: u16| -> String { (0..60).map(|x| buf[(x, y)].symbol().to_owned()).collect() };
        assert!(row(2).contains("Hunt"));
        assert!(row(3).contains("Nisugi · play windows"), "{}", row(3));
        assert_eq!(
            hits.at(2, 4),
            Some(&Target::Button("hub:launch:0".to_owned()))
        );
    }
}
