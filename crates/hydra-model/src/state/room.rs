//! The room the character is in.
//!
//! # The room is several independent feeds
//!
//! `<compDef>` is the snapshot on arrival and `<component>` the live update,
//! the same ids and the same body shape; the parser gives both as
//! [`Frame::Component`](hydra_protocol::Frame::Component). Each id replaces
//! only its own entry: creatures and players come and go one update at a time,
//! and an empty body ("nobody here") is a real update. So the room keeps each
//! component's body as it came, beside the typed lists read from it.
//!
//! # Creatures are the bold entries of `room objs`
//!
//! There is no separate creature feed: `<pushBold/>` is the only thing that
//! tells a creature from an object in `room objs`.
//!
//! # Where the character is, not what it saw
//!
//! Only the window feed (`<nav>`, `<streamWindow id='room'>`, the room
//! components) moves the room. The story window's styled room text is what
//! the character saw, and abilities that look into another room send it
//! without the window feed; reading it here would move the character
//! wherever it looked.

use std::collections::BTreeMap;

use hydra_protocol::RoomMeta;
use hydra_protocol::frame::LinkKind;
use hydra_protocol::runs::{Run, Runs};

/// One thing in the room a command can name: a creature, an object or a
/// player, from one `<a exist= noun=>` link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomItem {
    /// `exist=`, verbatim. Negative for fixtures and players, so not a number.
    pub id: String,
    /// `noun=`: what a command targets it by.
    pub noun: String,
    /// The link's text, e.g. `gaunt masked artificer`.
    pub text: String,
    /// The line's prose before the link, trimmed: `a`, `an`, `some`. Read
    /// for a container's one-item lines; a room listing names many things on
    /// one line, so there the prose between links belongs to neither and this
    /// is `None`.
    pub before: Option<String>,
    /// The line's prose after the link, trimmed: `scuffed at the corners`,
    /// `is closed.`. The game's words, not parsed into cases. As
    /// [`Self::before`], read for container lines only.
    pub after: Option<String>,
    /// What the room says this player is doing: `hiding`, `sitting`, `dead`.
    /// Read for `room players` only; `None` when the room said nothing more.
    pub status: Option<PlayerStatus>,
}

/// What a player in the room is doing, as the room put it. The game's words,
/// joined with a space; not a closed set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerStatus(String);

impl PlayerStatus {
    /// The status as stated, e.g. `hiding`, `lying down`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Is this player hiding? A hiding group member is named in the roster,
    /// unlike a hiding stranger.
    #[must_use]
    pub fn is_hiding(&self) -> bool {
        self.0.split_whitespace().any(|word| word == "hiding")
    }
}

impl std::fmt::Display for PlayerStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The room the character is in, as the wire stated it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Room {
    /// `<nav rm=>`: the game's own id.
    pub id: Option<String>,
    /// `<streamWindow id='room' subtitle=>`, less its leading ` - `. Kept as
    /// the wire states it, with ` - 7503251` after it when the player shows
    /// room numbers. Arrives after `<nav>`, so `None` for a moment each move.
    pub title: Option<String>,
    /// `room desc`. Also in [`Self::component`].
    pub description: Option<Runs>,
    /// `<compass>`: direction tokens.
    ///
    /// Three states: `None` is not told yet; `Some(vec![])` is told there are
    /// no cardinal exits, which is real twice over -- a room left only by a
    /// door or portal, and a room with no way out at all.
    pub exits: Option<Vec<String>>,
    /// The bold entries of `room objs`.
    pub creatures: Vec<RoomItem>,
    /// The other entries of `room objs`: items and fixtures.
    pub objects: Vec<RoomItem>,
    /// The entries of `room players`.
    pub players: Vec<RoomItem>,
    /// `<roommeta>`: the room's environment, as the game's own codes.
    pub meta: Option<RoomMeta>,
    /// Each component's body as it came, by id. Private, so that one never
    /// sent reads as absent through [`Self::component`], not as empty.
    components: BTreeMap<String, Runs>,
}

impl Room {
    /// One component's body, if the game has sent it. `None` is never told;
    /// an empty body is told, and empty.
    #[must_use]
    pub fn component(&self, id: &str) -> Option<&Runs> {
        self.components.get(id)
    }

    /// Every component the game has sent for this room, in id order.
    pub fn components(&self) -> impl Iterator<Item = (&str, &Runs)> {
        self.components.iter().map(|(id, body)| (id.as_str(), body))
    }

    /// Whether the game has said who is in the room. An empty
    /// [`Self::players`] is both "nobody" and "not told"; this tells them apart.
    #[must_use]
    pub fn saw_players(&self) -> bool {
        self.components.contains_key("room players")
    }

    /// Forget who and what is here, keeping the place: for a reconnect.
    ///
    /// The id, name, description, exits and environment describe somewhere
    /// that cannot have changed while the character was out of the world.
    /// The roster is the opposite: creatures wander and players come and go
    /// whether or not we watch, and each entry is an id a command could
    /// target. The raw bodies of the roster components go too, so
    /// [`Self::saw_players`] answers "not told" rather than "nobody here".
    pub(super) fn forget_contents(&mut self) {
        self.creatures.clear();
        self.objects.clear();
        self.players.clear();
        self.components.retain(|key, _| {
            !matches!(
                key.as_str(),
                "room objs" | "room players" | "room creatures"
            )
        });
    }

