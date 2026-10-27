//! The Containers widget on the window's own character, as the character
//! chose to arrange them (`hydra_board::containers`): a section each, `▸`
//! or `▾` folding it, or a tab each; each named by its label, with what the
//! whole inventory said of it.
//!
//! A line at the top switches list and tabs, turns show-on-look on and off,
//! and shows the hidden containers again. Each container's `⋯` opens its
//! own line beneath it: label it for the character or for every character,
//! hide it, move it up or down. The choices are saved as they change.

use std::path::{Path, PathBuf};

use hydra_board::containers::{Arranged, Change, Containers, Detail, Layout, SharedLabels};
use hydra_board::disk::Disk;
use hydra_model::GameState;
use hydra_ui::RunLink;
use hydra_ui::theme::Token;

use super::{Bit, Pressed, Row, Seen, State, button, link, note, word};
use hydra_board::Seat;

/// Whose choices: the game, and the character by name.
#[derive(Clone, Debug)]
struct Whose {
    /// The game, by its code.
    instance: Option<String>,
    /// The character.
    name: String,
}

impl Whose {
    /// `seat`'s.
    fn of(seat: &Seat) -> Self {
        Self {
            instance: seat.instance.clone(),
            name: seat.name.clone(),
        }
    }
}

/// The verb of every button here.
pub(super) const VERB: &str = "containers";

/// Where `whose` choices and the shared labels are kept, in `data`.
fn files(whose: &Whose, data: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let dir = data.join("layouts");
    let own = hydra_board::containers::file(&dir, whose.instance.as_deref(), &whose.name);
    let shared = hydra_board::containers::shared_file(&dir);
    (dir, own, shared)
}

/// The cache's key for a file.
fn key(path: &Path) -> String {
    format!("tui-containers:{}", path.display())
}

/// `whose` choices and the shared labels, read off the drawing thread and
/// kept until their files change; the defaults before the first read.
fn choices(whose: &Whose, data: &Path) -> (Containers, SharedLabels) {
    let (dir, own, shared) = files(whose, data);
    let disk = Disk::hydras();
    let choices = disk
        .kept(&key(&own), &own, None, Containers::read)
        .map(|(_, choices)| choices)
        .unwrap_or_default();
    let labels = disk
        .kept(&key(&shared), &shared, None, move |_: &Path| {
            Some(SharedLabels::load(&dir))
        })
        .map(|(_, labels)| labels)
        .unwrap_or_default();
    (choices, labels)
}

/// `change` made to `whose` choices and saved, then read again.
fn change(whose: &Whose, data: &Path, change: Change) {
    let (dir, own, _) = files(whose, data);
    // From the file, not the cache, which may not have caught up with the
    // last change.
    let mut choices = Containers::load(&dir, whose.instance.as_deref(), &whose.name);
    if choices.apply(change)
        && choices
            .save(&dir, whose.instance.as_deref(), &whose.name)
            .is_ok()
    {
        hydra_board::store::flush();
        Disk::hydras().look_again(&key(&own));
    }
}

/// A label for every character set and saved, then read again.
fn share(whose: &Whose, data: &Path, name: String, label: Option<String>) {
    let (dir, _, shared) = files(whose, data);
    let mut labels = SharedLabels::load(&dir);
    if labels.set(name, label) && labels.save(&dir).is_ok() {
        hydra_board::store::flush();
        Disk::hydras().look_again(&key(&shared));
    }
}

/// A button of this widget: `act` on the container `name`.
fn act(words: &str, act: &str, name: &str, seen: &Seen<'_>) -> Bit {
    button(
        words,
        seen.colors.text(Token::Accent),
        format!("{VERB}:{act}:{name}"),
    )
}

/// What the whole inventory said of a container: ` 14/25 lb`, ` closed`.
fn detailed(detail: Detail) -> String {
    let mut words = match (detail.held, detail.capacity) {
        (Some(held), Some(most)) => format!(" {held}/{} lb", most.pounds),
        (Some(held), None) => format!(" {held} lb"),
        _ => String::new(),
    };
    if detail.closed {
        words.push_str(" closed");
    }
    words
}

/// A link to the object `exist`, its words `words`.
fn object(words: &str, (exist, noun): (&str, &str), seen: &Seen<'_>) -> Bit {
    link(
        words.to_owned(),
        seen.colors.text(Token::Object),
        Some(RunLink::Object {
            exist: exist.to_owned(),
            noun: noun.to_owned(),
            coord: None,
        }),
    )
}

