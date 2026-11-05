//! A quit asks for the inventory first, and for the enhancive list.
//!
//! The loot ledger (`hydra_loot`) walks the inventory after a relog against
//! the one carried before it, so an item kept through a logout stays one
//! row under its new id. The one before it must be the last: so `quit` or
//! `exit` typed on its own asks the game quietly for the whole inventory,
//! waits for the answer up to `hydra_loot::ANSWER_WITHIN`, and only then
//! goes to the game; the enhancive list is asked for the same way, so the
//! last reading of each item is the quit's. Every other line is the next
//! taker's.

use hydra_session::{Origin, SessionHandle, Taker};

/// The rule in front of `inner`.
pub(crate) fn start(handle: &SessionHandle, inner: Taker) -> Taker {
    let sender = handle.clone();
    std::sync::Arc::new(move |line: &str| {
        if !quits(line) {
            return inner(line);
        }
        let handle = sender.clone();
        let line = line.trim().to_owned();
        tokio::spawn(async move {
            hydra_loot::ask_inventory(&handle).await;
            hydra_enhancives::ask_list(&handle).await;
            let _ = handle.write(&line, Origin::Player).await;
        });
        true
    })
}

/// Whether `line` is a quit: `quit` or `exit` alone.
pub(crate) fn quits(line: &str) -> bool {
    let word = line.trim();
    word.eq_ignore_ascii_case("quit") || word.eq_ignore_ascii_case("exit")
}

#[cfg(test)]
mod tests {
    use super::quits;

    #[test]
    fn only_a_bare_quit_or_exit_is_one() {
        assert!(quits("quit"));
        assert!(quits(" EXIT "));
        assert!(!quits("quit now"));
        assert!(!quits("exits"));
        assert!(!quits("look"));
    }
}
