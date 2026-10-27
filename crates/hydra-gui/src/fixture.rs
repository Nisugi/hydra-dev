//! What the GUI's tests draw: Ashryn mid-hunt, as a snapshot and a story
//! (`hydra_ui::fixture`), and its picture taken.

pub(crate) use hydra_ui::fixture::{TOLD, heard, line, said, snapshot, story, typed};

/// Keep every text cursor drawn steady from the next frame on: a cursor's
/// blink follows the test's clock, which runs on while pictures load, so a
/// slower machine would catch it dark in a picture.
pub(crate) fn steady_cursor(ctx: &egui::Context) {
    let blinks = [egui::Theme::Dark, egui::Theme::Light]
        .into_iter()
        .any(|theme| ctx.style_of(theme).visuals.text_cursor.blink);
    if blinks {
        ctx.all_styles_mut(|style| style.visuals.text_cursor.blink = false);
    }
}

/// The turn to draw: one picture at a time across the tests, since each
/// makes a GPU device to draw it, and several made at once crash the
/// process on some Windows drivers.
pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Take `harness`'s picture as `name`, compared with the snapshot kept, as
/// closely as [`leeway`] says.
pub(crate) fn picture<State>(harness: &mut egui_kittest::Harness<'_, State>, name: &str) {
    let _turn = one_at_a_time();
    let size = harness.ctx.content_rect().size() * harness.ctx.pixels_per_point();
    let mut options = egui_kittest::SnapshotOptions::default();
    options.failed_pixel_count_threshold = options.failed_pixel_count_threshold.max(leeway(size));
    harness.snapshot_options(name, &options);
}

/// How many of a picture's pixels may differ from the snapshot kept, `size`
/// being the picture's in pixels: none on the machine the snapshots are
/// drawn on (`kittest.toml` says how close each system is held); in CI,
/// twice a row and a column's worth.
///
/// CI draws on other machines, whose rasterizers shade the edge of a shape
/// that falls between two pixels the other way: a line of pixels along the
/// edge, not a change to what is drawn. A real change that small passes CI,
/// and is caught where the snapshots are drawn.
pub(crate) fn leeway(size: egui::Vec2) -> usize {
    if std::env::var_os("CI").is_none() {
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a picture's sides: whole, and some hundreds of pixels"
    )]
    let edges = (size.x + size.y).round() as usize;
    2 * edges
}
