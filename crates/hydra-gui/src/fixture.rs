//! What the GUI's tests draw: Ashryn mid-hunt, as a snapshot and a story
//! (`hydra_ui::fixture`), and its picture taken.

pub(crate) use hydra_ui::fixture::{TOLD, line, said, snapshot, story, typed};

/// Take `harness`'s picture as `name`, one at a time across the tests:
/// each makes a GPU device to draw it, and several made at once crash the
/// process on some Windows drivers.
pub(crate) fn picture<State>(harness: &mut egui_kittest::Harness<'_, State>, name: &str) {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    harness.snapshot(name);
}
