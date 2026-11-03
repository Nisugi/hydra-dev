//! What crosses the page's socket, as JSON: each message an object whose
//! `t` names it.
//!
//! The page draws and sends; it decides nothing about the game. A run comes
//! with the theme colour it is drawn in already chosen ([`run_token`]), by
//! the token's name, which the page has as a CSS variable; the theme's
//! colours come in their own message, so a theme worn again recolours what
//! is drawn without sending it again. Game text is text: the page sets it as
//! text, never as markup.

use std::collections::BTreeMap;

use hydra_board::targets::TargetsLook;
use hydra_model::state::hands::Hand;
use hydra_model::{GameState, RoomItem};
use hydra_session::{NoticeKind, Snapshot, State};
use hydra_ui::theme::{Palette, Token};
use hydra_ui::{MenuGroup, PlayView, RunLink, Shown, StyledRun, run_token};
use serde::{Deserialize, Serialize};

/// What the page says.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum In {
    /// The pairing, said first: nothing else is answered before it.
    Hello {
        /// The pairing, as the address carried it.
        pairing: String,
    },
    /// Show the hub.
    Hub,
    /// Show the character seated as `id`.
    Attach {
        /// Its session's number.
        id: u32,
    },
    /// Send `line` on the character shown, as typed.
    Send {
        /// What was typed.
        line: String,
    },
    /// Text copied from the story shown, kept for `.note clip`.
    Clip {
        /// What was copied, as the page read it.
        text: String,
    },
    /// A link tapped in what the character shown sees.
    Link {
        /// What the link does.
        link: RunLink,
    },
    /// An entry of the object menu shown, chosen: its command.
    Choose {
        /// What the entry sends.
        command: String,
    },
    /// List the characters an account has on a game: the login form,
    /// answered only for a page on the device Hydra runs on.
    Characters {
        /// The account.
        account: String,
        /// Its password.
        password: Secret,
        /// The game's code: `GS3` is Prime.
        game: String,
        /// Keep the password on this device once the service has proved it.
        remember: bool,
    },
    /// Log one of an account's characters in: the login form, answered only
    /// for a page on the device Hydra runs on.
    Login {
        /// The account.
        account: String,
        /// Its password.
        password: Secret,
        /// The game's code.
        game: String,
        /// The character, by name.
        character: String,
        /// Keep the password on this device once the login is proven.
        remember: bool,
    },
    /// Start a roster character by its name, with its kept password.
    Launch {
        /// The name the hub offered it by.
        name: String,
    },
    /// Start a team by its name: each of its characters not playing.
    LaunchTeam {
        /// The team's name.
        name: String,
    },
    /// Start a character whose connection ended, again.
    Reconnect {
        /// Its session's number.
        id: u32,
    },
    /// Take a character off the table: it quits.
    Remove {
        /// Its session's number.
        id: u32,
    },
    /// The streams the page shows, by id: their lines are sent from now.
    Streams {
        /// The streams' ids: `thoughts`, `familiar`.
        ids: Vec<String>,
    },
    /// A slice of the touch wheel fired: its command is read from the
    /// character's files and sent.
    Wheel {
        /// The wheel, as Hydra named it.
        wheel: String,
        /// Each folder's place, then the slice's.
        path: Vec<usize>,
    },
    /// A hotbar's button pressed: what it sends now is read from the
    /// character's hotbars and sent.
    Hotbar {
        /// The bar's name.
        bar: String,
        /// The button's id.
        button: String,
    },
    /// A button of the page's own pressed, or a slice of its own wheel:
    /// what it sends, each line sent as typed; never a hotbar press.
    Button {
        /// The command the page keeps for it, lines apart by `\r` or `\n`.
        command: String,
    },
    /// Wear `name`, one of Hydra's themes, on this page alone; none, wear
    /// what the window wears.
    Theme {
        /// The theme's name.
        #[serde(default)]
        name: Option<String>,
    },
    /// Read or keep the layout a character uses, as an HTTP request would:
    /// `GET`, or `PUT` with the layout kept in `body`; or `SHARE` it, take
    /// an `OWN` copy of the shared one, or go back to the `SHARED` one
    /// (`crate::layout`).
    Layout {
        /// The page's number for the request, which the answer carries.
        ask: u32,
        /// `GET`, `PUT`, `SHARE`, `OWN` or `SHARED`.
        method: String,
        /// What a `PUT` keeps.
        #[serde(default)]
        body: Option<String>,
        /// The character it is for, `GAME:Name`; none, the character shown.
        #[serde(default)]
        character: Option<String>,
    },
    /// The page's highlights editor opened or closed: while it is open the
    /// highlights are sent, and again whenever they change.
    Highlights {
        /// Opened.
        open: bool,
    },
    /// Keep a highlight as the page's form says, in place of the one called
    /// `was` when it was one.
    HighlightSave {
        /// The name it had; none, a new one.
        #[serde(default)]
        was: Option<String>,
        /// Its name.
        name: String,
        /// What the page edits of it.
        form: Box<crate::highlights::Form>,
    },
    /// Switch the highlight or category called `name` on or off.
    HighlightSwitch {
        /// The highlight's or the category's name.
        name: String,
        /// On.
        on: bool,
    },
    /// Take the highlight called `name` away.
    HighlightRemove {
        /// Its name.
        name: String,
    },
    /// The highlights file as this computer keeps it, asked for: answered
    /// with [`Out::HighlightsText`].
    HighlightsText,
    /// A phone's highlights merged into this computer's: each kept by
    /// name, the rest added, none taken away.
    HighlightsMerge {
        /// The file's text, TOML.
        text: String,
    },
    /// What this computer keeps as the phone's `kind` -- its buttons, its
    /// wheel, its layout -- asked for: answered with [`Out::Phone`].
    PhoneGet {
        /// `buttons`, `wheel` or `ui`.
        kind: String,
    },
    /// The app pairs this phone for push to phone: its device token from
    /// Apple, whether it is a build run from Xcode, its name, and a sealing
    /// key it made (32 bytes, base64). Answered with [`Out::PushPaired`].
    PushPair {
        /// The device token, hex.
        device: String,
        /// Apple's sandbox.
        #[serde(default)]
        sandbox: bool,
        /// What the phone calls itself.
        name: String,
        /// The sealing key.
        key: String,
    },
    /// The app no longer wants pushes on this phone.
    PushForget {
        /// The device token, hex.
        device: String,
    },
    /// The phone's `kind` copied to this computer, as the page keeps it.
    PhonePut {
        /// `buttons`, `wheel` or `ui`.
        kind: String,
        /// The file's text, JSON.
        text: String,
    },
    /// The page's inventory opened or closed: while it is open, the shown
    /// character's inventory is sent, and again whenever it changes.
    Inventory {
        /// Opened.
        open: bool,
    },
    /// An act from an item's menu: what it sends is made by Hydra, and
    /// only when the menu offers it.
    InventoryAct {
        /// The item's id.
        id: String,
        /// The act's name: `inspect`, `look`, `right`, `left`, `drop`,
        /// `wear`, `open`, `close`.
        act: String,
    },
    /// Ask the game for the whole inventory again.
    InventoryRefresh,
    /// The page's tasks opened or closed: while they are open, the shown
    /// character's bounty and objectives are sent, and again whenever they
    /// change.
    Tasks {
        /// Opened.
        open: bool,
    },
    /// The page's skill trainer opened or closed: while it is open, the
    /// shown character's trainer is sent, and again whenever it changes.
    Trainer {
        /// Opened.
        open: bool,
    },
    /// The page's notes opened or closed: while they are open, every note
    /// is sent, and again whenever one changes.
    Notes {
        /// Opened.
        open: bool,
    },
    /// A note made, empty, under the character shown.
    NoteNew {
        /// Its name, one word.
        name: String,
    },
    /// A note's words, as the page edited them.
    NoteWrite {
        /// Its writer's key, as the note was sent.
        who: String,
        /// Its name.
        name: String,
        /// Its words now.
        text: String,
    },
    /// A note taken out.
    NoteForget {
        /// Its writer's key, as the note was sent.
        who: String,
        /// Its name.
        name: String,
    },
    /// A goal on the shown character's trainer stepped `times` ranks.
    TrainerStep {
        /// The skill's id.
        id: u32,
        /// Up rather than down.
        up: bool,
        /// How many ranks.
        times: u32,
    },
    /// Every goal on the trainer back to the ranks it has.
    TrainerReset,
    /// The trainer's goals applied on play.net.
    TrainerApply,
    /// A goal profile loaded into the trainer, the goals now saved under
    /// its name, or it deleted: `act` is `load`, `save` or `delete`.
    TrainerProfile {
        /// What to do with it.
        act: String,
        /// The profile's name.
        name: String,
    },
}

