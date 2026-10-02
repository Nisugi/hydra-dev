//! The quick bar: one widget for the game's three quick bars and the
//! player's own pages (the author, 2026-10-02).
//!
//! The game sends its bars as dialogs of links -- `quick` (the main one),
//! `quick-combat` and `quick-simu` -- and says which to show with
//! `<switchQuickBar id=>` (the model keeps it as `Dialogs::quick_bar`). The
//! button at the bar's left opens a menu of every page: the game's, then the
//! player's own, each a list of links made on the widget's settings page.
//!
//! **Which page shows.** The game's switch, until the player picks one; the
//! pick holds until the game switches again, then the game's shows. A link
//! sends its command as if typed; a game link whose command is `url:` opens
//! that page of play.net in the browser instead, as Wrayth does.

use hydra_model::GameState;
use hydra_model::state::dialogs::Part;
use serde::{Deserialize, Serialize};

use super::Clicked;

/// The game's quick bars, in the menu's order: dialog id, and its name when
/// the game gives it no title.
const GAME_PAGES: [(&str, &str); 3] = [
    ("quick", "Main"),
    ("quick-combat", "Combat"),
    ("quick-simu", "Information"),
];

/// Where a game link's `url:` path is.
const SITE: &str = "https://www.play.net";

/// A Quick widget's own settings, kept with the layout.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct QuickLook {
    /// The player's own links: page, name, command. A page is every link
    /// that names it, in the order they come.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) links: Vec<[String; 3]>,
    /// The page the player picked, and the game's bar when they did: the pick
    /// holds while the game's bar is still that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) picked: Option<Picked>,
}

/// A page picked from the menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Picked {
    /// The page: a game bar's dialog id, or the player's page's name.
    pub(crate) page: String,
    /// The game's bar when it was picked.
    pub(crate) during: Option<String>,
}

/// The key the widget sets when a page is picked; written `page\nduring`.
pub(crate) const PICK: &str = "picked";
/// The settings page's key for the player's links.
pub(crate) const LINKS: &str = "links";

/// One page the menu offers: its key and what the player calls it.
struct Page {
    key: String,
    name: String,
}

impl QuickLook {
    /// The player's pages, each named once, in the order their links come.
    fn own_pages(&self) -> Vec<String> {
        let mut pages: Vec<String> = Vec::new();
        for [page, ..] in &self.links {
            if !page.is_empty() && !pages.contains(page) {
                pages.push(page.clone());
            }
        }
        pages
    }
}

/// Every page there is to show: the game's bars it has sent, then the
/// player's.
fn pages(state: Option<&GameState>, look: &QuickLook) -> Vec<Page> {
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
            })
        })
        .collect();
    pages.extend(look.own_pages().into_iter().map(|page| Page {
        key: page.clone(),
        name: page,
    }));
    pages
}

/// `words` with a capital.
fn capitalised(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The page that shows: the pick while the game's bar is the one it was
/// picked over, else the game's bar, else the main one.
fn showing(state: Option<&GameState>, look: &QuickLook) -> String {
    let game = state.and_then(|state| state.dialogs.quick_bar.clone());
    if let Some(picked) = &look.picked
        && picked.during == game
    {
        return picked.page.clone();
    }
    game.unwrap_or_else(|| "quick".to_owned())
}

/// Draw the bar: the page menu's button, then the page's links. What a click
/// asks for; `own` is false for another character's bar, which only shows.
pub(super) fn quick(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    look: &QuickLook,
    own: bool,
) -> Option<Clicked> {
    let pages = pages(state, look);
    let page = showing(state, look);
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        let called = pages
            .iter()
            .find(|each| each.key == page)
            .map_or("Quick", |each| each.name.as_str());
        ui.menu_button("☰", |ui| {
            for each in &pages {
                if ui.selectable_label(each.key == page, &each.name).clicked() {
                    let during = state
                        .and_then(|state| state.dialogs.quick_bar.clone())
                        .unwrap_or_default();
                    clicked = Some(Clicked::Set {
                        key: PICK.to_owned(),
                        to: format!("{}\n{during}", each.key),
                    });
                    ui.close();
                }
            }
            if pages.is_empty() {
                ui.weak("No pages yet");
            }
        })
        .response
        .on_hover_text(format!("{called}: pick a page"));
        ui.add_enabled_ui(own, |ui| {
            let sent = if GAME_PAGES.iter().any(|(id, _)| *id == page) {
                game_links(ui, state, &page)
            } else {
                own_links(ui, look, &page)
            };
            if sent.is_some() {
                clicked = sent;
            }
        });
    });
    clicked
}

/// The game bar `id`'s links; a `url:` one opens in the browser.
fn game_links(ui: &mut egui::Ui, state: Option<&GameState>, id: &str) -> Option<Clicked> {
    let Some(dialog) = state.and_then(|state| state.dialogs.get(id)) else {
        ui.weak("Not sent yet");
        return None;
    };
    let mut clicked = None;
    for (_, part) in &dialog.parts {
        let Part::Widget { kind, attrs } = part else {
            continue;
        };
        if kind != "link" {
            continue;
        }
        let get = |name: &str| {
            attrs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        let (Some(words), Some(command)) = (get("value"), get("cmd")) else {
            continue;
        };
        if let Some(path) = command.strip_prefix("url:") {
            let url = if path.starts_with("http") {
                path.to_owned()
            } else {
                format!("{SITE}{path}")
            };
            if ui.link(words).on_hover_text(&url).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        } else if ui.link(words).on_hover_text(command).clicked() {
            clicked = Some(Clicked::Send(command.to_owned()));
        }
    }
    clicked
}

/// The player's page `page`'s links.
fn own_links(ui: &mut egui::Ui, look: &QuickLook, page: &str) -> Option<Clicked> {
    let mut clicked = None;
    for [_, name, command] in look.links.iter().filter(|[each, ..]| each == page) {
        let words = if name.is_empty() { command } else { name };
        if ui.link(words).on_hover_text(command).clicked() && !command.is_empty() {
            clicked = Some(Clicked::Send(command.clone()));
        }
    }
    clicked
}

/// The widget's settings page: the player's links, a row each.
pub(crate) fn rows(look: Option<&QuickLook>) -> Vec<hydra_ui::settings::Row> {
    use hydra_ui::settings::{Row, RowKind, Value};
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
pub(crate) fn set(look: &mut QuickLook, key: &str, to: Option<&str>) -> Result<(), String> {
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
        set(&mut look, LINKS, Some(r#"[["Hunt","stance","stance off"],["Hunt","hide","hide"],["Town","bank","go2 bank"]]"#)).unwrap();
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
        set(&mut look, PICK, Some("quick-simu\nquick")).unwrap();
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
        set(&mut look, LINKS, Some(r#"[["Hunt","hide"]]"#)).unwrap();
        assert_eq!(
            look.links,
            [["Hunt".to_owned(), "hide".to_owned(), String::new()]]
        );
    }
}
