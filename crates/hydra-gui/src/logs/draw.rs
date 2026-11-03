//! Drawing a log window: its tabs, the day and its lines, search and export.
//! What it asks to read goes on the window's list for the app to hand on.

use hydra_ui::settings::size;

use super::around::{self, Spot};
use super::find::{self, Finding};
use super::lines::{Drawn, lines_area, select, selection_bar};
use super::read::{Days, Hit};
use super::{Ask, Logs, Preset, Show, Tab, open_folder};

impl Logs {
    /// Draw the window into `ui`.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        self.take_replies();
        // Today, read on as it is played.
        let now = ui.input(|input| input.time);
        if let Some(after) = self.follow_today(now, &hydra_net::date_dir()) {
            ui.ctx().request_repaint_after(after);
        }
        // Ctrl+F: Find over *Recent*'s lines; in *Search*, its field.
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            match self.tab {
                Tab::Recent => match &mut self.finding {
                    Some(bar) => bar.focus = true,
                    None => self.finding = Some(Finding::opened()),
                },
                Tab::Search => self.focus_query = true,
                Tab::Export => {}
            }
        }
        ui.horizontal(|ui| {
            for (tab, label) in [
                (Tab::Recent, "Recent"),
                (Tab::Search, "Search"),
                (Tab::Export, "Export"),
            ] {
                ui.selectable_value(&mut self.tab, tab, label);
            }
            if self.waiting > 0 {
                ui.spinner();
            }
        });
        ui.separator();
        match self.tab {
            Tab::Recent => self.recent(ui),
            Tab::Search => self.search(ui),
            Tab::Export => self.export(ui),
        }
        self.line_menu(ui.ctx());
    }

    /// The menu of the line right-clicked, while it is open: the streams
    /// the lines like it can be sent to, a rule made for them brought to
    /// the Streams page on a click. A click outside it, or Escape, closes
    /// it.
    fn line_menu(&mut self, context: &egui::Context) {
        let Some(menu) = &self.line_menu else {
            return;
        };
        let (pressed, pointer, escape) = context.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.interact_pos(),
                input.key_pressed(egui::Key::Escape),
            )
        });
        let from = super::window::sortable(&menu.entry.stream);
        let mut picked = None;
        let shown = egui::Area::new(egui::Id::new(("log-line-menu", &self.character)))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.at)
            .show(context, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(170.0);
                    ui.label("Send lines like this to:");
                    picked = crate::stream_editor::send_to(ui, from, &self.own_streams);
                });
            });
        if let Some(to) = &picked {
            let runs = super::lines::runs(&menu.entry);
            self.brought = Some(crate::stream_editor::Brought::of(from, &runs, to));
        }
        let outside = pressed && pointer.is_some_and(|at| !shown.response.rect.contains(at));
        if picked.is_some() || outside || escape {
            self.line_menu = None;
        }
    }

    /// A day, whole: the day picker, *Go to*, the filters, the lines;
    /// today's read on as it is played.
    fn recent(&mut self, ui: &mut egui::Ui) {
        let goto = self.day_row(ui);
        self.filters(ui);
        let held = self.highlights();
        let highlights = held
            .as_ref()
            .map(|(generation, matcher)| (*generation, matcher.as_ref()));
        let lines = self
            .day_rows
            .of(&self.lines, self.generation, &self.view, highlights);
        // Go to a time: the first line shown at or after it, marked.
        if let Some(typed) = goto {
            match time_of(&typed) {
                None => {
                    self.said = Some(format!(
                        "`{typed}` is not a time of day: say 12:12, or 12:12:30."
                    ));
                }
                Some(time) => {
                    let first = (0..lines.len())
                        .filter_map(|row| lines.get(row))
                        .find(|(entry, _)| entry.at.as_str() >= time.as_str());
                    match first {
                        Some((entry, _)) => self.spot = Some(Spot::new(Hit::of(entry))),
                        None => self.said = Some(format!("No line shown is at or after {time}.")),
                    }
                }
            }
        }
        let spot = self
            .spot
            .as_mut()
            .and_then(|spot| spot.row(&self.lines, lines, self.generation));
        let mut unmark = false;
        if let Some(marked) = &self.spot {
            ui.horizontal(|ui| {
                let at = marked.hit.at.get(..8).unwrap_or(&marked.hit.at);
                ui.weak(format!("Marked: the line at {at}"));
                if marked.left_out(spot) {
                    ui.weak("· its class or sender is not ticked, so it is not shown");
                }
                unmark = ui.small_button("×").on_hover_text("Unmark it").clicked();
            });
        }
        let marks = find::bar(
            ui,
            (&mut self.finding, &mut self.matches),
            (&self.lines, lines, self.generation),
            &self.view,
            spot.map(|(row, _)| row),
        );
        selection_bar(ui, lines, &mut self.day_selection, self.view.show);
        let drawn = Drawn {
            show: self.view.show,
            highlights: highlights.map(|(_, matcher)| matcher),
            // The newest kept in view, unless Find is going through them or
            // a line is marked.
            follow: self.finding.is_none() && self.spot.is_none(),
            tall: ui.available_height() - 64.0,
            marks: marks.as_ref(),
            spot,
            groups: &[],
            pick: true,
            selected: self.day_selection,
            salt: "log-day",
        };
        let acted = lines_area(ui, lines, drawn);
        self.clicked.extend(acted.link);
        if let Some(menu) = super::window::menu_for(lines, acted.pointed) {
            self.line_menu = Some(menu);
        }
        if let Some(picked) = acted.picked
            && let Some(index) = lines.index(picked.row)
        {
            select(&mut self.day_selection, index, picked.shift);
        }
        if unmark {
            self.spot = None;
        }
        self.footer(ui);
    }

    /// The day picker, *Refresh*, *Go to*, and whether the day is today's,
    /// read on as it is played: the time typed to go to, once Enter is
    /// pressed in it.
    fn day_row(&mut self, ui: &mut egui::Ui) -> Option<String> {
        let chosen = self.day.clone().unwrap_or_default();
        let shown = self.day_label(&chosen);
        let labels: Vec<(String, String)> = self
            .days
            .iter()
            .map(|(day, _)| (day.clone(), self.day_label(day)))
            .collect();
        let live = self.day.as_deref() == Some(hydra_net::date_dir().as_str());
        let (mut picked, mut refresh, mut goto) = (None, false, None);
        ui.horizontal(|ui| {
            ui.label("Day");
            egui::ComboBox::from_id_salt(("log-day", &self.character))
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (day, label) in labels {
                        if ui.selectable_label(day == chosen, label).clicked() {
                            picked = Some(day);
                        }
                    }
                });
            refresh = ui
                .button("Refresh")
                .on_hover_text("Read the days and this day again")
                .clicked();
            if live {
                ui.weak("● live")
                    .on_hover_text("Today: its lines come in as they are written");
            }
            ui.separator();
            let label = ui.label("Go to");
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut self.goto)
                        .hint_text("12:12")
                        .desired_width(70.0),
                )
                .labelled_by(label.id)
                .on_hover_text("The first line shown at or after a time of day, marked");
            if field.lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
                && !self.goto.trim().is_empty()
            {
                goto = Some(self.goto.trim().to_owned());
            }
        });
        if let Some(day) = picked.filter(|day| *day != chosen) {
            self.choose_day(day);
        }
        if refresh {
            self.asked.push(Ask::Days);
            if let Some(day) = self.day.clone() {
                self.asked.push(Ask::Day(day));
            }
        }
        goto
    }

    /// The presets, *Dedup*, *Show*, a box per class the window has seen,
    /// and one per sender.
    fn filters(&mut self, ui: &mut egui::Ui) {
        let view = &mut self.view;
        ui.horizontal(|ui| {
            for preset in Preset::ALL {
                if ui.button(preset.label()).clicked() {
                    view.preset(preset);
                }
            }
            ui.checkbox(&mut view.dedup, "Dedup")
                .on_hover_text("Show a run of the same line once, with its count. Nothing is left out of an export.");
            show_menu(ui, &mut view.show);
        });
        ui.horizontal_wrapped(|ui| {
            for (class, on) in &mut view.ticked {
                ui.checkbox(on, class.as_str());
            }
        });
        if !view.senders.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Sent by")
                    .on_hover_text("Commands are shown when who sent them is ticked.");
                for (sender, on) in &mut view.senders {
                    ui.checkbox(on, sender.as_str());
                }
            });
        }
        ui.separator();
    }

    /// Lines holding a text, in the days chosen and the classes and senders
    /// ticked, newest first, a day at a time; a page more on asking; the
    /// lines around the one picked under them.
    fn search(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let typed = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Text to find, any case")
                    .desired_width(320.0),
            );
            if std::mem::take(&mut self.focus_query) {
                typed.request_focus();
            }
            ui.checkbox(&mut self.regex, "Regex")
                .on_hover_text("A regular expression, where case matters unless it says (?i)");
            let entered = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Search").clicked() || entered) && !self.query.trim().is_empty() {
                let query = self.query.trim().to_owned();
                self.ask_search(&query, self.regex);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Days");
            day_choice(
                ui,
                ("log-search-from", &self.character),
                &mut self.range.0,
                ("first kept", &self.days),
            );
            ui.label("to");
            day_choice(
                ui,
                ("log-search-to", &self.character),
                &mut self.range.1,
                ("last kept", &self.days),
            );
        });
        self.filters(ui);
        let asked = self.results(ui);
        match asked {
            Asked::None => {}
            Asked::More => self.load_more(),
            Asked::Hit(hit, true) => self.show_in_day(hit),
            Asked::Hit(hit, false) => self.pick(hit),
        }
        self.footer(ui);
    }

    /// What the search found, a heading above each day's, with *Load more*
    /// while there is more; the lines around the one picked under them; a
    /// word when the ticks changed since it was asked. What a click there
    /// asked.
    fn results(&mut self, ui: &mut egui::Ui) -> Asked {
        let again = self.searched.as_ref().is_some_and(|search| {
            self.found.is_some() && search.streams != self.view.export_streams()
        }) && ui
            .horizontal(|ui| {
                ui.weak("The ticks changed since this search, which looked through the others.");
                ui.small_button("Search again").clicked()
            })
            .inner;
        if again && let Some(search) = self.searched.clone() {
            self.ask_search(&search.query, search.regex);
        }
        let mut asked = Asked::None;
        let held = self.highlights();
        let highlights = held
            .as_ref()
            .map(|(generation, matcher)| (*generation, matcher.as_ref()));
        if let Some(found) = &self.found {
            let lines = self
                .found_rows
                .of(&found.entries, self.generation, &self.view, highlights);
            let groups = around::groups(lines);
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} found in {} {}, newest first",
                    lines.len(),
                    groups.len(),
                    if groups.len() == 1 { "day" } else { "days" }
                ));
                if found.resume.is_some()
                    && ui
                        .button("Load more")
                        .on_hover_text("The next thousand, further back")
                        .clicked()
                {
                    asked = Asked::More;
                }
            });
            let room = ui.available_height() - 64.0;
            let tall = if self.context.is_some() {
                room * 0.5
            } else {
                room
            };
            let picked = self.context.as_ref().and_then(|context| {
                (0..lines.len()).find(|row| {
                    lines
                        .get(*row)
                        .is_some_and(|(entry, _)| context.hit.is(entry))
                })
            });
            selection_bar(ui, lines, &mut self.found_selection, self.view.show);
            let drawn = Drawn {
                show: self.view.show,
                highlights: highlights.map(|(_, matcher)| matcher),
                follow: false,
                tall,
                marks: None,
                spot: picked.map(|row| (row, false)),
                groups: &groups,
                pick: true,
                selected: self.found_selection,
                salt: "log-results",
            };
            let acted = lines_area(ui, lines, drawn);
            self.clicked.extend(acted.link);
            if let Some(menu) = super::window::menu_for(lines, acted.pointed) {
                self.line_menu = Some(menu);
            }
            if let Some(picked) = acted.picked
                && let (Some((entry, _)), Some(index)) =
                    (lines.get(picked.row), lines.index(picked.row))
            {
                select(&mut self.found_selection, index, picked.shift);
                // Shift+click only selects.
                if !picked.shift {
                    asked = Asked::Hit(Hit::of(entry), picked.twice);
                }
            }
            self.context_panel(ui, room - tall);
        }
        asked
    }

    /// The lines around the result picked, as they were written, every
    /// class: *More* lines, *Show in day*, and × to close.
    fn context_panel(&mut self, ui: &mut egui::Ui, tall: f32) {
        let held = self.highlights();
        let Some(context) = &mut self.context else {
            return;
        };
        ui.separator();
        let mut asked = Panel::None;
        ui.horizontal(|ui| {
            let at = context.hit.at.get(..8).unwrap_or(&context.hit.at);
            ui.strong(format!("Around {} {at}", context.hit.day));
            if ui
                .button("More")
                .on_hover_text(format!("{} more lines each side", around::STEP))
                .clicked()
            {
                asked = Panel::More;
            }
            if ui
                .button("Show in day")
                .on_hover_text(
                    "Recent, at this line in its day; a double-click on a result does too",
                )
                .clicked()
            {
                asked = Panel::ShowInDay;
            }
            if ui.small_button("×").on_hover_text("Close").clicked() {
                asked = Panel::Close;
            }
        });
        // Brought to it once its lines are read.
        let go = context.shown().is_some() && std::mem::take(&mut context.go);
        let hit = context.hit.clone();
        if let Some((rows, at)) = context.shown() {
            let drawn = Drawn {
                show: self.view.show,
                highlights: held.as_ref().map(|(_, matcher)| matcher.as_ref()),
                follow: false,
                tall: (tall - 28.0).max(60.0),
                marks: None,
                spot: Some((at, go)),
                groups: &[],
                pick: false,
                selected: None,
                salt: "log-around",
            };
            let acted = lines_area(ui, rows, drawn);
            self.clicked.extend(acted.link);
            if let Some(menu) = super::window::menu_for(rows, acted.pointed) {
                self.line_menu = Some(menu);
            }
        } else {
            ui.weak("Reading the lines around it...");
        }
        match asked {
            Panel::None => {}
            Panel::More => self.widen(),
            Panel::ShowInDay => self.show_in_day(hit),
            Panel::Close => self.context = None,
        }
    }

    /// Days from one to another written to a file.
    fn export(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "Write every line of the days chosen, of the ticked kinds and senders, to one text \
             file, with the parts Show leaves on. Links are never written.",
        );
        egui::Grid::new(("log-export", &self.character)).show(ui, |ui| {
            for (label, value) in [("From", &mut self.from), ("To", &mut self.to)] {
                ui.label(label);
                egui::ComboBox::from_id_salt(("log-export", label, &self.character))
                    .selected_text(value.as_str())
                    .show_ui(ui, |ui| {
                        for (day, _) in &self.days {
                            ui.selectable_value(value, day.clone(), day);
                        }
                    });
                ui.end_row();
            }
        });
        self.filters(ui);
        if ui.button("Create log file").clicked() && !self.from.is_empty() {
            self.asked.push(Ask::Export(
                self.from.clone(),
                self.to.clone(),
                self.view.export_streams(),
                self.view.parts(),
            ));
        }
        if ui.button("Open exports folder").clicked() {
            self.said = open_folder(&self.folder().join("exports")).err();
        }
        self.footer(ui);
    }

    /// What was said, the disk used, and the folder.
    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Open logs folder").clicked() {
                self.said = open_folder(&self.folder()).err();
            }
            if let Some(usage) = &self.usage {
                ui.label(format!(
                    "{} days · {} in all, {} plain, {} archived",
                    usage.days,
                    size(usage.total()),
                    size(usage.plain),
                    size(usage.archived)
                ));
            }
        });
        // Lines the log fell behind on: the days read are not whole.
        if self.dropped > 0 {
            ui.colored_label(
                crate::theme::color(ui.ctx(), crate::theme::T::Wrong),
                format!(
                    "{} lines this session came faster than the log could keep, and were not \
                     recorded.",
                    self.dropped
                ),
            );
        }
        // An archive that cannot be read: its days are not listed.
        for why in self.usage.iter().flat_map(|usage| &usage.unreadable) {
            ui.colored_label(
                crate::theme::color(ui.ctx(), crate::theme::T::Wrong),
                format!("Could not read an archive, so its days are not listed: {why}"),
            );
        }
        if let Some(said) = &self.said {
            ui.label(said.as_str());
        }
    }

    /// A day as the picker shows it: with its size, or that it is archived.
    pub(super) fn day_label(&self, day: &str) -> String {
        match self.days.iter().find(|(d, _)| d == day) {
            Some((_, Some(bytes))) => format!("{day} · {}", size(*bytes)),
            Some((_, None)) => format!("{day} · archived"),
            None if day.is_empty() => "none kept yet".to_owned(),
            None => day.to_owned(),
        }
    }
}

