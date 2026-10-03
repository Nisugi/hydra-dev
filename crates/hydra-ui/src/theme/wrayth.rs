//! Wrayth's colours as a theme (`plan/57` step 8): the preset colours of a
//! Wrayth settings file or of a Wrayth skin become pins on the tokens that
//! mean the same. A skin with window colours of its own gives the theme its
//! background, its seed and its text, and the rest is generated round them;
//! anything else is laid over Despana. Colours alone: a skin's fonts and
//! pictures are not carried (the author, 2026-10-02).
//!
//! Blueprint: Cena's `cena-ui/src/theme/wrayth.rs` and the `<presets>`
//! reader in `cena-behavior/src/triggers/wrayth.rs`; the skin reader is new.
//!
//! # A settings file
//!
//! One `<settings>` element; its `<presets>` hold a `<p id color>` each,
//! the colour `#rrggbb`, `@N` for entry N of its `<palette>`, or `skin` for
//! the skin's. Read without an XML library, as Cena read it: every element
//! inside closes itself, and the values are quoted.
//!
//! # A skin
//!
//! A `.skn` is an OLE compound file whose `SkinData` stream holds the
//! skin's objects, each a run of properties: a `u32` byte length, the
//! property's name in UTF-16 with its terminator, a `u32` size and the
//! value. `m_bstrName` names the object the properties after it belong to;
//! `m_TextStyle` holds its text colour at byte 8, `m_BackColor` its ground
//! at byte 4, each as blue, green, red, 0: read red first, *stealth*, a
//! burnt orange skin, came out blue, and *stealthblue* orange (the author,
//! 2026-10-02). MEASURED over five skins (2026-10-02): every one has the
//! ten `preset*` objects, and an object the skin leaves alone is black on
//! white. The window colours are its side panels' ground (`LeftPanel`,
//! else `PanelBackground`), a stream window's text (`expand`, whose
//! caption is *Default stream window text colors*) and its interface's
//! text (`Text`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::Path;

use super::file::{RecipeFile, Theme, Themes, file_stem};
use super::shape::ShapeFile;
use super::typeface::TypeFile;
use super::{Rgb, Token, hex, parse_hex};

/// Wrayth's preset ids and the tokens they mean.
const PRESETS: &[(&str, Token)] = &[
    ("roomName", Token::RoomName),
    ("roomDesc", Token::RoomDesc),
    ("bold", Token::Creature),
    ("monsterbold", Token::Creature),
    ("speech", Token::Speech),
    ("whisper", Token::Whisper),
    ("thought", Token::Thought),
    ("watching", Token::Watching),
    ("link", Token::Link),
    ("links", Token::Link),
    ("selectedLink", Token::SelectedLink),
    ("command", Token::Command),
];

/// A skin's preset objects and the preset ids they colour. `presetLink` is
/// a link drawn on a ground of its own, which Hydra does not draw: the
/// underlined link's colour is the link's.
const SKIN_PRESETS: &[(&str, &str)] = &[
    ("presetRoomName", "roomName"),
    ("presetBold", "bold"),
    ("presetSpeech", "speech"),
    ("presetWhisper", "whisper"),
    ("presetThought", "thought"),
    ("presetWatching", "watching"),
    ("presetLinkUnderline", "link"),
    ("presetSelectedLink", "selectedLink"),
    ("presetCommand", "command"),
];

/// `presets`, Wrayth's by id as `#rrggbb`, as pins; and a note for each that
/// is not a token of Hydra's or not a colour.
#[must_use]
pub fn pins_from_wrayth(presets: &BTreeMap<String, String>) -> (BTreeMap<Token, Rgb>, Vec<String>) {
    let mut pins = BTreeMap::new();
    let mut notes = Vec::new();
    for (id, colour) in presets {
        let Some((_, token)) = PRESETS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(id))
        else {
            notes.push(format!("the preset {id} is not a colour Hydra names"));
            continue;
        };
        match parse_hex(colour) {
            Some(rgb) => {
                pins.insert(*token, rgb);
            }
            None => notes.push(format!("{id}'s colour `{colour}` is not #rrggbb")),
        }
    }
    (pins, notes)
}

