//! The editor's *Shape*: each kind of thing's corners, the edges, the room
//! inside a window's edge, the density, the scrollbar, the shadows, the
//! panes' gap and padding, the bars' thickness, the title bars' height and
//! the buttons.

use hydra_ui::theme::{Buttons, Density, Shape, TabStyle, TitleAlign};

/// Draw the shape's controls into `ui`, changing `shape` as the player
/// does.
pub(super) fn show(ui: &mut egui::Ui, shape: &mut Shape) {
    ui.strong("Corners");
    let corners = &mut shape.corners;
    for (value, label, help) in [
        (
            &mut corners.controls,
            "Controls",
            "Buttons, fields, checkboxes, dropdowns, tabs",
        ),
        (&mut corners.windows, "Windows", "Windows, menus and popups"),
        (&mut corners.bars, "Bars", "The vitals and every other bar"),
        (
            &mut corners.panes,
            "In panes",
            "Indicators, compass cells, a find's hits, the window in use's outline",
        ),
    ] {
        ui.add(egui::Slider::new(value, 0..=32).text(label))
            .on_hover_text(help);
    }
    ui.separator();
    ui.add(egui::Slider::new(&mut shape.stroke, 0.0..=8.0).text("Edges"))
        .on_hover_text("An edge's width, on controls and windows");
    ui.add(egui::Slider::new(&mut shape.window_margin, 0..=32).text("Room inside a window's edge"))
        .on_hover_text(
            "Between every window's edge and its title and what it holds; 6 is the usual. \
             A window wearing a frame keeps the frame's",
        );
    ui.horizontal(|ui| {
        ui.label("Density");
        for density in Density::ALL {
            ui.selectable_value(&mut shape.density, density, density.name());
        }
    })
    .response
    .on_hover_text("The gaps between controls and the padding in them");
    ui.horizontal(|ui| {
        ui.label("Buttons");
        for buttons in Buttons::ALL {
            ui.selectable_value(&mut shape.buttons, buttons, buttons.name());
        }
    })
    .response
    .on_hover_text("How a button is drawn at rest; every style fills under the pointer");
    ui.add(egui::Slider::new(&mut shape.scrollbar, 2.0..=32.0).text("Scrollbar"));
    ui.checkbox(&mut shape.shadows, "Windows and menus cast shadows");
    ui.separator();
    ui.add(egui::Slider::new(&mut shape.pane_gap, 0.0..=32.0).text("Gap between cells"))
        .on_hover_text("Between the cells of a custom window");
    ui.add(egui::Slider::new(&mut shape.pane_padding, 0.0..=32.0).text("Room inside a pane"))
        .on_hover_text("Round each widget, inside its pane");
    ui.add(egui::Slider::new(&mut shape.bar_thickness, 0.0..=200.0).text("Bar thickness"))
        .on_hover_text("The most a bar is thick, centred in its pane; 0 fills the pane");
    ui.add(egui::Slider::new(&mut shape.title_height, 0.0..=64.0).text("Title bars"))
        .on_hover_text("A window's title bar and a cell's tabs; 0 is the usual height");
    ui.horizontal(|ui| {
        ui.label("Title text");
        for align in TitleAlign::ALL {
            ui.selectable_value(&mut shape.title_align, align, align.name());
        }
    })
    .response
    .on_hover_text("Where a window's title sits in its title bar");
    ui.horizontal(|ui| {
        ui.label("Tabs");
        for style in TabStyle::ALL {
            ui.selectable_value(&mut shape.tabs, style, style.name());
        }
    })
    .response
    .on_hover_text(
        "How a cell's tabs are drawn: their words alone, a line between them, an edge \
         round each, or each on the tab ground; a cell may choose its own",
    );
}