/// The *Show* menu: which parts of a line are drawn. It stays open while
/// they are ticked.
fn show_menu(ui: &mut egui::Ui, show: &mut Show) {
    crate::main_menu::menu_button(ui, "Show", |ui| {
        ui.checkbox(&mut show.time, "Time")
            .on_hover_text("When each line was written.");
        ui.checkbox(&mut show.class, "Class")
            .on_hover_text("What kind of line it is: main, combat, cmd, thoughts...");
        ui.checkbox(&mut show.sender, "Sender")
            .on_hover_text("Who sent a command: you, Lich, travel, a trigger...");
        ui.checkbox(&mut show.links, "Links")
            .on_hover_text("Links drawn as the story draws them, to click; plain text when off.");
        ui.checkbox(&mut show.highlights, "Highlights")
            .on_hover_text(
                "Lines coloured and hidden as the highlights have them now, by their words alone; \
             every line plain when off. Nothing sounds or shows a banner.",
            );
    });
}

/// What a click among the results asked.
enum Asked {
    None,
    /// The next page.
    More,
    /// A result: its lines around it, or, double-clicked, *Show in day*.
    Hit(Hit, bool),
}

/// What a click on the panel of lines around a result asked.
enum Panel {
    None,
    More,
    ShowInDay,
    Close,
}

/// A day to choose, among `days`, or none: `none` says what none means.
fn day_choice(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    chosen: &mut Option<String>,
    (none, days): (&str, &Days),
) {
    egui::ComboBox::from_id_salt(salt)
        .selected_text(chosen.as_deref().unwrap_or(none))
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, None, none);
            for (day, _) in days {
                ui.selectable_value(chosen, Some(day.clone()), day);
            }
        });
}

/// `typed`, a time of day as a player types it -- `12`, `12:12`, `9:05:30`
/// -- as the log writes one, `HH:MM:SS`; `None` when it is none.
pub(super) fn time_of(typed: &str) -> Option<String> {
    let mut parts = typed.trim().split(':');
    let mut next = |most: u32| -> Option<u32> {
        match parts.next() {
            None => Some(0),
            Some(part) => part.trim().parse().ok().filter(|n| *n <= most),
        }
    };
    let (hours, minutes, seconds) = (next(23)?, next(59)?, next(59)?);
    if parts.next().is_some() {
        return None;
    }
    Some(format!("{hours:02}:{minutes:02}:{seconds:02}"))
}
