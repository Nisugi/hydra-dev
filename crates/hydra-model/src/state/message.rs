//! Who said what, and on which channel.
//!
//! The wire is the only authority here, and it turns out to say more than
//! enough.
//!
//! # The markup already carries the channel and the speaker
//!
//! ```text
//! <preset id='speech'><a exist="-10007833" noun="Pukk">Pukk</a> says</preset>, "Have fun!"
//! <preset id="whisper"><a exist="-10807620" noun="Calvix">Calvix</a>
//! whispers,</preset> "See you there"
//! ```
//!
//! Three facts, all structural:
//!
//! | Fact | Where |
//! |---|---|
//! | the channel | the `<preset id=>` |
//! | the speaker | the `exist` link inside it |
//! | the body | the run **after** the preset closes |
//!
//! So this classifier re-tokenizes nothing, which is the reason it is twenty
//! lines rather than a pile of regexes. A text-matching version
//! would have to decide what `says` means in prose, and the corpus shows why
//! that fails: **`<X> whispers a quiet invocation`** and **`<X> whispers
//! arcane incantations`** are *spell-casting emotes*, not speech. They carry
//! no preset, so nothing here mistakes them for messages.
//!
//! MEASURED over 208 recorded sessions: **203 `speech` and 3 `whisper`
//! presets**, and those are the only two preset ids in the corpus.
//!
//! The wire uses **both quoting styles** for the preset's id -- the whisper
//! lines use double quotes -- which `text::attribute` already handles and a
//! hand-rolled scan for single quotes would not.
//!
//! # Verbs are kept, not enumerated
//!
//! The verb phrase is whatever sits between the speaker and the close:
//! `says`, `asks`, `exclaims`, and also `softly`, `squeakily`, `monotonously`,
//! `darkly`. MEASURED: **14 distinct openers over 206 lines**, and the tail is
//! plainly adverbial rather than a closed set. So [`Message::verb`] is the
//! text, and the *channel* — the part that is closed — is the preset.

use hydra_protocol::frame::LinkKind;

use crate::state::lines::ChunkLine;

/// Which channel a message arrived on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    /// Spoken aloud in the room: `<preset id='speech'>`.
    Speech,
    /// Whispered to you: `<preset id='whisper'>`.
    Whisper,
}

impl Channel {
    /// Read a `<preset id=>` value.
    ///
    /// `None` for any other preset: this is **not** a catch-all for styled
    /// text, and treating an unknown preset as speech would invent a message
    /// the game did not send.
    #[must_use]
    pub fn parse(preset: &str) -> Option<Self> {
        Some(match preset.trim() {
            "speech" => Self::Speech,
            "whisper" => Self::Whisper,
            _ => return None,
        })
    }
}

/// Something a character said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Which channel it came on.
    pub channel: Channel,
    /// The speaker's `exist` id, when the line named one.
    ///
    /// **`None` for your own speech**, which the game writes without a link:
    /// `<preset id='speech'>You say</preset>, "..."`. MEASURED: 16 of the 206
    /// carry no speaker link.
    pub speaker_id: Option<String>,
    /// The speaker's name as displayed, when the line named one.
    pub speaker: Option<String>,
    /// Who it was said to, by `exist` id, when the line named someone:
    /// `Speaking to <listener>, <speaker> asks`.
    pub listener_id: Option<String>,
    /// Who it was said to, as displayed.
    pub listener: Option<String>,
    /// What the preset says before the speaker: how, in what tongue, and to
    /// whom -- `Speaking hoarsely to you`, `Speaking in Elven to Saesyra`,
    /// `The ghostly voice of`. `None` when the speaker opens it.
    pub lead: Option<String>,
    /// Said to the character: `Speaking ... to you`.
    pub to_you: bool,
    /// The verb phrase, e.g. `"says"`, `"asks softly"`, `"exclaims"`.
    ///
    /// **Text, not an enum.** MEASURED: 14 distinct openers over 206 lines,
    /// with an adverbial tail that is plainly open. The part that IS closed is
    /// [`Self::channel`].
    pub verb: String,
    /// What was said, without the surrounding quotes.
    pub body: String,
}

