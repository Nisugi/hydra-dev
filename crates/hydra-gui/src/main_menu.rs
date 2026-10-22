//! The *Menu*: everything Hydra opens, the same at the hub's header and on
//! a play window's title bar, so each reaches everything with the other
//! closed. *Editors*, a list of every editor; on a play window *Layout*,
//! its layout's own entries, and *Logs*, its character's; *Explorer*, the
//! map and the bestiary; *Reports*; *Settings*; and *Pair*, the web page's
//! address and the code a phone scans. The hub has *Performance* too. The
//! room survey's entry is in a build with the `survey` feature alone, a
//! tool for working on Hydra.
//!
//! An editor opens in the Editors window: from a play window, working for
//! its character; from the hub, for whomever it worked for.

use crate::editors_menu::Editor;
use crate::settings_menu::Tool;

/// Whether the room survey is offered: its entry, and so its window.
pub(crate) const SURVEY: bool = cfg!(feature = "survey");

/// What the Menu was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Settings.
    Settings,
    /// The Pair window: the web page's address and its code.
    Pair,
    /// The Editors window, at this editor.
    Editor(Editor),
    /// A window of its own.
    Open(Tool),
    /// Each live card on the hub shows how quick its window is, or no
    /// longer does.
    Performance(bool),
    /// One of a play window's *Layout* entries: asked of the window itself.
    Layout(LayoutAsk),
}

/// What a play window's *Layout* entries ask of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutAsk {
    /// The list of widgets to add.
    AddWidget,
    /// A new custom window.
    NewCustom,
    /// The layout laid out afresh.
    Afresh,
    /// Settings at the window's own page: its title bar and its arranging.
    Settings,
}

/// Where the Menu stands, and what it offers there.
pub(crate) enum Place<'a> {
    /// The hub's header: *Performance*, `perf` whether it is on.
    Hub { perf: bool },
    /// A play window's title bar: its *Layout* entries, Arrange and Lock
    /// switching `arranging` and `locked` at once.
    Play {
        arranging: &'a mut bool,
        locked: &'a mut bool,
    },
}

/// What *Pair* is for, as its hover says.
const PAIR: &str = "The web page's address, and a code a phone scans to open it";

/// The Menu's button at `place`, its entries in the order read when opened,
/// and what one chosen asked.
pub(crate) fn show(ui: &mut egui::Ui, place: Place<'_>) -> Option<Choice> {
    let mut asked = None;
    ui.menu_button("Menu", |ui| {
        ui.menu_button("Editors", |ui| {
            for editor in Editor::ALL {
                let choice = Choice::Editor(editor);
                entry(ui, (editor.title(), editor.hover()), choice, &mut asked);
            }
        });
        match place {
            Place::Play { arranging, locked } => {
                ui.menu_button("Layout", |ui| {
                    if let Some(ask) = layout_entries(ui, arranging, locked) {
                        asked = Some(Choice::Layout(ask));
                    }
                });
                let logs = ("Logs", "What this character has read, kept a file a day");
                entry(ui, logs, Choice::Open(Tool::Log), &mut asked);
                shared(ui, &mut asked);
            }
            Place::Hub { perf } => {
                shared(ui, &mut asked);
                let mut on = perf;
                if ui
                    .checkbox(&mut on, "Performance")
                    .on_hover_text(
                        "How quick each character's window is, stage by stage, on its hub card; \
                         logged every 10 seconds while on, in the data folder's perf folder",
                    )
                    .changed()
                {
                    asked = Some(Choice::Performance(on));
                    ui.close();
                }
            }
        }
        if SURVEY {
            let survey = (
                "Survey",
                "The map a survey is making, drawn as its rooms are walked",
            );
            entry(ui, survey, Choice::Open(Tool::Survey), &mut asked);
        }
    });
    asked
}

/// The entries the hub and a play window share after their own: Explorer,
/// Reports, Settings and Pair.
fn shared(ui: &mut egui::Ui, asked: &mut Option<Choice>) {
    let explorer = (
        "Explorer",
        "The whole map, any area, a room found and where everyone stands; and the \
         bestiary",
    );
    entry(ui, explorer, Choice::Open(Tool::Map), asked);
    let reports = (
        "Reports",
        "Every report the ledger answers, for any character",
    );
    entry(ui, reports, Choice::Open(Tool::Reports), asked);
    let settings = ("Settings", "Hydra's own settings, and each character's");
    entry(ui, settings, Choice::Settings, asked);
    entry(ui, ("Pair", PAIR), Choice::Pair, asked);
}

/// One entry, `(name, hover)`: chosen, `choice` is asked and the menu
/// closes.
fn entry(
    ui: &mut egui::Ui,
    (name, hover): (&str, &str),
    choice: Choice,
    asked: &mut Option<Choice>,
) {
    if ui.button(name).on_hover_text(hover).clicked() {
        *asked = Some(choice);
        ui.close();
    }
}

/// A play window's *Layout* entries, in a menu: a widget or a custom window
/// added, the layout laid out afresh, Arrange and Lock switched at once,
/// and the window's own page in Settings. What one asked of the window.
pub(crate) fn layout_entries(
    ui: &mut egui::Ui,
    arranging: &mut bool,
    locked: &mut bool,
) -> Option<LayoutAsk> {
    let mut asked = None;
    let mut ask = |ui: &mut egui::Ui, (name, hover): (&str, &str), what: LayoutAsk| {
        if ui.button(name).on_hover_text(hover).clicked() {
            asked = Some(what);
            ui.close();
        }
    };
    let add = (
        "Add a widget...",
        "Every widget there is, to add as a window",
    );
    ask(ui, add, LayoutAsk::AddWidget);
    let custom = (
        "Custom window",
        "A new window to lay widgets out in side by side, with Arrange on",
    );
    ask(ui, custom, LayoutAsk::NewCustom);
    let afresh = (
        "Lay out afresh",
        "The windows laid out as a new layout lays them",
    );
    ask(ui, afresh, LayoutAsk::Afresh);
    ui.separator();
    ui.add_enabled_ui(!*locked, |ui| {
        ui.checkbox(arranging, "Arrange")
            .on_hover_text("Move, resize and drag widgets in and out of custom windows");
    });
    ui.checkbox(locked, "Lock")
        .on_hover_text("Keep every window where it is: none is dragged or resized");
    ui.separator();
    let settings = (
        "Layout settings...",
        "Settings at this window's own page: its title bar, the grid, its lines and the veil",
    );
    ask(ui, settings, LayoutAsk::Settings);
    asked
}

#[cfg(test)]
pub(crate) mod tests {
    /// The hub's Menu's entries, in the order read, the room survey's
    /// where the build offers it.
    pub(crate) fn hub_entries() -> Vec<&'static str> {
        let mut entries = vec![
            "Editors",
            "Explorer",
            "Reports",
            "Settings",
            "Pair",
            "Performance",
        ];
        if super::SURVEY {
            entries.push("Survey");
        }
        entries
    }
}
