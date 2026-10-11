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

use hydra_model::state::hands::Hand;
use hydra_model::{GameState, RoomItem};
use hydra_session::{NoticeKind, Snapshot, State};
use hydra_ui::theme::Token;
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
    /// Read or keep the shown character's workspace, as an HTTP request
    /// would: `GET`, or `PUT` with the workspace kept in `body`.
    Workspace {
        /// The page's number for the request, which the answer carries.
        ask: u32,
        /// `GET` or `PUT`.
        method: String,
        /// What a `PUT` keeps.
        #[serde(default)]
        body: Option<String>,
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
    /// A stream's lines from line `from` on, as [`Out::Lines`] are.
    Stream {
        /// The stream.
        id: String,
        /// The first line's number in the stream.
        from: u64,
        /// The lines.
        lines: Vec<Line>,
    },
    /// The answer to a workspace request, as an HTTP answer would be.
    Workspace {
        /// The request's number.
        ask: u32,
        /// `200`, `404` for none kept, `412` for a newer one kept (in
        /// `body`), `400` or `413` for one refused, `500` for one that could
        /// not be read or written.
        status: u16,
        /// The workspace kept, when there is one to say.
        body: Option<String>,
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
    /// What it is: `game`, `typed`, `prompt`, `gap`, `hydra` or `said`.
    pub kind: &'static str,
    /// The stream a game line came from, when not the main one.
    pub stream: Option<String>,
    /// Its text.
    pub runs: Vec<Run>,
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
}

/// `file`'s bars as they look in `world`.
#[must_use]
pub fn hotbars(
    file: &hydra_ui::hotbar::HotbarFile,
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
                        let look = button.look(world);
                        Some(ButtonOut {
                            id: button.id.clone(),
                            label: look.label,
                            fg: look.fg,
                            bg: look.bg,
                            dim: look.dim,
                            countdown: look.countdown,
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
        background: run.background.clone(),
        bold: run.bold,
        mono: run.monospace,
        link: run.link.clone(),
    }
}

/// Plain `text` in `token`'s colour, or the text colour.
fn plain(text: &str, token: Option<Token>) -> Run {
    Run {
        text: text.to_owned(),
        token: token.map(Token::name),
        ..Run::default()
    }
}

/// `shown` as the page draws it.
#[must_use]
pub fn line(shown: &Shown) -> Line {
    let (kind, stream, runs) = match shown {
        Shown::Game(runs) => ("game", None, runs.iter().map(run).collect()),
        Shown::From(stream, runs) => ("game", Some(stream.clone()), runs.iter().map(run).collect()),
        Shown::Typed { prompt, line } => (
            "typed",
            None,
            vec![plain(prompt, Some(Token::Muted)), plain(line, None)],
        ),
        Shown::Prompt(prompt) => ("prompt", None, vec![plain(prompt, Some(Token::Muted))]),
        Shown::Gap => (
            "gap",
            None,
            vec![plain("— lines were lost here —", Some(Token::Warning))],
        ),
        Shown::Hydra(text) => ("hydra", None, vec![plain(text, Some(Token::Hydra))]),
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
    };
    Line { kind, stream, runs }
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
pub fn view(snapshot: &Snapshot, lifecycle: State) -> View {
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
        room: room(state),
        effects: effects(state),
        conditions: state
            .status
            .iter()
            .filter(|(_, on)| *on)
            .map(|(id, _)| id.to_owned())
            .collect(),
        injuries: crate::injuries::injuries(state),
        spells: spells(state),
    }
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
fn room(state: &GameState) -> RoomOut {
    let room = &state.room;
    let linked = |items: &[RoomItem], token: Token| -> Vec<Run> {
        items
            .iter()
            .map(|item| Run {
                text: match &item.status {
                    Some(status) => format!("{} ({status})", item.text),
                    None => item.text.clone(),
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
        let room = room(&state);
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
}

/// A stream read alongside the story, as the page lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StreamOut {
    /// Its id, as the game names it.
    pub id: String,
    /// What it is called.
    pub name: String,
}

/// Every stream read alongside the story, for the page.
#[must_use]
pub fn streams() -> Vec<StreamOut> {
    hydra_ui::story::STREAMS
        .iter()
        .map(|(id, name)| StreamOut {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
        })
        .collect()
}
