//! The thin tier: a typed frame for every wire tag not modelled in depth.
//!
//! Room, prompt and vitals have real handlers in `dispatch.rs`. Everything
//! else lands here, and it still **parses and renders**: a typed variant
//! carrying the wire's own attributes, never a `todo!()` and never a drop.

use super::inner::inner_display_text;
use crate::frame::{ActiveEffect, Attrs, DialogWidgets, Frame};
use crate::tags;
use crate::text;

/// Shortest interval between pulses, in seconds.
///
/// The wire sends `<pulse mana="1"/>` bare -- the only form in a 272-file
/// corpus sample, 1,419 of 1,419 occurrences -- so the interval is implied
/// rather than stated and a default is the only way to have one. `0` would
/// claim the pulse is instantaneous. Measured over 4,068 gaps between two
/// pulses in 250 Lich logs: 45 seconds at the fifth percentile, 60 at the
/// median, 75 at the ninety-fifth, spread evenly between, each gap its own.
const PULSE_MIN_SECS: u32 = 45;

/// Longest interval between pulses, in seconds. See [`PULSE_MIN_SECS`].
const PULSE_MAX_SECS: u32 = 75;

/// The thin tier: a typed frame carrying the wire's own attributes.
///
/// A name in [`tags::is_known`] gets its
/// variant; a name that is not gets [`Frame::UnknownTag`] with the raw bytes,
/// so a protocol change announces itself instead of being swallowed.
pub(super) fn thin_frame(name: &str, tag: &str, dialog: Option<&str>) -> Frame {
    // Built on demand, not up front. Most arms never read the bag -- the
    // hands, the timers, `indicator` -- and building it eagerly would walk
    // every attribute of every one of them into owned strings only to drop
    // them: in a release build, 1M `parse_line` calls over `<indicator>`,
    // `<roundTime>`, `<left>` and `<spell>` take ~800 ms eager against
    // ~480 ms lazy. The paired ones are worse than wasted: `attributes` over
    // `<left exist=..>sword</left>` walks the body too.
    let attrs = || -> Attrs { text::attributes(tag) };
    let id = || text::attribute(tag, "id").unwrap_or_default();
    match name {
        "spell" => Frame::Spell {
            text: inner_display_text(tag),
            link: text::link_from_tag(tag),
        },
        "left" => Frame::LeftHand {
            item: inner_display_text(tag),
            link: text::link_from_tag(tag),
        },
        "right" => Frame::RightHand {
            item: inner_display_text(tag),
            link: text::link_from_tag(tag),
        },
        // A timer whose value is not a number -- absent, negative, too large,
        // or words -- is a tag that cannot be read, not a timer of zero: a
        // zero ends a roundtime the game never ended. The frame keeps its
        // bytes, and the model leaves the timer as it was.
        "roundTime" | "castTime" | "timer" => {
            let Some(value) = text::attribute_u32(tag, "value") else {
                return Frame::MalformedTag {
                    raw: tag.to_owned(),
                };
            };
            match name {
                "roundTime" => Frame::RoundTime { value },
                "castTime" => Frame::CastTime { value },
                _ => Frame::AimTime { value },
            }
        }
        // KNOWN LIMIT, measured and deliberately not closed: a `<label>` with
        // a BODY (`<label id='x'>text</label>`) reports an empty `value` and
        // its text arrives as a separate `Text` frame.
        //
        // The body fallback below only fires for a body on the open tag, and
        // `<label>` is not in `is_paired`, so the paired form never reaches
        // here whole. Adding it there would close the gap -- and it is not
        // worth the line, because the form does not exist on this wire:
        //
        //   $ grep -h -o '<label'   <272 stratified files> | wc -l  -> 1486284
        //   $ grep -h -o '</label>' <272 stratified files> | wc -l  ->       0
        //
        // 1,486,284 opens, zero closes. Every one is self-closing with
        // `value=`. UPGRADE TRIGGER: a non-zero `</label>` count in the corpus
        // replay means adding `"label"` to `is_paired` in `parser.rs`.
        "label" => Frame::Label {
            id: id(),
            value: text::attribute(tag, "value").unwrap_or_else(|| inner_display_text(tag)),
            dialog: dialog.map(str::to_owned),
            attrs: attrs(),
        },
        "crtrStatus" => Frame::CreatureStatus {
            id: text::attribute(tag, "exist").unwrap_or_default(),
            attrs: attrs(),
        },
        "roommeta" => Frame::RoomMeta(room_meta(tag)),
        "closeDialog" | "closedialog" => Frame::CloseDialog { id: id() },
        "exposeDialog" | "exposeStream" | "exposeContainer" => Frame::Expose {
            kind: name.to_owned(),
            id: id(),
        },
        "deleteContainer" => Frame::DeleteContainer { id: id() },
        "app" => Frame::AppInfo {
            character: text::attribute(tag, "char").unwrap_or_default(),
            // `game` is the instance, and two characters of the same name in
            // Prime and Platinum are two different characters -- so a
            // multi-session client cannot identify a session without it.
            game: text::attribute(tag, "game").unwrap_or_default(),
            title: text::attribute(tag, "title").unwrap_or_default(),
        },
        "image" => Frame::InjuryImage {
            id: id(),
            name: text::attribute(tag, "name").unwrap_or_default(),
            dialog: dialog.map(str::to_owned),
            attrs: attrs(),
        },
        // The `Icon` prefix is kept, deliberately. The wire id IS
        // `IconSTUNNED` in all 22,749 occurrences across a 272-file sample,
        // and stripping is a rename: it makes the frame disagree with the
        // bytes. Parsing is here and naming above; the layer that wants
        // `STUNNED` can strip five characters.
        //
        // `visible=` absent is treated as inactive, and that is safe rather
        // than merely convenient: the attribute is present in all 22,749 of
        // those occurrences, so "absent" is not a case the wire produces.
        "indicator" => Frame::StatusIndicator {
            id: id(),
            active: text::attribute(tag, "visible").as_deref() == Some("y"),
        },
        // `<objectives>` has NO arm here, deliberately. It is a paired tag,
        // so every form of it -- self-closing, empty, or carrying rows --
        // reaches `dispatch::objectives` and never this function. An arm
        // here would be unreachable code that nothing tests.
        //
        // A stray `<objective>` outside any envelope IS reachable: typed as
        // itself rather than falling through to the placement-attrs bag.
        "objective" => stray_objective(tag),
        // A `<menu>` is assembled whole in `dispatch.rs`, every form of it,
        // and never reaches here: it has no arm, as `<objectives>` has none.
        // This is the stray-item path -- an `<mi>` outside any menu, which
        // the wire is not known to send. Typed as a one-item menu with no id
        // rather than dropped, so a wire change goes visible instead of
        // silent.
        "mi" => Frame::MenuResponse(crate::frame::Menu {
            id: id(),
            path: text::attribute(tag, "path"),
            categories: Vec::new(),
            items: vec![crate::parser::dispatch::menu_item(tag)],
        }),
        "switchQuickBar" => Frame::QuickbarSwitch { id: id() },
        "vellumTimer" => script_timer(tag),
        "openDialog" | "opendialog" => {
            let title = text::attribute(tag, "title");
            if text::attribute(tag, "resident").as_deref() == Some("true") {
                Frame::DialogPanelOpen {
                    id: id(),
                    title,
                    attrs: attrs(),
                }
            } else {
                Frame::DialogOpen {
                    id: id(),
                    title,
                    attrs: attrs(),
                }
            }
        }
        "cmdButton" | "closeButton" | "dropDownBox" | "editBox" | "upDownEditBox" | "skin"
        | "link" | "menuLink" | "sep" | "checkBox" | "radio" | "hScrollBar" | "vScrollBar" => {
            Frame::DialogWidgets(DialogWidgets {
                id: id(),
                dialog: dialog.map(str::to_owned),
                kind: name.to_owned(),
                widgets: vec![attrs()],
            })
        }
        // Containers, inventory and the remaining singletons live in
        // `thin_frame_rest` so neither function exceeds the 100-line clippy
        // ceiling; the split is alphabetically arbitrary but the boundary is
        // stable, and both halves are one flat match.
        _ => thin_frame_rest(name, tag),
    }
}

