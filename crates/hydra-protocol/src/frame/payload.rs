//! The payloads [`Frame`](super::Frame) variants carry.
//!
//! The enum, which is the vocabulary, is in `vocabulary`; this module holds
//! the shapes its larger variants carry.

/// A run of text plus the markup that was open around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextFrame {
    /// Display text, entity-decoded, control characters stripped.
    pub content: String,
    /// The stream this text belongs to (`""` is the main window).
    pub stream: String,
    /// Structural markup, not resolved colour. See the module docs.
    pub style: Style,
    /// The link this text sits inside, if any. The **outermost** one open.
    pub link: Option<Link>,
    /// The innermost open `<a exist=>`, when it is not already [`Self::link`].
    ///
    /// See [`Run::inner_link`](crate::runs::Run::inner_link) for why: one
    /// clickable region can both NAME an object and SEND a command --
    /// clicking the katar in `ready list` sends `store WEAPON clear` -- and
    /// without this field only the command survived.
    pub inner_link: Option<Link>,
    /// Whether this run ended a **physical wire line**.
    ///
    /// # Why a frame has to say this at all
    ///
    /// `Parser::push_bytes` splits on newlines and the newline never reaches a
    /// frame, so a consumer could not tell a *markup* boundary from a *line*
    /// boundary -- and the parser emits one run per markup boundary. A terminal
    /// printer that wrote a line per frame produced
    ///
    /// ```text
    /// [inv]   a
    /// [inv] pebbled grey leather doublet
    /// ```
    ///
    /// because `<a exist=...>` sits between those two pieces; and one that
    /// accumulated until a newline appeared joined every line in the room
    /// together, because no newline ever arrives.
    ///
    /// A parser fed one line at a time leaves its caller knowing every line
    /// boundary. This one splits *inside* `push_bytes` -- which is what lets
    /// it handle a chunk that ends mid-line -- and this field is how the
    /// boundary reaches the consumer.
    ///
    /// **True on the last run of a line only.** A line yielding three runs
    /// carries `false, false, true`.
    pub ends_line: bool,
}

impl TextFrame {
    /// This run as a [`Run`](crate::runs::Run), for assembling into a line.
    ///
    /// A `TextFrame` is a `Run` plus the two facts a frame carries and a run does
    /// not: which stream it went to, and whether it ended a line. Both are
    /// consumed by whoever is doing the assembling, so what is left is exactly a
    /// `Run` -- and this lives here, beside both types, rather than being an
    /// open-coded struct literal in every consumer that buffers text.
    ///
    /// Clones rather than consuming: `apply` takes `&Frame`, because a frame is
    /// broadcast to every subscriber as well as folded into state.
    #[must_use]
    pub fn as_run(&self) -> crate::runs::Run {
        crate::runs::Run {
            text: self.content.clone(),
            style: self.style.clone(),
            link: self.link.clone(),
            inner_link: self.inner_link.clone(),
        }
    }

    /// The game object this text refers to, whether or not it is nested.
    #[must_use]
    pub fn object(&self) -> Option<&Link> {
        for link in [self.inner_link.as_ref(), self.link.as_ref()]
            .into_iter()
            .flatten()
        {
            if matches!(link.kind, LinkKind::Exist { .. }) {
                return Some(link);
            }
        }
        None
    }
}

/// Markup that was open when a run of text was emitted.
///
/// Structure, not appearance: the layer that draws maps these to colours.
/// `preset` is the raw `<preset id=>` / `<style id=>` value, so a preset the
/// game invents needs no change here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// Depth of open `<pushBold>` scopes. Semantic ("this is hostile"), not a
    /// font instruction.
    pub bold_depth: u16,
    /// Innermost `<preset id=>` or `<style id=>`, verbatim.
    pub preset: Option<String>,
    /// Inside an `<output class="mono"/>` region.
    pub mono: bool,
}