/// A password the page typed, which says it is hidden when printed.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

/// What the page is told.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Out {
    /// The pairing was right: the page is answered from now. `login`:
    /// whether it may log a character in, which a page on the device Hydra
    /// runs on may.
    Welcome {
        /// The login form is answered.
        login: bool,
    },
    /// The pairing was wrong, or never said: the socket closes.
    Refused {
        /// Why, for the page to say.
        why: String,
    },
    /// The character's hotbars, each button as it looks now; and why a
    /// file of them does not read, when one does not.
    Hotbars {
        /// The bars, in the files' order.
        bars: Vec<BarOut>,
        /// What is wrong with the files.
        problems: Vec<String>,
    },
    /// The themes a page can wear, by name.
    Themes {
        /// Every theme: the built-in ones, then the themes folder's.
        names: Vec<String>,
    },
    /// The colours the page wears, by token name, `#rrggbb`: the window's,
    /// or the theme the page chose.
    Theme {
        /// Every token's colour.
        colors: BTreeMap<String, String>,
        /// The colours the theme gives lines by their names, each name as
        /// a run carries it ([`css_name`]).
        names: BTreeMap<String, String>,
        /// Each prompt character's look ([`prompt_looks`]).
        prompt: BTreeMap<String, BTreeMap<&'static str, String>>,
    },
    /// The hub: every character seated, and those that can be started.
    Hub(HubOut),
    /// The character the page asked for is shown.
    Attached {
        /// Its session's number.
        id: u32,
        /// Its name.
        name: String,
        /// Its game's code.
        game: String,
        /// The streams read alongside the story, which the page offers a
        /// chip for and can keep out of the story.
        streams: Vec<StreamOut>,
        /// How many of the story's lines the page keeps.
        story_lines: usize,
        /// How many of each stream's lines the page keeps.
        stream_lines: usize,
    },
    /// The character shown is no longer on the table.
    Detached {
        /// Why, for the page to say.
        why: String,
    },
    /// The story's lines from line `from` on: the page keeps the lines it
    /// has before `from`, and puts these after them. A `from` past what it
    /// has means lines were lost between.
    Lines {
        /// The first line's number in the story.
        from: u64,
        /// The lines.
        lines: Vec<Line>,
    },
    /// What the play page shows beside the story.
    View(Box<View>),
    /// An object's menu, as the game answered it.
    Menu {
        /// What was tapped.
        noun: String,
        /// Its entries, in groups.
        groups: Vec<MenuGroupOut>,
    },
    /// A link the game sent for something the page asked -- the skill
    /// manager, for `goals web` -- offered for a tap, as a page cannot open
    /// one itself unasked.
    Offer {
        /// What the link is, for the page to say.
        text: String,
        /// The link, play.net's.
        url: String,
    },
    /// Hydra's answer to something the page asked.
    Said {
        /// The answer.
        text: String,
    },
    /// The character's touch wheel, without its commands; none when its
    /// controller files have no wheel.
    Wheel {
        /// The wheel.
        wheel: Option<hydra_board::TouchWheel>,
    },
    /// The shown character's banners, a highlight's alerts, as they float
    /// over the page: sent again when one comes or goes, or the *Banners*
    /// page changes.
    Banners {
        /// The banners, oldest first.
        banners: Vec<BannerOut>,
        /// Where across: `left`, `centre` or `right`.
        across: &'static str,
        /// Where down: `top`, `middle` or `bottom`.
        down: &'static str,
        /// Its width, a share of the page's.
        width: f32,
        /// How solid it is.
        opacity: f32,
        /// Its ground, `#rrggbb`; none, the theme's warning colour.
        ground: Option<String>,
        /// Its words' colour, `#rrggbb`; none, what reads on its ground.
        text: Option<String>,
    },
    /// A stream's lines from line `from` on, as [`Out::Lines`] are.
    Stream {
        /// The stream.
        id: String,
        /// The first line's number in the stream.
        from: u64,
        /// The lines.
        lines: Vec<Line>,
    },
    /// The answer to a layout request, as an HTTP answer would be.
    Layout {
        /// The request's number.
        ask: u32,
        /// `200`, `404` for none kept, `412` for a newer one kept (in
        /// `body`), `400` or `413` for one refused, `500` for one that could
        /// not be read or written.
        status: u16,
        /// The layout kept, when there is one to say.
        body: Option<String>,
        /// Whether the character uses the layout every character shares.
        shared: bool,
    },
    /// Every highlight, for the page's editor.
    Highlights {
        /// The categories, by name.
        categories: Vec<crate::highlights::CategoryOut>,
        /// The highlights, by name.
        rules: Vec<crate::highlights::RuleOut>,
        /// The sounds a highlight can play, by file name.
        sounds: Vec<String>,
    },
    /// The injury doll's body, once a character is shown.
    Doll(Box<crate::injuries::DollOut>),
    /// The shown character's inventory, while the page's is open.
    Inventory(Box<crate::inventory::InventoryOut>),
    /// The shown character's bounty and objectives, while the page's tasks
    /// are open.
    Tasks(Box<crate::tasks::TasksOut>),
    /// The shown character's skill trainer, while the page's is open.
    Trainer(Box<crate::trainer::TrainerOut>),
    /// Every note, while the page's notes are open.
    Notes(Box<crate::notes::NotesOut>),
    /// The highlights file as this computer keeps it, and when it last
    /// changed, seconds since the epoch.
    HighlightsText {
        /// The file's text.
        text: String,
        /// When it last changed, seconds since the epoch; none, never.
        changed: Option<u64>,
    },
    /// What this computer keeps as the phone's `kind`, and when it last
    /// changed, seconds since the epoch; nothing, with none kept.
    Phone {
        /// Which of the phone's files: `buttons`, `wheel` or `ui`.
        kind: String,
        /// The file's text; none, with none kept.
        text: Option<String>,
        /// When it last changed, seconds since the epoch; none, with none kept.
        changed: Option<u64>,
    },
    /// The phone is paired for push: the id this desktop is known by,
    /// which each alert names for the tap to open.
    PushPaired {
        /// This desktop's id.
        desktop: String,
    },
    /// What a change the page asked of the highlights did.
    Highlighted {
        /// It was made.
        done: bool,
        /// What was done, or why not.
        text: String,
        /// The highlight kept, by its name, when one was saved.
        kept: Option<String>,
    },
}

