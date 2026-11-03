//! A report's blocks drawn in the pane: a heading, a card of facts, a
//! table with its columns aligned and sortable by a click on a header, a
//! chart painted in the theme's colours, a note, and lines of text with
//! their links live. A link clicked, in a cell or a line, is the command
//! handed back for the pane to run.

use std::fmt::Write as _;

use egui::{Align, Color32, Layout, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use hydra_report::{Align as Side, Block, Cell, Chart, ChartKind, Hue, Report, Table};
use hydra_session::notice::NoticeLink;
use hydra_ui::theme::Token;
use hydra_ui::{RunLink, StyledRun};

use crate::text;
use crate::theme;

/// How a table is sorted: which table of the report, by which column,
/// descending or not.
pub(crate) type Sort = Option<(usize, usize, bool)>;

/// The widest a horizontal bar or a chart is drawn, points.
const CHART_WIDE: f32 = 420.0;
/// A vertical chart's height, points.
const CHART_TALL: f32 = 150.0;
/// A row's bar height, points.
const ROW_TALL: f32 = 14.0;
/// A bar inside a table cell: its width and height.
const CELL_BAR: (f32, f32) = (110.0, 12.0);

/// A step on the cool-to-hot scale, 0 green through yellow to 7 red,
/// drawn the same under every theme so a scale reads the same.
fn scale(step: u8) -> Color32 {
    let step = f32::from(step.min(7)) / 7.0;
    egui::ecolor::Hsva::new((1.0 - step) / 3.0, 0.55, 0.85, 1.0).into()
}

/// The theme's colour for a hue.
fn hue(ctx: &egui::Context, hue: Hue) -> Color32 {
    let token = match hue {
        Hue::Primary => Token::Accent,
        Hue::Secondary => Token::Link,
        Hue::Tertiary => Token::Hydra,
        Hue::Muted => Token::Muted,
        Hue::Good => return scale(0),
        Hue::Warn => return scale(4),
        Hue::Bad => return scale(7),
        Hue::Scale(step) => return scale(step),
    };
    theme::color(ctx, token)
}

/// Draw `report`; a link clicked is the command returned.
pub(crate) fn report(ui: &mut egui::Ui, report: &Report, sort: &mut Sort) -> Option<String> {
    let mut clicked = None;
    let mut tables = 0;
    for block in &report.blocks {
        match block {
            Block::Heading(text) => {
                ui.add_space(6.0);
                ui.heading(text);
                ui.add_space(2.0);
            }
            Block::Facts(facts) => {
                ui.add_space(4.0);
                egui::Grid::new(("report-facts", ui.next_auto_id()))
                    .spacing([16.0, 3.0])
                    .show(ui, |ui| {
                        for (name, value) in facts {
                            ui.weak(name);
                            if let Some(command) = cell(ui, value, Side::Left) {
                                clicked = Some(command);
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(4.0);
            }
            Block::Table(table) => {
                ui.add_space(4.0);
                if let Some(command) = draw_table(ui, table, tables, sort) {
                    clicked = Some(command);
                }
                tables += 1;
                ui.add_space(4.0);
            }
            Block::Chart(chart) => {
                ui.add_space(4.0);
                draw_chart(ui, chart);
                ui.add_space(4.0);
            }
            Block::Note(text) => {
                ui.add(egui::Label::new(egui::RichText::new(text).weak().small()).wrap());
            }
            Block::Text(lines) => {
                if let Some(command) = draw_lines(ui, lines) {
                    clicked = Some(command);
                }
            }
        }
    }
    clicked
}

/// Lines of a text report, their links live.
fn draw_lines(ui: &mut egui::Ui, lines: &[String]) -> Option<String> {
    let mut clicked = None;
    let palette = theme::palette(ui.ctx());
    for line in hydra_combat_log::linked(lines) {
        let runs: Vec<StyledRun> = line
            .iter()
            .map(|span| StyledRun {
                text: span.text.clone(),
                monospace: true,
                link: span.link.as_ref().map(|link| match link {
                    NoticeLink::Hydra(command) | NoticeLink::Game(command) => RunLink::Command {
                        command: command.clone(),
                    },
                    NoticeLink::Url(href) => RunLink::Url { href: href.clone() },
                }),
                ..StyledRun::default()
            })
            .collect();
        let job = text::job(&runs, ui.style(), &palette);
        if let Some(text::Acted::Clicked(RunLink::Command { command }, _)) =
            ui.scope(|ui| text::linked(ui, job, &runs)).inner
        {
            clicked = Some(command);
        }
    }
    clicked
}

/// One cell, aligned as its column says; a link clicked is returned.
fn cell(ui: &mut egui::Ui, cell: &Cell, side: Side) -> Option<String> {
    let layout = match side {
        Side::Left => Layout::left_to_right(Align::Center),
        Side::Right => Layout::right_to_left(Align::Center),
    };
    ui.with_layout(layout, |ui| match cell {
        Cell::Link(text, command) => ui.link(text).clicked().then(|| command.clone()),
        Cell::Bar(value, max, words) => {
            let (rect, _) = ui.allocate_exact_size(vec2(CELL_BAR.0, CELL_BAR.1), Sense::hover());
            let share = if *max > 0.0 {
                (value / max).clamp(0.0, 1.0)
            } else {
                0.0
            };
            #[allow(clippy::cast_possible_truncation)]
            let filled =
                Rect::from_min_size(rect.min, vec2(rect.width() * share as f32, rect.height()));
            ui.painter()
                .rect_filled(rect, 2.0, theme::color(ui.ctx(), Token::Inset));
            ui.painter()
                .rect_filled(filled, 2.0, hue(ui.ctx(), Hue::Primary));
            ui.label(words);
            None
        }
        Cell::Empty => {
            ui.weak("-");
            None
        }
        Cell::Linked(text) => {
            let (indent, rest) = indented(text);
            ui.add_space(indent);
            draw_lines(ui, &[rest.to_owned()])
        }
        Cell::Text(text) => {
            let (indent, rest) = indented(text);
            ui.add_space(indent);
            ui.label(rest);
            None
        }
        other => {
            ui.label(other.words());
            None
        }
    })
    .inner
}

/// A table: a header row, sortable by a click when the table says so,
/// striped rows, and a footer under a rule.
fn draw_table(ui: &mut egui::Ui, table: &Table, index: usize, sort: &mut Sort) -> Option<String> {
    let mut clicked = None;
    let sorted = match *sort {
        Some((t, by, desc)) if t == index => Some(table.sorted(by, desc)),
        _ => None,
    };
    let rows: Vec<&Vec<Cell>> = sorted.unwrap_or_else(|| table.rows.iter().collect());
    egui::Grid::new(("report-table", index))
        .striped(true)
        .spacing([14.0, 3.0])
        .min_col_width(24.0)
        .show(ui, |ui| {
            for (i, column) in table.columns.iter().enumerate() {
                let layout = match column.align {
                    Side::Left => Layout::left_to_right(Align::Center),
                    Side::Right => Layout::right_to_left(Align::Center),
                };
                ui.with_layout(layout, |ui| {
                    let marked = match *sort {
                        Some((t, by, desc)) if t == index && by == i => {
                            if desc {
                                " ▼"
                            } else {
                                " ▲"
                            }
                        }
                        _ => "",
                    };
                    let name = egui::RichText::new(format!("{}{marked}", column.name)).strong();
                    if table.sortable {
                        if ui.add(egui::Button::new(name).frame(false)).clicked() {
                            *sort = match *sort {
                                Some((t, by, desc)) if t == index && by == i => {
                                    if desc {
                                        Some((index, i, false))
                                    } else {
                                        None
                                    }
                                }
                                _ => Some((index, i, true)),
                            };
                        }
                    } else {
                        ui.label(name);
                    }
                });
            }
            ui.end_row();
            for row in rows {
                // A row blank in every cell sets groups apart.
                if row.iter().all(|c| matches!(c, Cell::Empty)) {
                    ui.label("");
                    ui.end_row();
                    continue;
                }
                for (i, value) in row.iter().enumerate() {
                    let side = table.columns.get(i).map_or(Side::Left, |c| c.align);
                    if let Some(command) = cell(ui, value, side) {
                        clicked = Some(command);
                    }
                }
                ui.end_row();
            }
            if let Some(footer) = &table.footer {
                for (i, value) in footer.iter().enumerate() {
                    let side = table.columns.get(i).map_or(Side::Left, |c| c.align);
                    ui.with_layout(
                        match side {
                            Side::Left => Layout::left_to_right(Align::Center),
                            Side::Right => Layout::right_to_left(Align::Center),
                        },
                        |ui| {
                            ui.label(egui::RichText::new(value.shown()).strong());
                        },
                    );
                }
                ui.end_row();
            }
        });
    clicked
}

/// A cell's leading spaces as points of indent, and the rest.
fn indented(text: &str) -> (f32, &str) {
    let rest = text.trim_start_matches(' ');
    #[allow(clippy::cast_precision_loss)]
    let indent = (text.len() - rest.len()) as f32 * 4.0;
    (indent, rest)
}

/// A value as words for a chart.
fn words(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        #[allow(clippy::cast_possible_truncation)]
        hydra_report::grouped(x as i64)
    } else {
        format!("{x:.1}")
    }
}

/// A chart, by its kind.
fn draw_chart(ui: &mut egui::Ui, chart: &Chart) {
    ui.label(egui::RichText::new(&chart.title).strong());
    if chart.series.len() > 1 && chart.kind != ChartKind::Stacked {
        ui.horizontal(|ui| {
            for s in &chart.series {
                let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().rect_filled(rect, 2.0, hue(ui.ctx(), s.hue));
                ui.weak(&s.name);
            }
        });
    }
    match chart.kind {
        ChartKind::Rows => rows(ui, chart),
        ChartKind::Bars => bars(ui, chart),
        ChartKind::Lines => lines(ui, chart),
        ChartKind::Stacked => stacked(ui, chart),
    }
}

/// Horizontal bars, a row a category: the label, the bars, the value,
/// the note.
fn rows(ui: &mut egui::Ui, chart: &Chart) {
    let max = chart.max();
    let label_wide = chart
        .categories
        .iter()
        .map(|c| c.chars().count())
        .max()
        .unwrap_or(4);
    #[allow(clippy::cast_precision_loss)]
    let label_points = label_wide as f32 * 7.5 + 8.0;
    let wide = (ui.available_width() - label_points - 120.0).clamp(120.0, CHART_WIDE);
    for (i, category) in chart.categories.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                vec2(label_points, ROW_TALL + 4.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.monospace(category);
                },
            );
            for s in &chart.series {
                let value = s.values.get(i).copied().unwrap_or(0.0);
                let (rect, response) = ui.allocate_exact_size(vec2(wide, ROW_TALL), Sense::hover());
                let share = if max > 0.0 { value / max } else { 0.0 };
                #[allow(clippy::cast_possible_truncation)]
                let filled =
                    Rect::from_min_size(rect.min, vec2(rect.width() * share as f32, rect.height()));
                let colour = s
                    .hues
                    .as_ref()
                    .and_then(|h| h.get(i).copied())
                    .unwrap_or(s.hue);
                ui.painter()
                    .rect_filled(rect, 2.0, theme::color(ui.ctx(), Token::Inset));
                if value > 0.0 {
                    ui.painter().rect_filled(filled, 2.0, hue(ui.ctx(), colour));
                }
                if let Some(note) = chart.notes.get(i).filter(|n| !n.is_empty()) {
                    response.on_hover_text(format!("{} {}\n{note}", words(value), chart.unit));
                }
                ui.label(words(value));
            }
            if let Some(note) = chart.notes.get(i).filter(|n| !n.is_empty()) {
                ui.weak(note);
            }
        });
    }
}

