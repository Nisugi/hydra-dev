//! The ledger shared by every character in this process: opened once, in
//! the data folder, with one writer every recorder hands rows to.

use std::sync::OnceLock;

use hydra_ledger::{Ledger, Writer};

/// The ledger and its writer, opened on first use; `None` when the file
/// could not be opened, said once.
fn shared() -> Option<&'static (Ledger, Writer)> {
    static SHARED: OnceLock<Option<(Ledger, Writer)>> = OnceLock::new();
    SHARED
        .get_or_init(|| {
            let path = Ledger::path_in(&crate::account::data_dir());
            match Ledger::open(&path).and_then(|ledger| Ok((ledger.writer()?, ledger))) {
                Ok((writer, ledger)) => Some((ledger, writer)),
                Err(e) => {
                    eprintln!("The ledger at {} could not be opened: {e}", path.display());
                    None
                }
            }
        })
        .as_ref()
}

/// The ledger, and a writer on it.
pub(crate) fn open() -> Option<(&'static Ledger, Writer)> {
    shared().map(|(ledger, writer)| (ledger, writer.clone()))
}

/// Every row handed to the ledger so far written, waited for: Hydra
/// stopping, the writer's thread not waited for otherwise. Nothing when the
/// ledger was never opened.
pub(crate) async fn flush() {
    let Some((_, writer)) = shared() else {
        return;
    };
    if let Err(why) = writer.flush().await {
        eprintln!("[hydra] the ledger as Hydra stopped: {why}");
    }
}
