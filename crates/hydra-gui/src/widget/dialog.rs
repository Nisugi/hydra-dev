//! One of the game's own dialogs, drawn from what the model keeps of it
//! (`hydra_model::state::dialogs`): the Betrayer panel's blood points and
//! items, the combat panel's buttons, a panel an event adds.
//!
//! When its parts say where they go, each is put there
//! (`hydra_ui::dialog_layout`): its offsets and anchors placed in the game's
//! pixels, scaled to the widget's width, a label aligned as its `justify`
//! says. Otherwise they are drawn in the order they came, one to a line. A
//! part is a label's text, a bar, or a button, link, picture or drop-down
//! that sends its command; one that sends nothing and says nothing, an edit
//! box or a skin, is drawn as nothing.
//!
//! A command starting `_` is the client's own and is sent without an echo,
//! as a dragged item is (`crate::carry`); any other is sent as typed. A
//! dialog of another character's, followed, sends nothing.

use hydra_model::GameState;
use hydra_model::state::dialogs::{Dialog, Part};
use hydra_ui::dialog_layout;

use super::Clicked;

/// Draw the dialog `id` from `state`; the command a part sent, if one did
/// and the dialog is the window's own character's (`own`).
pub(super) fn dialog(
    ui: &mut egui::Ui,
    state: Option<&GameState>,
    id: &str,
    own: bool,
) -> Option<Clicked> {
    let Some(dialog) = state.and_then(|state| state.dialogs.get(id)) else {
        ui.weak("Nothing yet.");
        return None;
    };
    if let Some(title) = &dialog.title {
        ui.strong(title);
    }
    if !dialog.open {
        ui.weak("Closed by the game.");
    }
    let mut sent = None;
    let placed = dialog_layout::place(
        dialog_layout::controls_of(dialog),
        dialog_layout::declared_height(dialog),
    );
    ui.add_enabled_ui(own, |ui| match placed {
        Some(placed) => sent = positioned(ui, dialog, &placed),
        None => {
            for (part_id, part) in &dialog.parts {
                if let Some(command) = draw_part(ui, part_id, part) {
                    sent = Some(command);
                }
            }
        }
    });
    // The game's: checked before it goes, whichever way.
    sent.map(Clicked::FromGame)
}

/// Draw each part where the dialog's layout puts it, scaled to the width
/// the widget has; the command one sent, when one did.
fn positioned(
    ui: &mut egui::Ui,
    dialog: &Dialog,
    (places, (width, height)): &dialog_layout::Placed<usize>,
) -> Option<String> {
    let scale = (ui.available_width() / width).clamp(0.5, 3.0);
    let (whole, _) = ui.allocate_exact_size(
        egui::vec2(width * scale, height * scale),
        egui::Sense::hover(),
    );
    let mut sent = None;
    for (at, (x, y, w, h)) in places {
        let Some((id, part)) = dialog.parts.get(*at) else {
            continue;
        };
        // A point others hang from, as UberBar's wound pictures are.
        if *w <= 0.0 || *h <= 0.0 {
            continue;
        }
        let place = egui::Rect::from_min_size(
            whole.min + egui::vec2(x * scale, y * scale),
            egui::vec2(w * scale, h * scale),
        );
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(aligned(part)));
        if let Some(command) = draw_part(&mut inside, id, part) {
            sent = Some(command);
        }
    }
    sent
}

/// How a part's contents sit in its place: a label as its `justify` says,
/// its low two bits left, centre or right; the rest from the left.
fn aligned(part: &Part) -> egui::Layout {
    let Part::Label { attrs, .. } = part else {
        return egui::Layout::left_to_right(egui::Align::Center);
    };
    let justify = attrs
        .iter()
        .find(|(name, _)| name == "justify")
        .and_then(|(_, value)| value.parse::<u8>().ok())
        .unwrap_or(0);
    match justify & 3 {
        1 => egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        2 => egui::Layout::right_to_left(egui::Align::Center),
        _ => egui::Layout::left_to_right(egui::Align::Center),
    }
}

