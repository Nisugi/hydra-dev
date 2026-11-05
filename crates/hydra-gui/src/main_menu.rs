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
    /// Every window brought back on the screen, at its corner.
    Gather,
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
    /// Settings at the window's title bar's page.
    Settings,
}

/// Where the Menu stands, and what it offers there.
pub(crate) enum Place<'a> {
    /// The hub's header: *Performance*, `perf` whether it is on.
    Hub { perf: bool },
    /// A play window's title bar: its *Layout* entries, Arrange and Lock
    /// switching `arranging` and `locked` at once, and the arranging
    /// `guides` set there.
    Play {
        arranging: &'a mut bool,
        locked: &'a mut bool,
        guides: &'a mut crate::layout::Guides,
    },
}

/// What *Pair* is for, as its hover says.
const PAIR: &str = "The web page's address, and a code a phone scans to open it";

/// A menu's button named `name`, its menu drawn by `inside` while open:
/// a switch flipped in it leaves it open, and an entry that opens something
/// closes it itself (`Ui::close`); a click outside it, or Escape, closes it
/// too. Its lists open as it does. What `inside` gave, while open.
pub(crate) fn menu_button<R>(
    ui: &mut egui::Ui,
    name: &str,
    inside: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let config = egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(name)
        .config(config)
        .ui(ui, inside)
        .1
        .map(|shown| shown.inner)
}

/// The Menu's button at `place`, its entries in the order read when opened,
/// and what one chosen asked.
pub(crate) fn show(ui: &mut egui::Ui, place: Place<'_>) -> Option<Choice> {
    let mut asked = None;
    menu_button(ui, "Menu", |ui| {
        ui.menu_button("Editors", |ui| {
            for editor in Editor::ALL {
                let choice = Choice::Editor(editor);
                entry(ui, (editor.title(), editor.hover()), choice, &mut asked);
            }
        });
        match place {
            Place::Play {
                arranging,
                locked,
                guides,
            } => {
                ui.menu_button("Layout", |ui| {
                    if let Some(ask) = layout_entries(ui, (arranging, locked), guides) {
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
    let gather = (
        "Bring windows back on screen",
        "Every window to the corner of the screen, one step in from the last: for a window \
         left off the screen by another monitor, or lost; .windows here does the same",
    );
    entry(ui, gather, Choice::Gather, asked);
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
/// the arranging `guides` set, and the title bar's page in Settings. What
/// one asked of the window.
pub(crate) fn layout_entries(
    ui: &mut egui::Ui,
    (arranging, locked): (&mut bool, &mut bool),
    guides: &mut crate::layout::Guides,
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
    guide_sliders(ui, guides);
    ui.separator();
    let settings = (
        "Title bar settings...",
        "Settings at this window's title bar: what each side of it shows",
    );
    ask(ui, settings, LayoutAsk::Settings);
    asked
}

/// The arranging `guides`, each on a slider, set as it moves, with a mark
/// to put it back where it is not Hydra's own: the grid's pitch, how
/// strongly its lines show, the veil over a custom window's cells.
fn guide_sliders(ui: &mut egui::Ui, guides: &mut crate::layout::Guides) {
    let plain = crate::layout::Guides::default();
    let sliders = [
        (
            "Grid",
            "What the windows' edges snap to, in points; 0 for none. Shift while dragging \
             snaps to nothing.",
            &mut guides.grid,
            plain.grid,
            64.0,
        ),
        (
            "Grid lines",
            "How strongly the grid shows while something is dragged, in percent.",
            &mut guides.lines,
            plain.lines,
            100.0,
        ),
        (
            "Veil",
            "How much the wash over a custom window's cells hides while arranging, in \
             percent; 0 to see what they hold.",
            &mut guides.veil,
            plain.veil,
            100.0,
        ),
    ];
    for (name, hover, now, was, most) in sliders {
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(now, 0.0..=most)
                    .step_by(1.0)
                    .fixed_decimals(0)
                    .text(name),
            )
            .on_hover_text(hover);
            if (*now - was).abs() > f32::EPSILON
                && ui
                    .small_button("\u{21ba}")
                    .on_hover_text("Back to Hydra's own")
                    .clicked()
            {
                *now = was;
            }
        });
    }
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
