//! The quick bar, whatever draws it: one widget for the game's quick bars,
//! a script's, and the player's own pages.
//!
//! The game sends its bars as dialogs of links -- `quick` (the main one),
//! `quick-combat` and `quick-simu` -- and says which to show with
//! `<switchQuickBar id=>` (the model keeps it as `Dialogs::quick_bar`). A
//! Lich script opens a bar of its own the same way, a dialog at
//! `location='quickBar'` -- foreach.lic's, `quick-foreach-1`, says how far
//! it has come -- shown while it is open and gone when the script closes
//! it. Every page there is to show: the game's, a script's, then the
//! player's own, each a list of links made on the widget's settings page.
//!
//! **Which page shows.** The game's switch, until the player picks one of
//! their own; the pick holds until the game switches again, then the
//! game's shows. Picking the game's bar or a script's asks the game to
//! switch, `_qlink change <id>`, as Wrayth does: the game sends that bar
//! afresh, and a script listening for it answers for its own. A bar is its
//! labels, separators and links. A link sends its command as if typed -- a
//! script's as the player's own, a game's once checked; a game link whose
//! command is `url:` opens that page of play.net instead.

use hydra_model::GameState;
use hydra_model::state::dialogs::{Dialog, Part as DialogPart};
use serde::{Deserialize, Serialize};

use crate::settings::{Row, RowKind, Value};

/// The game's quick bars, in the menu's order: dialog id, and its name when
/// the game gives it no title.
pub const GAME_PAGES: [(&str, &str); 3] = [
    ("quick", "Main"),
    ("quick-combat", "Combat"),
    ("quick-simu", "Information"),
];

/// Where a game link's `url:` path is.
const SITE: &str = "https://www.play.net";

/// The key the widget sets when a page is picked; written `page\nduring`.
pub const PICK: &str = "picked";
/// The settings page's key for the player's links.
pub const LINKS: &str = "links";

/// A Quick widget's own settings, kept with the layout.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickLook {
    /// The player's own links: page, name, command. A page is every link
    /// that names it, in the order they come.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<[String; 3]>,
    /// The page the player picked, and the game's bar when they did: the pick
    /// holds while the game's bar is still that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<Picked>,
}

/// A page picked from the menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picked {
    /// The page: a game bar's dialog id, or the player's page's name.
    pub page: String,
    /// The game's bar when it was picked.
    pub during: Option<String>,
}

/// One page the menu offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// What it is known by: a bar's dialog id, or the player's page's name.
    pub key: String,
    /// What the player calls it.
    pub name: String,
    /// The player's own, rather than a bar the game or a script sent.
    pub own: bool,
}

impl QuickLook {
    /// The player's pages, each named once, in the order their links come.
    #[must_use]
    pub fn own_pages(&self) -> Vec<String> {
        let mut pages: Vec<String> = Vec::new();
        for [page, ..] in &self.links {
            if !page.is_empty() && !pages.contains(page) {
                pages.push(page.clone());
            }
        }
        pages
    }
}

/// `words` with a capital.
fn capitalised(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Every page there is to show: the game's bars it has sent, a script's
/// that are open, then the player's.
#[must_use]
pub fn pages(state: Option<&GameState>, look: &QuickLook) -> Vec<Page> {
    let mut pages: Vec<Page> = GAME_PAGES
        .iter()
        .filter_map(|(id, name)| {
            let dialog = state?.dialogs.get(id)?;
            let name = dialog
                .title
                .as_deref()
                .filter(|title| !title.is_empty() && *id != "quick")
                .map_or_else(|| (*name).to_owned(), capitalised);
            Some(Page {
                key: (*id).to_owned(),
                name,
                own: false,
            })
        })
        .collect();
    let others = state.into_iter().flat_map(|state| state.dialogs.iter());
    pages.extend(
        others
            .filter(|(id, dialog)| {
                dialog.open
                    && dialog.location() == Some("quickBar")
                    && !GAME_PAGES.iter().any(|(game, _)| game == id)
            })
            .map(|(id, dialog)| Page {
                key: id.to_owned(),
                name: dialog
                    .title
                    .as_deref()
                    .filter(|title| !title.is_empty())
                    .map_or_else(|| id.to_owned(), capitalised),
                own: false,
            }),
    );
    pages.extend(look.own_pages().into_iter().map(|page| Page {
        key: page.clone(),
        name: page,
        own: true,
    }));
    pages
}

/// The page that shows: the pick while the game's bar is the one it was
/// picked over, else the bar switched to, else the main one. A switch may
/// name one of the player's own pages (`.quick`, a script's
/// `<switchQuickBar>`), in either case.
#[must_use]
pub fn showing(state: Option<&GameState>, look: &QuickLook) -> String {
    let game = state.and_then(|state| state.dialogs.quick_bar.clone());
    if let Some(picked) = &look.picked
        && picked.during == game
    {
        return picked.page.clone();
    }
    let shown = game.unwrap_or_else(|| "quick".to_owned());
    look.own_pages()
        .into_iter()
        .find(|page| page.eq_ignore_ascii_case(&shown))
        .unwrap_or(shown)
}

/// Whether `page` is a bar the game or a script sends, rather than the
/// player's own, among `pages`.
#[must_use]
pub fn sent(pages: &[Page], page: &str) -> bool {
    pages.iter().any(|each| each.key == page && !each.own)
        || GAME_PAGES.iter().any(|(id, _)| *id == page)
}

/// What a link on a bar does when clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarLink {
    /// A script's link: the player's own, sent as typed, a Lich command
    /// among them.
    Typed(String),
    /// A game link to a page of play.net, opened in the browser.
    Url(String),
    /// A game link: its command, sent once checked.
    Game(String),
}