/// Vertical bars over the categories, a group per category when there
/// are several series; the value and note on hover.
/// Lines over the categories, a series a polyline, a point a category; a
/// value that is not a number (a series ending before the others) breaks
/// the line there. A category's note is drawn as a ring on every point
/// at it, and said on hover with the values.
fn lines(ui: &mut egui::Ui, chart: &Chart) {
    let n = chart.categories.len().max(1);
    let wide = ui.available_width().clamp(160.0, CHART_WIDE * 1.6);
    let (rect, _) = ui.allocate_exact_size(vec2(wide, CHART_TALL + 18.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let plot = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - 18.0));
    let max = chart
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .filter(|v| v.is_finite())
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let line = theme::color(ui.ctx(), Token::Line);
    painter.line_segment(
        [pos2(plot.min.x, plot.max.y), pos2(plot.max.x, plot.max.y)],
        Stroke::new(1.0, line),
    );
    // The half line, for a chart read against a start.
    if chart.unit == "%" && max >= 100.0 {
        #[allow(clippy::cast_possible_truncation)]
        let y = plot.max.y - plot.height() * (50.0 / max) as f32;
        painter.line_segment(
            [pos2(plot.min.x, y), pos2(plot.max.x, y)],
            Stroke::new(1.0, line),
        );
    }
    #[allow(clippy::cast_precision_loss)]
    let slot = plot.width() / n as f32;
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let at = |i: usize, value: f64| {
        pos2(
            plot.min.x + slot * i as f32 + slot * 0.5,
            plot.max.y - plot.height() * (value / max) as f32,
        )
    };
    let ring = theme::color(ui.ctx(), Token::LineStrong);
    for s in &chart.series {
        let colour = hue(ui.ctx(), s.hue);
        let mut last: Option<egui::Pos2> = None;
        for (i, value) in s.values.iter().enumerate() {
            if !value.is_finite() {
                last = None;
                continue;
            }
            let point = at(i, *value);
            if let Some(from) = last {
                painter.line_segment([from, point], Stroke::new(1.5, colour));
            }
            painter.circle_filled(point, 2.5, colour);
            if chart.notes.get(i).is_some_and(|note| !note.is_empty()) {
                painter.circle_stroke(point, 6.0, Stroke::new(1.5, ring));
            }
            last = Some(point);
        }
    }
    line_labels(ui, &painter, chart, plot, slot, ring);
}