/// The `<presets>` of Wrayth's settings file `xml`, each colour as
/// `#rrggbb`, its `@N` resolved; and a note for each that cannot be read.
/// `skin`, and a preset with no colour, are left out.
#[must_use]
pub fn settings_presets(xml: &str) -> (BTreeMap<String, String>, Vec<String>) {
    let xml = &uncommented(xml);
    let palette: BTreeMap<String, String> = section(xml, "palette")
        .unwrap_or_default()
        .into_iter()
        .filter_map(|mut entry| Some((entry.remove("id")?, entry.remove("color")?)))
        .collect();
    let mut out = BTreeMap::new();
    let mut notes = Vec::new();
    for entry in section(xml, "presets").unwrap_or_default() {
        let Some(id) = entry.get("id").filter(|id| !id.is_empty()) else {
            continue;
        };
        let Some(written) = entry.get("color").map(|c| c.trim()) else {
            continue;
        };
        if written.is_empty() || written.eq_ignore_ascii_case("skin") {
            continue;
        }
        let colour = match written.strip_prefix('@') {
            Some(index) => {
                let Some(colour) = palette.get(index) else {
                    notes.push(format!(
                        "{id}'s colour {written} is not in the file's palette"
                    ));
                    continue;
                };
                colour.as_str()
            }
            None => written,
        };
        match parse_hex(colour) {
            Some(rgb) => {
                out.insert(id.clone(), hex(rgb));
            }
            None => notes.push(format!("{id}'s colour `{colour}` is not #rrggbb")),
        }
    }
    (out, notes)
}

/// What a skin's colours are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Skin {
    /// The preset colours, by preset id as `#rrggbb`.
    pub presets: BTreeMap<String, String>,
    /// A note for each preset the skin leaves alone or draws in its own
    /// ground's colour.
    pub notes: Vec<String>,
    /// Its side panels' ground: the theme's background. `None`, the skin
    /// leaves its windows alone.
    pub background: Option<Rgb>,
    /// Its interface's text, else its links': the theme's seed.
    pub seed: Option<Rgb>,
    /// A stream window's text: the theme's text.
    pub text: Option<Rgb>,
}

/// What an object the skin leaves alone is: black on white.
const LEFT_ALONE: (Rgb, Rgb) = ([0, 0, 0], [0xff, 0xff, 0xff]);

/// The colours of the Wrayth skin `bytes`.
///
/// # Errors
///
/// It is not a compound file, or has no `SkinData`.
pub fn read_skin(bytes: &[u8]) -> Result<Skin, String> {
    let data = skin_data(bytes)?;
    let objects = skin_objects(&data);
    let mut skin = Skin::default();
    for (object, id) in SKIN_PRESETS {
        let Some(&(text, back)) = objects.get(*object) else {
            continue;
        };
        if (text, back) == LEFT_ALONE {
            skin.notes.push(format!("the skin leaves {id} as it is"));
        } else if text == back {
            skin.notes.push(format!(
                "{id} is drawn in its own ground's colour, {}",
                hex(text)
            ));
        } else {
            skin.presets.insert((*id).to_owned(), hex(text));
        }
    }
    let set = |object: &str| {
        objects
            .get(object)
            .copied()
            .filter(|colours| *colours != LEFT_ALONE)
    };
    skin.background = set("LeftPanel")
        .or_else(|| set("PanelBackground"))
        .map(|(_, back)| back);
    skin.text = set("expand").map(|(text, _)| text);
    skin.seed = set("Text")
        .map(|(text, _)| text)
        .or_else(|| skin.presets.get("link").and_then(|link| parse_hex(link)));
    Ok(skin)
}

/// The `SkinData` stream of the compound file `bytes`.
fn skin_data(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes))
        .map_err(|_| "it is not a Wrayth skin".to_owned())?;
    let path = file
        .walk()
        .find(|entry| entry.is_stream() && entry.name().eq_ignore_ascii_case("SkinData"))
        .map(|entry| entry.path().to_owned())
        .ok_or_else(|| "it has no SkinData: not a Wrayth skin".to_owned())?;
    let mut data = Vec::new();
    file.open_stream(&path)
        .and_then(|mut stream| stream.read_to_end(&mut data))
        .map_err(|why| format!("its SkinData does not read: {why}"))?;
    Ok(data)
}

