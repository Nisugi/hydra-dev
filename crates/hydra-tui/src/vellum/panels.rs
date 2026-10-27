//! The panels, filled from a character's state: the missing effects,
//! the objectives, the spells and inventory streams, one container, the
//! whole inventory, the Betrayer's blood and a dialog of the game's. Each is
//! built for the frame and drawn into the inside of its window's frame.

use hydra_model::GameState;
use hydra_model::state::dialogs::{Dialog, Part};
use hydra_ui::widget::Widget;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use super::data::{
    BetrayerState, Container, DialogButton, DialogControlLayout, DialogDropDown, DialogField,
    DialogImage, DialogLabel, DialogLink, DialogProgressBar, DialogSkin, DialogSpinBox,
    DialogState, GameItem, ManagedInventoryItem, ManagedInventoryState, MissingSpell, Objective,
    ObjectiveAction, ObjectiveReward, ObjectivesContent,
};
use super::support::{AppTheme, SpanType, TextSegment};
use super::{betrayer, container, containers, dialog, inventory, missing_spells, quests, spells};
use crate::hits::{Hits, Target};
use crate::layout::vellum_schema::{
    BetrayerWidgetData, ContainerWidgetData, DialogPanelWidgetData, InventoryWidgetData, WindowBase,
};
use crate::widgets::{PRESS, Seen};

/// A colour as the widgets take it, `#rrggbb`.
fn hex(color: ratatui::style::Color) -> Option<String> {
    match color {
        ratatui::style::Color::Rgb(red, green, blue) => {
            Some(format!("#{red:02x}{green:02x}{blue:02x}"))
        }
        _ => None,
    }
}

/// The colour a window's settings give its text, else the theme's.
fn text_color(base: &WindowBase, seen: &Seen<'_>) -> Option<String> {
    base.text_color
        .clone()
        .or_else(|| hex(seen.colors.color(hydra_ui::theme::Token::Text)))
}

/// One of Hydra's pieces of a line as a widget's segment.
fn segment(piece: &crate::text::Piece) -> TextSegment {
    let link = piece
        .link
        .as_ref()
        .map(|link| super::text::link_data(link, &piece.text));
    TextSegment {
        text: piece.text.clone(),
        fg: piece.style.fg.and_then(hex),
        bg: piece.style.bg.and_then(hex),
        bold: piece.style.add_modifier.contains(Modifier::BOLD),
        mono: false,
        span_type: if link.is_some() {
            SpanType::Link
        } else {
            SpanType::Normal
        },
        link_data: link,
        custom_emoji: None,
        inline_image: None,
    }
}

/// The lines of the first of `streams` the story keeps, each as a widget's
/// segments.
fn stream_lines(streams: &[&str], seen: &Seen<'_>) -> Vec<Vec<TextSegment>> {
    streams
        .iter()
        .find_map(|stream| {
            crate::widgets::text_lines(&Widget::Stream((*stream).to_owned()), seen)
                .filter(|lines| !lines.is_empty())
        })
        .unwrap_or_default()
        .into_iter()
        .map(|(_, line)| line.iter().map(segment).collect())
        .collect()
}

/// Each cell's link in `area`, found by `link_at`, added as a click on the
/// window's own character.
fn cell_links(
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
    link_at: impl Fn(u16, u16) -> Option<super::data::LinkData>,
) {
    if !seen.own {
        return;
    }
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            if let Some(link) = link_at(x, y) {
                hits.add(
                    Rect::new(x, y, 1, 1),
                    Target::Link {
                        seat: seen.seat,
                        link: super::text::run_link(&link),
                    },
                );
            }
        }
    }
}