/// The containers arranged as the character chose, on its own window;
/// `None` for another character's, drawn as the plain list.
pub(super) fn containers(seen: &Seen<'_>, state: &State) -> Option<Vec<Row>> {
    let (seat, data) = seen.seated.filter(|_| seen.own)?;
    let colors = seen.colors;
    let Some(game) = seen.state() else {
        return Some(vec![note("Containers unknown", colors)]);
    };
    let whose = Whose::of(seat);
    let (choices, shared) = choices(&whose, data);
    let (arranged, unhide) = choices.arrange(&seat.name, game, &shared);
    for name in unhide {
        change(&whose, data, Change::Unhide(name));
    }
    let mut rows = vec![settings(&choices, state, seen)];
    if state.open.contains("settings") {
        rows.extend(hidden(&choices, seen));
    }
    if arranged.is_empty() {
        rows.push(note("No container seen yet", colors));
        return Some(rows);
    }
    match choices.layout {
        Layout::List => {
            for each in &arranged {
                rows.extend(section(each, state, seen));
            }
        }
        Layout::Tabs => rows.extend(tabs(&arranged, state, seen)),
    }
    Some(rows)
}

/// The line at the top: list or tabs, show-on-look, and the hidden ones.
fn settings(choices: &Containers, state: &State, seen: &Seen<'_>) -> Row {
    let colors = seen.colors;
    let (layout, other) = match choices.layout {
        Layout::List => ("list", "tabs"),
        Layout::Tabs => ("tabs", "list"),
    };
    let mut row = vec![
        button(
            format!("[{layout}]"),
            colors.text(Token::Accent),
            format!("{VERB}:layout:{other}"),
        ),
        word(" ", colors.canvas()),
        button(
            if choices.show_on_look {
                "[show on look: on]"
            } else {
                "[show on look: off]"
            },
            colors.text(Token::Accent),
            format!("{VERB}:look:{}", !choices.show_on_look),
        ),
    ];
    if !choices.hidden.is_empty() {
        let shown = if state.open.contains("settings") {
            "▾"
        } else {
            "▸"
        };
        row.push(word(" ", colors.canvas()));
        row.push(button(
            format!("[{shown} hidden {}]", choices.hidden.len()),
            colors.text(Token::Accent),
            "toggle:settings",
        ));
    }
    row
}

/// The hidden containers, each with a button to show it again.
fn hidden(choices: &Containers, seen: &Seen<'_>) -> Vec<Row> {
    choices
        .hidden
        .iter()
        .map(|name| {
            vec![
                word("  ", seen.colors.canvas()),
                act("[show]", "unhide", name, seen),
                word(format!(" {name}"), seen.colors.muted()),
            ]
        })
        .collect()
}

/// A container's header: its arrow when `arrow`, its name a link, its count
/// and detail, and its `⋯`.
fn header(each: &Arranged<'_>, arrow: bool, seen: &Seen<'_>) -> Row {
    let colors = seen.colors;
    let mut row = Vec::new();
    if arrow {
        let mark = if each.folded { "▸ " } else { "▾ " };
        let fold = if each.folded { "open" } else { "fold" };
        row.push(act(mark, fold, &each.name, seen));
    }
    row.push(object(&each.shown, (&each.target, &each.noun), seen));
    let mut count = format!(" ({})", each.items.len());
    if let Some(detail) = each.detail {
        count.push_str(&detailed(detail));
    }
    row.push(word(count, colors.muted()));
    row.push(button(
        " ⋯",
        colors.text(Token::Accent),
        format!("toggle:menu:{}", each.name),
    ));
    row
}

/// A container's own line, when its `⋯` is open: label, hide, move.
fn menu(each: &Arranged<'_>, state: &State, seen: &Seen<'_>) -> Option<Row> {
    if !state.open.contains(&format!("menu:{}", each.name)) {
        return None;
    }
    let colors = seen.colors;
    let space = || word(" ", colors.canvas());
    Some(vec![
        word("    ", colors.canvas()),
        act("[label]", "label", &each.name, seen),
        space(),
        act("[label all]", "share", &each.name, seen),
        space(),
        act("[hide]", "hide", &each.name, seen),
        space(),
        act("[up]", "up", &each.name, seen),
        space(),
        act("[down]", "down", &each.name, seen),
    ])
}

/// What a container holds, each a link, indented.
fn held(each: &Arranged<'_>, seen: &Seen<'_>) -> Vec<Row> {
    if each.items.is_empty() {
        return vec![note("    empty", seen.colors)];
    }
    each.items
        .iter()
        .map(|item| {
            vec![
                word("    ", seen.colors.canvas()),
                object(&item.text, (&item.id, &item.noun), seen),
            ]
        })
        .collect()
}

