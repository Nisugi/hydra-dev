//! Dialog popup rendering and hit-testing for dynamic openDialog payloads.

use crate::vellum::data::{DialogDragOperation, DialogState};
use crate::vellum::support;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Widget},
};

/// Where one of a dialog's rows sits, for finding what a click is on: one
/// for each row the dialog draws.
pub enum DialogRowArea {
    /// A label, which a click does nothing on.
    DisplayLabel {
        /// Its row.
        area: Rect,
    },
    /// A bar, which a click does nothing on.
    ProgressBar {
        /// Its row.
        area: Rect,
    },
    /// A field and the button that sends it, on one row.
    FieldWithButton {
        /// The field's input box.
        field_area: Rect,
        /// The button.
        button_area: Rect,
        /// The field, by its place in `fields`.
        field_idx: usize,
        /// The button, by its place in `buttons`.
        button_idx: usize,
    },
    /// A field with no button of its own.
    FieldOnly {
        /// Its input box.
        field_area: Rect,
        /// The field, by its place in `fields`.
        field_idx: usize,
    },
    /// Several links on one row.
    LinkGroup {
        /// Each link's place, and the link by its place in `buttons`.
        button_areas: Vec<(Rect, usize)>,
    },
    /// A button alone on its row, centred.
    SingleButton {
        /// Its place.
        area: Rect,
        /// The button, by its place in `buttons`.
        button_idx: usize,
    },
    /// A row of controls the game placed.
    ControlBand {
        /// Each control's place, and which control it is.
        cells: Vec<(Rect, BandHit)>,
    },
}

/// Where a dialog and its rows sit on the screen.
pub struct DialogLayout {
    /// The dialog, its border included.
    pub area: Rect,
    /// Its title row, which it is moved by.
    pub title_bar_area: Rect,
    /// Each of its rows.
    pub row_areas: Vec<DialogRowArea>,
}

/// What a clicked cell in a positioned control band maps to.
#[derive(Clone, Copy, Debug)]
pub enum BandHit {
    /// A button, by its place in `buttons`.
    Button(usize),
    /// A picker, by its place in `dropdowns`.
    DropDown(usize),
}

/// One renderable cell in a positioned control band (a horizontal row of
/// anchor-grid controls, e.g. combat's [defense][stance ▼][offense]).
enum BandCell {
    Button { index: usize, text: String },
    DropDown { index: usize, text: String },
    Progress { index: usize },
    Label { text: String },
}

/// One band's cells as a line's spans: a button in the picked style when it
/// is the one picked, everything else in the normal style.
fn band_spans(
    band: &[BandCell],
    dialog: &DialogState,
    (normal, selected): (Style, Style),
) -> Vec<Span<'static>> {
    let mut spans = vec![Span::raw(" ")];
    for (i, cell) in band.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        match cell {
            BandCell::Button { index, text } => {
                let style = if *index == dialog.selected {
                    selected
                } else {
                    normal
                };
                spans.push(Span::styled(text.clone(), style));
            }
            BandCell::DropDown { text, .. } | BandCell::Label { text } => {
                spans.push(Span::styled(text.clone(), normal));
            }
            BandCell::Progress { index } => {
                if let Some(pb) = dialog.progress_bars.get(*index) {
                    spans.push(Span::styled(pb.text.clone(), normal));
                }
            }
        }
    }
    spans
}