/// The hub, as the page shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct HubOut {
    /// Every character seated, in the order seated.
    pub cards: Vec<Card>,
    /// The roster's characters that can be started, by the names they are
    /// started by, not running.
    pub offered: Vec<String>,
    /// The teams kept, each started with one tap.
    pub teams: Vec<TeamOut>,
    /// The binary's last answer, while the hub shows it.
    pub said: Option<String>,
    /// The characters the last account logged in to has, for the login
    /// form; sent only to a page on the device Hydra runs on.
    pub listing: Option<ListingOut>,
}

/// An account's characters on one game, as the login service listed them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListingOut {
    /// The account.
    pub account: String,
    /// The game's code.
    pub game: String,
    /// The characters, by name, in the service's order.
    pub characters: Vec<String>,
}

/// A team, as the page's hub shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TeamOut {
    /// Its name, which starts it.
    pub name: String,
    /// Its characters, by name.
    pub members: Vec<String>,
}

/// One character on the hub.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Card {
    /// Its session's number.
    pub id: u32,
    /// Its name.
    pub name: String,
    /// Its game's code.
    pub game: String,
    /// How it is connected, as the hub says it.
    pub state: &'static str,
    /// The colour that is said in.
    pub state_token: &'static str,
    /// Whether it has ended: it can be reconnected or removed.
    pub closed: bool,
    /// Its four gauges.
    pub vitals: Vec<Gauge>,
    /// The room it is in.
    pub room: Option<String>,
}

/// One gauge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Gauge {
    /// What it is called.
    pub label: &'static str,
    /// Its colour's token.
    pub token: &'static str,
    /// How full, out of 100; `None` before the game has said.
    pub percent: Option<u32>,
    /// The amount, when the game states it.
    pub current: Option<i32>,
    /// The most, when the game states it.
    pub max: Option<i32>,
}

/// What the play page shows beside the story.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    /// How it is connected.
    pub state: &'static str,
    /// The colour that is said in.
    pub state_token: &'static str,
    /// Health, mana, stamina and spirit.
    pub vitals: Vec<Gauge>,
    /// Seconds of roundtime left.
    pub roundtime: Option<u32>,
    /// Seconds of cast roundtime left.
    pub casttime: Option<u32>,
    /// What the left hand holds; `None` before the game has said.
    pub left: Option<Vec<Run>>,
    /// What the right hand holds.
    pub right: Option<Vec<Run>>,
    /// The spell prepared.
    pub prepared: Option<String>,
    /// The room.
    pub room: RoomOut,
    /// The effects the game lists, by list.
    pub effects: Vec<EffectList>,
    /// The conditions on now, by the game's names for them: `stunned`,
    /// `hidden`, `kneeling`.
    pub conditions: Vec<String>,
    /// Each part that shows a wound or a scar, in the doll's order.
    pub injuries: Vec<crate::injuries::InjuryOut>,
    /// The spells the game lists for the character, in its order.
    pub spells: Vec<SpellOut>,
    /// The Ebon Gate merchants at work, newest first.
    pub merchants: Vec<MerchantOut>,
    /// The targets in the room, as the window's Targets widget shows them.
    pub targets: TargetsOut,
    /// The effect chips, as the window's Chip widgets show them, each
    /// gathered over the effects now.
    pub chips: Vec<ChipOut>,
}

/// One effect chip: what it says and lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChipOut {
    /// What the player calls it.
    pub name: String,
    /// The mark before the words.
    pub mark: String,
    /// Its colour, `#rrggbb`; none, the theme's accent.
    pub color: Option<String>,
    /// The words beside the mark.
    pub words: String,
    /// `plain`, `warn` or `critical`, by its own seconds.
    pub level: &'static str,
    /// Whether it is drawn: hidden with nothing up, unless shown at zero.
    pub shown: bool,
    /// What it gathered, the ones up first, soonest first.
    pub rows: Vec<ChipRowOut>,
}

/// One effect a chip gathered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChipRowOut {
    /// As the game shows it, or the timer's name.
    pub name: String,
    /// The list it came from, as the game names it; `Timers`, `Missing`.
    pub list: String,
    /// Seconds left; none for one with no end.
    pub left: Option<u32>,
    /// Up now; a named effect not up is listed down.
    pub up: bool,
}

/// The Targets panel: the creatures to fight, and the look the window's
/// Targets widget was given, which the panel follows.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct TargetsOut {
    /// What the player chose for the window's Targets widget.
    pub look: TargetsLook,
    /// The game has said what is in the room.
    pub known: bool,
    /// Each target, in the game's order.
    pub targets: Vec<TargetOut>,
    /// How many appendages (arms, claws, tentacles) were left out.
    pub arms: usize,
}

/// One target on the panel.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TargetOut {
    /// Its name as the room's line says it, a link to it, in the targeted
    /// colour when targeted, the boss colour for a boss.
    pub name: Run,
    /// Its name without its article.
    pub bare: String,
    /// Its noun.
    pub noun: String,
    /// The one targeted now.
    pub current: bool,
    /// Its statuses, the most important first and no more than the look
    /// shows, each as the look says it and in its colour.
    pub statuses: Vec<Run>,
    /// Its health, 0-100, when the game states it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<u32>,
    /// What the bestiary says of it, when it knows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// An Ebon Gate merchant at work.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MerchantOut {
    /// Who.
    pub name: String,
    /// Where they work, in the game's words.
    pub room: Option<String>,
    /// A word the game last used of them that is not known: shown beside
    /// the name.
    pub status: Option<String>,
    /// Seconds they stay; `None` before the game's clock is known.
    pub left: Option<u32>,
    /// Their announcement, its links taps.
    pub announcement: Vec<Run>,
    /// What a word not known came with, when it is not the announcement
    /// again.
    pub said: Vec<Run>,
    /// Their rules, folded on the page.
    pub rules: Vec<Run>,
}

/// A spell the game lists for the character.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpellOut {
    /// Its number.
    pub number: u32,
    /// Its name, the game's link to it.
    pub name: Run,
    /// Its circle, which the list is headed by.
    pub circle: Option<String>,
}

/// One of the game's effect lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EffectList {
    /// The list, as the game names it: `Active Spells`, `Buffs`,
    /// `Debuffs`, `Cooldowns`.
    pub list: &'static str,
    /// Its effects, the soonest to end first.
    pub effects: Vec<EffectOut>,
}

/// One effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EffectOut {
    /// As the game shows it.
    pub text: String,
    /// Seconds left; `None` for one with no end, or not yet timed.
    pub left: Option<u32>,
    /// How full its bar is, out of 100.
    pub percent: u32,
}

/// The game's effect lists, in the order a page shows them.
pub const EFFECT_LISTS: [&str; 4] = ["Active Spells", "Buffs", "Debuffs", "Cooldowns"];

/// The room, as far as it has been seen; everything in it a link.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RoomOut {
    /// Its name.
    pub title: Option<String>,
    /// Its description, as the game styled it.
    pub description: Vec<Run>,
    /// Creatures.
    pub creatures: Vec<Run>,
    /// Other objects.
    pub objects: Vec<Run>,
    /// Other players, each with what it is doing when the room says.
    pub players: Vec<Run>,
    /// The ways out, in full (`northeast`); `None` before the compass has
    /// been seen.
    pub exits: Option<Vec<String>>,
}

/// One line of the story.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    /// What it is: `game`, `typed`, `prompt`, `gap`, `hydra`, `said` or
    /// `picture`: a `picture` line's runs are the picture's words, said when
    /// it is not drawn, and none while pictures are switched off.
    pub kind: &'static str,
    /// The stream a game line came from, when not the main one.
    pub stream: Option<String>,
    /// Its text.
    pub runs: Vec<Run>,
    /// A `picture` line's picture, when it is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureOut>,
    /// A `help` line's parts, drawn in two columns; its runs are the same
    /// as plain lines, for a page that draws no columns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<Vec<HelpOut>>,
}

