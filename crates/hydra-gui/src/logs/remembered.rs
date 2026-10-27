//! What the log windows show, kept between openings and between runs in the
//! data folder's [`FILE`]: one view for every character's window, each
//! window opening on the last one changed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::view::View;

/// The file, in the data folder.
pub(crate) const FILE: &str = "log_view.json";

/// The file's version.
const VERSION: u32 = 1;

/// The view as its file holds it.
#[derive(Debug, Deserialize, Serialize)]
struct Kept {
    version: u32,
    view: View,
}

/// The view kept, and where.
#[derive(Debug, Default)]
pub(crate) struct Remembered {
    view: View,
    /// Where it is written; `None`, and it is only held.
    file: Option<PathBuf>,
    /// The writes, off the window's thread.
    saves: crate::store::Later,
}

impl Remembered {
    /// The view as kept in `data`, the data folder; the first view when
    /// there is no file, or one that does not read.
    pub(crate) fn load(data: &Path) -> Self {
        let file = data.join(FILE);
        let view = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
            .filter(|kept| kept.version == VERSION)
            .map(|kept| kept.view)
            .unwrap_or_default();
        Self {
            view,
            file: Some(file),
            ..Self::default()
        }
    }

    /// The view a window opens on.
    pub(crate) const fn view(&self) -> &View {
        &self.view
    }

    /// Keep `view`, written when it is not the view kept.
    pub(crate) fn keep(&mut self, view: &View) {
        if *view == self.view {
            return;
        }
        self.view = view.clone();
        let Some(file) = &self.file else { return };
        let Some(data) = file.parent() else { return };
        let kept = Kept {
            version: VERSION,
            view: self.view.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&kept) {
            // A file there that `load` could not read is kept beside, not
            // written over: a hand edit that broke it, or a later build's.
            self.saves
                .write_keeping_unread(data, file.clone(), text.into_bytes(), Self::reads);
        }
    }

    /// Whether `text` reads as the view this build keeps.
    fn reads(text: &str) -> bool {
        serde_json::from_str::<Kept>(text).is_ok_and(|kept| kept.version == VERSION)
    }

    /// Everything waiting written, and why the last write failed, if it did.
    #[cfg(test)]
    pub(crate) fn finish(&mut self) -> Option<String> {
        self.saves.finish()
    }
}