/// One container as a section: its header, its own line when open, and
/// what it holds unless folded.
fn section(each: &Arranged<'_>, state: &State, seen: &Seen<'_>) -> Vec<Row> {
    let mut rows = vec![header(each, true, seen)];
    rows.extend(menu(each, state, seen));
    if !each.folded {
        rows.extend(held(each, seen));
    }
    rows
}

/// The containers as tabs, the one picked showing what it holds.
fn tabs(arranged: &[Arranged<'_>], state: &State, seen: &Seen<'_>) -> Vec<Row> {
    let colors = seen.colors;
    let picked = arranged
        .iter()
        .position(|each| state.picked.as_ref() == Some(&each.name))
        .unwrap_or(0);
    let mut bar = Vec::new();
    for (at, each) in arranged.iter().enumerate() {
        let style = if at == picked {
            colors.text(Token::TabShown)
        } else {
            colors.text(Token::Tab)
        };
        bar.push(button(
            format!(" {} ", each.shown),
            style,
            format!("{VERB}:tab:{}", each.name),
        ));
        bar.push(word("│", colors.muted()));
    }
    let mut rows = vec![bar];
    if let Some(each) = arranged.get(picked) {
        rows.push(header(each, false, seen));
        rows.extend(menu(each, state, seen));
        rows.extend(held(each, seen));
    }
    rows
}

/// The button `rest` (after `containers:`) pressed on `seat`'s widget.
pub(super) fn press(rest: &str, state: &mut State, (seat, data): (&Seat, &Path)) -> Pressed {
    let (act, name) = rest.split_once(':').unwrap_or((rest, ""));
    let name = name.to_owned();
    let whose = Whose::of(seat);
    match act {
        "layout" => {
            let layout = if name == "tabs" {
                Layout::Tabs
            } else {
                Layout::List
            };
            change(&whose, data, Change::Layout(layout));
        }
        "look" => change(&whose, data, Change::ShowOnLook(name == "true")),
        "unhide" => change(&whose, data, Change::Unhide(name)),
        "hide" => {
            state.open.remove(&format!("menu:{name}"));
            change(&whose, data, Change::Hide(name));
        }
        "fold" => change(&whose, data, Change::Fold(name, true)),
        "open" => change(&whose, data, Change::Fold(name, false)),
        "tab" => state.picked = Some(name),
        "up" | "down" => {
            let shown = shown(seat, data);
            change(
                &whose,
                data,
                Change::Move {
                    name,
                    shown,
                    up: act == "up",
                },
            );
        }
        "label" | "share" => {
            let data = data.to_owned();
            let every = act == "share";
            let asks = if every {
                format!("Label {name} for every character")
            } else {
                format!("Label {name}")
            };
            let question = super::ask::Question::then(&asks, move |words| {
                let label = Some(words).filter(|words| !words.is_empty());
                if every {
                    share(&whose, &data, name, label);
                } else {
                    change(&whose, &data, Change::Label(name, label));
                }
            });
            return Pressed::Open(Box::new(question));
        }
        _ => {}
    }
    Pressed::Done
}

/// The containers shown now, by full name, in the order shown.
fn shown(seat: &Seat, data: &Path) -> Vec<String> {
    let Some(snapshot) = seat.snapshot() else {
        return Vec::new();
    };
    let state: &GameState = &snapshot.state;
    let (choices, shared) = choices(&Whose::of(seat), data);
    let (arranged, _) = choices.arrange(&seat.name, state, &shared);
    arranged.into_iter().map(|each| each.name).collect()
}

#[cfg(test)]
mod tests {
    use hydra_board::Seat;
    use hydra_board::containers::Containers;

    use super::press;
    use crate::widgets::{Pressed, State};

    /// The buttons save the choices beside the character's layout: a fold,
    /// then a hide, both kept; a label asked for over the screen.
    #[test]
    fn a_press_saves_the_choice() {
        let data =
            std::env::temp_dir().join(format!("hydra-tui-containers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let (seat, _typed) = Seat::idle(1, "Ashryn");
        let mut state = State::default();
        let pressed = press("fold:a gem pouch", &mut state, (&seat, &data));
        assert!(matches!(pressed, Pressed::Done));
        let _ = press("hide:a satchel", &mut state, (&seat, &data));
        let kept = Containers::load(&data.join("layouts"), seat.instance.as_deref(), "Ashryn");
        assert!(kept.folded.contains("a gem pouch"), "{kept:?}");
        assert!(kept.hidden.contains("a satchel"), "{kept:?}");
        assert!(matches!(
            press("label:a gem pouch", &mut state, (&seat, &data)),
            Pressed::Open(_)
        ));
        let _ = press("tab:a gem pouch", &mut state, (&seat, &data));
        assert_eq!(state.picked.as_deref(), Some("a gem pouch"));
        let _ = std::fs::remove_dir_all(&data);
    }
}