/// Group the anchor-grid resolution into horizontal bands for the TUI:
/// controls sorted by resolved y then x, with a new band whenever the
/// vertical gap exceeds half a control height. Pixel positions become
/// row order + left-to-right cell order — the TUI keeps the structure,
/// not the pixels. None when the dialog carries no layout data.
fn positioned_band_cells(dialog: &DialogState) -> Option<Vec<Vec<BandCell>>> {
    let (mut controls, _) = dialog.positioned_controls()?;
    controls.sort_by(|a, b| {
        (a.rect.1, a.rect.0)
            .partial_cmp(&(b.rect.1, b.rect.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut bands: Vec<Vec<BandCell>> = Vec::new();
    let mut band_y = f32::MIN;
    for control in controls {
        use crate::vellum::data::PositionedControlKind;
        let cell = match control.kind {
            PositionedControlKind::Button(index) => {
                dialog.buttons.get(index).map(|b| BandCell::Button {
                    index,
                    text: display_label(b),
                })
            }
            PositionedControlKind::DropDown(index) => dialog.dropdowns.get(index).map(|d| {
                let shown = d
                    .options
                    .iter()
                    .find(|(_, value)| *value == d.value)
                    .map_or(d.value.as_str(), |(text, _)| text.as_str());
                BandCell::DropDown {
                    index,
                    text: format!("[{shown} ▼]"),
                }
            }),
            PositionedControlKind::ProgressBar(index) => dialog
                .progress_bars
                .get(index)
                .map(|_| BandCell::Progress { index }),
            PositionedControlKind::Label(index) => {
                dialog.display_labels.get(index).map(|l| BandCell::Label {
                    text: l.value.clone(),
                })
            }
            // Links and spinners are shown, read only, in the banded view.
            PositionedControlKind::Link(index) => {
                dialog.links.get(index).map(|l| BandCell::Label {
                    text: format!("[{}]", l.label),
                })
            }
            PositionedControlKind::SpinBox(index) => {
                dialog.spinboxes.get(index).map(|s| BandCell::Label {
                    text: format!("<{}>", s.value),
                })
            }
            // Skins + anchor-only images have no TUI representation.
            PositionedControlKind::Skin(_) | PositionedControlKind::Image(_) => None,
        };
        let Some(cell) = cell else { continue };
        match bands.last_mut() {
            Some(band) if (control.rect.1 - band_y).abs() <= 12.0 => band.push(cell),
            _ => {
                bands.push(vec![cell]);
                band_y = control.rect.1;
            }
        }
    }
    (!bands.is_empty()).then_some(bands)
}

fn band_cell_text_len(cell: &BandCell, dialog: &DialogState) -> usize {
    match cell {
        BandCell::Button { text, .. }
        | BandCell::DropDown { text, .. }
        | BandCell::Label { text } => text.chars().count(),
        BandCell::Progress { index } => dialog
            .progress_bars
            .get(*index)
            .map_or(20, |pb| pb.text.chars().count().max(20)),
    }
}

fn band_width(band: &[BandCell], dialog: &DialogState) -> usize {
    let cells: usize = band.iter().map(|c| band_cell_text_len(c, dialog)).sum();
    cells + band.len().saturating_sub(1) * 2
}

fn display_label(button: &crate::vellum::data::DialogButton) -> String {
    if button.is_radio {
        let marker = if button.selected { "x" } else { " " };
        format!("[{}] {}", marker, button.label)
    } else {
        button.label.clone()
    }
}

/// Format a number with commas for display (e.g., 1000 → 1,000)
fn format_number_with_commas(value: &str) -> String {
    // Only format if it's a pure number (digits only)
    if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit()) {
        return value.to_string();
    }

    let mut result = String::new();
    let chars: Vec<char> = value.chars().collect();
    let len = chars.len();

    for (i, ch) in chars.iter().enumerate() {
        result.push(*ch);
        let remaining = len - i - 1;
        if remaining > 0 && remaining.is_multiple_of(3) {
            result.push(',');
        }
    }
    result
}

/// Get formatted value for a dialog field (with commas, no cursor)
fn field_formatted_value(dialog: &DialogState, index: usize) -> String {
    let field = &dialog.fields[index];
    format_number_with_commas(&field.value)
}

/// Create a fixed-width input box display: "[     value]"
/// The `box_width` is the total width including brackets
const FIELD_BOX_WIDTH: usize = 22; // 20 chars + 2 brackets

fn field_input_box(value: &str) -> String {
    let content_width = FIELD_BOX_WIDTH - 2; // Space for content inside brackets
    if value.len() >= content_width {
        format!("[{}]", &value[value.len().saturating_sub(content_width)..])
    } else {
        // Right-align value in the box
        format!("[{value:>content_width$}]")
    }
}

/// Strip common suffixes from field IDs for button matching
/// e.g., "depositSB" → "deposit", "withdrawAmount" → "withdraw"
fn strip_field_suffix(field_id: &str) -> String {
    // Common suffixes in dialog field IDs (case-insensitive, already lowercase input)
    const SUFFIXES: &[&str] = &[
        "sb",     // SpinBox
        "amount", // Amount field
        "input",  // Input field
        "field",  // Generic field
        "value",  // Value field
        "text",   // Text field
        "edit",   // Edit field
        "box",    // Box suffix
        "entry",  // Entry field
    ];

    let mut result = field_id.to_string();
    for suffix in SUFFIXES {
        if result.len() > suffix.len() && result.ends_with(suffix) {
            result.truncate(result.len() - suffix.len());
            break; // Only strip one suffix
        }
    }
    result
}

/// The rows the dialog takes: its labels, bands and fields when its
/// controls are placed, else the rows `build_dialog_rows` makes.
fn count_dialog_rows(dialog: &DialogState) -> usize {
    if let Some(bands) = positioned_band_cells(dialog) {
        return (dialog.display_labels.len() + bands.len() + dialog.fields.len()).max(1);
    }
    build_dialog_rows(dialog).len().max(1)
}

/// The button each field is paired with, by its place in `buttons`: the
/// one its `enter_button` names, else the first unpaired button with a
/// command whose id its own id names (`depositSB` and `deposit`).
fn field_buttons(dialog: &DialogState) -> Vec<Option<usize>> {
    let mut used: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut pairs = Vec::with_capacity(dialog.fields.len());
    for field in &dialog.fields {
        let named = field
            .enter_button
            .as_ref()
            .and_then(|wanted| dialog.buttons.iter().position(|b| &b.id == wanted));
        let paired = named.or_else(|| {
            let field_id = field.id.to_lowercase();
            let base = strip_field_suffix(&field_id);
            dialog.buttons.iter().enumerate().position(|(at, button)| {
                let button_id = button.id.to_lowercase();
                !used.contains(&at)
                    && !button.is_close
                    && !button.command.is_empty()
                    && (base == button_id
                        || field_id.starts_with(&button_id)
                        || button_id.starts_with(&base))
            })
        });
        if let Some(at) = paired {
            used.insert(at);
        }
        pairs.push(paired);
    }
    pairs
}

/// The columns the dialog's content takes: its widest row, its title, and
/// never under 20.
fn content_width(dialog: &DialogState, title: &str, bands: Option<&[Vec<BandCell>]>) -> usize {
    let widest = |lens: &mut dyn Iterator<Item = usize>| lens.max().unwrap_or(0);
    let labels = widest(&mut dialog.display_labels.iter().map(|label| label.value.len()));
    if let Some(bands) = bands {
        let band = widest(&mut bands.iter().map(|band| band_width(band, dialog)));
        return band.max(labels).max(title.len()).max(20);
    }
    let buttons = dialog
        .buttons
        .iter()
        .map(|button| display_label(button).len())
        .max()
        .unwrap_or(4);
    // A field's input box is 22 columns, then two before its button.
    let fields = widest(
        &mut field_buttons(dialog)
            .into_iter()
            .flatten()
            .map(|at| 22 + 2 + display_label(&dialog.buttons[at]).len()),
    );
    let bars = widest(&mut dialog.progress_bars.iter().map(|bar| bar.text.len()));
    let links: usize = dialog
        .buttons
        .iter()
        .filter(|b| !b.is_close && !b.command.is_empty() && !b.is_radio)
        .map(|b| display_label(b).len() + 2)
        .sum();
    buttons
        .max(fields)
        .max(bars)
        .max(labels)
        .max(links)
        .max(title.len())
        .max(20)
}

/// Where the dialog sits on `screen`: where it was put and its size as it
/// was left, else its content's size, centred.
fn dialog_area(screen: Rect, dialog: &DialogState, content_width: usize) -> Rect {
    let (width, height) = dialog.size.unwrap_or_else(|| {
        let mut width = u16::try_from(content_width + 4).unwrap_or(u16::MAX);
        if screen.width > 0 {
            width = width.min(screen.width);
        }
        let mut height = u16::try_from(count_dialog_rows(dialog) + 2).unwrap_or(u16::MAX);
        if screen.height > 0 {
            height = height.min(screen.height);
        }
        (width, height)
    });
    let (x, y) = dialog.position.unwrap_or_else(|| {
        (
            screen
                .x
                .saturating_add(screen.width.saturating_sub(width) / 2),
            screen
                .y
                .saturating_add(screen.height.saturating_sub(height) / 2),
        )
    });
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Where the dialog and each of its rows sit on `screen`.
#[must_use]
pub fn compute_dialog_layout(screen: Rect, dialog: &DialogState) -> DialogLayout {
    let title = dialog.title.as_deref().unwrap_or("Dialog");
    let bands = positioned_band_cells(dialog);
    let area = dialog_area(
        screen,
        dialog,
        content_width(dialog, title, bands.as_deref()),
    );
    let title_bar_area = Rect { height: 1, ..area };
    let inner = (area.x.saturating_add(1), area.width.saturating_sub(2));
    let rows = (
        area.y.saturating_add(1),
        area.y.saturating_add(area.height.saturating_sub(1)),
    );
    let row_areas = match &bands {
        Some(bands) => banded_row_areas(dialog, bands, inner, rows),
        None => plain_row_areas(dialog, inner, rows),
    };
    DialogLayout {
        area,
        title_bar_area,
        row_areas,
    }
}

/// Where a field's input box sits on row `y`: two columns in.
fn field_area(dialog: &DialogState, field_idx: usize, inner_x: u16, y: u16) -> Rect {
    let input_box = field_input_box(&field_formatted_value(dialog, field_idx));
    Rect {
        x: inner_x + 2,
        y,
        width: u16::try_from(input_box.len()).unwrap_or(u16::MAX),
        height: 1,
    }
}

/// The rows of a dialog whose controls are placed: its labels, its bands,
/// then its fields, as many as fit between `top` and `bottom`.
fn banded_row_areas(
    dialog: &DialogState,
    bands: &[Vec<BandCell>],
    (inner_x, inner_width): (u16, u16),
    (top, bottom): (u16, u16),
) -> Vec<DialogRowArea> {
    let mut areas = Vec::new();
    let mut y = top;
    let row = |y: u16| Rect {
        x: inner_x,
        y,
        width: inner_width,
        height: 1,
    };
    for _ in &dialog.display_labels {
        if y < bottom {
            areas.push(DialogRowArea::DisplayLabel { area: row(y) });
            y += 1;
        }
    }
    for band in bands {
        if y >= bottom {
            break;
        }
        let mut cell_x = inner_x.saturating_add(1);
        let mut cells = Vec::new();
        for cell in band {
            let width = u16::try_from(band_cell_text_len(cell, dialog)).unwrap_or(u16::MAX);
            let area = Rect {
                x: cell_x,
                y,
                width,
                height: 1,
            };
            match cell {
                BandCell::Button { index, .. } => cells.push((area, BandHit::Button(*index))),
                BandCell::DropDown { index, .. } => cells.push((area, BandHit::DropDown(*index))),
                // Bars and labels are not clicked.
                BandCell::Progress { .. } | BandCell::Label { .. } => {}
            }
            cell_x = cell_x.saturating_add(width + 2);
        }
        areas.push(DialogRowArea::ControlBand { cells });
        y += 1;
    }
    for field_idx in 0..dialog.fields.len() {
        if y >= bottom {
            break;
        }
        areas.push(DialogRowArea::FieldOnly {
            field_area: field_area(dialog, field_idx, inner_x, y),
            field_idx,
        });
        y += 1;
    }
    areas
}

/// The rows of a dialog laid out in rows, as `build_dialog_rows` makes
/// them, as many as fit between `top` and `bottom`.
fn plain_row_areas(
    dialog: &DialogState,
    (inner_x, inner_width): (u16, u16),
    (top, bottom): (u16, u16),
) -> Vec<DialogRowArea> {
    let row = |y: u16| Rect {
        x: inner_x,
        y,
        width: inner_width,
        height: 1,
    };
    build_dialog_rows(dialog)
        .into_iter()
        .zip(top..bottom)
        .map(|(shown, y)| match shown {
            DialogRow::DisplayLabel(_) => DialogRowArea::DisplayLabel { area: row(y) },
            DialogRow::ProgressBar(_) => DialogRowArea::ProgressBar { area: row(y) },
            DialogRow::FieldWithButton {
                field_idx,
                button_idx,
            } => {
                let field_area = field_area(dialog, field_idx, inner_x, y);
                let label = display_label(&dialog.buttons[button_idx]);
                DialogRowArea::FieldWithButton {
                    field_area,
                    button_area: Rect {
                        x: field_area.x + field_area.width + 2,
                        y,
                        width: u16::try_from(label.len()).unwrap_or(u16::MAX),
                        height: 1,
                    },
                    field_idx,
                    button_idx,
                }
            }
            DialogRow::FieldOnly(field_idx) => DialogRowArea::FieldOnly {
                field_area: field_area(dialog, field_idx, inner_x, y),
                field_idx,
            },
            DialogRow::LinkGroup(buttons) => DialogRowArea::LinkGroup {
                button_areas: compute_link_group_areas(dialog, &buttons, inner_x, y, inner_width),
            },
            DialogRow::SingleButton(button_idx) => {
                let width = u16::try_from(display_label(&dialog.buttons[button_idx]).len())
                    .unwrap_or(u16::MAX);
                DialogRowArea::SingleButton {
                    area: Rect {
                        x: inner_x + inner_width.saturating_sub(width) / 2,
                        y,
                        width,
                        height: 1,
                    },
                    button_idx,
                }
            }
        })
        .collect()
}

/// Compute hit-test areas for a group of link buttons on the same row
fn compute_link_group_areas(
    dialog: &DialogState,
    button_indices: &[usize],
    inner_x: u16,
    row_y: u16,
    inner_width: u16,
) -> Vec<(Rect, usize)> {
    let mut areas = Vec::new();
    let num_buttons = button_indices.len();
    if num_buttons == 0 {
        return areas;
    }

    let total_button_len: u16 = button_indices
        .iter()
        .map(|idx| u16::try_from(display_label(&dialog.buttons[*idx]).len()).unwrap_or(u16::MAX))
        .sum();

    let spacing = if num_buttons > 1 {
        inner_width.saturating_sub(total_button_len)
            / (u16::try_from(num_buttons).unwrap_or(u16::MAX) + 1)
    } else {
        inner_width.saturating_sub(total_button_len) / 2
    };

    let mut current_x = inner_x + spacing;

    for &btn_idx in button_indices {
        let button_text = display_label(&dialog.buttons[btn_idx]);
        let button_len = u16::try_from(button_text.len()).unwrap_or(u16::MAX);

        areas.push((
            Rect {
                x: current_x,
                y: row_y,
                width: button_len,
                height: 1,
            },
            btn_idx,
        ));

        current_x += button_len + spacing.max(2);
    }

    areas
}

/// The button at `x`, `y`, by its place in `buttons`.
#[must_use]
pub fn hit_test_button(layout: &DialogLayout, x: u16, y: u16) -> Option<usize> {
    for row_area in &layout.row_areas {
        match row_area {
            DialogRowArea::FieldWithButton {
                button_area,
                button_idx,
                ..
            } => {
                if x >= button_area.x
                    && x < button_area.x.saturating_add(button_area.width)
                    && y >= button_area.y
                    && y < button_area.y.saturating_add(button_area.height)
                {
                    return Some(*button_idx);
                }
            }
            DialogRowArea::LinkGroup { button_areas } => {
                for (area, btn_idx) in button_areas {
                    if x >= area.x
                        && x < area.x.saturating_add(area.width)
                        && y >= area.y
                        && y < area.y.saturating_add(area.height)
                    {
                        return Some(*btn_idx);
                    }
                }
            }
            DialogRowArea::SingleButton { area, button_idx } => {
                if x >= area.x
                    && x < area.x.saturating_add(area.width)
                    && y >= area.y
                    && y < area.y.saturating_add(area.height)
                {
                    return Some(*button_idx);
                }
            }
            DialogRowArea::ControlBand { cells } => {
                for (area, hit) in cells {
                    if let BandHit::Button(button_idx) = hit
                        && x >= area.x
                        && x < area.x.saturating_add(area.width)
                        && y >= area.y
                        && y < area.y.saturating_add(area.height)
                    {
                        return Some(*button_idx);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Hit-test positioned control bands for a dropdown cell.
#[must_use]
pub fn hit_test_dropdown(layout: &DialogLayout, x: u16, y: u16) -> Option<usize> {
    for row_area in &layout.row_areas {
        if let DialogRowArea::ControlBand { cells } = row_area {
            for (area, hit) in cells {
                if let BandHit::DropDown(index) = hit
                    && x >= area.x
                    && x < area.x.saturating_add(area.width)
                    && y >= area.y
                    && y < area.y.saturating_add(area.height)
                {
                    return Some(*index);
                }
            }
        }
    }
    None
}

/// The field at `x`, `y`, by its place in `fields`.
#[must_use]
pub fn hit_test_field(layout: &DialogLayout, x: u16, y: u16) -> Option<usize> {
    for row_area in &layout.row_areas {
        match row_area {
            DialogRowArea::FieldWithButton {
                field_area,
                field_idx,
                ..
            } => {
                if x >= field_area.x
                    && x < field_area.x.saturating_add(field_area.width)
                    && y >= field_area.y
                    && y < field_area.y.saturating_add(field_area.height)
                {
                    return Some(*field_idx);
                }
            }
            DialogRowArea::FieldOnly {
                field_area,
                field_idx,
            } if x >= field_area.x
                && x < field_area.x.saturating_add(field_area.width)
                && y >= field_area.y
                && y < field_area.y.saturating_add(field_area.height) =>
            {
                return Some(*field_idx);
            }
            _ => {}
        }
    }
    None
}

/// Test if a mouse position is on the dialog title bar (for dragging)
#[must_use]
pub fn hit_test_title_bar(layout: &DialogLayout, x: u16, y: u16) -> bool {
    let area = &layout.title_bar_area;
    x >= area.x && x < area.x.saturating_add(area.width) && y == area.y
}

/// Test if a mouse position is on a resize handle.
/// Returns the resize operation type if on a handle, None otherwise.
/// Resize handles are the edges and corners of the dialog.
#[must_use]
pub fn hit_test_resize_handle(
    layout: &DialogLayout,
    x: u16,
    y: u16,
) -> Option<DialogDragOperation> {
    let area = &layout.area;
    let left = area.x;
    let right = area.x.saturating_add(area.width.saturating_sub(1));
    let top = area.y;
    let bottom = area.y.saturating_add(area.height.saturating_sub(1));

    // Corner detection (2 cells from corner)
    let corner_size = 2u16;
    let is_near_left = x <= left.saturating_add(corner_size);
    let is_near_right = x >= right.saturating_sub(corner_size);
    let is_on_left = x == left;
    let is_on_right = x == right;
    let is_on_top = y == top;
    let is_on_bottom = y == bottom;

    // Corners take priority
    if is_on_top && is_near_left && is_on_left {
        return Some(DialogDragOperation::ResizeTopLeft);
    }
    if is_on_top && is_near_right && is_on_right {
        return Some(DialogDragOperation::ResizeTopRight);
    }
    if is_on_bottom && is_near_left && is_on_left {
        return Some(DialogDragOperation::ResizeBottomLeft);
    }
    if is_on_bottom && is_near_right && is_on_right {
        return Some(DialogDragOperation::ResizeBottomRight);
    }

    // Edges
    if is_on_left && y > top && y < bottom {
        return Some(DialogDragOperation::ResizeLeft);
    }
    if is_on_right && y > top && y < bottom {
        return Some(DialogDragOperation::ResizeRight);
    }
    if is_on_bottom && x > left && x < right {
        return Some(DialogDragOperation::ResizeBottom);
    }
    // Note: top edge is title bar for move, not resize

    None
}

/// Represents a row in the dialog layout
enum DialogRow<'a> {
    /// Centered display label (e.g., "Balance: 144573897")
    DisplayLabel(&'a crate::vellum::data::DialogLabel),
    /// Progress bar
    ProgressBar(&'a crate::vellum::data::DialogProgressBar),
    /// Field with its paired button on the same row
    FieldWithButton { field_idx: usize, button_idx: usize },
    /// Field without a paired button (rendered alone)
    FieldOnly(usize),
    /// Multiple links grouped on the same row
    LinkGroup(Vec<usize>), // button indices
    /// Single button (e.g., Close) - centered
    SingleButton(usize),
}

/// Build dialog rows from dialog state
fn build_dialog_rows(dialog: &DialogState) -> Vec<DialogRow<'_>> {
    let mut rows = Vec::new();

    // 1. Display labels first (centered)
    for label in &dialog.display_labels {
        rows.push(DialogRow::DisplayLabel(label));
    }

    // 2. Progress bars
    for pb in &dialog.progress_bars {
        rows.push(DialogRow::ProgressBar(pb));
    }

    // 3. Each field, with the button it is paired with when it is.
    let pairs = field_buttons(dialog);
    let used_buttons: std::collections::HashSet<usize> = pairs.iter().flatten().copied().collect();
    for (field_idx, paired) in pairs.into_iter().enumerate() {
        rows.push(match paired {
            Some(button_idx) => DialogRow::FieldWithButton {
                field_idx,
                button_idx,
            },
            None => DialogRow::FieldOnly(field_idx),
        });
    }

    // 4. Group remaining buttons
    // - Links (non-close buttons with commands) get grouped together
    // - Close buttons are rendered individually
    let mut link_group: Vec<usize> = Vec::new();

    for (idx, button) in dialog.buttons.iter().enumerate() {
        if used_buttons.contains(&idx) {
            continue;
        }

        // Check if this is a "link" type button (has command, not a close button)
        let is_link = !button.is_close && !button.command.is_empty() && !button.is_radio;

        if is_link {
            link_group.push(idx);
        } else {
            // Flush any pending link group
            if !link_group.is_empty() {
                rows.push(DialogRow::LinkGroup(std::mem::take(&mut link_group)));
            }
            // Add this button as a single button
            rows.push(DialogRow::SingleButton(idx));
        }
    }

    // Flush remaining link group
    if !link_group.is_empty() {
        rows.push(DialogRow::LinkGroup(link_group));
    }

    rows
}

/// The lines of a dialog whose controls are placed: its labels centred,
/// its bands, a lone bar drawn whole, then its fields.
fn banded_lines(
    dialog: &DialogState,
    bands: &[Vec<BandCell>],
    inner_width: usize,
    (normal, selected, theme): (Style, Style, &crate::vellum::support::AppTheme),
) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = Vec::new();
    for label in &dialog.display_labels {
        let padding = inner_width.saturating_sub(label.value.len()) / 2;
        lines.push(Line::from(vec![
            Span::raw(" "),
            Span::styled(format!("{:>padding$}{}", "", label.value), normal),
        ]));
    }
    for band in bands {
        if let [BandCell::Progress { index }] = band.as_slice()
            && let Some(pb) = dialog.progress_bars.get(*index)
        {
            lines.push(render_progress_bar_line(pb, inner_width, theme));
            continue;
        }
        lines.push(Line::from(band_spans(band, dialog, (normal, selected))));
    }
    for field_idx in 0..dialog.fields.len() {
        let style = if dialog.focused_field == Some(field_idx) {
            selected
        } else {
            normal
        };
        let value = field_formatted_value(dialog, field_idx);
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(field_input_box(&value), style),
        ]));
    }
    lines
}

/// The links of a row of links, spaced evenly across it.
fn link_group_line(
    dialog: &DialogState,
    buttons: &[usize],
    inner_width: usize,
    (normal, selected): (Style, Style),
) -> Line<'static> {
    let total: usize = buttons
        .iter()
        .map(|at| display_label(&dialog.buttons[*at]).len())
        .sum();
    let count = buttons.len();
    let spacing = if count > 1 {
        inner_width.saturating_sub(total) / (count + 1)
    } else {
        inner_width.saturating_sub(total) / 2
    };
    let mut spans = vec![Span::raw(" ")];
    for (i, &at) in buttons.iter().enumerate() {
        if i == 0 || count == 1 {
            spans.push(Span::raw(" ".repeat(spacing)));
        }
        let style = if at == dialog.selected {
            selected
        } else {
            normal
        };
        spans.push(Span::styled(display_label(&dialog.buttons[at]), style));
        if i < count - 1 {
            spans.push(Span::raw(" ".repeat(spacing.max(2))));
        }
    }
    spans.push(Span::raw(" "));
    Line::from(spans)
}

/// One of a plain dialog's rows as its line: a label centred, a bar, a
/// field with its button padded to `button_width` so the rows line up, a
/// row of links, or a button centred.
fn row_line(
    dialog: &DialogState,
    row: &DialogRow<'_>,
    (inner_width, button_width): (usize, usize),
    (normal, selected, theme): (Style, Style, &crate::vellum::support::AppTheme),
) -> Line<'static> {
    let pick = |picked: bool| if picked { selected } else { normal };
    let field = |field_idx: usize| {
        let value = field_formatted_value(dialog, field_idx);
        Span::styled(
            field_input_box(&value),
            pick(dialog.focused_field == Some(field_idx)),
        )
    };
    match row {
        DialogRow::DisplayLabel(label) => {
            let padding = inner_width.saturating_sub(label.value.len()) / 2;
            Line::from(vec![
                Span::raw(" "),
                Span::styled(format!("{:>padding$}{}", "", label.value), normal),
                Span::raw(" "),
            ])
        }
        DialogRow::ProgressBar(pb) => render_progress_bar_line(pb, inner_width, theme),
        DialogRow::FieldWithButton {
            field_idx,
            button_idx,
        } => {
            let label = display_label(&dialog.buttons[*button_idx]);
            Line::from(vec![
                Span::raw("  "),
                field(*field_idx),
                Span::raw("  "),
                Span::styled(
                    format!("{label:<button_width$}"),
                    pick(*button_idx == dialog.selected),
                ),
            ])
        }
        DialogRow::LinkGroup(buttons) => {
            link_group_line(dialog, buttons, inner_width, (normal, selected))
        }
        DialogRow::SingleButton(button_idx) => {
            let label = display_label(&dialog.buttons[*button_idx]);
            let padding = inner_width.saturating_sub(label.len()) / 2;
            Line::from(vec![
                Span::raw(" "),
                Span::raw(" ".repeat(padding)),
                Span::styled(label, pick(*button_idx == dialog.selected)),
                Span::raw(" "),
            ])
        }
        DialogRow::FieldOnly(field_idx) => Line::from(vec![Span::raw("  "), field(*field_idx)]),
    }
}

/// The dialog drawn over `screen` as a box of its own, where its layout
/// puts it.
pub fn render_dialog(
    dialog: &DialogState,
    screen: Rect,
    buf: &mut Buffer,
    theme: &crate::vellum::support::AppTheme,
) {
    let layout = compute_dialog_layout(screen, dialog);
    let title = dialog.title.as_deref().unwrap_or("Dialog");
    Clear.render(layout.area, buf);
    let normal = Style::default()
        .fg(support::to_ratatui_color(theme.menu_item_normal))
        .bg(support::to_ratatui_color(theme.menu_background));
    let selected = Style::default()
        .fg(support::to_ratatui_color(theme.menu_item_selected))
        .bg(support::to_ratatui_color(theme.menu_item_focused));
    // Borders and a column of padding each side.
    let inner_width = layout.area.width.saturating_sub(4) as usize;

    let mut lines = if let Some(bands) = positioned_band_cells(dialog) {
        banded_lines(dialog, &bands, inner_width, (normal, selected, theme))
    } else {
        let rows = build_dialog_rows(dialog);
        let button_width = rows
            .iter()
            .filter_map(|row| match row {
                DialogRow::FieldWithButton { button_idx, .. } => {
                    Some(display_label(&dialog.buttons[*button_idx]).len())
                }
                _ => None,
            })
            .max()
            .unwrap_or(0);
        rows.iter()
            .map(|row| {
                row_line(
                    dialog,
                    row,
                    (inner_width, button_width),
                    (normal, selected, theme),
                )
            })
            .collect()
    };
    if lines.is_empty() {
        lines.push(Line::from(Span::raw(" ")));
    }
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(support::to_ratatui_color(theme.menu_border)))
        .style(Style::default().bg(support::to_ratatui_color(theme.menu_background)));
    Paragraph::new(lines).block(block).render(layout.area, buf);
}

/// Render a resident dialog as a DOCKED panel filling `area` (no popup
/// centering/sizing): title border plus the banded control rows. Reuses
/// the banded cell layout so combat's rows read defense|stance ▼|offense.
pub fn render_dialog_panel(
    dialog: &DialogState,
    area: Rect,
    buf: &mut Buffer,
    theme: &crate::vellum::support::AppTheme,
) {
    let title = dialog.title.as_deref().unwrap_or("Panel");
    let normal = Style::default()
        .fg(support::to_ratatui_color(theme.menu_item_normal))
        .bg(support::to_ratatui_color(theme.menu_background));
    let selected = Style::default()
        .fg(support::to_ratatui_color(theme.menu_item_selected))
        .bg(support::to_ratatui_color(theme.menu_item_focused));

    let inner_width = area.width.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = Vec::new();

    if let Some(bands) = positioned_band_cells(dialog) {
        for band in &bands {
            if let [BandCell::Progress { index }] = band.as_slice()
                && let Some(pb) = dialog.progress_bars.get(*index)
            {
                lines.push(render_progress_bar_line(pb, inner_width, theme));
                continue;
            }
            lines.push(Line::from(band_spans(band, dialog, (normal, selected))));
        }
    }
    // Footer links (skin/search/grip/...).
    if !dialog.links.is_empty() {
        let mut spans = vec![Span::raw(" ")];
        for (i, link) in dialog.links.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw("  "));
            }
            spans.push(Span::styled(link.label.clone(), normal));
        }
        lines.push(Line::from(spans));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::raw(" waiting for panel data… ")));
    }

    let block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(support::to_ratatui_color(theme.menu_border)))
        .style(Style::default().bg(support::to_ratatui_color(theme.menu_background)));
    Paragraph::new(lines).block(block).render(area, buf);
}