/// One part of help, as the page draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HelpOut {
    /// A heading over the commands after it.
    Heading(String),
    /// A command, and what it does.
    Entry {
        /// The command as typed, without its symbol.
        command: String,
        /// What it does.
        says: String,
    },
    /// A line across both columns.
    Note(String),
}

/// A picture placed in the story, as the page draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PictureOut {
    /// Where the page has it from: an `https://` address, or a data URI --
    /// a file of the pictures folder is sent as one.
    pub src: String,
    /// Its words.
    pub alt: Option<String>,
    /// How wide it asked to be, in pixels.
    pub width: Option<u32>,
    /// How tall.
    pub height: Option<u32>,
}

/// The most bytes a file of the pictures folder is sent to the page at, as
/// a data URI in the line; a larger one is said by its words.
pub const PAGE_FILE_MOST: u64 = 2 * 1024 * 1024;

/// One banner as the page floats it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BannerOut {
    /// Which it is, the same each time it is sent: the page takes away the
    /// ones clicked by it.
    pub key: u64,
    /// Its words.
    pub text: String,
    /// How long it has left, in milliseconds.
    pub left_ms: u64,
}

/// The banners `alerts` says, as of `now`, floated as `look` says; `since`
/// gives each its key.
#[must_use]
pub fn banners(
    alerts: &[(std::time::Instant, &str)],
    look: &hydra_board::banner::Look,
    since: std::time::Instant,
    now: std::time::Instant,
) -> Out {
    use hydra_board::banner::{Across, Down};
    let lasting = std::time::Duration::from_secs(u64::from(look.seconds));
    let millis =
        |duration: std::time::Duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
    Out::Banners {
        banners: alerts
            .iter()
            .map(|(at, text)| BannerOut {
                key: millis(at.saturating_duration_since(since)),
                text: (*text).to_owned(),
                left_ms: millis(lasting.saturating_sub(now.saturating_duration_since(*at))),
            })
            .collect(),
        across: match look.across {
            Across::Left => "left",
            Across::Centre => "centre",
            Across::Right => "right",
        },
        down: match look.down {
            Down::Top => "top",
            Down::Middle => "middle",
            Down::Bottom => "bottom",
        },
        width: look.width,
        opacity: look.opacity,
        ground: look.ground.map(hydra_ui::theme::hex),
        text: look.text.map(hydra_ui::theme::hex),
    }
}

/// Whether the story's pictures are shown, and the folder a script's files
/// may be read from: Hydra's General page's settings, as the page draws by
/// them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pictures {
    /// Pictures are shown; none is, by default.
    pub shown: bool,
    /// The pictures folder.
    pub folder: Option<std::path::PathBuf>,
}

impl Pictures {
    /// As the settings kept in `data`, the data folder, say.
    #[must_use]
    pub fn load(data: &std::path::Path) -> Self {
        let own = hydra_board::own::Own::load(data);
        Self {
            shown: own.story_pictures(),
            folder: own.pictures_folder(),
        }
    }
}

/// `picture` as the page draws it, by `pictures`: `None` when switched off
/// or when its source is not taken, and then why.
fn picture_out(
    picture: &hydra_protocol::frame::InlineImage,
    pictures: &Pictures,
) -> Result<PictureOut, Option<String>> {
    use base64::Engine as _;
    use hydra_ui::picture::{Source, kind_of, source, within};
    if !pictures.shown {
        return Err(None);
    }
    let src = match source(&picture.src, pictures.folder.as_deref()).map_err(Some)? {
        Source::Https(address) => address,
        Source::Data { kind, base64 } => format!("data:image/{kind};base64,{base64}"),
        Source::File(path) => {
            if !pictures
                .folder
                .as_deref()
                .is_some_and(|folder| within(&path, folder))
            {
                return Err(Some(format!(
                    "{} is not a file in the pictures folder",
                    path.display()
                )));
            }
            let small = std::fs::metadata(&path).is_ok_and(|meta| meta.len() <= PAGE_FILE_MOST);
            if !small {
                return Err(Some(format!(
                    "{} is too large to send to the page",
                    path.display()
                )));
            }
            let bytes = std::fs::read(&path)
                .map_err(|e| Some(format!("{} cannot be read: {e}", path.display())))?;
            let Some(kind) = kind_of(&bytes) else {
                return Err(Some(format!(
                    "{} is not a picture the page draws",
                    path.display()
                )));
            };
            format!(
                "data:image/{kind};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )
        }
    };
    Ok(PictureOut {
        src,
        alt: picture.alt.clone(),
        width: picture.width,
        height: picture.height,
    })
}

/// A piece of styled text.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Run {
    /// The text.
    pub text: String,
    /// The theme colour it is drawn in, by name, unless its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<&'static str>,
    /// Its own colour, `#rrggbb`: a highlight's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The name of a line named one by one, as the page's colours name it
    /// ([`css_name`]): drawn in the theme's colour for that name, where it
    /// gives one, else its token's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named: Option<String>,
    /// Its own ground, `#rrggbb`: a highlight's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Drawn bold.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    /// Drawn in the fixed-width font: a table the game lined up.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mono: bool,
    /// What a tap on it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<RunLink>,
    /// The game's prompt: the page draws it a character at a time in the
    /// theme's prompt colours ([`Out::Theme`]'s `prompt`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prompt: bool,
}

/// A hotbar, as its grid lays it out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BarOut {
    /// Its name.
    pub name: String,
    /// What it is called, when it says.
    pub title: Option<String>,
    /// Slots in a row.
    pub columns: u16,
    /// Each slot, along each row from the top left; empty ones none.
    pub slots: Vec<Option<ButtonOut>>,
}

/// A hotbar's button, as it looks now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ButtonOut {
    /// Its id, by which it is pressed.
    pub id: String,
    /// What it says.
    pub label: String,
    /// Its text colour, `#rrggbb`, when its state gives one.
    pub fg: Option<String>,
    /// Its ground, when its state gives one.
    pub bg: Option<String>,
    /// Drawn faint: what it watches is not so.
    pub dim: bool,
    /// Seconds it counts down.
    pub countdown: Option<u32>,
    /// The colour those seconds are drawn in, `#rrggbb`, when the timer
    /// gives one.
    pub countdown_colour: Option<String>,
}

/// `file`'s bars as they look in `world`, a button's macro read from
/// `macros`.
#[must_use]
pub fn hotbars(
    file: &hydra_ui::hotbar::HotbarFile,
    macros: &hydra_ui::macros::MacroFile,
    world: &hydra_ui::condition::World<'_>,
) -> Vec<BarOut> {
    file.bars
        .iter()
        .map(|bar| {
            let grid = bar.grid();
            BarOut {
                name: bar.name.clone(),
                title: bar.title.clone(),
                columns: grid.columns,
                slots: grid
                    .slots
                    .iter()
                    .map(|slot| {
                        let button = bar.buttons.get((*slot)?)?;
                        let look = hydra_ui::macros::button_look(button, world, macros);
                        Some(ButtonOut {
                            id: button.id.clone(),
                            label: look.label,
                            fg: look.fg,
                            bg: look.bg,
                            dim: look.dim,
                            countdown: look.countdown,
                            countdown_colour: look.countdown_colour,
                        })
                    })
                    .collect(),
            }
        })
        .collect()
}

/// A group of an object's menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MenuGroupOut {
    /// Its path below the top: empty for one shown in place.
    pub under: Vec<String>,
    /// Its entries, in the game's order.
    pub entries: Vec<MenuEntryOut>,
}