/// The second half of [`thin_frame`]: containers, inventory, and the rest.
fn thin_frame_rest(name: &str, tag: &str) -> Frame {
    let id = || text::attribute(tag, "id").unwrap_or_default();
    match name {
        "container" => Frame::Container {
            id: id(),
            title: text::attribute(tag, "title"),
            target: text::attribute(tag, "target"),
            attrs: text::attributes(tag),
        },
        "clearContainer" => Frame::ClearContainer { id: id() },
        // The dictionary version the server just stated. Typed rather than
        // bagged because a client compares it against what it holds to know
        // whether it is current.
        "cmdtimestamp" => Frame::CmdTimestamp {
            version: text::attribute(tag, "data").unwrap_or_default(),
        },
        // An inventory response's token is carried in `id=`, not in an
        // attribute called `token`: reading `token` would leave the field
        // always empty, so no response could be matched to its request.
        // `inventoryManager` and `inventoryViewItem` are assembled rather
        // than thinned -- one in `dispatch.rs` (its body is `<i>` children on
        // one line), one in `view_item.rs` (its body spans lines). Neither
        // reaches this function.
        "launchURL" | "LaunchURL" => Frame::LaunchUrl {
            url: text::attribute(tag, "src")
                .or_else(|| text::attribute(tag, "url"))
                .unwrap_or_default(),
        },
        // `mana` is the attribute's VALUE, not its presence. Presence carries
        // no information at all: the wire always sends the attribute, and
        // over 272 corpus files the split is almost exactly even -- 710
        // `mana="1"` against 709 `mana="0"`. The two alternate, and `1` says
        // the NEXT pulse brings mana: over 4,307 pulses in 250 Lich logs the
        // mana bar rose with a pulse 708 times, every one of them `mana="0"`,
        // the pulse after a `mana="1"`.
        //
        // The `min`/`max` defaults of 45/75 are load bearing: every `<pulse>`
        // in that sample is bare (`<pulse mana="1"/>`), so the wire states
        // the alternation and leaves the interval implied.
        "pulse" => Frame::Pulse {
            mana: text::attribute(tag, "mana").as_deref() == Some("1"),
            min: text::attribute_u32(tag, "min").unwrap_or(PULSE_MIN_SECS),
            max: text::attribute_u32(tag, "max").unwrap_or(PULSE_MAX_SECS),
        },
        "worldEvent" => Frame::WorldEvent {
            realm: text::attribute(tag, "realm").unwrap_or_default(),
            expires_min: text::attribute_u32(tag, "expires"),
            text: inner_display_text(tag),
        },
        "PantheonStatus" => Frame::PantheonStatus {
            value: text::attribute_u32(tag, "value").unwrap_or_default(),
        },
        // `dynaStream` and `clearDynaStream` are NOT window declarations --
        // they feed and clear a streamBox control -- and are handled in
        // `dispatch.rs` beside `<stream>`. `stream` itself is not in this arm
        // for the same reason: every form of it is handled in `dispatch.rs`,
        // and a name here would only invite the next caller of `thin_frame`
        // to declare a window nobody sent.
        "streamId" => Frame::StreamWindow {
            id: id(),
            title: text::attribute(tag, "title"),
            subtitle: text::attribute(tag, "subtitle"),
            attrs: text::attributes(tag),
        },
        // A known tag with no dedicated variant still becomes one: an effect
        // row when it looks like one, otherwise a window hint carrying its
        // attributes. Nothing is dropped.
        _ if tags::is_known(name) => known_fallback(name, tag),
        // Unmodelled markup, carried whole, never dropped.
        _ => Frame::UnknownTag {
            name: name.to_owned(),
            raw: tag.to_owned(),
        },
    }
}