/// The categories under a line chart, every twelfth or so named, and
/// what a hovered category says: each series' value there and the note.
fn line_labels(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    chart: &Chart,
    plot: Rect,
    slot: f32,
    ring: Color32,
) {
    let n = chart.categories.len().max(1);
    let text_colour = theme::color(ui.ctx(), Token::Muted);
    let font = egui::FontId::proportional(10.0);
    let step = (n / 12).max(1);
    for (i, category) in chart.categories.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x0 = plot.min.x + slot * i as f32;
        if i.is_multiple_of(step) {
            painter.text(
                pos2(x0 + slot * 0.5, plot.max.y + 3.0),
                egui::Align2::CENTER_TOP,
                category,
                font.clone(),
                text_colour,
            );
        }
        let hover = Rect::from_min_max(pos2(x0, plot.min.y), pos2(x0 + slot, plot.max.y));
        let response = ui.interact(hover, ui.id().with(("line", i)), Sense::hover());
        if response.hovered() {
            painter.line_segment(
                [
                    pos2(x0 + slot * 0.5, plot.min.y),
                    pos2(x0 + slot * 0.5, plot.max.y),
                ],
                Stroke::new(1.0, ring),
            );
            let mut said = category.clone();
            for s in &chart.series {
                if let Some(value) = s.values.get(i).copied().filter(|v| v.is_finite()) {
                    let _ = write!(
                        said,
                        "
{}: {} {}",
                        s.name,
                        words(value),
                        chart.unit
                    );
                }
            }
            if let Some(note) = chart.notes.get(i).filter(|note| !note.is_empty()) {
                let _ = write!(
                    said,
                    "
{note}"
                );
            }
            response.on_hover_text(said);
        }
    }
}
fn bars(ui: &mut egui::Ui, chart: &Chart) {
    let n = chart.categories.len().max(1);
    let wide = ui.available_width().clamp(160.0, CHART_WIDE * 1.6);
    let (rect, _) = ui.allocate_exact_size(vec2(wide, CHART_TALL + 18.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let plot = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - 18.0));
    let max = chart.max().max(1.0);
    let line = theme::color(ui.ctx(), Token::Line);
    painter.line_segment(
        [pos2(plot.min.x, plot.max.y), pos2(plot.max.x, plot.max.y)],
        Stroke::new(1.0, line),
    );
    #[allow(clippy::cast_precision_loss)]
    let slot = plot.width() / n as f32;
    #[allow(clippy::cast_precision_loss)]
    let bar_wide = (slot * 0.8 / chart.series.len().max(1) as f32).max(1.0);
    let text_colour = theme::color(ui.ctx(), Token::Muted);
    let font = egui::FontId::proportional(10.0);
    let step = (n / 12).max(1);
    for (i, category) in chart.categories.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x0 = plot.min.x + slot * i as f32 + slot * 0.1;
        let hover = Rect::from_min_max(pos2(x0, plot.min.y), pos2(x0 + slot * 0.8, plot.max.y));
        for (k, s) in chart.series.iter().enumerate() {
            let value = s.values.get(i).copied().unwrap_or(0.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            let tall =
                (plot.height() * (value / max) as f32).max(if value > 0.0 { 1.0 } else { 0.0 });
            #[allow(clippy::cast_precision_loss)]
            let x = x0 + bar_wide * k as f32;
            let bar =
                Rect::from_min_max(pos2(x, plot.max.y - tall), pos2(x + bar_wide, plot.max.y));
            let colour = s
                .hues
                .as_ref()
                .and_then(|h| h.get(i).copied())
                .unwrap_or(s.hue);
            painter.rect_filled(bar, 1.0, hue(ui.ctx(), colour));
        }
        if i.is_multiple_of(step) {
            painter.text(
                pos2(x0 + slot * 0.4, plot.max.y + 3.0),
                egui::Align2::CENTER_TOP,
                category,
                font.clone(),
                text_colour,
            );
        }
        let response = ui.interact(hover, ui.id().with(("bar", i)), Sense::hover());
        if response.hovered() {
            painter.rect_stroke(
                hover,
                1.0,
                Stroke::new(1.0, theme::color(ui.ctx(), Token::LineStrong)),
                StrokeKind::Outside,
            );
            let mut said = category.clone();
            for s in &chart.series {
                let value = s.values.get(i).copied().unwrap_or(0.0);
                let _ = write!(
                    said,
                    "\n{}{} {}",
                    if s.name.is_empty() {
                        String::new()
                    } else {
                        format!("{}: ", s.name)
                    },
                    words(value),
                    chart.unit
                );
            }
            if let Some(note) = chart.notes.get(i).filter(|n| !n.is_empty()) {
                said.push('\n');
                said.push_str(note);
            }
            response.on_hover_text(said);
        }
    }
}