/// Each object in a skin's `data` that has both colours: its text's and its
/// ground's, the first each that follows its name.
fn skin_objects(data: &[u8]) -> BTreeMap<String, (Rgb, Rgb)> {
    let mut named: BTreeMap<String, (Option<Rgb>, Option<Rgb>)> = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut at = 0;
    while at + 4 <= data.len() {
        let Some((name, value, next)) = property(data, at) else {
            at += 1;
            continue;
        };
        at = next;
        let colour = |offset: usize| {
            value
                .get(offset..offset + 3)
                .map(|bgr| [bgr[2], bgr[1], bgr[0]])
        };
        match name.as_str() {
            "m_bstrName" => {
                current = string(value);
                if let Some(object) = &current {
                    named.entry(object.clone()).or_default();
                }
            }
            "m_TextStyle" | "m_BackColor" => {
                let Some(entry) = current.as_ref().and_then(|object| named.get_mut(object)) else {
                    continue;
                };
                if name == "m_TextStyle" && entry.0.is_none() && value.len() >= 12 {
                    entry.0 = colour(8);
                } else if name == "m_BackColor" && entry.1.is_none() && value.len() >= 8 {
                    entry.1 = colour(4);
                }
            }
            _ => {}
        }
    }
    named
        .into_iter()
        .filter_map(|(object, colours)| match colours {
            (Some(text), Some(back)) => Some((object, (text, back))),
            _ => None,
        })
        .collect()
}

/// The property that starts at `at` in `data`, if one does: its name, its
/// value, and where its name ends, which is where the next is looked for
/// (an object's value holds its properties).
fn property(data: &[u8], at: usize) -> Option<(String, &[u8], usize)> {
    let u32_at = |at: usize| {
        data.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let length = u32_at(at)?;
    if !(8..=84).contains(&length) || length % 2 != 0 {
        return None;
    }
    let name_bytes = data.get(at + 4..at + 4 + length)?;
    let (name_bytes, terminator) = name_bytes.split_at(length - 2);
    if terminator != [0, 0] {
        return None;
    }
    let mut name = String::with_capacity(length / 2);
    for pair in name_bytes.chunks_exact(2) {
        let c = char::from(pair[0]);
        if pair[1] != 0 || !(c.is_ascii_alphanumeric() || c == '_') {
            return None;
        }
        name.push(c);
    }
    if !name.starts_with("m_") {
        return None;
    }
    let end = at + 4 + length;
    let size = u32_at(end)?;
    if size > 4096 {
        return None;
    }
    let value = data.get(end + 4..end + 4 + size)?;
    Some((name, value, end))
}

/// A string value: a `u32` byte length and the text in UTF-16.
fn string(value: &[u8]) -> Option<String> {
    let length = value
        .get(..4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)?;
    let units: Vec<u16> = value
        .get(4..4 + length)?
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let text = text.trim_end_matches('\0');
    (!text.is_empty()).then(|| text.to_owned())
}

/// Write the preset colours of `file`, a Wrayth settings file or skin, as a
/// theme over Despana in `folder`, the themes folder; named `name`, or for
/// the file. A theme already there, or a built-in's name, is never written
/// over. The theme's name, and what was done in words for the player.
///
/// # Errors
///
/// Why nothing was written.
pub fn import(folder: &Path, file: &Path, name: Option<&str>) -> Result<(String, String), String> {
    let shown = file.display();
    let bytes = std::fs::read(file).map_err(|why| format!("{shown} cannot be read: {why}."))?;
    let skin = file
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("skn"));
    let read = if skin {
        read_skin(&bytes).map_err(|why| format!("{shown}: {why}."))?
    } else {
        let (presets, notes) = settings_presets(&String::from_utf8_lossy(&bytes));
        Skin {
            presets,
            notes,
            ..Skin::default()
        }
    };
    let (mut pins, more) = pins_from_wrayth(&read.presets);
    let mut notes = read.notes;
    notes.extend(more);
    if pins.is_empty() {
        let mut why = format!(
            "{shown} has no preset colours of its own{}.",
            if skin {
                ""
            } else {
                ": each is the skin's, or it is not a Wrayth settings file"
            }
        );
        if !notes.is_empty() {
            let _ = write!(why, " ({})", notes.join("; "));
        }
        return Err(why);
    }
    let name = name
        .map(str::to_owned)
        .or_else(|| file.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "Say what to call it.".to_owned())?;
    if Themes::built_in().get(&name).is_some() {
        return Err(format!("{name} is built in: import it as another name."));
    }
    let path = folder.join(format!("{}.toml", file_stem(&name)));
    if path.exists() {
        return Err(format!(
            "{} is already there: import it as another name, or take that file away first.",
            path.display()
        ));
    }
    // Its own windows' colours: generated round them, over nothing.
    let (base, recipe, over) = match read.background {
        Some(background) => {
            if let Some(text) = read.text {
                pins.insert(Token::Text, text);
            }
            let over = format!(
                "generated from its background {}{}",
                hex(background),
                read.seed
                    .map(|seed| format!(" and seed {}", hex(seed)))
                    .unwrap_or_default()
            );
            let recipe = RecipeFile {
                background: Some(hex(background)),
                seed: read.seed.map(hex),
                ..RecipeFile::default()
            };
            (None, recipe, over)
        }
        None => (
            Some(Theme::DEFAULT.to_owned()),
            RecipeFile::default(),
            format!("over {}", Theme::DEFAULT),
        ),
    };
    let theme = Theme {
        name: name.clone(),
        base,
        recipe,
        pins,
        shape: ShapeFile::default(),
        kind: TypeFile::default(),
    };
    hydra_session::store::save_bytes(folder, &path, theme.to_toml().as_bytes())
        .map_err(|why| format!("{} was not written: {why}.", path.display()))?;
    let mut said = format!(
        "{name} written to {}: {} colour(s) from {shown}, {over}.",
        path.display(),
        theme.pins.len(),
    );
    if !notes.is_empty() {
        let _ = write!(said, " Left out: {}.", notes.join("; "));
    }
    Ok((name, said))
}