/// Read a line as a message, or `None` if it is not one.
///
/// The preset decides. A line with no `speech` or `whisper` preset is not a
/// message however much it looks like one — see the module doc on spell
/// emotes.
#[must_use]
pub fn classify(line: &ChunkLine) -> Option<Message> {
    let channel = line
        .runs
        .runs
        .iter()
        .find_map(|run| run.style.preset.as_deref().and_then(Channel::parse))?;

    // Who is named inside the preset, in order. Outside it, a link belongs
    // to the BODY -- `says, "Here are your winnings, <a exist=...>Ryeka</a>"`
    // names someone in what was said, not who said it.
    let runs = &line.runs.runs;
    let named: Vec<(usize, String, String)> = runs
        .iter()
        .enumerate()
        .filter(|(_, run)| run.style.preset.is_some())
        .filter_map(|(at, run)| match run.object().map(|link| &link.kind) {
            Some(LinkKind::Exist { id, .. }) => Some((at, id.clone(), run.text.clone())),
            _ => None,
        })
        .collect();
    let in_preset = |at: usize| runs.get(at).is_some_and(|run| run.style.preset.is_some());
    let first = (0..runs.len()).find(|at| in_preset(*at))?;
    let last = (0..runs.len()).rev().find(|at| in_preset(*at))?;
    // The character's own speech opens with `You`, and links its verb to
    // the `say` command: that link names nobody.
    let own = runs
        .iter()
        .take_while(|run| run.style.preset.is_some() && run.object().is_none())
        .map(|run| run.text.as_str())
        .collect::<String>()
        .trim()
        == "You";
    // Nobody named inside, and not the character's own: the one named just
    // before the preset speaks -- `The <meddler> <preset>replies</preset>`.
    // Named by a pronoun -- `She adds` -- it is the noun behind it.
    let before = runs[..first]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(at, run)| match run.object().map(|link| &link.kind) {
            Some(LinkKind::Exist { id, noun }) => {
                let name = if is_pronoun(&run.text) {
                    noun.clone()
                } else {
                    run.text.clone()
                };
                Some((at, id.clone(), name))
            }
            _ => None,
        });
    // The speaker is named last, just before the verb: `Speaking to
    // <listener>, <speaker> asks`. Anyone named before them is spoken to.
    let (speaker, listener) = match &named[..] {
        _ if own => (None, None),
        [] => (before.as_ref(), None),
        [only] => (Some(only), None),
        [first, .., last] => (Some(last), Some(first)),
    };

    // The lead is what the preset holds before the speaker, the verb what it
    // holds after; the body is what follows the preset.
    let inside = speaker.map(|(at, ..)| *at).filter(|at| in_preset(*at));
    let mut lead = String::new();
    let mut verb = String::new();
    for (at, run) in runs.iter().enumerate().filter(|(at, _)| in_preset(*at)) {
        match inside {
            Some(speaker) if at < speaker => lead.push_str(&run.text),
            Some(speaker) if at == speaker => {}
            _ => verb.push_str(&run.text),
        }
    }
    let body: String = runs[last + 1..]
        .iter()
        .map(|run| run.text.as_str())
        .collect();
    let lead = lead.trim().trim_end_matches(',').trim().to_owned();
    let to_you = lead.ends_with(" to you") || lead.contains(" to you ");

    Some(Message {
        channel,
        speaker_id: speaker.map(|(_, id, _)| id.clone()),
        speaker: speaker.map(|(_, _, name)| name.trim_end_matches("'s").to_owned()),
        listener_id: listener.map(|(_, id, _)| id.clone()),
        listener: listener.map(|(_, _, name)| name.clone()),
        lead: (!lead.is_empty()).then_some(lead),
        to_you,
        verb: verb.trim().trim_end_matches(',').trim().to_owned(),
        body: unquote(&body),
    })
}

/// The quoted parts of a body, without their quotes, joined: what the game
/// says between and after them -- *and shows you a service menu*, *She
/// scribbles in her order book* -- is not taken as said. A body with no
/// quote at all is kept whole.
///
/// The wire writes `, "Have fun!"` after a `speech` preset and `"See you
/// there"` after a `whisper` one — MEASURED, 193 of 206 begin `, ` and the
/// rest go straight into the quote. Both forms give the same body.
fn unquote(body: &str) -> String {
    let trimmed = body.trim().trim_start_matches(',').trim();
    if !trimmed.starts_with('"') {
        return trimmed.to_owned();
    }
    // Between the 1st and 2nd quotes, the 3rd and 4th, and so on; a last
    // quote never closed runs to the end.
    trimmed
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a speaker's link text is a pronoun, not a name.
fn is_pronoun(text: &str) -> bool {
    ["he", "she", "it", "they"]
        .iter()
        .any(|pronoun| text.trim().eq_ignore_ascii_case(pronoun))
}

/// The most recent messages, oldest first.
///
/// **Bounded**, for the reason `Chunk` is: a session that runs for hours in a
/// busy town would otherwise grow without limit, and the oldest message is
/// the one least worth keeping.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Messages {
    /// A `Ring` (`state/ring.rs`), so the drop at the cap does not shift
    /// the other 199.
    recent: super::ring::Ring<Message>,
}

/// How many messages are retained.
///
/// The same order as `MAX_CHUNK_LINES`, and chosen for the same reason: enough
/// that a consumer reacting a few lines later still sees it, few enough that
/// nothing accumulates.
pub const MAX_MESSAGES: usize = 200;

impl Messages {
    /// Record one, dropping the oldest at the cap.
    pub fn push(&mut self, message: Message) {
        self.recent.push(message, MAX_MESSAGES);
    }

    /// Every message held, oldest first.
    #[must_use]
    pub fn all(&self) -> &[Message] {
        self.recent.as_slice()
    }

    /// The most recent message on a channel.
    #[must_use]
    pub fn last_on(&self, channel: Channel) -> Option<&Message> {
        self.all().iter().rev().find(|m| m.channel == channel)
    }

    /// Everything one speaker has said, oldest first.
    pub fn from_speaker(&self, id: &str) -> impl Iterator<Item = &Message> {
        self.all()
            .iter()
            .filter(move |m| m.speaker_id.as_deref() == Some(id))
    }

    /// Whether anything has been heard.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.recent.is_empty()
    }

    /// Forget everything.
    pub fn clear(&mut self) {
        self.recent.clear();
    }
}