/// What a link does when clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// `<a exist= noun=>` -- a game object with an id.
    Exist {
        /// The object's wire id.
        id: String,
        /// The noun a command would target it by.
        noun: String,
    },
    /// `<d cmd=>` -- send this command.
    Direct {
        /// The command to send.
        cmd: String,
    },
    /// A bare `<d>` with no `cmd=`: **the link text is the command.**
    ///
    /// This is the dominant form on the wire, not an edge case. Measured over
    /// 40 stratified corpus files: 27,527 bare `<d>` against 4,890 `<d cmd=>`,
    /// so 85% of direct links carry their command as body text. Every room
    /// exit is one -- `<d>east</d>`, `<d>out</d>`, `<d>northwest</d>`.
    ///
    /// It is a **separate variant rather than a `Direct` with the text copied
    /// into `cmd`** so the distinction survives to the consumer: copying would
    /// erase which of the two the wire sent. [`Link::command`] is the single
    /// place that resolves both, so a consumer asks one question and cannot
    /// accidentally read an empty `cmd` as a real command -- the failure this
    /// variant exists to make unrepresentable.
    DirectText,
    /// A URL. Whether it is safe to open is the UI layer's policy.
    Url {
        /// The target, exactly as the wire spelled it.
        href: String,
    },
    /// An `<a>` carrying none of `href`, `exist` or `cmd`: **not actionable.**
    ///
    /// The protocol uses `<a char= game=>` for player references, and any
    /// attribute Simutronics adds later lands here too. Such a tag marks its
    /// text as *significant* without saying what a click would do.
    ///
    /// It is a variant rather than `Option::None` because the anchor still
    /// exists on the wire and the consumer should know it was there. It is
    /// not [`LinkKind::DirectText`] -- "send the link text as a command" --
    /// because then `<a char='Someone'>Someone</a>` would be a link that sends
    /// a player's NAME to the game. That is invention rather than omission,
    /// which is the failure a consumer is least able to detect, so
    /// [`Link::command`] returns `None` for it.
    NotActionable,
}

/// A clickable region of text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// What clicking it does.
    pub kind: LinkKind,
    /// Display text inside the link.
    pub text: String,
    /// `coord=` for movement links, e.g. `"2524,1864"`.
    pub coord: Option<String>,
}

impl Link {
    /// The command this link sends, if it sends one.
    ///
    /// The one place the two spellings of a direct link are resolved:
    /// [`LinkKind::Direct`] carries its command in `cmd=`, and
    /// [`LinkKind::DirectText`] carries it as the link's own display text.
    /// A consumer that wants "what would clicking this send" calls this and
    /// does not need to know which spelling arrived.
    ///
    /// `None` for [`LinkKind::Exist`] and [`LinkKind::Url`]: an object link is
    /// targeted by its noun and a URL is not a game command at all, so
    /// neither has a command to send.
    #[must_use]
    pub fn command(&self) -> Option<&str> {
        match &self.kind {
            LinkKind::Direct { cmd } => Some(cmd),
            LinkKind::DirectText => Some(&self.text),
            LinkKind::Exist { .. } | LinkKind::Url { .. } | LinkKind::NotActionable => None,
        }
    }
}

/// `<progressBar>` -- a vitals bar, an experience bar, or a labelled gauge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressBar {
    /// `health`, `mana`, `stamina`, `spirit`, `mindState`, ...
    pub id: String,
    /// The dialog it arrived in, e.g. `minivitals`; `None` for a bare bar.
    pub dialog: Option<String>,
    /// `value=` verbatim. **This is a percentage, not the current value.**
    pub percent: u32,
    /// `text=` verbatim, e.g. `"health 213/223"` or `"numbed"`.
    pub text: String,
    /// `current/max` parsed out of `text`, when it genuinely says so.
    ///
    /// `None` for a label-only bar such as `text='numbed'`. Answering
    /// `(percentage, 100)` there would fabricate a maximum the wire never
    /// sent; `Option` is the honest shape.
    pub amount: Option<Amount>,
    /// `time=` as **whole seconds remaining**, for the bars that carry it.
    ///
    /// Buffs, debuffs and cooldowns arrive as progress bars with a countdown:
    /// `<progressBar id='110572' value='100' text="Multi-Strike"
    /// time='00:00:37'/>`. Without this a consumer could not tell when a
    /// cooldown expires.
    ///
    /// Parsed to seconds rather than kept as the wire's `"00:00:37"` string,
    /// because parsing belongs in this crate and a consumer wants to compare
    /// durations, not strings. The wire form is uniform: every value seen in
    /// recorded sessions matches `HH:MM:SS`. `None` when the attribute is
    /// absent or does not have that shape.
    pub time_remaining_secs: Option<u32>,
    /// Every attribute, in wire order -- the modelled ones included.
    ///
    /// The fields above are the ones most consumers read; the wire sends
    /// more, and none of it is dropped. `vitals_secondary.xml` carries
    /// `top`/`left`/`width`/`height`/`align` on every bar and `tooltip` on
    /// the stance bar -- the whole layout a frontend needs to draw the
    /// dialog. The same bag `DialogOpen` and `StreamWindow` carry.
    pub attrs: super::Attrs,
}

