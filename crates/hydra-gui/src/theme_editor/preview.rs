//! The editor's preview: the whole palette as it comes out, each token a
//! swatch by its group, and a sample of story text, bars and controls in
//! it, in the draft's shape and on its canvas. The sample holds controls so
//! the shape shows.

use hydra_ui::StyledRun;
use hydra_ui::theme::{Group, Outfit, Token};

/// The story's sample: a room's name, a creature, speech, a link, and
/// Hydra's own line.
fn sample() -> Vec<Vec<StyledRun>> {
    let run = |text: &str| StyledRun {
        text: text.to_owned(),
        ..StyledRun::default()
    };
    let preset = |text: &str, preset: &str| StyledRun {
        preset: Some(preset.to_owned()),
        ..run(text)
    };
    vec![
        vec![preset("[Rawknuckle's, Watering Hole]", "roomName")],
        vec![
            run("You also see "),
            StyledRun {
                link: Some(hydra_ui::RunLink::Object {
                    exist: "1".to_owned(),
                    noun: "sword".to_owned(),
                    coord: None,
                }),
                ..run("a steel broadsword")
            },
            run(" and "),
            StyledRun {
                bold: true,
                ..preset("a kobold", "monsterbold")
            },
            run("."),
        ],
        vec![preset("Maravel says, \"Watch the kobold.\"", "speech")],
        vec![preset(
            "You hear the faint thoughts of Dicate echo in your mind.",
            "thought",
        )],
        vec![StyledRun {
            monospace: true,
            ..run("  HP 348/400   MP 48/120")
        }],
    ]
}

/// The frame the draft names, round a window of four cells, so the edge,
/// the stickers at every kind of junction and the ornaments are seen.
fn framed(ui: &mut egui::Ui, outfit: &Outfit) {
    let Some(name) = outfit.frame.as_deref() else {
        return;
    };
    let Some(frame) = crate::frames::recipe(ui.ctx(), name) else {
        return;
    };
    let of = |token| crate::theme::rgb(outfit.palette.get(token));
    let width = ui.available_width().max(120.0);
    let (whole, _) = ui.allocate_exact_size(egui::vec2(width, 180.0), egui::Sense::hover());
    ui.painter().rect_filled(whole, 0.0, of(Token::Canvas));
    let area = whole.shrink(crate::frames::margin(&frame));
    let (mid_x, mid_y) = (area.center().x, area.center().y);
    let cells = [
        egui::Rect::from_min_max(area.min, egui::pos2(mid_x, mid_y)),
        egui::Rect::from_min_max(egui::pos2(mid_x, area.min.y), egui::pos2(area.max.x, mid_y)),
        egui::Rect::from_min_max(egui::pos2(area.min.x, mid_y), egui::pos2(mid_x, area.max.y)),
        egui::Rect::from_min_max(egui::pos2(mid_x, mid_y), area.max),
    ];
    let gap = frame.gap() / 2.0;
    for cell in &cells {
        ui.painter()
            .rect_filled(cell.shrink(gap), 0.0, of(Token::Surface));
    }
    crate::frames::paint(ui.ctx(), ui.painter(), &frame, &cells);
    ui.add_space(6.0);
}

/// Draw the preview into `ui`. Its fonts are those egui has now: one the
/// draft names is drawn once the draft is worn.
pub(super) fn show(ui: &mut egui::Ui, outfit: &Outfit) {
    let mut style = (*ui.ctx().global_style()).clone();
    style.visuals = crate::theme::visuals(&outfit.palette);
    crate::theme::shaped(&mut style, &outfit.shape);
    crate::theme::typed(&mut style, &outfit.kind, &crate::fonts::loaded(ui.ctx()));
    let of = |token| crate::theme::rgb(outfit.palette.get(token));
    egui::Frame::new()
        .fill(of(Token::Canvas))
        .stroke(egui::Stroke::new(1.0, of(Token::LineStrong)))
        .corner_radius(outfit.shape.corners.windows)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_style(style.clone());
            ui.set_min_width(ui.available_width());
            for runs in sample() {
                let job = crate::text::job(&runs, &style, &outfit.palette);
                ui.label(job);
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (token, label) in [
                    (Token::Health, "HP"),
                    (Token::Mana, "MP"),
                    (Token::Stamina, "SP"),
                    (Token::Spirit, "Sp"),
                ] {
                    ui.add(
                        crate::bar::Bar::new(
                            label,
                            Some(crate::bar::Amount {
                                percent: 70,
                                current: None,
                                max: None,
                            }),
                        )
                        .fill(of(token))
                        .size([72.0, 16.0]),
                    );
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let _ = ui.button("A button");
                let mut on = true;
                ui.checkbox(&mut on, "A switch");
                let mut text = "A field".to_owned();
                ui.add(egui::TextEdit::singleline(&mut text).desired_width(90.0));
                egui::ComboBox::from_id_salt("theme-preview-choice")
                    .selected_text("A choice")
                    .show_ui(ui, |_| {});
            });
        });
    ui.add_space(6.0);
    framed(ui, outfit);
    for group in [
        Group::Surfaces,
        Group::Text,
        Group::Channels,
        Group::Vitals,
        Group::Status,
        Group::Injuries,
        Group::Map,
        Group::Marks,
        Group::Chrome,
    ] {
        ui.horizontal_wrapped(|ui| {
            for token in Token::ALL.into_iter().filter(|t| t.group() == group) {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(22.0, 16.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, of(token));
                response.on_hover_text(format!(
                    "{}: {}",
                    token.name(),
                    hydra_ui::theme::hex(outfit.palette.get(token))
                ));
            }
        });
    }
}
