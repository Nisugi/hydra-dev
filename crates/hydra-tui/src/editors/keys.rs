//! The keys editor, over a terminal's screen.

use crate::Context;
use crate::overlay::Next;

/// The keys editor opened over seat `seat`'s screen or the hub's.
#[must_use]
pub fn open(_seat: Option<u32>, _context: &Context) -> Next {
    Next::CloseTelling(
        "The keys editor is not in a terminal yet: use the windows' or the web page's.".to_owned(),
    )
}