/// A `current/max` pair parsed from a progress bar's `text=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amount {
    /// Signed, because negative health is real and is the interesting case.
    ///
    /// A splitter that discards the minus sign reads `health -10/125` as
    /// `(10, 125)`: a character at -10 HP reads as +10, and anything watching
    /// health concludes all is well while the character bleeds out.
    pub current: i32,
    /// Maximum, as the wire stated it.
    pub max: i32,
}

/// One `<i>` row from an `<inventoryManager>` snapshot: a single item.
///
/// The rows are assembled into
/// [`Frame::InventoryManager`](crate::Frame::InventoryManager) with their
/// envelope; apart, the inventory tree the response exists to deliver would
/// never be assembled.
///
/// # `<i>` is an item, not italics
///
/// On HTML instinct `<i>` would be styling beside `<b>`, and every row here
/// would degrade to `Frame::Structural` with its attributes trapped in a raw
/// string. In recorded sessions every `<i>` is inside an
/// `<inventoryManager>`, and none is italics (see `parser::markup::is_markup`).
///
/// # What the wire states
///
/// In recorded sessions (~149 items a snapshot):
///
/// ```sh
/// grep -ohE '<inventoryManager [^>]*>.*' *.xml ///   | grep -oE '<i [^>]*>' | grep -oE '[a-z_]+=' | sort | uniq -c
/// #  5364 id=   5364 loc=   5364 name=   5364 weight=
/// #  1044 long=  468 in_max=   72 on_max=    36 flags=
/// ```
///
/// So `id`, `loc`, `name` and `weight` are on every row and the rest are not.
/// `encum`, `in_encum`, `in_selector`, `locker` and `familyvault` have not
/// been seen but are read too, because the same feed can carry them and an
/// attribute we do not read is one we silently drop.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InventoryItem {
    /// `id=`: the item's exist id.
    pub id: String,
    /// `loc=`, split: where the item sits relative to [`Self::parent`].
    ///
    /// `worn,player` -> `("worn", "player")`; `in,309585704` -> `("in", that
    /// container)`; the bare `room` -> `("room", "room")`.
    ///
    /// In recorded sessions about four in five are `in,*`; the rest are
    /// `worn,*`.
    pub relation: String,
    /// What [`Self::relation`] is relative to: `player`, `room`, or a
    /// container's exist id.
    pub parent: String,
    /// `name=`, rejoined for display: `"a scorched glowbark long bow"`.
    pub name: String,
    /// `name=`'s first comma field. May be empty.
    pub article: String,
    /// `name=`'s second comma field. May be empty.
    pub adjective: String,
    /// `name=`'s third comma field, or the whole value when it does not split
    /// into three -- losing the item is worse than an odd noun.
    pub noun: String,
    /// `long=` with its `$_` emphasis markers stripped, when stated.
    pub long: Option<String>,
    /// `weight=` in pounds. `None` when unstated.
    ///
    /// **Signed, and `-1` is a sentinel** meaning the item cannot be picked
    /// up -- room furniture and fixtures. See [`Self::can_pick_up`].
    pub weight: Option<i32>,
    /// `encum=`: an encumbrance override, `-1` for a fixed item.
    pub encum: Option<i32>,
    /// `in_max=`: packed contents capacity. Decode with [`Self::in_capacity`].
    pub in_max: Option<u32>,
    /// `on_max=`: packed surface capacity, same encoding.
    pub on_max: Option<u32>,
    /// `in_encum=`: pounds currently inside, when the server reports it.
    pub in_encum: Option<u32>,
    /// `in_selector=`: a noun phrase to address the container by instead of
    /// its id (lockers and similar).
    pub in_selector: Option<String>,
    /// `locker="1"`.
    pub locker: bool,
    /// `familyvault="1"`.
    pub familyvault: bool,
    /// `flags=`, comma-split. Observed: `closed` (36 rows, all on a purse).
    pub flags: Vec<String>,
    /// Every attribute the wire sent that no field above reads, as `(name,
    /// value)` in wire order: one the wire grows is kept, not dropped.
    pub other: Vec<(String, String)>,
}