/// One part of a bar the game or a script sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarPart {
    /// A label's words.
    Label(String),
    /// A separator, with its words when it has them.
    Separator(Option<String>),
    /// A link: its words, and what a click does.
    Link {
        /// What it says.
        words: String,
        /// What a click does.
        does: BarLink,
    },
}

/// The bar `dialog`'s parts, the game's or a script's, in its order: its
/// labels, its separators and their words, and its links.
#[must_use]
pub fn parts(dialog: &Dialog) -> Vec<BarPart> {
    let mut parts = Vec::new();
    for (_, part) in &dialog.parts {
        let (kind, attrs) = match part {
            DialogPart::Label(words) => {
                parts.push(BarPart::Label(words.trim().to_owned()));
                continue;
            }
            DialogPart::Widget { kind, attrs } => (kind, attrs),
            DialogPart::Bar { .. } => continue,
        };
        let get = |name: &str| {
            attrs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        if kind == "sep" {
            let words = get("value").filter(|words| !words.is_empty());
            parts.push(BarPart::Separator(words.map(str::to_owned)));
            continue;
        }
        if kind != "link" {
            continue;
        }
        let (Some(words), Some(command)) = (get("value"), get("cmd")) else {
            continue;
        };
        let does = if dialog.scripted {
            BarLink::Typed(command.to_owned())
        } else if let Some(path) = command.strip_prefix("url:") {
            BarLink::Url(if path.starts_with("http") {
                path.to_owned()
            } else {
                format!("{SITE}{path}")
            })
        } else {
            BarLink::Game(command.to_owned())
        };
        parts.push(BarPart::Link {
            words: words.to_owned(),
            does,
        });
    }
    parts
}

/// The widget's settings page: the player's links, a row each.
#[must_use]
pub fn rows(look: Option<&QuickLook>) -> Vec<Row> {
    let links = look.map(|look| look.links.clone()).unwrap_or_default();
    vec![Row {
        key: LINKS.to_owned(),
        label: "Your own links".to_owned(),
        help: "Each a page, the words shown and the command sent. A page is \
               every link that names it; it is offered in the bar's menu \
               after the game's own."
            .to_owned(),
        kind: RowKind::Table(vec![
            "Page".to_owned(),
            "Name".to_owned(),
            "Command".to_owned(),
        ]),
        value: Value::Table(links.iter().map(|cells| cells.to_vec()).collect()),
        here: false,
        from: None,
    }]
}

/// Set `key` to `to` on `look`, as the settings page or the bar writes it;
/// `None` back to none.
///
/// # Errors
///
/// A key it does not have, or links not written as rows of three.
pub fn set(look: &mut QuickLook, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        LINKS => {
            look.links = match to {
                None => Vec::new(),
                Some(written) => {
                    let rows: Vec<Vec<String>> = serde_json::from_str(written)
                        .map_err(|_| "links are rows of page, name and command".to_owned())?;
                    rows.into_iter()
                        .map(|mut cells| {
                            cells.resize(3, String::new());
                            [cells.remove(0), cells.remove(0), cells.remove(0)]
                        })
                        .collect()
                }
            };
        }
        PICK => {
            look.picked = to.map(|written| {
                let (page, during) = written.split_once('\n').unwrap_or((written, ""));
                Picked {
                    page: page.to_owned(),
                    during: (!during.is_empty()).then(|| during.to_owned()),
                }
            });
        }
        _ => return Err(format!("the quick bar has no {key}")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with(markup: &str) -> GameState {
        let mut state = GameState::default();
        for frame in hydra_protocol::Parser::new().push_bytes(markup.as_bytes()) {
            state.apply(&frame);
        }
        state
    }

    const BARS: &str = concat!(
        "<openDialog id='quick' location='quickBar' title='main'>",
        "<dialogData id='quick' clear='true'><link id='1' value='look' cmd='look'/></dialogData></openDialog>\n",
        "<openDialog id='quick-simu' location='quickBar' title='information'>",
        "<dialogData id='quick-simu' clear='true'><link id='1' value='news' cmd='url:/gs4/news.asp'/></dialogData></openDialog>\n",
    );

    #[test]
    fn the_pages_are_the_games_then_the_players() {
        let state = state_with(BARS);
        let mut look = QuickLook::default();
        set(&mut look, LINKS, Some(r#"[["Hunt","stance","stance off"],["Hunt","hide","hide"],["Town","bank","go2 bank"]]"#)).expect("set");
        let names: Vec<String> = pages(Some(&state), &look)
            .into_iter()
            .map(|page| page.name)
            .collect();
        assert_eq!(names, ["Main", "Information", "Hunt", "Town"]);
    }

    #[test]
    fn a_pick_holds_until_the_game_switches() {
        let mut state = state_with(&format!("{BARS}<switchQuickBar id=\"quick\"/>\n"));
        let mut look = QuickLook::default();
        assert_eq!(showing(Some(&state), &look), "quick");
        set(&mut look, PICK, Some("quick-simu\nquick")).expect("set");
        assert_eq!(showing(Some(&state), &look), "quick-simu", "picked");
        for frame in
            hydra_protocol::Parser::new().push_bytes(b"<switchQuickBar id=\"quick-combat\"/>\n")
        {
            state.apply(&frame);
        }
        assert_eq!(
            showing(Some(&state), &look),
            "quick-combat",
            "the game switched"
        );
    }

    #[test]
    fn links_not_in_rows_are_refused_and_short_rows_filled() {
        let mut look = QuickLook::default();
        assert!(set(&mut look, LINKS, Some("not json")).is_err());
        set(&mut look, LINKS, Some(r#"[["Hunt","hide"]]"#)).expect("set");
        assert_eq!(
            look.links,
            [["Hunt".to_owned(), "hide".to_owned(), String::new()]]
        );
        assert!(set(&mut look, "colour", None).is_err());
    }

    /// foreach.lic's bar, as its script opens it.
    const FOREACH: &str = concat!(
        "<openDialog id=\"quick-foreach-1\" location=\"quickBar\" title=\"foreach\">",
        "<dialogData id=\"quick-foreach-1\" clear=\"true\">",
        "<label id=\"foreachLabel-1\" value=\"Foreach: \"/><label id=\"foreachStatusLabel-1\" value=\"Running\"/>",
        "<sep/><link id=\"foreachKill-1\" value=\"stop\" cmd=\";kill foreach\"/><sep/>",
        "<sep id=\"foreachItemData-1\" value=\"[1/3] (33%)\"/>",
        "</dialogData></openDialog><switchQuickBar id=\"quick-foreach-1\" />\n",
    );

    /// The state with `BARS` from the game, then foreach's bar from a
    /// script, as the session folds a script's in.
    fn with_foreach() -> GameState {
        let mut state = state_with(BARS);
        for frame in hydra_protocol::Parser::new().push_bytes(FOREACH.as_bytes()) {
            state.apply(&frame);
            state.dialogs.scripted(&frame);
        }
        state
    }

    /// A script's bar is a page while it is open, after the game's, named
    /// by its title; closed, it is gone.
    #[test]
    fn a_scripts_bar_is_a_page_while_it_is_open() {
        let mut state = with_foreach();
        let names = |state: &GameState| -> Vec<String> {
            pages(Some(state), &QuickLook::default())
                .into_iter()
                .map(|page| page.name)
                .collect()
        };
        assert_eq!(names(&state), ["Main", "Information", "Foreach"]);
        assert_eq!(
            showing(Some(&state), &QuickLook::default()),
            "quick-foreach-1"
        );
        for frame in
            hydra_protocol::Parser::new().push_bytes(b"<closeDialog id=\"quick-foreach-1\" />\n")
        {
            state.apply(&frame);
        }
        assert_eq!(names(&state), ["Main", "Information"]);
    }

    /// A script's bar is its labels, its separators and its links, each
    /// link the player's own; a game link to `url:` opens play.net's page.
    #[test]
    fn a_bars_parts_are_its_labels_separators_and_links() {
        let state = with_foreach();
        let foreach = parts(state.dialogs.get("quick-foreach-1").expect("open"));
        assert_eq!(
            foreach,
            [
                BarPart::Label("Foreach:".to_owned()),
                BarPart::Label("Running".to_owned()),
                BarPart::Separator(None),
                BarPart::Link {
                    words: "stop".to_owned(),
                    does: BarLink::Typed(";kill foreach".to_owned()),
                },
                BarPart::Separator(None),
                BarPart::Separator(Some("[1/3] (33%)".to_owned())),
            ]
        );
        let news = parts(state.dialogs.get("quick-simu").expect("sent"));
        assert_eq!(
            news,
            [BarPart::Link {
                words: "news".to_owned(),
                does: BarLink::Url("https://www.play.net/gs4/news.asp".to_owned()),
            }]
        );
        let main = parts(state.dialogs.get("quick").expect("sent"));
        assert!(
            matches!(&main[..], [BarPart::Link { does: BarLink::Game(command), .. }] if command == "look")
        );
    }
}