/// One element's attributes, entities decoded.
type Attributes = BTreeMap<String, String>;

/// `xml` with its comments taken out; one never closed runs to the end.
fn uncommented(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find("<!--") {
        out.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at + "<!--".len()..).unwrap_or_default();
        rest = after
            .find("-->")
            .and_then(|end| after.get(end + "-->".len()..))
            .unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// Each element inside the element `<name>` anywhere in `xml`; `None` when
/// there is none.
fn section(xml: &str, name: &str) -> Option<Vec<Attributes>> {
    let opener = format!("<{name}");
    let at = xml.match_indices(&opener).map(|(at, _)| at).find(|&at| {
        xml.get(at + opener.len()..)
            .and_then(|after| after.chars().next())
            .is_some_and(|c| c == '>' || c == '/' || c.is_whitespace())
    })?;
    let (_, closed, body_at) = element(xml, at)?;
    if closed {
        return Some(Vec::new());
    }
    let end = xml.get(body_at..)?.find(&format!("</{name}>"))? + body_at;
    let body = xml.get(body_at..end)?;
    let mut inside = Vec::new();
    let mut from = 0;
    while let Some(next) = body.get(from..).and_then(|rest| rest.find('<')) {
        let (attributes, _, after) = element(body, from + next)?;
        inside.push(attributes);
        from = after;
    }
    Some(inside)
}

/// The element that opens at `at`: its attributes, whether it closes
/// itself, and where it ends. Quotes are honoured, so a `>` inside a value
/// does not end it.
fn element(xml: &str, at: usize) -> Option<(Attributes, bool, usize)> {
    let tag = xml.get(at + 1..)?;
    let after_name = tag
        .char_indices()
        .skip_while(|(_, c)| !c.is_whitespace() && *c != '>' && *c != '/');
    let mut attributes = Attributes::new();
    let (mut key, mut value, mut quote) = (String::new(), String::new(), None);
    let mut closed = false;
    for (offset, c) in after_name {
        match (quote, c) {
            (Some(q), c) if c == q => {
                attributes.insert(
                    std::mem::take(&mut key),
                    decoded(&std::mem::take(&mut value)),
                );
                quote = None;
            }
            (Some(_), c) => value.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, '/') => closed = true,
            (None, '>') => return Some((attributes, closed, at + 1 + offset + 1)),
            (None, '=') => {}
            (None, c) if c.is_whitespace() => closed = false,
            (None, c) => {
                closed = false;
                key.push(c);
            }
        }
    }
    None
}

/// `text` with XML's entities made characters again; one not known is kept
/// as written.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at..).unwrap_or_default();
        let Some(end) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let name = after.get(1..end).unwrap_or_default();
        let character = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| name.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match character {
            Some(character) => out.push(character),
            None => out.push_str(after.get(..=end).unwrap_or_default()),
        }
        rest = after.get(end + 1..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests;