    /// `<nav>`: an arrival, unless it names the room already here.
    ///
    /// A new room forgets everything about the last one: its creatures above
    /// all, which a command must never be aimed at from the next room.
    ///
    /// The login burst re-declares the room the character stands in, with no
    /// compass after it, so the same id keeps what is known. Only a stated id
    /// can be the same: two id-less arrivals are two rooms as far as anything
    /// here can tell.
    ///
    /// `true` when it was an arrival.
    pub(super) fn arrive(&mut self, id: Option<&str>) -> bool {
        let same_room = id.is_some() && id == self.id.as_deref();
        if !same_room {
            // The login tells the room's `<roommeta>` before its first
            // `<nav>`: a first arrival is told of the room already stood in.
            let meta = self.id.is_none().then(|| self.meta.take()).flatten();
            *self = Self {
                id: id.map(str::to_owned),
                meta,
                ..Self::default()
            };
        }
        !same_room
    }

    /// `<streamWindow>`: the `room` window's subtitle names the room. Only
    /// that window's: `main` carries the same text as its own caption, and
    /// other windows' subtitles are about themselves.
    pub(super) fn name(&mut self, window: &str, subtitle: Option<&str>) {
        if window == "room"
            && let Some(subtitle) = subtitle
        {
            let name = subtitle.strip_prefix(" - ").unwrap_or(subtitle);
            self.title = Some(name.to_owned());
        }
    }

    /// One component body: it replaces its own entry and touches no other.
    pub(super) fn apply_component(&mut self, id: &str, body: &Runs) {
        match id {
            "room desc" => self.description = Some(body.clone()),
            "room objs" => {
                self.creatures = items(body, true, false);
                self.objects = items(body, false, false);
            }
            "room players" => self.players = items(body, false, true),
            _ => {}
        }
        self.components.insert(id.to_owned(), body.clone());
    }
}

/// The linked things in a body, bold or not, each once.
///
/// A link the game styles in parts (a preset or a bold change inside the
/// `<a>`) arrives as several runs that each carry it; adjacent runs naming
/// the same object are one occurrence, its text the last run's, a creature
/// when bold appears anywhere in it. Only `<a exist=>` links are things: a
/// `<d>` is a command, which keeps `room exits`' directions out of the list.
///
/// `with_status` reads a player's status from the prose after the link. Only
/// `room players` asks: for objects it would give a disk a player's `hiding`.
fn items(body: &Runs, bold: bool, with_status: bool) -> Vec<RoomItem> {
    let runs = &body.runs;
    let mut occurrences: Vec<(usize, usize)> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let Some(id) = exist_id(run) else {
            continue;
        };
        match occurrences.last_mut() {
            Some((_, last)) if *last + 1 == index && exist_id(&runs[*last]) == Some(id) => {
                *last = index;
            }
            _ => occurrences.push((index, index)),
        }
    }
    occurrences
        .into_iter()
        .filter(|&(first, last)| {
            runs[first..=last]
                .iter()
                .any(|run| run.style.bold_depth > 0)
                == bold
        })
        .filter_map(|(_, last)| {
            let link = runs[last].link.as_ref()?;
            let LinkKind::Exist { id, noun } = &link.kind else {
                return None;
            };
            let status = if with_status {
                runs.get(last + 1)
                    .filter(|next| next.link.is_none())
                    .and_then(|next| parse_status(&next.text))
            } else {
                None
            };
            Some(RoomItem {
                id: id.clone(),
                noun: noun.clone(),
                text: link.text.clone(),
                before: None,
                after: None,
                status,
            })
        })
        .collect()
}

/// The object a run's link names, when it names one.
fn exist_id(run: &Run) -> Option<&str> {
    match &run.link.as_ref()?.kind {
        LinkKind::Exist { id, .. } => Some(id.as_str()),
        _ => None,
    }
}

/// A status clause in the prose after a player's link.
///
/// Two forms: ` who is hiding,` / ` who appears dead.`, and ` (hiding)`, which
/// may come twice and is joined with a space.
/// An ordinary separator (`, `, ` and `, `.`) is no status.
fn parse_status(text: &str) -> Option<PlayerStatus> {
    if let Some(rest) = text
        .strip_prefix(" who is ")
        .or_else(|| text.strip_prefix(" who appears "))
    {
        let status: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect();
        let status = status.trim();
        if !status.is_empty() {
            return Some(PlayerStatus(status.to_owned()));
        }
    }

    let mut parts: Vec<&str> = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let inner = rest[open + 1..open + close].trim();
        if !inner.is_empty() && inner.chars().all(|c| c.is_alphanumeric() || c == ' ') {
            parts.push(inner);
        }
        rest = &rest[open + close + 1..];
    }
    if parts.is_empty() {
        None
    } else {
        Some(PlayerStatus(parts.join(" ")))
    }
}