/// A container's capacity, decoded from a packed `in_max` / `on_max`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    /// Weight capacity in pounds.
    pub pounds: u32,
    /// Maximum item count; `None` means unlimited.
    pub max_items: Option<u32>,
}

impl InventoryItem {
    /// Decode a packed capacity: `v / 10` pounds, `v % 10` item count with
    /// 0 meaning unlimited.
    const fn decode_capacity(packed: u32) -> Capacity {
        Capacity {
            pounds: packed / 10,
            max_items: match packed % 10 {
                0 => None,
                n => Some(n),
            },
        }
    }

    /// Contents capacity, when this is a container (`in_max` nonzero).
    #[must_use]
    pub fn in_capacity(&self) -> Option<Capacity> {
        self.in_max.filter(|v| *v > 0).map(Self::decode_capacity)
    }

    /// Surface capacity, when things rest on this (`on_max` nonzero).
    #[must_use]
    pub fn on_capacity(&self) -> Option<Capacity> {
        self.on_max.filter(|v| *v > 0).map(Self::decode_capacity)
    }

    /// Whether the item holds things in either orientation.
    #[must_use]
    pub fn is_container(&self) -> bool {
        self.in_capacity().is_some() || self.on_capacity().is_some()
    }

    /// Whether the item can be picked up.
    ///
    /// `encum == -1`, or an unstated `encum` with `weight == -1`, marks a
    /// fixture. An item that states neither is assumed portable, which is the
    /// common case.
    #[must_use]
    pub fn can_pick_up(&self) -> bool {
        match self.encum {
            Some(e) => e != -1,
            None => self.weight != Some(-1),
        }
    }

    /// Whether the wire flagged the item closed.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.flags.iter().any(|f| f == "closed")
    }

    /// Whether the wire flagged the item locked.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.flags.iter().any(|f| f == "locked")
    }
}

/// An `<inventoryManager>` response: the whole item tree, assembled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InventoryResponse {
    /// `id=`: the request token this answers. Named `token` because that is
    /// what it is -- see the note in `parser/thin.rs`.
    pub token: String,
    /// `room=`: the room the snapshot was taken in.
    pub room: String,
    /// `root=`: set on a continuation response, echoing the cursor.
    pub root: Option<String>,
    /// `after=`: set on a continuation response, echoing the cursor.
    pub after: Option<String>,
    /// `state=`: the server's error marker, e.g. `stale`. `None` on a good
    /// response.
    pub state: Option<String>,
    /// The item rows, in wire order.
    pub items: Vec<InventoryItem>,
    /// Cursors saying the snapshot is incomplete.
    pub continuations: Vec<Continuation>,
}

/// An `<inventoryViewItem>` response: one item's detail sections.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemView {
    /// `id=`: the request token.
    pub token: String,
    /// `exist=`: the item being described.
    pub exist: String,
    /// `state=`: the server's error marker, or `malformed` when a `<prompt>`
    /// tore the block mid-send.
    pub state: Option<String>,
    /// `closed="1"`: the container is closed, so `look` says nothing about
    /// its contents. Presence is the signal, not the value.
    pub closed: bool,
    /// The `<result>` sections, in wire order.
    pub results: Vec<ItemDetail>,
}