/// A missing window drawn: every tracked effect that is not up, a click on
/// one typing what puts it up.
pub fn missing(buf: &mut Buffer, area: Rect, (seen, hits): (&Seen<'_>, &mut Hits)) {
    let (gone, tracked) = crate::widgets::gone(seen);
    let mut widget = missing_spells::MissingSpells::new("");
    let listed: Vec<MissingSpell> = gone
        .iter()
        .map(|(name, _)| MissingSpell {
            number: None,
            name: name.clone(),
        })
        .collect();
    widget.update_from_state(&listed, tracked);
    widget.render(area, buf);
    for (row, (_, command)) in gone.iter().enumerate() {
        let (Ok(row), Some(command)) = (u16::try_from(row), command) else {
            continue;
        };
        if row >= area.height {
            break;
        }
        hits.add(
            Rect::new(area.x, area.y + row, area.width, 1),
            Target::Button(format!("{PRESS}typed:{command}")),
        );
    }
}

/// The objectives as the quest panel takes them.
fn objectives(state: &GameState) -> ObjectivesContent {
    ObjectivesContent {
        objectives: state
            .objectives
            .all()
            .map(|objective| Objective {
                id: objective.id.clone(),
                kind: objective.kind.clone(),
                state: objective.state.clone().unwrap_or_default(),
                name: objective.name.clone().unwrap_or_default(),
                description: objective.description.clone().unwrap_or_default(),
                location: objective.location.clone(),
                cadence: objective.cadence.clone(),
                rewards: objective
                    .rewards
                    .iter()
                    .map(|reward| ObjectiveReward {
                        reward_type: reward.kind.clone(),
                        amount: reward.amount.unwrap_or(0),
                    })
                    .collect(),
                actions: objective
                    .actions
                    .iter()
                    .map(|action| ObjectiveAction {
                        action_type: action.kind.clone(),
                        cmd: action.command.clone(),
                    })
                    .collect(),
            })
            .collect(),
        generation: 1,
    }
}

/// A quests window drawn: the objectives the game lists, a click on an
/// action typing it.
pub fn quests(
    base: &WindowBase,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = quests::QuestsWindow::new("");
    widget.set_border_config(false, None, None);
    widget.set_text_color(text_color(base, seen));
    widget.set_transparent_background(true);
    if let Some(state) = seen.state() {
        widget.update_from_state(&objectives(state));
    }
    widget.render(area, buf);
    if !seen.own {
        return;
    }
    for y in area.y..area.y + area.height {
        if let Some(command) = widget.handle_click(y, area) {
            hits.add(
                Rect::new(area.x, y, area.width, 1),
                Target::Button(format!("{PRESS}typed:{command}")),
            );
        }
    }
}

/// A spells window drawn: the game's Spells stream, each spell a link.
pub fn spells(
    base: &WindowBase,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = spells::SpellsWindow::new("");
    widget.set_border_config(false, None, None);
    widget.set_text_color(text_color(base, seen));
    widget.set_transparent_background(true);
    for line in stream_lines(&["Spells", "spells"], seen) {
        for segment in line {
            widget.add_text(
                segment.text,
                segment.fg,
                segment.bg,
                segment.bold,
                segment.span_type,
                segment.link_data,
            );
        }
        widget.finish_line();
    }
    widget.render(area, buf);
    cell_links(area, (seen, hits), |x, y| widget.handle_click(x, y, area));
}

/// An inventory window drawn: the game's inventory stream.
pub fn inventory(
    (base, data): (&WindowBase, &InventoryWidgetData),
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = inventory::InventoryWindow::new("");
    widget.set_border_config(false, None);
    widget.set_text_color(text_color(base, seen));
    widget.set_transparent_background(true);
    widget.set_word_wrap(data.wordwrap);
    let named: Vec<&str> = data.streams.iter().map(String::as_str).collect();
    let streams = if named.is_empty() { vec!["inv"] } else { named };
    for line in stream_lines(&streams, seen) {
        for segment in line {
            widget.add_segment(segment);
        }
        widget.finish_line();
    }
    widget.render(area, buf);
    cell_links(area, (seen, hits), |x, y| widget.link_at(x, y, area));
}

/// A container window drawn: the one the window names, as the game last
/// listed it.
pub fn container(
    (base, data): (&WindowBase, &ContainerWidgetData),
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = container::ContainerWindow::new("");
    widget.set_border_config(false, None);
    widget.set_text_color(text_color(base, seen));
    widget.set_transparent_background(true);
    let shown = seen.state().and_then(|state| {
        state.inventory.containers().find(|(id, kept)| {
            let title = kept.title.as_deref().unwrap_or(id);
            title.eq_ignore_ascii_case(&data.container_title)
        })
    });
    if let Some((id, kept)) = shown {
        let title = kept.title.clone().unwrap_or_else(|| id.to_owned());
        widget.update_from_cache(&Container {
            id: id.to_owned(),
            title_lower: title.to_lowercase(),
            title,
            target: kept.target.as_ref().map(|target| format!("#{target}")),
            items: kept
                .items
                .iter()
                .map(|item| GameItem::new(item.id.clone(), item.noun.clone(), item.text.clone()))
                .collect(),
            generation: 1,
            ..Container::default()
        });
    }
    widget.render(area, buf);
    cell_links(area, (seen, hits), |x, y| widget.link_at(x, y, area));
}

/// The whole-inventory snapshot as the tree takes it; none before one
/// came.
fn snapshot(state: &GameState) -> Option<ManagedInventoryState> {
    let snapshot = &state.inventory_snapshot;
    let items: Vec<ManagedInventoryItem> = snapshot
        .all()
        .map(|item| ManagedInventoryItem {
            id: item.id.clone(),
            relation: item.relation.clone(),
            parent: item.parent.clone(),
            name: item.name.clone(),
            article: item.article.clone(),
            adjective: item.adjective.clone(),
            noun: item.noun.clone(),
            long: item.long.clone(),
            weight: item.weight.unwrap_or(-1),
            encum: item.encum,
            in_max: item.in_max,
            on_max: item.on_max,
            in_encum: item.in_encum,
            in_selector: item.in_selector.clone(),
            locker: item.locker,
            familyvault: item.familyvault,
            flags: item.flags.clone(),
        })
        .collect();
    if items.is_empty() && snapshot.room().is_none() {
        return None;
    }
    Some(ManagedInventoryState {
        token: String::new(),
        room: snapshot.room().unwrap_or_default().to_owned(),
        items,
        complete: snapshot.is_complete(),
        generation: 1,
    })
}

/// A containers window drawn: everything carried, as a tree of what is in
/// what, from the last whole-inventory snapshot.
pub fn containers(
    base: &WindowBase,
    buf: &mut Buffer,
    area: Rect,
    (seen, hits): (&Seen<'_>, &mut Hits),
) {
    let mut widget = containers::ContainersWindow::new("");
    widget.set_border_config(false, None, None);
    widget.set_text_color(text_color(base, seen));
    widget.set_transparent_background(true);
    let state = seen.state();
    let held = state.and_then(snapshot);
    let room = state.and_then(|state| state.room.id.as_deref()?.parse().ok());
    widget.update_from_state(held.as_ref(), room);
    widget.render(area, buf);
    cell_links(area, (seen, hits), |x, y| widget.link_at(x, y, area));
}

/// The Betrayer's blood and items, as its panel's labels say them.
fn blood(dialog: &Dialog) -> BetrayerState {
    let label = |wanted: &str| {
        dialog.parts.iter().find_map(|(id, part)| match part {
            Part::Label { text, .. } if id == wanted => Some(text.clone()),
            _ => None,
        })
    };
    let mut state = BetrayerState::default();
    if let Some(text) = label("lblBPs") {
        state.update_blood_points(&text);
    }
    let items: Vec<String> = (1..=20)
        .map_while(|at| label(&format!("lblitem{at}")))
        .collect();
    state.update_items(items);
    state
}

/// A Betrayer window drawn: its blood points, and its items when shown.
pub fn betrayer(
    (base, data): (&WindowBase, &BetrayerWidgetData),
    buf: &mut Buffer,
    area: Rect,
    seen: &Seen<'_>,
) {
    let mut widget = betrayer::Betrayer::new("", false);
    widget.set_show_items(data.show_items);
    if let Some(color) = base
        .text_color
        .as_deref()
        .and_then(super::support::parse_color_to_ratatui)
    {
        widget.set_text_color(color);
    }
    if let Some(color) = data
        .bar_color
        .as_deref()
        .and_then(super::support::parse_color_to_ratatui)
    {
        widget.set_bar_color(color);
    }
    if let Some(panel) = seen
        .state()
        .and_then(|state| state.dialogs.get("BetrayerPanel"))
    {
        widget.update_from_state(&blood(panel));
    }
    widget.render(area, buf);
}

/// An attribute of a dialog control, by name.
fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// A control's place, as its attributes give it; none when they give none.
fn placed(attrs: &[(String, String)]) -> Option<DialogControlLayout> {
    DialogControlLayout::from_attrs(attrs)
}

/// Whether an attribute says yes: `1`, `t` or `true`.
fn yes(value: Option<&str>) -> bool {
    value.is_some_and(|value| matches!(value, "1" | "t") || value.eq_ignore_ascii_case("true"))
}

/// A button, a close button or a radio button, read from its attributes.
fn button(id: &str, kind: &str, attrs: &[(String, String)]) -> DialogButton {
    let radio = kind == "radio";
    let command = attr(attrs, "cmd").unwrap_or_default().to_owned();
    let label = attr(attrs, if radio { "text" } else { "value" })
        .map_or_else(|| id.to_owned(), str::to_owned);
    let autosend = attr(attrs, "autosend").is_some_and(|value| {
        let value = value.trim();
        value.is_empty() || !(matches!(value, "0" | "f") || value.eq_ignore_ascii_case("false"))
    });
    DialogButton {
        id: id.to_owned(),
        label,
        is_close: kind == "closeButton" || command.trim().is_empty(),
        command,
        is_radio: radio,
        selected: radio && yes(attr(attrs, "value")),
        autosend: radio && autosend,
        group: if radio {
            attr(attrs, "group").map(str::to_owned)
        } else {
            None
        },
        layout: placed(attrs),
    }
}

/// A picker, read from its attributes: its choices paired with the values
/// they send, a choice with no value sending its own words.
fn picker(id: &str, attrs: &[(String, String)]) -> DialogDropDown {
    let text = |name: &str| attr(attrs, name).unwrap_or_default().to_owned();
    let texts = text("content_text");
    let values = text("content_value");
    let values: Vec<&str> = values
        .split(',')
        .filter(|value| !value.is_empty())
        .collect();
    let options = texts
        .split(',')
        .filter(|shown| !shown.is_empty())
        .enumerate()
        .map(|(at, shown)| {
            let value = values.get(at).copied().unwrap_or(shown);
            (shown.to_owned(), value.to_owned())
        })
        .collect();
    DialogDropDown {
        id: id.to_owned(),
        value: text("value"),
        options,
        command: text("cmd"),
        tooltip: attr(attrs, "tooltip")
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        layout: placed(attrs),
    }
}

/// One of a dialog's widgets added to the dialog drawn: buttons, links,
/// images, skins, spinners, pickers and fields, each read from its
/// attributes.
fn add_control(shown: &mut DialogState, id: &str, (kind, attrs): (&str, &[(String, String)])) {
    let text = |name: &str| attr(attrs, name).unwrap_or_default().to_owned();
    let layout = placed(attrs);
    match kind {
        "cmdButton" | "closeButton" | "radio" => shown.buttons.push(button(id, kind, attrs)),
        "link" => shown.links.push(DialogLink {
            id: id.to_owned(),
            label: text("value"),
            command: text("cmd"),
            layout,
        }),
        "image" => shown.images.push(DialogImage {
            id: id.to_owned(),
            name: text("name"),
            command: text("cmd"),
            tooltip: attr(attrs, "tooltip")
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            layout,
        }),
        "skin" => shown.skins.push(DialogSkin {
            id: id.to_owned(),
            name: text("name"),
            controls: text("controls")
                .split(',')
                .map(str::trim)
                .filter(|control| !control.is_empty())
                .map(str::to_owned)
                .collect(),
            layout,
        }),
        "upDownEditBox" => shown.spinboxes.push(DialogSpinBox {
            id: id.to_owned(),
            value: attr(attrs, "value")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0),
            min: attr(attrs, "min")
                .and_then(|value| value.parse().ok())
                .unwrap_or(i32::MIN),
            max: attr(attrs, "max")
                .and_then(|value| value.parse().ok())
                .unwrap_or(i32::MAX),
            layout,
        }),
        "dropDownBox" => shown.dropdowns.push(picker(id, attrs)),
        "editBox" => {
            let value = text("value");
            shown.fields.push(DialogField {
                id: id.to_owned(),
                cursor: value.chars().count(),
                value,
                enter_button: attr(attrs, "enterButton").map(str::to_owned),
                focused: false,
            });
        }
        _ => {}
    }
}

/// One of the game's dialogs as the dialog drawn: its labels, bars and
/// controls in the order they came.
fn dialog_of(id: &str, kept: &Dialog) -> DialogState {
    let mut shown = DialogState::empty(id.to_owned(), kept.title.clone());
    for (part_id, part) in &kept.parts {
        match part {
            Part::Label { text, attrs } => shown.display_labels.push(DialogLabel {
                id: part_id.clone(),
                value: text.clone(),
                layout: placed(attrs),
                justify: attr(attrs, "justify").and_then(|value| value.parse().ok()),
            }),
            Part::Bar {
                percent,
                text,
                attrs,
            } => shown.progress_bars.push(DialogProgressBar {
                id: part_id.clone(),
                value: *percent,
                text: text.clone(),
                layout: placed(attrs),
            }),
            Part::Widget { kind, attrs } => add_control(&mut shown, part_id, (kind, attrs)),
        }
    }
    shown
}

/// A dialog panel drawn: the game's dialog the window names, as banded
/// rows.
pub fn dialog_panel(data: &DialogPanelWidgetData, buf: &mut Buffer, area: Rect, seen: &Seen<'_>) {
    let Some(kept) = seen
        .state()
        .and_then(|state| state.dialogs.get(&data.dialog_id))
    else {
        return;
    };
    let theme = AppTheme::of(seen.colors);
    dialog::render_dialog_panel(&dialog_of(&data.dialog_id, kept), area, buf, &theme);
}

#[cfg(test)]
mod tests {
    use hydra_model::state::dialogs::{Dialog, Part};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    use super::{dialog, dialog_of};
    use crate::vellum::support::AppTheme;

    /// A tag's attributes, from `name=value` pairs.
    fn attrs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    /// A label as a script sends it: its words, and where it hangs.
    fn label(id: &str, text: &str, place: &[(&str, &str)]) -> (String, Part) {
        let mut all = attrs(&[("id", id), ("value", text)]);
        all.extend(attrs(place));
        (
            id.to_owned(),
            Part::Label {
                text: text.to_owned(),
                attrs: all,
            },
        )
    }

    /// A panel's labels laid out by their anchors, as a script lays out a
    /// table: each name with its value on its row, each row below the last.
    #[test]
    fn a_panels_labels_hang_where_their_anchors_put_them() {
        let mut panel = Dialog::default();
        panel.parts.push((
            "ubinjury".to_owned(),
            Part::Widget {
                kind: "skin".to_owned(),
                attrs: attrs(&[
                    ("id", "ubinjury"),
                    ("name", "InjuriesPanel"),
                    ("top", "5"),
                    ("left", "5"),
                    ("width", "100"),
                    ("height", "150"),
                    ("align", "nw"),
                ]),
            },
        ));
        let size = [("height", "15"), ("width", "80")];
        let first = [
            ("anchor_left", "ubinjury"),
            ("align", "n"),
            ("top", "4"),
            ("left", "5"),
        ];
        let rows = [
            label(
                "ublog",
                "Today:",
                &[&first[..], &size[..], &[("justify", "4")]].concat(),
            ),
            label(
                "ublogv",
                "1,234",
                &[
                    ("anchor_left", "ublog"),
                    ("align", "n"),
                    ("top", "4"),
                    ("left", "0"),
                    ("justify", "6"),
                ],
            ),
            label(
                "ubhour",
                "AVG/Hr:",
                &[
                    ("anchor_left", "ubinjury"),
                    ("anchor_top", "ublog"),
                    ("top", "2"),
                    ("left", "5"),
                    ("height", "15"),
                    ("width", "80"),
                    ("justify", "4"),
                ],
            ),
            label(
                "ubhourv",
                "500",
                &[
                    ("anchor_left", "ubhour"),
                    ("anchor_top", "ublogv"),
                    ("top", "2"),
                    ("left", "0"),
                    ("justify", "6"),
                ],
            ),
        ];
        panel.parts.extend(rows);

        let area = Rect::new(0, 0, 40, 8);
        let mut buf = Buffer::empty(area);
        dialog::render_dialog_panel(
            &dialog_of("UberBar", &panel),
            area,
            &mut buf,
            &AppTheme::default(),
        );
        let lines: Vec<String> = (0..area.height)
            .map(|y| (0..area.width).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        let row_of = |words: &str| lines.iter().position(|line| line.contains(words));
        let (Some(today), Some(hour)) = (row_of("Today:"), row_of("AVG/Hr:")) else {
            panic!("both names are drawn: {lines:#?}");
        };
        assert_eq!(row_of("1,234"), Some(today), "{lines:#?}");
        assert_eq!(row_of("500"), Some(hour), "{lines:#?}");
        assert!(hour > today, "{lines:#?}");
    }
}