/// A known tag with no dedicated variant.
fn known_fallback(name: &str, tag: &str) -> Frame {
    let attrs = text::attributes(tag);
    match name {
        // Typed, not a bag: the session's readiness gate keys on it, and
        // matching a `WindowHints` by its id string is re-reading markup.
        "endSetup" => Frame::EndSetup,
        // Typed for the same reason: the model's "is that link me?" keys on it.
        "playerID" => Frame::PlayerId {
            id: text::attribute(tag, "id").unwrap_or_default(),
        },
        // Typed for the same reason: a Lich started late is told its game
        // by it.
        "settingsInfo" => Frame::SettingsInfo {
            instance: text::attribute(tag, "instance"),
            attrs,
        },
        "settings" | "sentSettings" | "presets" | "palette" | "macros" | "mode" | "FEVersion"
        | "LichWebUI" => Frame::WindowHints {
            id: name.to_owned(),
            attrs,
        },
        // `reward` is NOT here, though it looks like an effect row. The wire
        // sends `<reward type='fame' amount='20000'/>` -- self-closing, with
        // neither `id` nor `time` nor body text -- so every field this arm
        // reads would be absent, and the result an empty husk with `type`
        // and `amount` dropped on the floor. In a 1,547-file corpus sample
        // every `<reward>` has that shape, `type` being `fame` or
        // `experience`.
        //
        // Falling through to `WindowHints` below carries `attrs` whole, which
        // keeps `type` and `amount` and anything Simutronics adds later, such
        // as a `<reward type='custom' label='...'/>`.
        "celebration" => Frame::ActiveEffect(ActiveEffect {
            category: name.to_owned(),
            id: text::attribute(tag, "id").unwrap_or_default(),
            text: inner_display_text(tag),
            time: text::attribute(tag, "time").and_then(|t| t.parse().ok()),
        }),
        _ => Frame::WindowHints {
            id: text::attribute(tag, "id").unwrap_or_else(|| name.to_owned()),
            attrs,
        },
    }
}

