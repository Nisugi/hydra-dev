//! The [`Frame`](super::Frame) enum: the vocabulary itself.
//!
//! The parent module, `frame`, keeps the account of the vocabulary and
//! re-exports this as `hydra_protocol::frame::Frame`.

use super::{
    ActiveEffect, Attrs, CmdListUpdate, DialogWidgets, EbonGateMerchant, InlineImage,
    InventoryResponse, ItemView, Link, Menu, Objective, ObjectivesAction, ProgressBar, RoomMeta,
    TextFrame,
};
use crate::runs::Runs;

/// One thing the game said.
///
/// [`Frame::UnknownTag`] and [`Frame::MalformedTag`] exist, and neither is
/// optional, because Simutronics changes the protocol without notice: an
/// unmodelled tag must reach the user as text and a log, never panicking and
/// never silently dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Frame {
    // --- text and framing -------------------------------------------------
    /// A run of display text with the markup that was open around it.
    Text(TextFrame),
    /// `<prompt time=>`. The resync barrier; see [`crate::parser`].
    Prompt {
        /// `time=` as a string (epoch seconds on the wire); empty when absent.
        time: String,
        /// The body, e.g. `>` or `HR>`: entity-decoded, control characters
        /// stripped.
        text: String,
    },
    /// `<spell>` -- the currently prepared spell. A spell prepared comes
    /// as an object, `<spell exist='spell'>Tangleweed</spell>`, and none as
    /// `<spell>None</spell>`. In recorded sessions every one of the first kind
    /// carries `exist='spell'`, and none of the second carries anything.
    Spell {
        /// The body as display text: nested markup removed, entity-decoded,
        /// control characters stripped.
        text: String,
        /// As a hand's: from `exist=`, so the spell hand is a link, `#spell`.
        link: Option<Link>,
    },
    /// `<left exist= noun=>` -- left hand contents.
    LeftHand {
        /// The body as display text, as `Spell::text` is.
        item: String,
        /// From `href=`, else `exist=`/`noun=`, else `cmd=`; `None` when the
        /// tag carries none of them.
        link: Option<Link>,
    },
    /// `<right exist= noun=>` -- right hand contents.
    RightHand {
        /// The body as display text, as `Spell::text` is.
        item: String,
        /// From `href=`, else `exist=`/`noun=`, else `cmd=`; `None` when the
        /// tag carries none of them.
        link: Option<Link>,
    },

    // --- timers -----------------------------------------------------------
    /// `<roundTime value=>` -- absolute epoch second the roundtime ends.
    RoundTime {
        /// `value=`, epoch seconds. A tag whose value is absent or not a
        /// number is no timer of zero: it is [`Frame::MalformedTag`]
        /// (`parser/thin.rs`).
        value: u32,
    },
    /// `<castTime value=>`.
    CastTime {
        /// `value=`: the epoch second the cast time ends, not a duration.
        /// Absent or not a number, the tag is
        /// [`Frame::MalformedTag`], as a roundtime's is.
        value: u32,
    },
    /// `<timer>`, read as the aim timer. The parser does not check `id=`
    /// (`parser/thin.rs`, the `"timer"` arm): every `<timer>` lands here, and
    /// `aimTimer` is the only id this was written for.
    AimTime {
        /// `value=` as a whole number. Absent or not a number, the tag is
        /// [`Frame::MalformedTag`], as a roundtime's is.
        value: u32,
    },

    /// `<vellumTimer id= value=>`: a timer of the player's own, as a Lich
    /// script sets one -- the game never sends it.
    Timer {
        /// `id=`: the timer's name, never empty.
        id: String,
        /// `value=`: the epoch second it ends, as a roundtime's; 0 clears
        /// it. A tag with no name, or no number here, is
        /// [`Frame::MalformedTag`].
        value: u32,
        /// `category=`: the list it shows in, as the player names it --
        /// `buff`, `debuff`, `active spell`, `cooldown`, `custom`; none,
        /// the player's own.
        category: Option<String>,
    },

    // --- room and vitals --------------------------------------------------
    /// `<resource picture=>`.
    RoomPicture {
        /// `picture=`. Only emitted when it parses as a number; a `<resource>`
        /// without one becomes `Structural`.
        id: u32,
    },
    /// `<progressBar>`, bare or inside `<dialogData>`.
    ProgressBar(ProgressBar),
    /// `<label id= value=>`, and **which dialog enclosed it**.
    ///
    /// The dialog is load-bearing for the same reason it is on
    /// [`ProgressBar`] and
    /// [`Self::InjuryImage`]: `<label id='yourLvl'>` means a character level
    /// inside `expr` and a map legend inside `mapViewMain`, and the id alone
    /// cannot tell them apart.
    Label {
        /// `id=`.
        id: String,
        /// `value=`.
        value: String,
        /// The enclosing `<dialogData id=>`, if any.
        dialog: Option<String>,
        /// Every attribute, in wire order. `<label>` carries its layout --
        /// `top`/`left`/`width`/`height`/`align` in `character_info.xml` --
        /// beyond `id` and `value`, and none of it is dropped.
        attrs: Attrs,
    },
    /// `<compass><dir value=>` -- the obvious exits, as direction tokens.
    Compass {
        /// Each `<dir value=>`, entity-decoded, in wire order; a `<dir>`
        /// without `value=` is skipped.
        directions: Vec<String>,
    },
    /// `<component id=>` / `<compDef id=>` -- a named slice of the room.
    ///
    /// **`body` is parsed, not raw.** Storing the inner XML string verbatim
    /// would hand markup to the layer above and make it re-parse, which is
    /// what this crate exists to prevent. [`Runs`] carries it parsed.
    Component {
        /// `id=`, e.g. `room objs`; empty when absent.
        id: String,
        /// The tag's body, parsed into styled runs.
        body: Runs,
    },
    /// `<pushStream id=>`.
    StreamPush {
        /// `id=` of the `<pushStream>`, or of a paired `<stream>` /
        /// `<dynaStream>`; empty when absent.
        id: String,
    },
    /// `<crtrStatus exist= ...>`; `attrs` raw so the layer above owns the
    /// flag-name mapping.
    CreatureStatus {
        /// The creature's `exist=` id (there is no `id=`); empty when absent.
        id: String,
        /// Every attribute, in wire order, `exist` included.
        attrs: Attrs,
    },
    /// `<roommeta .../>`: the room's environment codes.
    RoomMeta(RoomMeta),

    // --- stream stack -----------------------------------------------------
    /// `<popStream/>`, bare or `<popStream id=>`.
    StreamPop {
        /// The stream closed: `id=` of a `<popStream>`, or the stream a
        /// `</stream>` / `</dynaStream>` ended. `None` for a bare
        /// `<popStream/>`, which closes whichever is current.
        id: Option<String>,
    },
    /// Synthesized when a `<prompt>` force-closes a stream nobody popped.
    StreamPopForced {
        /// The stream that was still open; emitted innermost first, before the
        /// `Prompt`.
        id: String,
    },
    /// Synthesized by the stream stack when an inner stream ends.
    StreamResume {
        /// The enclosing stream, current again. Not emitted when the stack
        /// empties: that is the main window, which `StreamPop` already implies.
        id: String,
    },
    /// `<clearStream id=>`.
    ClearStream {
        /// `id=` of the `<clearStream>` or `<clearDynaStream>`; empty when
        /// absent.
        id: String,
        /// Every attribute the tag carried, `id=` included: some carry
        /// `ifClosed=`, where the clearing goes when the window is shut.
        attrs: Attrs,
    },
    /// `<clearDialogData>`, or an empty `<dialogData>`.
    ClearDialogData {
        /// `id=`: the dialog to clear; empty when absent.
        id: String,
    },
    /// `<closeDialog>` / `<closedialog>`.
    CloseDialog {
        /// `id=`: the dialog to close; empty when absent.
        id: String,
    },
    /// `<exposeDialog>` / `<exposeStream>` / `<exposeContainer>`.
    Expose {
        /// The tag name, spelled as received: which of the three it was.
        kind: String,
        /// `id=`: the dialog, stream or container to expose; empty when absent.
        id: String,
    },
    /// `<deleteContainer id=>`.
    DeleteContainer {
        /// `id=`: the container to delete; empty when absent.
        id: String,
    },
    /// Placement attrs riding a `<streamWindow>`/`<openDialog>`/`<container>`.
    WindowHints {
        /// `id=`, or the tag name when absent. Always the tag name for
        /// client-configuration tags such as `mode` and `settingsInfo`.
        id: String,
        /// Every attribute, in wire order.
        attrs: Attrs,
    },
    /// `<playerID id=>`: the game's number for this character, sent once in
    /// every login burst.
    ///
    /// Typed for [`Frame::EndSetup`]'s reason: a consumer keys on it (the
    /// model's "is that link me?", for the group's leader), and matching a
    /// `WindowHints` bag by its id string is re-reading markup. `id` is the
    /// tag's one attribute, a number, so nothing the bag carried is lost.
    PlayerId {
        /// `id=`, verbatim; empty when absent.
        id: String,
    },
    /// `<settingsInfo client= major= crc= instance=>`: which of the game's
    /// instances this connection plays, by the game's own code, and the
    /// client settings it expects. Sent once in every login burst
    /// (`tests/fixtures/login_setup.xml`).
    ///
    /// Typed for [`Frame::PlayerId`]'s reason: a consumer keys on it. The
    /// model keeps `instance`, which is how Lich knows which game it is in,
    /// for a Lich handed the login late; and matching a `WindowHints` bag by
    /// its id string is re-reading markup. The other attributes ride in
    /// `attrs`, so nothing the bag carried is lost.
    SettingsInfo {
        /// `instance=`, verbatim; `None` when absent.
        instance: Option<String>,
        /// Every attribute, in wire order.
        attrs: Attrs,
    },
    /// `<endSetup/>`: the login setup is over. The session keys `Ready` on the
    /// first `<prompt>` after it. Typed rather than left in a `WindowHints`
    /// bag, which a consumer could only recognise by string; unit because the
    /// tag has no attributes, and every one seen in recorded sessions is bare.
    EndSetup,
    /// `<app char= game= title=>` -- who this connection is, and where.
    ///
    /// **`game` is the INSTANCE**, and a multi-session client needs it. The
    /// wire sends `<app char="Alderin" game="Prime" title="GemStone IV:
    /// Alderin [Prime]"/>` (as in `tests/fixtures/login_setup.xml`), and
    /// Prime, Platinum, Shattered and Test are separate worlds: the same
    /// character name in two of them is two different characters.
    ///
    /// `title` is kept rather than derived: it is what the game says to put in
    /// a window title bar, and reassembling it from the other two would be
    /// guessing at a format the server already sent.
    AppInfo {
        /// `char=`: the character's name; empty when absent.
        character: String,
        /// The instance: `Prime`, `Platinum`, `Shattered`, `Test`.
        game: String,
        /// The window title the game suggests, verbatim.
        title: String,
    },
    /// `<nav rm=>` -- the room changed. **`None` for a bare `<nav/>`**: a real
    /// shape meaning "arrived, and this room has no UID" (`DragonRealms`
    /// sends it). An empty string here could not be told from a UID.
    RoomId {
        /// `rm=`, entity-decoded; `None` for a bare `<nav/>`.
        id: Option<String>,
    },
    /// `<streamWindow id= title= subtitle= ...>`.
    ///
    /// `id`, `title` and `subtitle` are lifted because windows render them.
    /// Everything else rides in [`attrs`](Self::StreamWindow::attrs) rather
    /// than being dropped: a census of a 1,547-file corpus sample found
    /// 1,176,686 `<streamWindow>` carrying **15 distinct attribute names**,
    /// of which only three were kept. `location` (1,169,402) and `target`
    /// (1,163,813) are on ~99% of them, and `ifClosed` (602,513),
    /// `resident` (605,219) and `styleIfClosed` (1,353) are all live.
    StreamWindow {
        /// `id=`: the stream this window shows; empty when absent.
        id: String,
        /// `title=`; `None` when absent.
        title: Option<String>,
        /// `subtitle=`; `None` when absent.
        subtitle: Option<String>,
        /// Every attribute the tag carried, including the three above.
        attrs: Attrs,
    },

    // --- status -----------------------------------------------------------
    /// `<image id= name=>`, and **which dialog enclosed it**.
    ///
    /// The name says injuries because that is the one use worth modelling, but
    /// the tag is not exclusive to them: MEASURED over 24 files, 1,313 of 2,155
    /// `<image>` tags are `nomap.jpg` map tiles and ~50 are toolbar buttons.
    /// `dialog` is what separates them, exactly as it does for
    /// [`ProgressBar`] -- the same tag shape meaning
    /// different things depending on the dialog that encloses it.
    ///
    InjuryImage {
        /// `id=`. The body part, when `dialog` is `injuries`.
        id: String,
        /// `name=`. The severity (`Injury1`..`Scar3`), or the part's own name
        /// when it is unhurt.
        name: String,
        /// The enclosing `<dialogData id=>`, if any.
        dialog: Option<String>,
        /// Every attribute, in wire order. Not only layout: the toolbar
        /// `<image>`s in `inventory_container.xml` carry `cmd=`, `echo=` and
        /// `tooltip=` -- a button's whole behaviour -- beyond `id` and `name`.
        attrs: Attrs,
    },
    /// `<indicator id= visible=>`.
    StatusIndicator {
        /// `id=` verbatim, `Icon` prefix kept (e.g. `IconSTUNNED`); empty when
        /// absent.
        id: String,
        /// True only when `visible='y'`; any other value, or none, is false.
        active: bool,
    },
    /// A row of `ActiveSpells` / `Buffs` / `Debuffs` / `Cooldowns`.
    ActiveEffect(ActiveEffect),
    /// `<objectives action=>` and the `<objective>` rows it carries.
    ///
    /// One frame, like [`Frame::MenuResponse`] and for the same reason: as
    /// separate frames the rows would land in [`Frame::WindowHints`] -- the
    /// placement-attrs bag, which is not what a quest is -- apart from the
    /// action. An update that says `delete-objective` is meaningless apart
    /// from the rows it deletes.
    ObjectivesUpdate {
        /// What to do with `entries`.
        action: ObjectivesAction,
        /// The rows, in wire order.
        entries: Vec<Objective>,
    },
    /// A context menu the game built for one object: `<menu>` and its
    /// `<mi>` items, as **one** frame.
    ///
    /// As separate frames the items would carry an empty `id`, orphaned from
    /// the menu they answer, and no consumer could tell which request they
    /// belonged to. A menu opens and closes on one line, even one of 60
    /// items, so the envelope is assembled here, as `<component>` is.
    MenuResponse(Menu),
    /// `<cmdlist>`: dictionary rows the server is teaching us.
    ///
    /// One frame carrying its `<cli>` children, for the same reason
    /// [`Frame::MenuResponse`] is: the rows are the payload, and as separate
    /// `WindowHints` bags nothing would join them.
    CmdListUpdate(CmdListUpdate),
    /// `<cmdtimestamp data=>`: the dictionary version the server just sent.
    ///
    /// Separate from [`Frame::CmdListUpdate`] because the wire sends it as a
    /// separate tag, and because it is meaningful alone: a timestamp with no
    /// rows says the client is already current.
    CmdTimestamp {
        /// `data=`, as sent; empty when absent.
        version: String,
    },

    // --- dialogs and quickbar ---------------------------------------------
    /// `<switchQuickBar id=>`.
    QuickbarSwitch {
        /// `id=`: the quickbar to show; empty when absent.
        id: String,
    },
    /// `<openDialog>` / `<opendialog>`.
    DialogOpen {
        /// `id=`: the dialog's name; empty when absent.
        id: String,
        /// `title=`; always `None` when the frame came from `<dialogData>`.
        title: Option<String>,
        /// Every attribute, in wire order.
        attrs: Attrs,
    },
    /// A resident `<openDialog>` panel.
    DialogPanelOpen {
        /// `id=`: the panel's name; empty when absent.
        id: String,
        /// `title=`; `None` when absent.
        title: Option<String>,
        /// Every attribute, in wire order, `resident='true'` among them.
        attrs: Attrs,
    },
    /// Widgets inside a dialog, as raw attribute bags.
    ///
    /// Spinboxes, skins and the like are *toolkit* concepts; the wire fact is
    /// only "the game sent an `<upDownEditBox>` with these attributes". One
    /// variant keyed by [`DialogWidgets::kind`] keeps widget vocabulary out
    /// of this crate: every widget tag is the same shape, so it is one
    /// variant.
    DialogWidgets(DialogWidgets),

    // --- containers and inventory -----------------------------------------
    /// `<container id= title= target=>`.
    ///
    /// Everything else rides in [`attrs`](Self::Container::attrs), as a
    /// stream window's does: the committed fixtures' containers carry
    /// `location=`, `save=` and `resident=` too. `location` is where a
    /// frontend puts the container's window.
    Container {
        /// `id=`; empty when absent.
        id: String,
        /// `title=`; `None` when absent.
        title: Option<String>,
        /// `target=`, entity-decoded; `None` when absent.
        target: Option<String>,
        /// Every attribute the tag carried, including the three above.
        attrs: Attrs,
    },
    /// `<clearContainer id=>`.
    ClearContainer {
        /// `id=`: the container to empty; empty when absent.
        id: String,
    },
    /// `<inv id=>` -- one item in a container.
    ContainerItem {
        /// `id=` of the `<inv>`: the container the item is in; empty when
        /// absent.
        container_id: String,
        /// The tag's body, parsed into styled runs.
        content: Runs,
    },
    /// `<inventoryManager>`: a whole-inventory snapshot, assembled.
    ///
    /// One frame, like [`Frame::MenuResponse`] and
    /// [`Frame::ObjectivesUpdate`]: a snapshot is only a snapshot whole. See
    /// [`InventoryResponse`] for the fields.
    InventoryManager(InventoryResponse),
    /// `<inventoryViewItem>`: one item's detail, assembled across lines.
    ///
    /// The parser's only multi-line capture; `parser/view_item.rs` says
    /// why. See
    /// [`ItemView`] for the fields.
    InventoryViewItem(ItemView),

    // --- misc -------------------------------------------------------------
    /// `<launchURL>` / `<LaunchURL>`. The scheme allowlist is the UI's job.
    LaunchUrl {
        /// `src=`, else `url=`, entity-decoded; empty when neither is present.
        url: String,
    },
    /// `<pulse min= max= mana=>`.
    Pulse {
        /// True only when `mana="1"`; the wire sends `0` about as often.
        mana: bool,
        /// `min=` in seconds, `46` when absent -- which it always is on the
        /// wire seen so far.
        min: u32,
        /// `max=` in seconds, `75` when absent, as `min` is.
        max: u32,
    },
    /// `<worldEvent realm= expires=>`.
    WorldEvent {
        /// `realm=`, entity-decoded; empty when absent.
        realm: String,
        /// `expires=` as a whole number; `None` when absent or not one.
        expires_min: Option<u32>,
        /// The tag's body as display text, nested markup removed.
        text: String,
    },
    /// `<egMerchant name= room= status= expires= time=>`: an Ebon Gate
    /// merchant opening, posting their rules, or closing.
    EbonGateMerchant(EbonGateMerchant),
    /// `<sagaImage src= alt= width= height=/>`, either spelling: a picture
    /// placed in the text by a Lich script.
    InlineImage(InlineImage),
    /// `<PantheonStatus value=>`.
    PantheonStatus {
        /// `value=` as a whole number; `0` when absent or not a number.
        value: u32,
    },
    /// The player's own typed command, echoed back in the log.
    ///
    /// It arrives as `<!-- CLIENT --><c>;go2 3609<!-- ENDCLIENT -->`, and it
    /// is how a replay knows what the player did, which for a client that
    /// replays its own logs as test fixtures is the difference between a
    /// reproducible session and a one-sided transcript.
    ClientCommand {
        /// The text after `<c>` in the region, e.g. `;go2 3609`:
        /// entity-decoded, control characters stripped.
        command: String,
    },
    /// The login `<settings>` blob arrived and was consumed whole.
    ///
    /// A client-configuration document -- window layout, palettes, highlight
    /// strings, macros -- not game protocol. It carries dozens of element
    /// names of its own (`h`, `dc`, `cmdline`, `ignores`, `panels`,
    /// `toggles`, ...), all on one line.
    ///
    /// The frame records that the blob arrived, because a login is worth
    /// seeing in a replay; its contents are not modelled here.
    ClientSettings,

    // --- the escape hatches, both mandatory -------------------------------
    /// A tag this parser does not model, carried whole.
    ///
    /// `raw` is the original bytes, so a diagnosing reader sees exactly what
    /// the game sent. It is the one place raw markup crosses the vocabulary
    /// boundary. Words in angle brackets that cannot be an element are not
    /// this: the text scanner keeps them as prose (`text::is_prose`).
    ///
    /// It is a type of its own, not `Text`, so a consumer can tell "the game
    /// said something new" from "the game said hello".
    UnknownTag {
        /// The tag name, as spelled on the wire.
        name: String,
        /// The tag as received; a close tag is rebuilt as `</name>`.
        raw: String,
    },
    /// A tag that arrived and whose effect is not carried by any
    /// neighbouring frame's fields.
    ///
    /// Nothing that comes in is dropped: a known close form or self-closing
    /// form with nothing to model emits this, so every consumer can see it.
    ///
    /// Distinct from [`Frame::UnknownTag`] on purpose: an `UnknownTag` means
    /// the protocol changed and someone should look, a `Structural` means the
    /// protocol did exactly what it always does and there is nothing to model.
    /// Collapsing them would cry wolf on every `</a>`.
    ///
    /// `raw` is the original bytes, so nothing is unrecoverable. Use
    /// [`Frame::is_structural`] to filter these out; most consumers want to.
    Structural {
        /// The tag name, e.g. `a` for a `</a>`.
        name: String,
        /// The tag as received; a close tag is rebuilt as `</name>`.
        raw: String,
    },
    /// A tag that cannot be read: one that never closed before the line
    /// ended, or a timer whose value is not a number.
    ///
    /// Treating the unclosed fragment as text would silently desync the
    /// stream. Typed here so the case is visible, testable, and cannot be
    /// mistaken for prose. A timer read as zero instead would end a roundtime
    /// the game never ended.
    MalformedTag {
        /// The tag as received: the unterminated text through the end of the
        /// line, or the whole timer tag.
        raw: String,
    },
}