/// A `<continuation>` cursor: the snapshot is paginated and there is more.
///
/// **Not yet seen in recorded sessions**, but typed rather than dropped. A
/// client answers one with
/// `_inventory manager <token> continue <room> <root> <last>`. A cursor we
/// fail to surface is a snapshot silently truncated at the page boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Continuation {
    /// `root=`: the container whose contents were cut off.
    pub root: String,
    /// `last=`: the last item id delivered under that root.
    pub last: String,
}

/// One `<result command=>` section of an `<inventoryViewItem>` response.
///
/// The section header is a tag of its own, and unassembled it would land in
/// `Frame::WindowHints` -- the window PLACEMENT bag. The response spans 7 to
/// 50 lines, so assembling it needs the parser's only multi-line capture
/// (`parser/view_item.rs`), bounded by lines as `parser.rs`'s MULTI-LINE
/// CAPTURES note requires.
///
/// Four per response, always the same four commands, in this order --
/// `look`, `inspect`, `analyze`, `recall`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemDetail {
    /// `command=`: which query this section answers.
    pub command: String,
    /// The section's prose, with physical line breaks preserved.
    ///
    /// The wire formats `analyze` and `inspect` with real lines -- indented
    /// tables and blank separators -- so flattening them runs the paragraphs
    /// together.
    pub text: String,
    /// Item links found in the prose, in order.
    ///
    /// This parser already types links, so keeping them costs nothing and
    /// means a frontend can make the nouns in a description clickable,
    /// exactly as the game intends.
    pub links: Vec<Link>,
}

/// `<roommeta>`: the room's environment, as the game's own codes.
///
/// Eight attributes, and the wire sends **all eight every time**, as
/// recorded sessions show:
///
/// ```sh
/// grep -oh '<roommeta [^>]*>' *.xml | grep -oE '[a-z]+=' | sort | uniq -c
/// ```
///
/// # The codes are NOT decoded here
///
/// `terrain="13"` and `climate="2"` are the game's own integers, and nothing
/// documents what they mean. Inventing a mapping would be fabricating a fact.
///
/// The protocol has been documented as sending `terrain='forest'`, and
/// today's wire sends `terrain="1"`, so the attribute has changed shape at
/// least once. That is the other reason to keep the code: it is what the
/// server said.
///
/// `Option` on every field: a tag that omits one has not said, and an
/// unknown is not a fabricated zero.
///
/// `attrs` is the whole tag as the wire had it, every attribute in order
/// with its value as a string: an attribute the typed fields do not name,
/// or a value that is not a number, is kept there and nowhere else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomMeta {
    /// Every attribute, in wire order, raw.
    pub attrs: super::Attrs,
    /// `weather=`. Observed: 0, 2.
    pub weather: Option<u32>,
    /// `bonfire=`. Observed: 0, 1 -- a flag in practice.
    pub bonfire: Option<u32>,
    /// `inside=`. Observed: 0, 1.
    pub inside: Option<u32>,
    /// `water=`. Observed: 0.
    pub water: Option<u32>,
    /// `sanctuary=`. Observed: 0, 1.
    ///
    /// The one a script asks about first: no combat in a sanctuary.
    pub sanctuary: Option<u32>,
    /// `realm=`. Observed: 15, 19.
    pub realm: Option<u32>,
    /// `climate=`. Observed: 1..=10.
    pub climate: Option<u32>,
    /// `terrain=`. Observed: 0..=14.
    pub terrain: Option<u32>,
    /// `locker=`. Observed once, `1`, in a room with a locker.
    pub locker: Option<u32>,
}

/// What an `<objectives>` update does to the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectivesAction {
    /// `full-refresh`: this IS the list now.
    FullRefresh,
    /// `patch-objective`: add or update these.
    Patch,
    /// `delete-objective`: remove these.
    Delete,
    /// `delete-group`: remove the rows its `<group>`s name -- a finished
    /// bounty, whose group's id is its row's.
    DeleteGroup,
    /// An action this parser has not seen. Kept rather than dropped, because
    /// a new verb is a protocol change and silently ignoring it would apply
    /// the wrong operation to the list.
    Other(&'static str),
}