/// An entry of an object's menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MenuEntryOut {
    /// What it says.
    pub label: String,
    /// What choosing it sends; `None`, it cannot be sent.
    pub command: Option<String>,
}

/// `run` as the page draws it.
#[must_use]
pub fn run(run: &StyledRun) -> Run {
    Run {
        text: run.text.clone(),
        token: run_token(run).map(Token::name),
        color: run.color.clone(),
        named: run
            .preset
            .as_deref()
            .filter(|preset| preset.contains(':') && !run.bold && run.link.is_none())
            .map(css_name),
        background: run.background.clone(),
        bold: run.bold,
        mono: run.monospace,
        link: run.link.clone(),
        prompt: run.is_prompt(),
    }
}

/// Each prompt character's look as the page wears it: `{ fg, bg }`, each
/// `#rrggbb` or left out.
#[must_use]
pub fn prompt_looks(palette: &Palette) -> BTreeMap<String, BTreeMap<&'static str, String>> {
    palette
        .prompts()
        .iter()
        .map(|(character, look)| {
            let mut out = BTreeMap::new();
            if let Some(fg) = look.fg {
                out.insert("fg", hydra_ui::theme::hex(fg));
            }
            if let Some(bg) = look.bg {
                out.insert("bg", hydra_ui::theme::hex(bg));
            }
            (character.to_string(), out)
        })
        .collect()
}