/// One bar split by series, each its share of the whole, with a legend.
fn stacked(ui: &mut egui::Ui, chart: &Chart) {
    let whole: f64 = chart
        .series
        .iter()
        .map(|s| s.values.iter().sum::<f64>())
        .sum();
    let wide = ui.available_width().clamp(160.0, CHART_WIDE * 1.6);
    let (rect, _) = ui.allocate_exact_size(vec2(wide, 20.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, theme::color(ui.ctx(), Token::Inset));
    let mut x = rect.min.x;
    for s in &chart.series {
        let value: f64 = s.values.iter().sum();
        if whole <= 0.0 || value <= 0.0 {
            continue;
        }
        #[allow(clippy::cast_possible_truncation)]
        let span = rect.width() * (value / whole) as f32;
        let part = Rect::from_min_max(pos2(x, rect.min.y), pos2(x + span, rect.max.y));
        painter.rect_filled(part, 0.0, hue(ui.ctx(), s.hue));
        let response = ui.interact(part, ui.id().with(("stack", &s.name)), Sense::hover());
        response.on_hover_text(format!("{}: {:.0}%", s.name, value * 100.0 / whole));
        x += span;
    }
    ui.horizontal_wrapped(|ui| {
        for s in &chart.series {
            let value: f64 = s.values.iter().sum();
            let (swatch, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().rect_filled(swatch, 2.0, hue(ui.ctx(), s.hue));
            ui.weak(format!(
                "{} {:.0}%",
                s.name,
                if whole > 0.0 {
                    value * 100.0 / whole
                } else {
                    0.0
                }
            ));
            ui.add_space(8.0);
        }
    });
}