impl ObjectivesAction {
    /// The wire's word.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        match text {
            "full-refresh" => Self::FullRefresh,
            "patch-objective" => Self::Patch,
            "delete-objective" => Self::Delete,
            "delete-group" => Self::DeleteGroup,
            // A leak-free `Other`: the three above are every action seen in
            // recorded sessions, so an unknown one is a change worth seeing
            // rather than a string worth keeping.
            _ => Self::Other("unrecognised"),
        }
    }
}

/// One quest or bounty on the objectives list.
///
/// In recorded sessions `type` and `id` are on every row, the others on
/// most, and `expires` almost never. So only the first two are guaranteed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Objective {
    /// `id=`, e.g. `"24330"`.
    pub id: String,
    /// `type=`. Observed: `QUEST`, `BOUNTY`.
    pub kind: String,
    /// `state=`. Observed: `available`, `offered`.
    pub state: Option<String>,
    /// `name=`, e.g. `"Shadow's Descent"`.
    pub name: Option<String>,
    /// `description=`. Carries newlines as `&#10;` on the wire.
    pub description: Option<String>,
    /// `location=`, e.g. `"The Rift"`.
    pub location: Option<String>,
    /// `cadence=`. Observed: `weekly`, `monthly`.
    pub cadence: Option<String>,
    /// `expires=`. Seen once in 1,067.
    pub expires: Option<String>,
    /// What doing it earns: its `<reward>` rows, in wire order.
    pub rewards: Vec<ObjectiveReward>,
    /// What can be done about it: its `<action>` rows, the command that
    /// accepts it among them.
    pub actions: Vec<ObjectiveAction>,
    /// Any other tag the wire sent between this row's open and its close,
    /// raw.
    pub children: Vec<String>,
    /// Every attribute the wire sent that no field above reads, as `(name,
    /// value)` in wire order: one the wire grows is kept, not dropped.
    pub other: Vec<(String, String)>,
}

/// One `<reward>` in an `<objective>`'s body:
/// `<reward type='experience' amount='5000'/>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectiveReward {
    /// `type=`. Seen: `experience`, `fame`.
    pub kind: String,
    /// `amount=`, when a number.
    pub amount: Option<u64>,
    /// Every attribute no field above reads, as `(name, value)`.
    pub other: Vec<(String, String)>,
}

/// One `<action>` in an `<objective>`'s body:
/// `<action type='accept' cmd='QUEST ACCEPT s24352'/>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectiveAction {
    /// `type=`. Seen: `accept`.
    pub kind: String,
    /// `cmd=`: the command that does it.
    pub command: String,
    /// Every attribute no field above reads, as `(name, value)`.
    pub other: Vec<(String, String)>,
}

/// One `<cli>` row of a `<cmdlist>` push: a dictionary entry from the server.
///
/// The same four fields as a row of `cmdlist1.xml`, because that file is the
/// client's CACHE of these pushes -- see [`CmdListUpdate`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CmdListEntry {
    /// `coord=`, e.g. `"2524,12785"`. The dictionary key.
    pub coord: String,
    /// `menu=`: the display template, e.g. `"sense @"`.
    pub label: String,
    /// `command=`: the command template, e.g. `"sense #"`.
    pub command: String,
    /// `menu_cat=`: the category, e.g. `"5_roleplay"`.
    pub category: String,
    /// Every attribute the wire sent that no field above reads, as `(name,
    /// value)` in wire order: one the wire grows is kept, not dropped.
    pub other: Vec<(String, String)>,
}

