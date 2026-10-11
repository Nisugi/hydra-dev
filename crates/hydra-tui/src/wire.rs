//! What a terminal and Hydra say to each other over the instance's
//! loopback port, once the terminal has asked for a screen (`hydra tui`).
//!
//! The terminal sends what the player does -- each key, paste, mouse
//! event, resize -- and Hydra sends each frame drawn, as the bytes the
//! terminal writes; and asks the terminal to copy text or open a link,
//! which only the terminal's own computer can do.
//!
//! Each message is a frame: its kind (a byte), its length (four bytes,
//! little-endian) and its payload. A drawn frame's payload is the bytes to
//! write; every other is JSON. No frame is longer than [`MOST`].

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

/// The protocol both ends speak: a terminal speaking another is refused.
pub const PROTOCOL: u32 = 1;

/// The longest frame either end sends or reads.
pub const MOST: usize = 4 * 1024 * 1024;

/// A frame of JSON: an [`Up`] or a [`Down`] other than [`Down::Draw`].
const JSON: u8 = 1;

/// A frame of bytes drawn: [`Down::Draw`].
const DRAWN: u8 = 2;

/// The modifiers held, as bits: the keys file's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mods(pub u8);

impl Mods {
    /// Ctrl.
    pub const CTRL: u8 = 1;
    /// Shift.
    pub const SHIFT: u8 = 2;
    /// Alt.
    pub const ALT: u8 = 4;
    /// Cmd, on macOS.
    pub const CMD: u8 = 8;

    /// Whether `bit` is held.
    #[must_use]
    pub const fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    /// Whether Ctrl, Alt or Cmd is held: the key commands, never types.
    #[must_use]
    pub const fn commands(self) -> bool {
        self.0 & (Self::CTRL | Self::ALT | Self::CMD) != 0
    }
}

/// A key pressed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    /// The physical key, as the keys file names it: `KeyA`, `Digit1`,
    /// `Numpad8`, `ArrowUp`, `F3`, `Enter`, `Pause`.
    pub name: String,
    /// What it types, when it types something.
    pub text: Option<char>,
    /// The modifiers held.
    pub mods: Mods,
}

impl Key {
    /// The key `name` with nothing held and nothing typed: for a test.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            text: None,
            mods: Mods::default(),
        }
    }

    /// The key that types `c`, as on a US keyboard: for a test.
    #[must_use]
    pub fn typing(c: char) -> Self {
        let (name, shift) = crate::client_keys::us_key(c);
        Self {
            name,
            text: Some(c),
            mods: Mods(if shift { Mods::SHIFT } else { 0 }),
        }
    }
}

/// A mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    /// The left.
    Left,
    /// The right.
    Right,
    /// The middle.
    Middle,
}

/// What the mouse did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseKind {
    /// A button went down.
    Down(Button),
    /// A button came up.
    Up(Button),
    /// It moved with a button down.
    Drag(Button),
    /// It moved.
    Moved,
    /// The wheel turned up, toward what came before.
    ScrollUp,
    /// The wheel turned down.
    ScrollDown,
}

/// The mouse, at a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mouse {
    /// What it did.
    pub kind: MouseKind,
    /// Its column, from 0 at the left.
    pub col: u16,
    /// Its row, from 0 at the top.
    pub row: u16,
    /// The modifiers held.
    pub mods: Mods,
}

/// What a terminal sends Hydra.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Up {
    /// The first message: the terminal's size, whether it is reached from
    /// another computer (over SSH), and whether it speaks the kitty
    /// keyboard protocol.
    Hello {
        /// Its columns.
        cols: u16,
        /// Its rows.
        rows: u16,
        /// It is on another computer: links are shown, not opened here.
        remote: bool,
        /// Its keys come exactly, the numpad's among them.
        kitty: bool,
    },
    /// A key pressed.
    Key(Key),
    /// Text pasted.
    Paste(String),
    /// The mouse.
    Mouse(Mouse),
    /// The terminal's new size.
    Resize {
        /// Its columns.
        cols: u16,
        /// Its rows.
        rows: u16,
    },
    /// The terminal gained the focus (`true`) or lost it.
    Focus(bool),
    /// The terminal is leaving.
    Bye,
}

/// What Hydra sends a terminal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Down {
    /// A frame drawn: the bytes to write.
    #[serde(skip)]
    Draw(Vec<u8>),
    /// Copy this to the clipboard.
    Copy(String),
    /// Open this link in the browser.
    OpenUrl(String),
    /// The screen is closed, and why: the terminal leaves.
    Bye(String),
}

/// Write one frame of `kind` holding `payload`.
fn frame(to: &mut impl Write, kind: u8, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .ok()
        .filter(|len| *len as usize <= MOST)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a frame too long"))?;
    let mut head = [0u8; 5];
    head[0] = kind;
    head[1..].copy_from_slice(&len.to_le_bytes());
    to.write_all(&head)?;
    to.write_all(payload)?;
    to.flush()
}

/// Read one frame: its kind and payload.
fn read_frame(from: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0u8; 5];
    from.read_exact(&mut head)?;
    let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if len > MOST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a frame too long",
        ));
    }
    let mut payload = vec![0u8; len];
    from.read_exact(&mut payload)?;
    Ok((head[0], payload))
}

