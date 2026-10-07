//! `hydra` and `hydra gui`: the hub and the characters' windows, each
//! character on a supervised session, all in one host table.
//!
//! The windows take the main thread, so the sessions and their feeds run on
//! the runtime's workers. Characters named on the command line start at
//! once, their passwords asked at the terminal when none is kept; the hub
//! starts the roster's and new logins. Closing a character's play window
//! leaves it running; closing the hub, or its Shut down, stops every
//! character in order: `quit` to each, a wait for the game to close each
//! connection, then the sessions end.
//!
//! The web page is served beside the windows, over the same board, while
//! the hub's *Web page* setting is on (`hydra_web::serve`).

use std::sync::Arc;

use hydra_gui::{Sessions, Wake};
use hydra_ui::HubControl;

use crate::connect::Target;
use crate::table::Table;

/// Log every target in, open the hub, and stop them all when it closes.
///
/// # Errors
///
/// What failed before a named character's session could start, or the
/// windows could not be opened.
pub fn run(runtime: &tokio::runtime::Runtime, targets: Vec<Target>) -> Result<(), String> {
    // Every password the command line needs, asked before the windows open.
    let mut logins = Vec::new();
    for target in targets {
        let login = target.resolve()?;
        let password = crate::account::password(&login.account).map_err(|e| e.to_string())?;
        logins.push((login, password));
    }
    let sessions = Sessions::new(Wake::default());
    let table = Table::new(sessions.clone(), runtime.handle().clone());
    let answering = Arc::clone(&table);
    let control: HubControl = Arc::new(move |request| {
        let table = Arc::clone(&answering);
        Box::pin(async move { table.answer(request).await })
    });
    sessions.control(control);
    runtime.block_on(async {
        for (login, password) in logins {
            if let Err(e) = table.start(login, password, false).await {
                eprintln!("[hydra] {e}");
            }
        }
        table.offer().await;
    });

    runtime.spawn(hydra_web::serve(
        sessions.clone(),
        crate::account::data_dir(),
    ));
    let shown = hydra_gui::run(
        sessions,
        runtime.handle().clone(),
        &crate::account::data_dir(),
    );

    eprintln!("[hydra] the hub closed; quitting every character");
    runtime.block_on(table.stop_everything());
    shown.map_err(|e| format!("cannot open the window: {e}"))
}
