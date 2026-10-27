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