/// `<cmdlist>`: the server teaching the client new context-menu commands.
///
/// # This is how the dictionary stays current
///
/// A `<menu>` carries coordinates and no labels, so a client needs a
/// dictionary to render one. That dictionary is NOT static data a client is
/// expected to find: the server pushes changes to it and stamps a version.
///
/// As seen live, in a Wrayth-banner session:
///
/// ```text
/// <cmdlist><cli coord="2524,12785" menu="sense @" command="sense #"
///               menu_cat="5_roleplay"/>
///          <cli coord="2524,12784" menu="whisper @ about %"
///               command="whisper # about %" menu_cat="9_questions"/>
/// </cmdlist><cmdtimestamp data='1788300900.1.1.1'/>
/// ```
///
/// That timestamp is **exactly** the one in the Wrayth client's own
/// `cmdlist1.xml` header, which is what identifies the file as a cache of
/// these pushes rather than shipped data.
///
/// # A delta, not a full dump
///
/// The dictionary is over a thousand rows and the observed push carried
/// **2**: pushing every command each time would be a lot to send. Only one
/// push has been captured, so the merge is **additive**, the safe direction
/// to be wrong in either way.
///
/// # It arrives mid-session
///
/// Well after `<endSetup/>`, not in the login burst.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CmdListUpdate {
    /// The rows the server sent, in wire order.
    pub entries: Vec<CmdListEntry>,
}

/// A context menu the game returned for one object.
///
/// # What a menu is, and why it carries no labels
///
/// Right-click menus are **coordinate lookups**. The client asks with
/// `_menu #<exist id>`; the game answers with this, where every item is a
/// key into a command dictionary (`cmdlist1.xml`, 588 entries) and nothing
/// else. The dictionary maps each coordinate to a label and a command
/// template, in which `@` substitutes the object's noun and `#` its exist
/// id.
///
/// **The dictionary does not arrive at login.** Recorded logins carry
/// menus and no `<cmdlist>`, though the protocol has been documented as
/// sending it then -- so it is data a client ships, kept current by the
/// occasional push [`CmdListUpdate`] carries, and only the response below
/// is live.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// `id=`: which request this answers.
    pub id: String,
    /// `path=`, e.g. `" in #103330"` -- where the object is.
    pub path: Option<String>,
    /// `cat_list=`: the order to present categories in, e.g. `"1 2 3 6"`.
    pub categories: Vec<String>,
    /// The items, in wire order.
    pub items: Vec<MenuItem>,
}

/// One `<mi>`: a key into the command dictionary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuItem {
    /// `coord=`, e.g. `"2524,1703"`. The dictionary key.
    pub coord: Option<String>,
    /// `noun=`, which **disambiguates a repeated coordinate**.
    ///
    /// Not decoration: one real menu carries nine items all on coordinate
    /// `2524,1906`, separated only by this -- `amplify`, `codex`, `dust`,
    /// `instill`, `reshape`, `shatter`, `unbind`, `unlock`, `writing`.
    /// Dropping it collapses nine commands into one.
    pub noun: Option<String>,
    /// `menu_cat=`, which **overrides the dictionary's own category**.
    ///
    /// The dictionary gives each coordinate a category, and the wire may
    /// disagree: `2524,1639` is `5_roleplay` in `cmdlist1.xml` and arrives
    /// as `5_Survivalist's_Kit`. The game is grouping that item under the
    /// container it came from, so the wire's word wins.
    ///
    /// In recorded sessions `coord` is on nearly every item, `noun` and
    /// `menu_cat` on a few, and nothing else:
    ///
    /// ```sh
    /// grep -o '<mi [^>]*>' *.xml | grep -oE '[a-z_]+=' | sort | uniq -c
    /// ```
    pub menu_cat: Option<String>,
    /// Every attribute the wire sent that no field above reads, as `(name,
    /// value)` in wire order: one the wire grows is kept, not dropped.
    pub other: Vec<(String, String)>,
}

/// One row of an effects dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveEffect {
    /// `ActiveSpells`, `Buffs`, `Debuffs`, `Cooldowns`.
    pub category: String,
    /// The effect's id on the wire.
    pub id: String,
    /// Display text for the effect.
    pub text: String,
    /// Absolute epoch second the effect ends, when the wire said so.
    pub time: Option<u64>,
}