/// A named line's preset as the page's colours name it, every character
/// that a CSS name cannot hold a `-`: `flare:acid`, `flare-acid`.
#[must_use]
pub fn css_name(preset: &str) -> String {
    preset
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// The colours `palette` gives lines by their names, each name as a run
/// carries it.
#[must_use]
pub fn names(palette: &Palette) -> BTreeMap<String, String> {
    palette
        .names()
        .iter()
        .map(|(preset, color)| (css_name(preset), hydra_ui::theme::hex(*color)))
        .collect()
}

/// Plain `text` in `token`'s colour, or the text colour.
fn plain(text: &str, token: Option<Token>) -> Run {
    Run {
        text: text.to_owned(),
        token: token.map(Token::name),
        ..Run::default()
    }
}

/// `shown` as the page draws it, with no picture shown: a stream's line, a
/// task's.
#[must_use]
pub fn line(shown: &Shown) -> Line {
    story_line(shown, &Pictures::default())
}

/// A line of the story as the page draws it, its picture drawn as
/// `pictures` says.
#[must_use]
pub fn story_line(shown: &Shown, pictures: &Pictures) -> Line {
    if let Shown::Picture(picture) = shown {
        let words = || {
            vec![plain(
                &format!("[{}]", picture.alt.as_deref().unwrap_or("a picture")),
                Some(Token::Muted),
            )]
        };
        let (runs, picture) = match picture_out(picture, pictures) {
            Ok(out) => (words(), Some(out)),
            Err(Some(_)) => (words(), None),
            Err(None) => (Vec::new(), None),
        };
        return Line {
            kind: "picture",
            stream: None,
            runs,
            picture,
            help: None,
        };
    }
    let (kind, stream, runs) = match shown {
        Shown::Game(runs) => ("game", None, runs.iter().map(run).collect()),
        Shown::From(stream, runs) => ("game", Some(stream.clone()), runs.iter().map(run).collect()),
        Shown::Typed { prompt, line } => (
            "typed",
            None,
            vec![run(&StyledRun::prompt(prompt)), plain(line, None)],
        ),
        Shown::Prompt(prompt) => ("prompt", None, vec![run(&StyledRun::prompt(prompt))]),
        Shown::Gap => (
            "gap",
            None,
            vec![plain("— lines were lost here —", Some(Token::Warning))],
        ),
        Shown::Hydra(text) => ("hydra", None, vec![plain(text, Some(Token::Hydra))]),
        Shown::Said(notice) if matches!(notice.body, hydra_session::notice::Body::Help { .. }) => {
            return help_line(notice);
        }
        Shown::Said(notice) => {
            let token = match notice.kind {
                NoticeKind::Error => Token::Wrong,
                NoticeKind::Warn => Token::Warning,
                NoticeKind::Info | NoticeKind::Debug => Token::Hydra,
            };
            let mut said = plain(&notice.lines().join("\n"), Some(token));
            said.mono = notice.is_mono();
            ("said", None, vec![said])
        }
        // Taken above.
        Shown::Picture(_) => ("picture", None, Vec::new()),
        // A line the story leaves out: there, so the lines keep their
        // numbers, and drawn as nothing.
        Shown::Left(_) => ("left", None, Vec::new()),
    };
    Line {
        kind,
        stream,
        runs,
        picture: None,
        help: None,
    }
}

/// Help, as a `help` line: its parts for the page's two columns, and its
/// plain lines for a page that draws none.
fn help_line(notice: &hydra_session::Notice) -> Line {
    use hydra_session::notice::{Body, HelpPart};
    let Body::Help { parts, .. } = &notice.body else {
        return line(&Shown::Hydra(notice.lines().join("\n")));
    };
    let help = parts
        .iter()
        .map(|part| match part {
            HelpPart::Heading(heading) => HelpOut::Heading(heading.clone()),
            HelpPart::Entry { command, says, .. } => HelpOut::Entry {
                command: command.clone(),
                says: says.clone(),
            },
            HelpPart::Note(note) => HelpOut::Note(note.clone()),
        })
        .collect();
    let mut said = plain(&notice.lines().join("\n"), Some(Token::Hydra));
    said.mono = true;
    Line {
        kind: "help",
        stream: None,
        runs: vec![said],
        picture: None,
        help: Some(help),
    }
}

/// The four gauges of `view`.
fn gauges(view: &PlayView) -> Vec<Gauge> {
    view.vitals
        .iter()
        .zip([Token::Health, Token::Mana, Token::Stamina, Token::Spirit])
        .map(|(gauge, token)| Gauge {
            label: gauge.label,
            token: token.name(),
            percent: gauge.vital.map(|vital| vital.percent),
            current: gauge.vital.and_then(|vital| vital.current),
            max: gauge.vital.and_then(|vital| vital.max),
        })
        .collect()
}

/// A card of the character seated as `id`, `name` on `game`, connected as
/// `lifecycle`, from its last snapshot, when it has one.
#[must_use]
pub fn card(
    (id, name, game): (u32, &str, &str),
    lifecycle: State,
    snapshot: Option<&Snapshot>,
) -> Card {
    let (state, token) = hydra_board::connection(lifecycle);
    let state_of = snapshot.map(|snapshot| &snapshot.state);
    let view = state_of.map(|state| PlayView::project(state, lifecycle, state.game_time_now()));
    Card {
        id,
        name: name.to_owned(),
        game: game.to_owned(),
        state,
        state_token: token.name(),
        closed: lifecycle == State::Closed,
        vitals: view.as_ref().map(gauges).unwrap_or_default(),
        room: state_of.and_then(|state| state.room.title.clone()),
    }
}

/// What the play page shows of `snapshot`'s character, connected as
/// `lifecycle`.
#[must_use]
pub fn view(
    snapshot: &Snapshot,
    lifecycle: State,
    (targets_look, tags): (&TargetsLook, Option<hydra_model::targetid::Style>),
    chips: &[hydra_board::chips::Chip],
) -> View {
    let state = &snapshot.state;
    let projected = PlayView::project(state, lifecycle, state.game_time_now());
    let (said, token) = hydra_board::connection(lifecycle);
    View {
        state: said,
        state_token: token.name(),
        vitals: gauges(&projected),
        roundtime: projected.roundtime,
        casttime: projected.casttime,
        left: hand(&state.left_hand),
        right: hand(&state.right_hand),
        prepared: state.prepared.clone(),
        room: room(state, tags),
        effects: effects(state),
        conditions: state
            .status
            .iter()
            .filter(|(_, on)| *on)
            .map(|(id, _)| id.to_owned())
            .collect(),
        injuries: crate::injuries::injuries(state),
        spells: spells(state),
        merchants: merchants(state),
        targets: targets(state, targets_look),
        chips: chips_out(state, chips),
    }
}

/// Each chip gathered over `state` now. The page knows no tracked effects,
/// so a chip's missing list is empty here.
fn chips_out(state: &GameState, chips: &[hydra_board::chips::Chip]) -> Vec<ChipOut> {
    let now = state.game_time_now();
    chips
        .iter()
        .map(|chip| {
            let gathered = chip.gather(state, now, &[]);
            ChipOut {
                name: chip.name.clone(),
                mark: chip.mark.clone(),
                color: chip
                    .color
                    .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")),
                words: chip.words(&gathered),
                level: match chip.level(&gathered) {
                    hydra_board::chips::Level::Plain => "plain",
                    hydra_board::chips::Level::Warn => "warn",
                    hydra_board::chips::Level::Critical => "critical",
                },
                shown: chip.shown(&gathered),
                rows: gathered
                    .rows
                    .into_iter()
                    .map(|row| ChipRowOut {
                        name: row.name,
                        list: row.list,
                        left: row.left,
                        up: row.up,
                    })
                    .collect(),
            }
        })
        .collect()
}

/// The targets in `state`'s room as `look` shows them: each a link to it,
/// its statuses said and coloured as chosen.
fn targets(state: &GameState, look: &TargetsLook) -> TargetsOut {
    let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
    let Some((listed, arms)) = hydra_board::targets::targets(state, None, look) else {
        return TargetsOut {
            look: look.clone(),
            ..TargetsOut::default()
        };
    };
    let targets = listed
        .into_iter()
        .map(|target| {
            let (token, color) = if target.current {
                (Token::Accent, look.current)
            } else if target.boss {
                (Token::Creature, look.boss)
            } else {
                (Token::Creature, None)
            };
            TargetOut {
                name: Run {
                    text: target.name.clone(),
                    token: Some(token.name()),
                    color: color.map(hex),
                    link: Some(RunLink::Object {
                        exist: target.id.to_string(),
                        noun: target.noun.clone().unwrap_or_default(),
                        coord: None,
                    }),
                    ..Run::default()
                },
                bare: target.bare().to_owned(),
                noun: target.noun().to_owned(),
                current: target.current,
                statuses: target
                    .statuses
                    .iter()
                    .map(|status| Run {
                        text: status.words.clone(),
                        token: Some(Token::Muted.name()),
                        color: status.color.map(hex),
                        background: status.background.map(hex),
                        ..Run::default()
                    })
                    .collect(),
                health: target.health,
                hint: target.hint(),
            }
        })
        .collect();
    TargetsOut {
        look: look.clone(),
        known: true,
        targets,
        arms,
    }
}

/// The Ebon Gate merchants at work in `state`, newest first: by the second
/// the game gave, else when it was heard.
fn merchants(state: &GameState) -> Vec<MerchantOut> {
    use hydra_protocol::MerchantStatus;
    let now = state.game_time_now();
    let runs = |said: &hydra_protocol::runs::Runs| -> Vec<Run> {
        hydra_ui::styled(&said.runs).iter().map(run).collect()
    };
    let mut at_work: Vec<_> = state.world.merchants.at_work(now).collect();
    at_work.sort_by_key(|merchant| std::cmp::Reverse(merchant.time.or(merchant.since)));
    at_work
        .into_iter()
        .map(|merchant| {
            let unknown = match &merchant.status {
                MerchantStatus::Other(word) => Some(word.clone()),
                _ => None,
            };
            let said = if unknown.is_some() && merchant.said != merchant.announcement {
                runs(&merchant.said)
            } else {
                Vec::new()
            };
            MerchantOut {
                name: merchant.name.clone(),
                room: merchant.room.clone(),
                status: unknown.filter(|word| !word.is_empty()),
                left: now
                    .zip(merchant.expires_at)
                    .map(|(now, at)| at.saturating_sub(now)),
                announcement: runs(&merchant.announcement),
                said,
                rules: runs(&merchant.rules),
            }
        })
        .collect()
}

/// The spells the game lists for `state`'s character, each name its link.
fn spells(state: &GameState) -> Vec<SpellOut> {
    state
        .known_spells
        .iter()
        .map(|(number, spell)| SpellOut {
            number,
            name: run(&StyledRun {
                text: spell.name.clone(),
                link: RunLink::of(&spell.link),
                ..StyledRun::default()
            }),
            circle: spell.circle.clone(),
        })
        .collect()
}

/// `state`'s effect lists, each effect's time left by the game's clock.
fn effects(state: &GameState) -> Vec<EffectList> {
    let now = state.game_time_now();
    EFFECT_LISTS
        .into_iter()
        .map(|list| {
            let mut effects: Vec<EffectOut> = state
                .effects
                .in_category(list)
                .map(|(_, effect)| EffectOut {
                    text: effect.text.clone(),
                    left: effect
                        .ends_at
                        .zip(now)
                        .map(|(ends, now)| ends.saturating_sub(now)),
                    percent: effect.percent,
                })
                .filter(|effect| effect.left != Some(0))
                .collect();
            effects.sort_by_key(|effect| (effect.left.is_none(), effect.left));
            EffectList { list, effects }
        })
        .collect()
}

/// What `hand` holds, a link to it when the game gave its id.
fn hand(hand: &Hand) -> Option<Vec<Run>> {
    match hand {
        Hand::Unknown => None,
        Hand::Empty => Some(vec![plain("Empty", Some(Token::Muted))]),
        Hand::Holding { id, noun, name } => Some(vec![Run {
            text: name.clone(),
            token: Some(Token::Link.name()),
            link: id
                .as_ref()
                .zip(noun.as_ref())
                .map(|(id, noun)| RunLink::Object {
                    exist: id.clone(),
                    noun: noun.clone(),
                    coord: None,
                }),
            ..Run::default()
        }]),
    }
}

/// `state`'s room, everything in it a link.
fn room(state: &GameState, tags: Option<hydra_model::targetid::Style>) -> RoomOut {
    let room = &state.room;
    let linked = |items: &[RoomItem], token: Token| -> Vec<Run> {
        items
            .iter()
            .map(|item| Run {
                text: {
                    let mut text = item.text.clone();
                    if token == Token::Creature
                        && let Some(tag) = hydra_ui::room::tag(state, &item.id, tags)
                    {
                        text = format!("{text} ({tag})");
                    }
                    if let Some(status) = &item.status {
                        text = format!("{text} ({status})");
                    }
                    text
                },
                token: Some(token.name()),
                bold: token == Token::Creature,
                link: Some(RunLink::Object {
                    exist: item.id.clone(),
                    noun: item.noun.clone(),
                    coord: None,
                }),
                ..Run::default()
            })
            .collect()
    };
    RoomOut {
        title: room.title.clone(),
        description: hydra_ui::room_description(state)
            .map(|runs| runs.iter().map(run).collect())
            .unwrap_or_default(),
        creatures: linked(&room.creatures, Token::Creature),
        objects: linked(&room.objects, Token::Object),
        players: linked(&room.players, Token::Player),
        exits: room.exits.as_ref().map(|exits| {
            exits
                .iter()
                .map(|exit| hydra_ui::exit_word(exit).to_owned())
                .collect()
        }),
    }
}

/// An object's menu, as the page shows it.
#[must_use]
pub fn menu(groups: Vec<MenuGroup>) -> Vec<MenuGroupOut> {
    groups
        .into_iter()
        .map(|group| MenuGroupOut {
            under: group.under,
            entries: group
                .entries
                .into_iter()
                .map(|entry| MenuEntryOut {
                    label: entry.label,
                    command: entry.command,
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A banner goes to the page keyed the same each time, with the time it
    /// has left, and floated as the *Banners* page says.
    #[test]
    fn a_banner_goes_keyed_with_its_time_left_and_its_look() {
        use std::time::{Duration, Instant};
        let since = Instant::now();
        let at = since + Duration::from_secs(2);
        let now = at + Duration::from_secs(3);
        let look = hydra_board::banner::BannerFile::default().look();
        let Out::Banners {
            banners,
            across,
            down,
            ground,
            ..
        } = banners(&[(at, "You are stunned!")], &look, since, now)
        else {
            panic!("banners");
        };
        assert_eq!(
            banners,
            vec![BannerOut {
                key: 2000,
                text: "You are stunned!".to_owned(),
                left_ms: 7000,
            }]
        );
        assert_eq!((across, down, ground), ("centre", "top", None));
    }

    /// A prompt goes to the page marked as one, for its script to colour a
    /// character at a time; the theme's message carries each character's
    /// look, the defaults among them.
    #[test]
    fn a_prompt_goes_marked_and_its_colours_with_the_theme() {
        let prompt = line(&Shown::Prompt("R>".to_owned()));
        assert!(prompt.runs[0].prompt);
        assert_eq!(prompt.runs[0].text, "R>");
        let typed = line(&Shown::Typed {
            prompt: ">".to_owned(),
            line: "look".to_owned(),
        });
        assert!(typed.runs[0].prompt && !typed.runs[1].prompt);
        let palette = Palette::bare();
        let looks = prompt_looks(&palette);
        assert_eq!(
            looks.get("R").and_then(|look| look.get("fg")),
            Some(&hydra_ui::theme::hex(palette.get(Token::Wrong)))
        );
        assert!(!looks.contains_key(">"), "faint: no look of its own");
    }

    /// Help goes to the page as a `help` line whose parts its script draws
    /// in two columns -- `heading`, `entry` with its command and what it
    /// does, `note` -- with its plain lines beside them.
    #[test]
    fn help_goes_as_its_parts() {
        use hydra_session::notice::HelpPart;
        let notice = hydra_session::Notice::help(
            NoticeKind::Info,
            vec![
                HelpPart::Note("first".to_owned()),
                HelpPart::Heading("Travel".to_owned()),
                HelpPart::Entry {
                    command: "go2 help".to_owned(),
                    runs: Some("go2 help".to_owned()),
                    says: "walk anywhere".to_owned(),
                },
            ],
        );
        let line = line(&Shown::Said(notice));
        assert_eq!(line.kind, "help");
        assert_eq!(
            serde_json::to_value(&line.help).expect("written"),
            serde_json::json!([
                {"note": "first"},
                {"heading": "Travel"},
                {"entry": {"command": "go2 help", "says": "walk anywhere"}},
            ])
        );
        assert!(line.runs[0].text.contains("go2 help  walk anywhere"));
    }

    /// Each message is named by `t`, and what the page says is read by it.
    #[test]
    fn messages_are_named_by_t() {
        let said: In = serde_json::from_str(r#"{"t":"attach","id":3}"#).expect("reads");
        assert_eq!(said, In::Attach { id: 3 });
        let said: In = serde_json::from_str(
            r#"{"t":"link","link":{"kind":"object","exist":"12","noun":"kobold"}}"#,
        )
        .expect("reads");
        assert_eq!(
            said,
            In::Link {
                link: RunLink::Object {
                    exist: "12".to_owned(),
                    noun: "kobold".to_owned(),
                    coord: None,
                }
            }
        );
        let said: In = serde_json::from_str(r#"{"t":"button","command":"hide"}"#).expect("reads");
        assert_eq!(
            said,
            In::Button {
                command: "hide".to_owned()
            }
        );
        let said: In = serde_json::from_str(
            r#"{"t":"push_pair","device":"ab12","name":"iPhone","key":"a2V5"}"#,
        )
        .expect("reads");
        assert_eq!(
            said,
            In::PushPair {
                device: "ab12".to_owned(),
                sandbox: false,
                name: "iPhone".to_owned(),
                key: "a2V5".to_owned(),
            }
        );
        let told = serde_json::to_string(&Out::PushPaired {
            desktop: "d1".to_owned(),
        })
        .expect("writes");
        assert_eq!(told, r#"{"t":"push_paired","desktop":"d1"}"#);
        let told = serde_json::to_string(&Out::Said {
            text: "Starting Tester.".to_owned(),
        })
        .expect("writes");
        assert_eq!(told, r#"{"t":"said","text":"Starting Tester."}"#);
    }

    /// A run carries the theme colour it is drawn in, chosen here; a plain
    /// one says nothing more than its text.
    #[test]
    fn a_run_carries_its_colour_by_name() {
        let creature = StyledRun {
            bold: true,
            ..StyledRun::plain("a kobold")
        };
        let spoken = StyledRun {
            preset: Some("speech".to_owned()),
            ..StyledRun::plain("hi")
        };
        assert_eq!(run(&creature).token, Some("creature"));
        assert_eq!(run(&spoken).token, Some("speech"));
        let flare = StyledRun {
            preset: Some("flare:acid".to_owned()),
            ..StyledRun::plain("** Your bow flares! **")
        };
        assert_eq!(run(&flare).token, Some("flare"));
        assert_eq!(run(&flare).named.as_deref(), Some("flare-acid"));
        assert_eq!(run(&spoken).named, None);
        assert_eq!(
            serde_json::to_string(&run(&StyledRun::plain("You see"))).expect("writes"),
            r#"{"text":"You see"}"#
        );
    }

    /// A typed line shows its prompt; Hydra's own answer is in its colour.
    #[test]
    fn each_kind_of_line_is_drawn() {
        let typed = line(&Shown::Typed {
            prompt: ">".to_owned(),
            line: "look".to_owned(),
        });
        assert_eq!(typed.kind, "typed");
        assert_eq!(
            typed
                .runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<Vec<_>>(),
            [">", "look"]
        );
        let said = line(&Shown::Said(hydra_session::Notice::line(
            NoticeKind::Warn,
            "Not sent.",
        )));
        assert_eq!((said.kind, said.runs[0].token), ("said", Some("warning")));
    }

    /// The room's creatures, objects and players are links to them, and
    /// the hands what they hold.
    #[test]
    fn what_is_in_the_room_and_the_hands_are_links() {
        let mut state = GameState::default();
        for frame in hydra_protocol::Parser::new().push_bytes(
            concat!(
                "<nav rm='7'/><streamWindow id='room' title='Room' subtitle=\" - [Town Square]\"/>",
                "<component id='room objs'>You also see <pushBold/>a <a exist=\"12\" noun=\"kobold\">kobold</a><popBold/>.</component>\n",
                "<right exist=\"40\" noun=\"sword\">steel sword</right>\n",
                "<compass><dir value=\"ne\"/><dir value=\"out\"/></compass>\n",
            )
            .as_bytes(),
        ) {
            state.apply(&frame);
        }
        let room = room(&state, None);
        assert_eq!(room.creatures.len(), 1, "{room:?}");
        assert_eq!(room.creatures[0].text, "kobold");
        assert_eq!(
            room.exits,
            Some(vec!["northeast".to_owned(), "out".to_owned()]),
            "the ways out in full"
        );
        assert!(
            matches!(&room.creatures[0].link, Some(RunLink::Object { exist, .. }) if exist == "12")
        );
        let right = hand(&state.right_hand).expect("held");
        assert!(
            matches!(&right[0].link, Some(RunLink::Object { exist, noun, .. }) if exist == "40" && noun == "sword")
        );
        assert_eq!(hand(&state.left_hand), None, "not told");
    }

    /// The targets follow the look: the creature a link in the creature
    /// colour, its statuses as the look says them; unknown before the
    /// room is seen.
    #[test]
    fn the_targets_follow_the_look() {
        let look = TargetsLook {
            statuses: vec![hydra_board::targets::StatusLook {
                status: "stunned".to_owned(),
                shown: Some("STN".to_owned()),
                color: Some([255, 0, 0]),
                background: Some([0, 0, 64]),
            }],
            ..TargetsLook::default()
        };
        let mut state = GameState::default();
        let unseen = targets(&state, &look);
        assert!(!unseen.known);
        assert_eq!(unseen.look, look, "the look goes even before the room");
        for frame in hydra_protocol::Parser::new().push_bytes(
            concat!(
                "<nav rm='7'/><streamWindow id='room' title='Room' subtitle=\" - [Town Square]\"/>",
                "<component id='room objs'>You also see<crtrStatus exist=\"12\" hostile=\"1\" stunned=\"1\"/> <pushBold/>a <a exist=\"12\" noun=\"kobold\">kobold</a><popBold/>.</component>
",
            )
            .as_bytes(),
        ) {
            state.apply(&frame);
        }
        let out = targets(&state, &look);
        assert!(out.known);
        assert_eq!(out.targets.len(), 1, "{out:?}");
        let kobold = &out.targets[0];
        assert_eq!(kobold.name.text, "kobold", "the link's words");
        assert_eq!(kobold.bare, "kobold");
        assert_eq!(kobold.noun, "kobold");
        assert_eq!(kobold.name.token, Some("creature"));
        assert!(matches!(&kobold.name.link, Some(RunLink::Object { exist, .. }) if exist == "12"));
        let statuses: Vec<(&str, Option<&str>)> = kobold
            .statuses
            .iter()
            .map(|run| (run.text.as_str(), run.color.as_deref()))
            .collect();
        assert_eq!(statuses, [("STN", Some("#ff0000"))]);
    }

    /// The merchants at work, newest first, each announcement's link a
    /// link, the rules beside it, and a word not known said.
    #[test]
    fn the_merchants_are_sent_newest_first_with_their_links() {
        let mut state = GameState::default();
        for line in [
            r#"<egMerchant name="Baker" room="Fate's Holding" status="start" time="1791000000"/>"#,
            r#"<egMerchant name="Tinker" room="Hotel Lawn" status="start" time="1791000100">Wares: <a exist="123" noun="trinkets">trinkets</a></egMerchant>"#,
            r#"<egMerchant name="Tinker" status="rules">One each.</egMerchant>"#,
            r#"<egMerchant name="Baker" status="Resting">Back soon.</egMerchant>"#,
        ] {
            for frame in hydra_protocol::Parser::new().parse_line(line) {
                state.apply(&frame);
            }
        }
        let sent = merchants(&state);
        let names: Vec<&str> = sent.iter().map(|merchant| merchant.name.as_str()).collect();
        assert_eq!(names, ["Tinker", "Baker"], "newest first");
        let tinker = &sent[0];
        assert_eq!(tinker.room.as_deref(), Some("Hotel Lawn"));
        assert_eq!(tinker.status, None);
        assert_eq!(tinker.left, None, "no clock yet");
        assert!(
            tinker.announcement.iter().any(|run| matches!(
                &run.link,
                Some(RunLink::Object { exist, .. }) if exist == "123"
            )),
            "{:?}",
            tinker.announcement
        );
        let rules: String = tinker.rules.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(rules, "One each.");
        assert!(tinker.said.is_empty());
        let baker = &sent[1];
        assert_eq!(baker.status.as_deref(), Some("Resting"));
        let said: String = baker.said.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(said, "Back soon.");
    }

    /// A picture line carries its picture as the settings say: an https
    /// address and a data URI as written, a file of the folder as a data
    /// URI; one outside the folder, too large, or not taken, by its words;
    /// and nothing at all while pictures are switched off.
    #[test]
    fn a_picture_line_carries_its_picture_as_the_settings_say() {
        let root = std::env::temp_dir().join(format!("hydra-web-pictures-{}", std::process::id()));
        let folder = root.join("pictures");
        std::fs::create_dir_all(&folder).expect("made");
        let png = b"\x89PNG\r\n\x1a\nthe rest of a picture";
        std::fs::write(folder.join("tile.png"), png).expect("written");
        std::fs::write(root.join("outside.png"), png).expect("written");
        let mut big = png.to_vec();
        big.resize(usize::try_from(PAGE_FILE_MOST).expect("small") + 1, 0);
        std::fs::write(folder.join("big.png"), big).expect("written");
        std::fs::write(folder.join("words.png"), b"not a picture").expect("written");

        let line = |src: &str, pictures: &Pictures| {
            story_line(
                &Shown::Picture(hydra_protocol::frame::InlineImage {
                    stream: String::new(),
                    src: src.to_owned(),
                    alt: Some("A tile".to_owned()),
                    width: Some(32),
                    height: None,
                    attrs: Vec::new(),
                }),
                pictures,
            )
        };
        let on = Pictures {
            shown: true,
            folder: Some(folder.clone()),
        };
        let src = |line: &Line| line.picture.as_ref().map(|picture| picture.src.clone());
        let words = |line: &Line| {
            line.runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>()
        };

        let https = line("https://example.com/a.png", &on);
        assert_eq!(https.kind, "picture");
        assert_eq!(src(&https).as_deref(), Some("https://example.com/a.png"));
        assert_eq!(
            https.picture.as_ref().and_then(|picture| picture.width),
            Some(32)
        );
        assert_eq!(
            src(&line("data:image/gif;base64,R0lG ODlh", &on)).as_deref(),
            Some("data:image/gif;base64,R0lGODlh")
        );
        let file = src(&line("tile.png", &on)).expect("sent");
        assert!(file.starts_with("data:image/png;base64,"), "{file}");

        for (refused, why) in [
            (
                root.join("outside.png").to_string_lossy().into_owned(),
                "outside",
            ),
            ("big.png".to_owned(), "too large"),
            ("words.png".to_owned(), "not a picture"),
            ("http://example.com/a.png".to_owned(), "not https"),
        ] {
            let sent = line(&refused, &on);
            assert_eq!(sent.picture, None, "{why}");
            assert_eq!(words(&sent), "[A tile]", "{why}");
        }
        let off = line("https://example.com/a.png", &Pictures::default());
        assert_eq!(off.picture, None);
        assert!(off.runs.is_empty(), "switched off: nothing");
        assert_eq!(
            line(
                "tile.png",
                &Pictures {
                    shown: true,
                    folder: None
                }
            )
            .picture,
            None,
            "no folder"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// A stream read alongside the story, as the page lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StreamOut {
    /// Its id, as the game names it.
    pub id: String,
    /// What it is called.
    pub name: String,
}

/// Every stream read alongside the story, for the page, and `own`, those
/// the stream rules make, after them.
#[must_use]
pub fn streams(own: &[String]) -> Vec<StreamOut> {
    let game = hydra_ui::story::STREAMS
        .iter()
        .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()));
    let own = hydra_ui::story::own_streams(own.iter().map(String::as_str))
        .into_iter()
        .map(|id| (id.clone(), id));
    game.chain(own)
        .map(|(id, name)| StreamOut { id, name })
        .collect()
}
