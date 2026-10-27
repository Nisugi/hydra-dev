//! `hydra replay <file>`: run a recording through the parser and print the frames.
//!
//! Shows what the parser makes of real traffic. Takes a `.bytes` session log
//! or a Lich `logxml` `.xml` file (the same framing).
//! Prints one frame per line (or, with `--text`, what `hydra play` would show),
//! then a summary of frame kinds and unknown tags.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use hydra_protocol::{Frame, Parser};

use crate::render::Renderer;

/// What to print for each frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// The frame's `Debug` form.
    Frames,
    /// The terminal text the dumb client would show.
    Text,
    /// Nothing: only the summary.
    Summary,
}

impl Show {
    /// From the `--summary` / `--text` flags.
    pub fn from_args(args: &[String]) -> Self {
        if args.iter().any(|a| a == "--summary") {
            Self::Summary
        } else if args.iter().any(|a| a == "--text") {
            Self::Text
        } else {
            Self::Frames
        }
    }
}

/// Replay `path`.
///
/// # Errors
///
/// When the file cannot be read.
pub fn replay(path: &Path, show: Show) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut parser = Parser::new();
    let mut renderer = Renderer::default();
    let mut out = std::io::stdout().lock();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();

    // Fixed-size chunks, so lines split across reads take the same path they do live.
    let mut last = Vec::new();
    for chunk in bytes.chunks(4096).map(Some).chain(std::iter::once(None)) {
        // The last line, when the recording ends without a newline.
        let frames = match chunk {
            Some(chunk) => parser.push_bytes(chunk),
            None => std::mem::take(&mut last)
                .into_iter()
                .chain(parser.finish())
                .collect(),
        };
        for frame in frames {
            *kinds.entry(kind(&frame)).or_default() += 1;
            if let Frame::UnknownTag { name, .. } = &frame {
                *unknown.entry(name.clone()).or_default() += 1;
            }
            match show {
                Show::Frames => {
                    let _ = writeln!(out, "{frame:?}");
                }
                Show::Text => {
                    let _ = write!(out, "{}", renderer.frame(&frame));
                }
                Show::Summary => {}
            }
        }
    }

    let total: usize = kinds.values().sum();
    let _ = writeln!(out, "\n== {total} frames from {} bytes", bytes.len());
    for (kind, count) in &kinds {
        let _ = writeln!(out, "{count:>8}  {kind}");
    }
    if unknown.is_empty() {
        let _ = writeln!(out, "== no unknown tags");
    } else {
        let _ = writeln!(out, "== unknown tags");
        for (name, count) in &unknown {
            // Escaped: a name off the wire may hold control characters, and
            // a terminal obeys those.
            let _ = writeln!(out, "{count:>8}  <{}>", name.escape_debug());
        }
    }
    Ok(())
}

/// A frame's variant name, from its `Debug` form.
fn kind(frame: &Frame) -> String {
    let debug = format!("{frame:?}");
    debug
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or_default()
        .to_string()
}