/// Widgets inside a dialog, as raw attribute bags.
///
/// Spinboxes, skins and the like are *toolkit* concepts; the wire fact is
/// only "the game sent an `<upDownEditBox>` with these attributes". One
/// shape keyed by [`kind`](Self::kind) keeps widget vocabulary out of this
/// crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogWidgets {
    /// **The WIDGET's own `id=`**, e.g. `exprLNK`, not the dialog's. The
    /// dialog is [`Self::dialog`].
    pub id: String,
    /// The `<dialogData>` this widget arrived inside, if any, as `Label`,
    /// `ProgressBar` and `InjuryImage` carry it.
    pub dialog: Option<String>,
    /// The wire tag that produced them: `cmdButton`, `dropDownBox`,
    /// `editBox`, `label`, `link`, `image`, `upDownEditBox`, `skin`, ...
    pub kind: String,
    // NO `clear` FIELD, and the absence is deliberate: "this set replaces the
    // dialog's contents" is on the wire as `clear='t'` or a self-closing
    // `<dialogData/>`, and `dispatch.rs` turns both into a separate
    // `Frame::ClearDialogData` ahead of the widgets. A consumer reads the
    // clear from that frame, in order, which is where the ordering
    // information lives.
    /// One bag per widget.
    pub widgets: Vec<super::Attrs>,
}

/// An Ebon Gate merchant, as one `<egMerchant>` tells of them: opening for
/// business, posting their rules, or closing.
///
/// `<egMerchant name= room= status= expires= time=>body</egMerchant>`, or
/// self-closing with no body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EbonGateMerchant {
    /// `name=`, entity-decoded and trimmed: who. A merchant is told apart
    /// from the others by this alone, without regard to case.
    pub name: String,
    /// `room=`, entity-decoded and trimmed: where they work, in the game's
    /// words; empty when absent.
    pub room: String,
    /// `status=`: what this tag says of them.
    pub status: MerchantStatus,
    /// `expires=`: the minutes they stay, counted from this tag; `None` when
    /// absent, zero or not a number.
    pub expires_min: Option<u32>,
    /// `time=`: an epoch second; `None` when absent, zero or not a number.
    pub time: Option<u32>,
    /// The body, with its links: the announcement of a `start`, the rules of
    /// a `rules`. Empty for the self-closing form.
    pub text: crate::runs::Runs,
    /// Every attribute, in wire order, the five above included.
    pub attrs: super::Attrs,
}

/// What an `<egMerchant>` says of its merchant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MerchantStatus {
    /// `start`: open for business; the body is their announcement.
    Start,
    /// `rules`: the body is their rules.
    Rules,
    /// `stop`: closed.
    Stop,
    /// A word not seen before, trimmed, as the wire spelled it; empty when
    /// `status=` is absent. Kept, not dropped: a new word is a protocol
    /// change worth seeing.
    Other(String),
}

impl MerchantStatus {
    /// The wire's word, read without regard to case.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let word = text.trim();
        match word.to_ascii_lowercase().as_str() {
            "start" => Self::Start,
            "rules" => Self::Rules,
            "stop" => Self::Stop,
            _ => Self::Other(word.to_owned()),
        }
    }
}

/// The most pixels a picture's `width=` or `height=` asks for: a larger
/// number is read as this.
pub const IMAGE_MOST: u32 = 1024;

/// A picture placed in the text: `<sagaImage src= alt= width= height=/>`,
/// as a Lich script sends it to its frontend; the game itself does not.
///
/// Where `src` may lead -- an https address, a data URI, a file in the
/// player's own folder -- is the drawing layer's to decide, as which of a
/// link's schemes may be opened is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImage {
    /// The stream it was placed in; `""` is the main window.
    pub stream: String,
    /// `src=`, entity-decoded and trimmed: where the picture is; empty when
    /// absent.
    pub src: String,
    /// `alt=`, trimmed: words for it; `None` when absent or empty.
    pub alt: Option<String>,
    /// `width=` in pixels, at most [`IMAGE_MOST`]; `None` when absent, zero
    /// or not a number.
    pub width: Option<u32>,
    /// `height=`, as `width`.
    pub height: Option<u32>,
    /// Every attribute, in wire order, the four above included.
    pub attrs: super::Attrs,
}
