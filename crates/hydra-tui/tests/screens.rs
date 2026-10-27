//! A character's screen as a terminal shows it, drawn from the shared test
//! fixture (Ashryn mid-hunt) and held to the screen kept beside this test:
//! every cell's text, row by row.
//!
//! A screen that differs is written beside the kept one as `<name>.new.txt`
//! and the test fails; the new one is looked at, and only then renamed over
//! the kept one.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "the helpers fail the test on what it did not expect, as a test does"
)]

use std::path::PathBuf;

use hydra_board::Seat;
use hydra_tui::hits::Hits;
use hydra_tui::layout::Layout;
use hydra_tui::seat::SeatScreen;
use hydra_tui::theme::Colors;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// The kept screens' folder.
fn screens() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("screens")
}

/// `buf`'s text, a row a line, trailing spaces kept off.
fn text(buf: &Buffer) -> String {
    let area = buf.area;
    let mut rows = Vec::new();
    for y in area.y..area.y + area.height {
        let row: String = (area.x..area.x + area.width)
            .map(|x| buf[(x, y)].symbol().to_owned())
            .collect();
        rows.push(row.trim_end().to_owned());
    }
    let mut text = rows.join("\n");
    text.push('\n');
    text
}

/// `drawn` held to the kept screen `name`.
fn held_to(name: &str, drawn: &str) {
    let kept = screens().join(format!("{name}.txt"));
    let new = screens().join(format!("{name}.new.txt"));
    match std::fs::read_to_string(&kept) {
        Ok(text) if text.replace("\r\n", "\n") == drawn => {
            let _ = std::fs::remove_file(&new);
        }
        Ok(_) | Err(_) => {
            std::fs::write(&new, drawn).expect("written");
            panic!(
                "{name} differs from {}: look at {} and rename it over the kept one if it is right",
                kept.display(),
                new.display()
            );
        }
    }
}

/// The fixture's character, seated, its story and state as the fixture
/// has them.
fn ashryn() -> std::sync::Arc<Seat> {
    let (seat, _typed) = Seat::idle(1, "Ashryn");
    *seat.story() = hydra_ui::fixture::story();
    seat.seen_as(hydra_ui::fixture::snapshot());
    seat
}

/// The default layout, Vellum's sidebar, at the size it was arranged for
/// with the command line's row below: the fixture drawn in it.
#[test]
fn ashryn_mid_hunt_in_the_default_layout() {
    let seat = ashryn();
    let data = std::env::temp_dir().join(format!("hydra-tui-screens-{}", std::process::id()));
    let mut screen = SeatScreen::new(1);
    let area = Rect::new(0, 0, 122, 70);
    screen.use_layout(Layout::default_for((area.width, area.height - 1)));
    let mut buf = Buffer::empty(area);
    let mut hits = Hits::default();
    screen.draw(
        &mut buf,
        area,
        (&seat, &[], &data),
        (&Colors::default(), &mut hits),
    );
    held_to("ashryn_default", &text(&buf));
}

/// A tabbed window's tab bar takes the window's background: the default
/// layout's `-` for its colour means none, never white.
#[test]
fn a_tab_bar_is_not_painted_white() {
    let seat = ashryn();
    let data = std::env::temp_dir().join(format!("hydra-tui-tabs-{}", std::process::id()));
    let mut screen = SeatScreen::new(1);
    let area = Rect::new(0, 0, 122, 70);
    screen.use_layout(Layout::default_for((area.width, area.height - 1)));
    let mut buf = Buffer::empty(area);
    let mut hits = Hits::default();
    screen.draw(
        &mut buf,
        area,
        (&seat, &[], &data),
        (&Colors::default(), &mut hits),
    );
    let white = (area.top()..area.bottom())
        .flat_map(|y| (area.left()..area.right()).map(move |x| (x, y)))
        .filter(|at| buf[*at].bg == ratatui::style::Color::White)
        .count();
    assert_eq!(white, 0, "{}", text(&buf));
}

/// Fitted to a bigger terminal, the default layout's windows overlap only
/// where they overlapped as it was arranged: the dashboard over the
/// compass's column, never the compass over the hands. A smaller one can
/// overlap more, where a column cannot shrink below its windows' least.
#[test]
fn fitting_the_layout_overlaps_only_what_overlapped() {
    let arranged = (122, 69);
    let layout = Layout::default_for(arranged);
    let at_first = layout.fitted(arranged);
    for size in [(122, 90), (140, 80), (160, 100)] {
        let fitted = layout.fitted(size);
        for (one, (a, a0)) in fitted.iter().zip(&at_first).enumerate() {
            for (b, b0) in fitted.iter().zip(&at_first).skip(one + 1) {
                assert!(
                    a.intersection(*b).is_empty() || !a0.intersection(*b0).is_empty(),
                    "at {size:?}: {a:?} and {b:?} overlap"
                );
            }
        }
    }
}

/// A custom window's cells sit inside its frame, counted from the inside's
/// top left, after the layout's own windows; it is written back with them.
#[test]
fn a_custom_window_places_its_cells_inside_it() {
    let layout = Layout::parse(
        r#"
terminal_width = 40
terminal_height = 20

[[windows]]
widget_type = "custom"
name = "status"
row = 2
col = 3
rows = 8
cols = 20

[[windows.cells]]
widget_type = "compass"
name = "compass"
row = 0
col = 10
rows = 5
cols = 8
show_border = false

[[windows.cells]]
widget_type = "injury_doll"
name = "injuries"
row = 0
col = 0
rows = 6
cols = 10
"#,
    )
    .expect("a layout");
    assert_eq!(layout.windows.len(), 1);
    assert_eq!(layout.drawn().len(), 3);
    let placed = layout.placed((40, 20));
    assert_eq!(placed[0], Rect::new(3, 2, 20, 8));
    assert_eq!(placed[1], Rect::new(14, 3, 8, 5));
    assert_eq!(placed[2], Rect::new(4, 3, 10, 6));
    let again = Layout::parse(&layout.to_toml()).expect("written back");
    assert_eq!(again.windows[0].cells.len(), 2);
}