/// Draw one part; the command it sends, when clicked or chosen.
fn draw_part(ui: &mut egui::Ui, id: &str, part: &Part) -> Option<String> {
    let attrs = match part {
        Part::Label { text, .. } => {
            if !text.trim().is_empty() {
                ui.label(text);
            }
            return None;
        }
        Part::Bar { percent, text, .. } => {
            let fill = f32::from(u16::try_from(*percent).unwrap_or(100).min(100)) / 100.0;
            ui.add(egui::ProgressBar::new(fill).text(text));
            return None;
        }
        Part::Widget { kind, attrs } => (kind.as_str(), attrs),
    };
    let (kind, attrs) = attrs;
    let get = |name: &str| {
        attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let command = get("cmd").filter(|cmd| !cmd.trim().is_empty())?;
    let tip = get("tooltip").unwrap_or_default();
    let words = get("value")
        .filter(|words| !words.is_empty())
        .or_else(|| get("echo"))
        .or(get("tooltip"))
        .unwrap_or(id);
    match kind {
        "cmdButton" => ui
            .button(words)
            .on_hover_text(tip)
            .clicked()
            .then(|| command.to_owned()),
        "link" => ui
            .link(words)
            .on_hover_text(tip)
            .clicked()
            .then(|| command.to_owned()),
        // An image with a command is a button: the combat panel's
        // sheathe and shield. Its picture is a skin's, which Hydra draws
        // as words.
        "image" => {
            let words = get("tooltip").or(get("echo")).unwrap_or(id);
            ui.button(words).clicked().then(|| command.to_owned())
        }
        "dropDownBox" => drop_down(ui, id, command, &get),
        _ => None,
    }
}

/// A drop-down's choices, `content_text` shown and `content_value` sent in
/// place of its `%id%` in the command; the choice sent, once made.
fn drop_down<'a>(
    ui: &mut egui::Ui,
    id: &str,
    command: &str,
    get: &dyn Fn(&str) -> Option<&'a str>,
) -> Option<String> {
    let texts = get("content_text").unwrap_or_default().split(',');
    let values = get("content_value").unwrap_or_default().split(',');
    let current = get("value").unwrap_or_default();
    let mut chosen = None;
    egui::ComboBox::from_id_salt(("dialog", id))
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (text, value) in texts.zip(values) {
                if ui.selectable_label(text == current, text).clicked() {
                    chosen = Some(command.replace(&format!("%{id}%"), value));
                }
            }
        });
    chosen
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use egui::Id;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use crate::fixture::{snapshot, story};
    use crate::widget::{Drawn, Seen, Widget};

    /// A game dialog shows its title and parts in the order they came; its
    /// button sends its command, and one starting `_` goes without an echo.
    #[test]
    fn a_game_dialog_shows_its_parts_and_sends_its_commands() {
        use hydra_protocol::Frame;
        let mut ashryn = snapshot();
        let dialog = Some("BetrayerPanel".to_owned());
        let button = |id: &str, tooltip: &str, cmd: &str| Frame::InjuryImage {
            id: id.to_owned(),
            name: String::new(),
            dialog: dialog.clone(),
            attrs: [("id", id), ("tooltip", tooltip), ("cmd", cmd)]
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .to_vec(),
        };
        for frame in [
            Frame::DialogOpen {
                id: "BetrayerPanel".to_owned(),
                title: Some("Betrayer".to_owned()),
                attrs: Vec::new(),
            },
            Frame::Label {
                id: "lblBPs".to_owned(),
                value: "Blood Points: 1".to_owned(),
                dialog: dialog.clone(),
                attrs: Vec::new(),
            },
            button("trade", "trade", "trade points"),
            button("configure", "configure", "_cmbtpl configure dialog"),
        ] {
            ashryn.state.apply(&frame);
        }
        let sent = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&sent);
        let story = story();
        let widget = Widget::Dialog("BetrayerPanel".to_owned());
        assert_eq!(widget.name(), "Betrayer panel");
        let mut harness = Harness::builder()
            .with_size((300.0, 200.0))
            .build_ui(move |ui| {
                let seen = Seen {
                    snapshot: Some(&ashryn),
                    story: &story,
                    who: None,
                    open: &[],
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let clicked = widget.draw(ui, &seen, Id::new("dialog"));
                let Some(crate::widget::Clicked::FromGame(line)) = clicked else {
                    return;
                };
                heard
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(line);
            });
        harness.run();
        harness.get_by_label("Betrayer");
        harness.get_by_label("Blood Points: 1");
        harness.get_by_label("trade").click();
        harness.run();
        harness.get_by_label("configure").click();
        harness.run();
        assert_eq!(
            *sent
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            ["trade points", "_cmbtpl configure dialog"]
        );
    }

    /// A dialog whose labels hang from each other is drawn as they hang: a
    /// value on its name's row, right of it, the next name below.
    #[test]
    fn a_dialogs_labels_are_put_where_their_anchors_say() {
        use hydra_protocol::Frame;
        let mut ashryn = snapshot();
        let label = |id: &str, value: &str, place: &[(&str, &str)]| Frame::Label {
            id: id.to_owned(),
            value: value.to_owned(),
            dialog: Some("UberBar".to_owned()),
            attrs: place
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        };
        for frame in [
            Frame::DialogOpen {
                id: "UberBar".to_owned(),
                title: None,
                attrs: Vec::new(),
            },
            label(
                "ublog",
                "Today:",
                &[("top", "4"), ("left", "5"), ("width", "80")],
            ),
            label(
                "ublogv",
                "1,234",
                &[("anchor_left", "ublog"), ("top", "4"), ("left", "0")],
            ),
            label(
                "ubhour",
                "AVG/Hr:",
                &[
                    ("anchor_top", "ublog"),
                    ("top", "2"),
                    ("left", "5"),
                    ("width", "80"),
                ],
            ),
        ] {
            ashryn.state.apply(&frame);
        }
        let story = story();
        let widget = Widget::Dialog("UberBar".to_owned());
        let mut harness = Harness::builder()
            .with_size((300.0, 200.0))
            .build_ui(move |ui| {
                let seen = Seen {
                    snapshot: Some(&ashryn),
                    story: &story,
                    who: None,
                    open: &[],
                    tags: None,
                    minimap: None,
                    travel: None,
                    notes: None,
                    trainer: None,
                    hydra: true,
                };
                let _ = widget.draw(ui, &seen, Id::new("dialog"));
            });
        harness.run();
        let today = harness.get_by_label("Today:").rect();
        let value = harness.get_by_label("1,234").rect();
        let hour = harness.get_by_label("AVG/Hr:").rect();
        assert!(value.left() > today.right() - 1.0, "right of its name");
        assert!(
            (value.center().y - today.center().y).abs() < 2.0,
            "on its name's row"
        );
        assert!(hour.top() >= today.bottom() - 1.0, "the next name below");
    }
}
