//! The *Menu*: Hydra's editors, its settings, its tools and the
//! *Performance* switch, the same at the hub's header and on a play
//! window's title bar, so each reaches everything with the other closed.
//!
//! An editor opens as a page of Settings: from a play window, at its
//! character; from the hub, at whoever's settings were shown. The Map and
//! the Survey open as windows of their own. *Web page* is a switch on the
//! hub, which shows the address and its code in place; elsewhere it opens
//! Settings at the web page's own page.

use crate::settings_menu::{Outside, Tool};

/// What the Menu was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Settings, at this page when one is named.
    Settings(Option<Outside>),
    /// A window of its own.
    Open(Tool),
    /// Each live card on the hub shows how quick its window is, or no
    /// longer does.
    Performance(bool),
}

/// The *Web page* entry: a switch where the address can be shown in place,
/// or an entry opening its page.
pub(crate) enum Web<'a> {
    /// The address and its code are shown in place while on; offered only
    /// while the page is `served`.
    Shown {
        /// Shown now.
        on: &'a mut bool,
        /// The web page is served.
        served: bool,
    },
    /// Settings at the web page's page.
    Page,
}

/// The Menu's button, its entries in the order read when opened, and what
/// one chosen asked: `perf`, whether *Performance* is on now.
pub(crate) fn show(ui: &mut egui::Ui, perf: bool, web: Web<'_>) -> Option<Choice> {
    // Shared by the entries and the switch, each of which may set it.
    let asked = std::cell::Cell::new(None);
    ui.menu_button("Menu", |ui| {
        let open = |ui: &mut egui::Ui, name: &str, hover: &str, choice: Choice| {
            if ui.button(name).on_hover_text(hover).clicked() {
                asked.set(Some(choice));
                ui.close();
            }
        };
        let (before, after) = entries();
        for (name, hover, choice) in before {
            open(ui, name, hover, choice);
        }
        let mut on = perf;
        if ui
            .checkbox(&mut on, "Performance")
            .on_hover_text(
                "How quick each character's window is, stage by stage, on its hub card; \
                 logged every 10 seconds while on, in the data folder's perf folder",
            )
            .changed()
        {
            asked.set(Some(Choice::Performance(on)));
            ui.close();
        }
        for (name, hover, choice) in after {
            open(ui, name, hover, choice);
        }
        let hover = "The web page's address, and a code a phone scans to open it";
        match web {
            Web::Shown { on, served } => {
                if ui
                    .add_enabled(served, egui::Checkbox::new(on, "Web page"))
                    .on_hover_text(hover)
                    .on_disabled_hover_text(
                        "The web page is not served: Settings, on the Window page, switches \
                         it on",
                    )
                    .changed()
                {
                    ui.close();
                }
            }
            Web::Page => open(ui, "Web page", hover, Choice::Settings(Some(Outside::Web))),
        }
    });
    asked.into_inner()
}

/// One entry: its name, its hover, and what it asks.
type Entry = (&'static str, &'static str, Choice);

/// The entries before the *Performance* switch, and those after it, in
/// the order read.
fn entries() -> ([Entry; 5], [Entry; 5]) {
    let page = |page| Choice::Settings(Some(page));
    let before = [
        (
            "Cards",
            "What every character's card on the hub shows, and how it is laid out",
            page(Outside::Cards),
        ),
        (
            "Hotbars",
            "Your own bars of buttons, restyled by the character's state",
            page(Outside::Hotbars),
        ),
        (
            "Macros",
            "Chains of commands with the logic, each a key, a word and a button",
            page(Outside::Macros),
        ),
        (
            "Map",
            "The whole map: any area, a room found, and where everyone stands",
            Choice::Open(Tool::Map),
        ),
        (
            "Packs",
            "Pictures to fetch: frames, the Injuries doll, compasses",
            page(Outside::Packs),
        ),
    ];
    let after = [
        (
            "Reports",
            "Every report the ledger answers, for any character",
            Choice::Open(Tool::Reports),
        ),
        (
            "Settings",
            "Hydra's own settings, the keys, and each character's",
            Choice::Settings(None),
        ),
        (
            "Survey",
            "The map a survey is making, drawn as its rooms are walked",
            Choice::Open(Tool::Survey),
        ),
        (
            "Themes",
            "Make a theme: its colours and its shape",
            page(Outside::Themes),
        ),
        (
            "Triggers",
            "What the game says, coloured, hidden or answered: a sound, a banner, a timer, \
             a command sent",
            page(Outside::Triggers),
        ),
    ];
    (before, after)
}

#[cfg(test)]
pub(crate) mod tests {
    /// Every entry, in the order the Menu reads.
    pub(crate) const ENTRIES: [&str; 12] = [
        "Cards",
        "Hotbars",
        "Macros",
        "Map",
        "Packs",
        "Performance",
        "Reports",
        "Settings",
        "Survey",
        "Themes",
        "Triggers",
        "Web page",
    ];
}