/// Send `up` to Hydra.
///
/// # Errors
///
/// The connection failed.
pub fn send_up(to: &mut impl Write, up: &Up) -> io::Result<()> {
    let json = serde_json::to_vec(up).map_err(io::Error::other)?;
    frame(to, JSON, &json)
}

/// Read what the terminal sent.
///
/// # Errors
///
/// The connection failed or ended, or what came is not a message.
pub fn read_up(from: &mut impl Read) -> io::Result<Up> {
    let (kind, payload) = read_frame(from)?;
    if kind != JSON {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a terminal's message",
        ));
    }
    serde_json::from_slice(&payload).map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))
}

/// Send `down` to the terminal.
///
/// # Errors
///
/// The connection failed.
pub fn send_down(to: &mut impl Write, down: &Down) -> io::Result<()> {
    match down {
        Down::Draw(bytes) => frame(to, DRAWN, bytes),
        other => {
            let json = serde_json::to_vec(other).map_err(io::Error::other)?;
            frame(to, JSON, &json)
        }
    }
}

/// Read what Hydra sent.
///
/// # Errors
///
/// The connection failed or ended, or what came is not a message.
pub fn read_down(from: &mut impl Read) -> io::Result<Down> {
    let (kind, payload) = read_frame(from)?;
    match kind {
        DRAWN => Ok(Down::Draw(payload)),
        JSON => serde_json::from_slice(&payload)
            .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not Hydra's message",
        )),
    }
}

/// The line a terminal asks for a screen with, after the instance's key:
/// `tui`, and the character to open on (`GAME:Name`), if any.
#[must_use]
pub fn ask_line(key: &str, seat: Option<&str>) -> String {
    match seat {
        Some(seat) => format!("{key} tui {seat}\n"),
        None => format!("{key} tui\n"),
    }
}

/// Hydra's answer to a terminal's ask: yes, in this protocol, or no and why.
#[must_use]
pub fn answer_line(refused: Option<&str>) -> String {
    match refused {
        None => format!("tui {PROTOCOL} {}\n", env!("CARGO_PKG_VERSION")),
        Some(why) => format!("no {}\n", why.replace('\n', " ")),
    }
}

/// What Hydra's answer line says: `Ok` to go on, or why not.
///
/// # Errors
///
/// Hydra refused, or speaks another protocol.
pub fn answered(line: &str) -> Result<(), String> {
    let line = line.trim();
    if let Some(why) = line.strip_prefix("no ") {
        return Err(why.to_owned());
    }
    let mut words = line.split_whitespace();
    match (
        words.next(),
        words.next().and_then(|n| n.parse::<u32>().ok()),
    ) {
        (Some("tui"), Some(PROTOCOL)) => Ok(()),
        (Some("tui"), Some(other)) => Err(format!(
            "Hydra speaks the terminal protocol {other}, this terminal {PROTOCOL}: run the same Hydra."
        )),
        _ => Err(format!("Hydra answered `{line}`.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each message goes over and comes back as it was.
    #[test]
    fn messages_go_over_as_they_were() {
        let ups = [
            Up::Hello {
                cols: 120,
                rows: 40,
                remote: false,
                kitty: true,
            },
            Up::Key(Key::typing('a')),
            Up::Paste("look\nsearch".to_owned()),
            Up::Mouse(Mouse {
                kind: MouseKind::Down(Button::Left),
                col: 3,
                row: 4,
                mods: Mods(Mods::SHIFT),
            }),
            Up::Resize { cols: 80, rows: 24 },
            Up::Bye,
        ];
        let mut wire = Vec::new();
        for up in &ups {
            send_up(&mut wire, up).expect("sent");
        }
        let mut reading = wire.as_slice();
        for up in &ups {
            assert_eq!(&read_up(&mut reading).expect("read"), up);
        }
        let downs = [
            Down::Draw(b"\x1b[1;1Hhi".to_vec()),
            Down::Copy("words".to_owned()),
            Down::OpenUrl("https://play.net".to_owned()),
            Down::Bye("Hydra shut down.".to_owned()),
        ];
        let mut wire = Vec::new();
        for down in &downs {
            send_down(&mut wire, down).expect("sent");
        }
        let mut reading = wire.as_slice();
        for down in &downs {
            assert_eq!(&read_down(&mut reading).expect("read"), down);
        }
    }

    /// A frame claiming more than the most is refused, not read.
    #[test]
    fn a_frame_too_long_is_refused() {
        let mut wire = vec![JSON];
        wire.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(read_up(&mut wire.as_slice()).is_err());
    }

    /// The answer says yes in this protocol, or no and why.
    #[test]
    fn the_answer_is_yes_or_why_not() {
        assert_eq!(answered(&answer_line(None)), Ok(()));
        assert_eq!(
            answered(&answer_line(Some("no such character"))),
            Err("no such character".to_owned())
        );
        assert!(answered("tui 99 9.9.9").is_err());
        assert_eq!(ask_line("k", Some("GS3:Ashryn")), "k tui GS3:Ashryn\n");
    }
}
