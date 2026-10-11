//! The quick bar: one widget for the game's quick bars, a script's, and
//! the player's own pages, as `hydra_ui::quick` reads them.
//!
//! The button at the bar's left opens a menu of every page: the game's, a
//! script's, then the player's own, each a list of links made on the
//! widget's settings page. Picking the game's bar or a script's asks the
//! game to switch, `_qlink change <id>`, as Wrayth does; the player's own
//! page is picked here, and holds until the game switches again. A link
//! sends its command as if typed -- a script's as the player's own, a
//! game's once checked; a game link whose command is `url:` opens that
//! page of play.net in the browser instead.

use hydra_model::GameState;
use hydra_ui::quick::{self, BarLink, BarPart, PICK, QuickLook};

use super::Clicked;

/// Draw the bar: the page menu's button, then the page's links. What a click
/// asks for; `own` is false for another character's bar, which only shows.
pub(super) fn quick(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    look: &QuickLook,
    own: bool,
) -> Option<Clicked> {
    let pages = quick::pages(state, look);
    let page = quick::showing(state, look);
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        let called = pages
            .iter()
            .find(|each| each.key == page)
            .map_or("Quick", |each| each.name.as_str());
        ui.menu_button("☰", |ui| {
            for each in &pages {
                if ui.selectable_label(each.key == page, &each.name).clicked() {
                    clicked = Some(if each.own {
                        let during = state
                            .and_then(|state| state.dialogs.quick_bar.clone())
                            .unwrap_or_default();
                        Clicked::Set {
                            key: PICK.to_owned(),
                            to: format!("{}\n{during}", each.key),
                        }
                    } else {
                        // The game's switch, or a script's answer to it.
                        Clicked::Quietly(format!("_qlink change {}", each.key))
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
            let sent = if quick::sent(&pages, &page) {
                bar_parts(ui, state, &page)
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

/// The bar `id`'s parts, the game's or a script's: its labels, its
/// separators, a separator's words, and its links; a game link to `url:`
/// opens in the browser.
fn bar_parts(ui: &mut egui::Ui, state: Option<&GameState>, id: &str) -> Option<Clicked> {
    let Some(dialog) = state.and_then(|state| state.dialogs.get(id)) else {
        ui.weak("Not sent yet");
        return None;
    };
    let mut clicked = None;
    for part in quick::parts(dialog) {
        match part {
            BarPart::Label(words) => {
                ui.label(words);
            }
            BarPart::Separator(Some(words)) => {
                ui.weak(words);
            }
            BarPart::Separator(None) => {
                ui.separator();
            }
            BarPart::Link { words, does } => match does {
                BarLink::Typed(command) => {
                    if ui.link(words).on_hover_text(&command).clicked() {
                        clicked = Some(Clicked::Send(command));
                    }
                }
                BarLink::Url(url) => {
                    if ui.link(words).on_hover_text(&url).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                }
                BarLink::Game(command) => {
                    if ui.link(words).on_hover_text(&command).clicked() {
                        clicked = Some(Clicked::FromGame(command));
                    }
                }
            },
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

#[cfg(test)]
mod tests {
    use hydra_ui::quick::{LINKS, set};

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

    /// What a click on the bar asks, in a harness drawing it from `state`.
    fn clicked_on(state: GameState, look: QuickLook, press: &[&str]) -> Option<Clicked> {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable as _;
        let mut harness = Harness::builder().with_size((500.0, 300.0)).build_ui_state(
            move |ui, clicked: &mut Option<Clicked>| {
                if let Some(now) = quick(ui, Some(&state), &look, true) {
                    *clicked = Some(now);
                }
            },
            None,
        );
        harness.run();
        for label in press {
            harness.get_by_label(label).click();
            harness.run();
        }
        harness.state().clone()
    }

    /// A script's bar draws its labels, its separators and its links; a
    /// link sends its command as typed, a Lich command among them.
    #[test]
    fn a_scripts_bar_is_drawn_and_its_links_are_the_players() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable as _;
        let state = with_foreach();
        let shown = state.clone();
        let harness = Harness::builder()
            .with_size((500.0, 100.0))
            .build_ui(move |ui| {
                let _ = quick(ui, Some(&shown), &QuickLook::default(), true);
            });
        for words in ["Foreach:", "Running", "stop", "[1/3] (33%)"] {
            assert!(harness.query_by_label_contains(words).is_some(), "{words}");
        }
        assert_eq!(
            clicked_on(state, QuickLook::default(), &["stop"]),
            Some(Clicked::Send(";kill foreach".to_owned()))
        );
    }

    /// A switch to the player's own page -- `.quick hunt`, or a script's
    /// `<switchQuickBar>` -- shows it, by its name in either case.
    #[test]
    fn a_switch_to_an_own_page_shows_it() {
        let mut state = with_foreach();
        state.apply(&hydra_protocol::Frame::QuickbarSwitch {
            id: "hunt".to_owned(),
        });
        let mut look = QuickLook::default();
        set(&mut look, LINKS, Some(r#"[["Hunt","hide","hide"]]"#)).unwrap();
        assert_eq!(quick::showing(Some(&state), &look), "Hunt");
        assert_eq!(
            clicked_on(state, look, &["hide"]),
            Some(Clicked::Send("hide".to_owned()))
        );
    }

    /// Picking the game's bar or a script's from the menu asks the game to
    /// switch to it, as Wrayth does, and a script listening for it hears;
    /// the player's own page is picked here.
    #[test]
    fn picking_a_bar_asks_the_game_to_switch() {
        let mut look = QuickLook::default();
        set(&mut look, LINKS, Some(r#"[["Hunt","hide","hide"]]"#)).unwrap();
        assert_eq!(
            clicked_on(with_foreach(), look.clone(), &["☰", "Information"]),
            Some(Clicked::Quietly("_qlink change quick-simu".to_owned()))
        );
        assert_eq!(
            clicked_on(with_foreach(), look.clone(), &["☰", "Foreach"]),
            Some(Clicked::Quietly("_qlink change quick-foreach-1".to_owned()))
        );
        assert!(matches!(
            clicked_on(with_foreach(), look, &["☰", "Hunt"]),
            Some(Clicked::Set { key, .. }) if key == PICK
        ));
    }
}