/// Render a progress bar as a styled line for dialog display
fn render_progress_bar_line(
    pb: &crate::vellum::data::DialogProgressBar,
    width: usize,
    theme: &crate::vellum::support::AppTheme,
) -> Line<'static> {
    let value = pb.value.min(100) as usize;
    let text = &pb.text;

    // Calculate filled vs unfilled portions
    let bar_width = width.saturating_sub(2); // Leave space for borders
    let filled_width = (bar_width * value) / 100;

    // Create the progress bar characters
    let filled_char = '█';
    let unfilled_char = '░';

    // Use theme colors
    let filled_style = Style::default().fg(support::to_ratatui_color(theme.background_selected));
    let unfilled_style = Style::default().fg(support::to_ratatui_color(theme.background_secondary));

    // Build the line with text overlaid on the bar
    // Center the text over the bar
    let text_start = if bar_width > text.len() {
        (bar_width - text.len()) / 2
    } else {
        0
    };
    let text_end = text_start + text.len().min(bar_width);

    let mut spans = Vec::new();
    spans.push(Span::raw(" ")); // Left padding

    // Build the bar with text overlay
    let mut pos = 0;
    while pos < bar_width {
        if pos >= text_start && pos < text_end {
            // Render text character with appropriate background
            let char_idx = pos - text_start;
            let ch = text.chars().nth(char_idx).unwrap_or(' ');
            let is_filled = pos < filled_width;
            let style = if is_filled {
                Style::default()
                    .fg(support::to_ratatui_color(theme.text_primary))
                    .bg(support::to_ratatui_color(theme.background_selected))
            } else {
                Style::default()
                    .fg(support::to_ratatui_color(theme.text_primary))
                    .bg(support::to_ratatui_color(theme.menu_background))
            };
            spans.push(Span::styled(ch.to_string(), style));
            pos += 1;
        } else {
            // Render bar character
            let is_filled = pos < filled_width;
            if is_filled {
                // Collect consecutive filled chars
                let count = (text_start.saturating_sub(pos)).min(filled_width.saturating_sub(pos));
                if count > 0 {
                    let s: String = std::iter::repeat_n(filled_char, count).collect();
                    spans.push(Span::styled(s, filled_style));
                    pos += count;
                } else {
                    spans.push(Span::styled(filled_char.to_string(), filled_style));
                    pos += 1;
                }
            } else {
                // Collect consecutive unfilled chars
                let count = text_start
                    .saturating_sub(pos)
                    .max(1)
                    .min(bar_width.saturating_sub(pos));
                if count > 0 && pos < text_start {
                    let s: String = std::iter::repeat_n(unfilled_char, count).collect();
                    spans.push(Span::styled(s, unfilled_style));
                    pos += count;
                } else {
                    spans.push(Span::styled(unfilled_char.to_string(), unfilled_style));
                    pos += 1;
                }
            }
        }
    }

    spans.push(Span::raw(" ")); // Right padding

    Line::from(spans)
}