/// `<roommeta>`: eight environment codes, each `None` when unstated.
///
/// The codes are the game's own and are NOT decoded here; see
/// [`crate::frame::RoomMeta`] for why, and for the census that says all
/// eight arrive together.
fn room_meta(tag: &str) -> crate::frame::RoomMeta {
    let code = |name: &str| text::attribute(tag, name).and_then(|v| v.parse().ok());
    crate::frame::RoomMeta {
        attrs: text::attributes(tag),
        weather: code("weather"),
        bonfire: code("bonfire"),
        inside: code("inside"),
        water: code("water"),
        sanctuary: code("sanctuary"),
        realm: code("realm"),
        climate: code("climate"),
        terrain: code("terrain"),
        locker: code("locker"),
    }
}

/// An `<objective>` that arrived outside any `<objectives>` envelope.
///
/// Treated as a patch of one: the wire is not known to send this, and
/// assuming a refresh would let one stray row erase the list.
fn stray_objective(tag: &str) -> Frame {
    Frame::ObjectivesUpdate {
        action: crate::frame::ObjectivesAction::Patch,
        entries: vec![crate::parser::dispatch::objective(tag)],
    }
}

/// A script's timer, `<vellumTimer id= value=>`: a name, and the second it
/// ends. One with no name, or no number for its end, cannot be read.
fn script_timer(tag: &str) -> Frame {
    match (
        text::attribute(tag, "id").filter(|id| !id.is_empty()),
        text::attribute_u32(tag, "value"),
    ) {
        (Some(id), Some(value)) => Frame::Timer {
            id,
            value,
            category: text::attribute(tag, "category").filter(|list| !list.is_empty()),
        },
        _ => Frame::MalformedTag {
            raw: tag.to_owned(),
        },
    }
}
