# The Wrayth protocol: the game stream

The protocol's public description is the GemStone wiki page
<https://gswiki.play.net/Wrayth_protocol>. A copy lives beside this file in
[wrayth-protocol-wiki.txt](wrayth-protocol-wiki.txt); line cites below (`:NN`) are into that copy.
Login is covered in [eaccess-spec.md](eaccess-spec.md). This document covers what arrives on the
game socket after login: the stream `hydra-protocol` parses into `Frame`s and `hydra-model` folds
into `GameState`.

The wiki says what tags mean. It is not a reliable account of what the server does today. Where
the two differ, captured traffic decides, and this document says so at each point.

Counts below come from captured traffic: the client's own byte recordings and `logxml` `.xml`
captures. A count is true for the captures it was taken from.

---

## 1. The handshake

### 1.1 The banner decides how much protocol you receive

```
/FE:WRAYTH /VERSION:saga-0.10.4 /P:SAGA /XML
```

This string decides the feed. There is no other negotiation: no capability exchange and no option
command. The server keys on the banner alone and serves a reduced feed to anything that identifies
as an older frontend (for example `/FE:STORMFRONT /VERSION:1.0.1.26`). `/FE:WRAYTH` with a current
version unlocks the extended feed; `/VERSION:saga-0.10.4 /P:SAGA` names the newest client the game
knows, so a feed the game adds for that client (the Ebon Gate merchants' `<egMerchant>`) is not
withheld.

The extended feed carries at least `<pulse>`, `<exposeContainer>`, and `<inventoryManager>` in
reply to `_inventory manager`. The server echoes the version back during setup, here from a
capture taken under `/VERSION:1.0.1.28 /P:WIN_UNKNOWN`:

```xml
<settingsInfo  client='1.0.1.28' major='19325' crc='3328816843' instance='GS4'/>
```

Consequences:

1. The server keys on the banner the game sees. A proxy that sends a Wrayth identity gets the
   extended feed through the proxy too. Hydra connects directly and sends its own banner.
2. A stale banner reduces the protocol silently. Nothing errors. Tags simply never arrive, and a
   parser built against that feed looks complete while missing whole families.

The captured logs this document measures were all recorded on the extended feed. A sample of 73
files echoed `client='1.0.1.28'` 20 times and no other version, and carried 303 `<pulse>` and 61
`<exposeContainer>`. They carried 0 `<inventoryManager>`, because that tag is only a reply and the
sessions never asked. Absence of a request explains absence of a reply, so "0 in the logs" never
by itself means "not real".

### 1.2 Send the `<c>` ready signals

The client sends `<c>` ready lines at handshake. Without them the login still succeeds, but the
stream stops at `<settingsInfo>`:

| `<c>` sent | Result |
|---|---|
| yes | 2,347 bytes: the whole login burst, room, exits, inventory, `exposeContainer` |
| no | 163 bytes: stops at `<settingsInfo>` |

So the signals are not required to log in, but without them the client never receives the room.
Send them.

---

## 2. Rules for reading the stream

### 2.1 Newline suppression

`:514-518`, as the captured copy has it:

```
Tags followed by newlines suppress newline output except for:
* <code><a></code> (hyperlinks)
* <code>
</code> (bold start)
```

The second exception is not known. Line 518's `<code>` element is empty: its contents were
stripped when the page was captured. `<pushBold>` is a plausible guess at the lost tag, not
something the source says. Settle it against the live wiki page before implementing that
exception.

This is a correctness rule, not cosmetics. Getting it wrong emits blank lines the game's own
client does not, so output looks subtly wrong forever. The exceptions are the whole difficulty: a
blanket rule is easy and wrong.

Hydra's parser keeps the line structure explicit instead: each `TextFrame` carries `ends_line`,
true on the last run of a physical wire line, so a consumer can tell a markup boundary from a line
boundary.

### 2.2 Quoting is inconsistent by design

`:13`, restated at `:526-527`: the same tag may arrive with single or double quotes depending on
which server system emitted it, so parsers must accept both. Both forms appear side by side in one
capture: `<indicator id="IconSTANDING" visible="y"/>` next to `<roundTime value='1789775824'/>`.
Anything that greps captures must not assume one form.

**A quote inside a value.** Names with apostrophes are everywhere (`Imaera's Lace`,
`jack-o'-lantern`, `Ta'Vaalor`), and a reader that ends a value at the first matching quote would
truncate them. The server never produces that input. It does one of two things:

| Mechanism | Example | Where |
|---|---|---|
| Escape as `&apos;` | `<d cmd='forage Imaera&apos;s Lace'>Imaera's Lace</d>` | single-quoted values |
| Switch to double quotes | `<label value="Ta'Vaalor Environs"/>`, `subtitle=" - Widowmaker's Road"` | everywhere else |

Both can appear on one line: the `&apos;` in the attribute, the literal apostrophe in the text.
The parser decodes entities in attribute values, so `cmd` arrives as `forage Imaera's Lace`,
sendable as is.

Measured:

- 0 malformed attribute regions in 11,576,123 tags from 42 foraging sessions, the traffic most
  likely to hold possessive herb names.
- 0 malformed, and 1,637 well-formed double-quoted values containing `'`, in 995,407 tags across 8
  characters. By attribute: `text` 1014, `subtitle` 412, `noun` 136, `value` 39.

A survey for malformed values must walk attributes in sequence. A pattern that matches across
them reports false hits: `id="1" path=" in #64863953"` matches as one span across two attributes.
For the same reason, "end a value at the last quote followed by whitespace, `/` or `>`" is wrong:
a later attribute's terminator satisfies an earlier attribute's scan, and `id` swallows the rest
of the tag.

### 2.3 Timers are absolute end-times, not durations

`:377`: `roundTime` and `castTime` report an epoch end time, not a duration. The remaining span is
`value - prompt time`, using the most recent `<prompt time>` as the clock.

So the model stores an end time, and the clock reference is the prompt, not the local machine.
The local clock drifts; the server's does not. Roundtime is worked through in §5.4.

The same holds elsewhere: `<objective expires=>` and `cooldownuntil` are epoch seconds too (§8.2).

### 2.4 `<d>` sends its contents when `cmd` is absent

`:328`: when clicked, `<d>` sends the command in its `cmd` attribute, or its own contents if `cmd`
is omitted. It is used for compass directions but works for any command. A `<d>` may be nested
inside an `<a>`; the outer link wins.

Bare `<d>` is the common case: 31,838 bare against 9,138 with `cmd=`, 78% of direct links and
every room exit in the game. The parser types it as `LinkKind::DirectText` ("send the link text")
rather than inventing an empty `cmd`.

The outer-wins rule holds without special cases, because the parser's link stack keeps the
outermost link for every run:

```
<a exist='123' noun='sword'>a <d>sharp</d> sword</a>
   Text link=Exist { id: "123", noun: "sword" }  "a "
   Text link=Exist { id: "123", noun: "sword" }  "sharp"     <- inner <d> does not override
   Text link=Exist { id: "123", noun: "sword" }  " sword"
```

`<a char= game=>` (`:317-318`) is documented and appears 0 times in sampled traffic. An `<a>` with
nothing actionable becomes `LinkKind::NotActionable`; falling back to "send the text" would turn a
documented-but-unseen attribute into a command nobody wrote.

### 2.5 The vocabulary is open: unknown ids fall back

`:530`: a frontend that sees an unknown dialog id should fall back to a generic renderer rather
than treat the id as bad. The protocol is designed for extension by ids a client does not know,
because third-party tools inject through the same grammar (`:531-532`: `UberBar`, `UberBounty`,
`FlareLog`, `InfoCenter`, `TargetWindow`, `Missing Spells`, and `<LichWebUI/>`). Injected tags are
indistinguishable from game traffic by design.

The parser follows the same rule for tags. A tag it does not know becomes `Frame::UnknownTag`
carrying its raw bytes, so nothing is lost. Its table of known tags is a superset of what the wiki
documents. The wiki tags absent from it are not wire traffic: `<w>` and `<dialog>` travel client
to server (§10), `<code>` is the wiki's own markup, and `<window>` is a placeholder in
`ifClosed='<window>'`.

Some known tags are attested only weakly: `clearDialogData`, `map` and `mapInfo` have no wiki entry
and 0 hits in sampled logs; `FEStart` and `streamBox` are documented but appear only during setup
or in dialogs. Keeping an unattested tag known is harmless (it makes the parser more tolerant);
removing one is the risky act. Likewise a client dropping a tag from its own recognizer says
nothing about the wire: `group` is live today (§8.2).

### 2.6 Ids are identity, and `exist` ids can be negative

Streams, dialogs, containers, creatures (`exist`) and rooms (`nav rm`) are all keyed by id.
`:523-524`: negative `exist` ids are normal for rooms and NPCs (for example `-11225598`). A parser
that treats `exist` as unsigned is wrong.

### 2.7 The stream is almost-XML, and only a mid-token end is damage

Bare text, several top-level elements on one line, unescaped ampersands and missing `</d>` end
tags are all routine and must be tolerated. The one unambiguous truncation signal is a line that
ends mid-token: a complete line cannot end inside an open tag, an attribute list or a quoted value.
An element missing its end tag is routine; a start tag that never got its `>` is truncation. A
complete line with an unquoted attribute (`<a x=y>`) is not truncation either.

Other repairs a client might expect to need were measured and do not occur: open-ended
`<component>`/`<dynaStream>`, dangling close tags, a `<d cmd="transfer ... nerves">` truncation,
`<settingsInfo  space not found >`, and room components buffered across `...wait N seconds.` all
appeared 0 times. The parser types what it cannot read as `Frame::MalformedTag`.

**Line length.** One measured line was 513,700 bytes. The parser caps a line at 256 KB
(`MAX_LINE_BYTES`) and discards the tail, resuming at the next newline.

**The bell character.** Every bell (`\x07`) in sampled traffic (3 characters, 6 bells) wraps the
idle-kick warning:

```
\x07YOU HAVE BEEN IDLE TOO LONG. PLEASE RESPOND.\x07
```

The server announces an idle kick in advance, in plain text. A client should read it as a signal,
not strip it.

---

## 3. Streams, components and dialogs

### 3.1 The three id-keyed systems

`:9-11`:

- **Streams** are named text channels. Text between `pushStream`/`popStream`, or inside a paired
  `<stream>…</stream>`, belongs to that channel. Everything else belongs to `main`.
- **Components** (`<compDef>`, `<component>`) are named parts of a window, replaced whole (§4.2).
- **Dialogs** ship positioned controls, and updates are incremental: a re-sent `dialogData` carries
  only the controls that changed, merged by control `id` (§4.1).

### 3.2 Most of the stream is state, not story text

Of the parser's more than fifty frame kinds, three carry displayable text: `Text`, `Prompt` and
`Component`. The rest are state, dialog controls, window declarations, indicators and timers. The
wire is a state feed that includes some narration.

That is about how much carries text, not about where text goes. Story (`main`) is the default
destination, because routed text falls back to it when its own window is closed (§3.3).

`dialogData` is the clearest bulk example: a single movement carries `combat`, `minivitals`,
`injuries` and `Buffs`, none of it story text.

### 3.3 `ifClosed`: what a stream's text does when its window is closed

Each `<streamWindow>` declares its fallback (`:73-80`). Four behaviours, with the streams seen
declaring each in a census of 208 logs (157,220 `<streamWindow>` tags):

| Declaration | When the window is closed | Streams seen |
|---|---|---|
| `ifClosed=''` (empty) | **Copy.** The server also sends the line to main, so the closed window's copy is dropped | `room` 77,411, `society` 1,087, `speech` 201, `inv` 162, `Spells` 86, `announcements`, `bounty`, `loot`, `reserve`, `charprofile` |
| `styleIfClosed='x'`, no `ifClosed` | falls through to main wrapped in that style (the inline-thoughts look) | `thoughts` -> `thought` 86, `familiar` -> `watching` 86 |
| neither attribute | falls through to main, unstyled | `main` 77,497, `death` 86, `logons` 86 |
| `ifClosed='<window>'` | routed to another window, chaining if that one is closed too (voln -> thoughts -> main) | none ever seen |

Notes:

- **Empty is not absent.** `ifClosed=''` and a missing `ifClosed` mean opposite things: drop the
  copy, versus show it in main. Collapsing them would make every unspecified stream drop its text
  and lose `death` and `logons` entirely. Hydra's model keeps the distinction
  (`stream_windows.rs`, `Closed::Drop` / `Styled` / `Main` / `Route`).
- **`ambients`** declares `styleIfClosed` present and empty, with no `ifClosed`. The wiki does not
  name this shape. An empty style is no style, so it reads as the unstyled fallthrough.
- **Routed is unverified.** It is the one documented behaviour never observed on the wire, so the
  chaining rule is implemented from the wiki alone.
- **The wire uses the quoted form only.** 7,246 `ifClosed=''` against 0 bare `ifClosed=` across
  twelve files, although the wiki writes it bare (`:78`, `:83`).
- **The stream list is open.** Streams the wiki's list (`:55-71`) does not name are declared with
  real attributes: `reserve` ("Reserved Items", `ifClosed=''`), `charprofile`, and a `*_SFHELP`
  family (`spell_SFHELP`, `character sheet_SFHELP`, `save='true'`, no `ifClosed`). Contextual help
  opens a stream per topic. Any table of streams is a seeded default, never a closed set.

**The Copy behaviour means the same text arrives twice.** Speech, for example:

```text
<pushStream id="speech"/><preset id='speech'>You <a ...>say</a></preset>, "Yep."
<popStream/>
<preset id='speech'>You <a ...>say</a></preset>, "Yep."
<prompt time="1790052928">&gt;</prompt>
```

That is the wire keeping a promise to a client that has a speech window open. A client without
one drops the copy; a client that shows both prints everything twice. The room is the same: one
room change sends the description and the object list once inside `pushStream id='room'` and once
as styled main-window prose (`pushStream id='room'` occurs 516, 486 and 539 times in three single
files). A consumer counting objects from `Frame::Text` double-counts on every move. So a consumer
must not assume a line it sees on main was only on main.

### 3.4 Components are a routing signal: the room arrives twice

Anything arriving as `<component>` or `<compDef>` is meant for a supplemental window, not the story
window. Every id seen fits: `room desc`, `room objs`, `room players`, `room exits`, `sprite`.

The same room content often arrives in both shapes, and they are not interchangeable:

| Shape | Window | Means |
|---|---|---|
| `<compDef id='room desc'>` | room window | where the character **is** |
| inline text styled `<style id="roomDesc"/>` | story window | what the character **saw** |

A `look` emits only the story form, with zero component frames; movement emits both. The window
form stays structured (`room desc`, `room objs`, `room players` separate); the story form is
flattened, with objects appended to the prose.

The asymmetry carries meaning. Abilities that look into another room write the story form without
the window form, which is how a client knows the character did not move. A model that folded story
text into current location would turn every scry into a phantom move. So the component feed is the
truth for location and for the creatures, objects and players in the room. `GameState` folds only
the component form.

### 3.5 `<streamWindow>` carries fifteen attributes

Census, 1,547-file sample:

```
1,176,686 <streamWindow>   title 1176686, id 1176686, location 1169402, target 1163813,
  subtitle 1142932, resident 605219, ifClosed 602513, scroll 24207, save 14513,
  appearance 14507, timestamp 2706, styleIfClosed 1353, nameFilterOption 902,
  width 1, height 1
```

The wiki lists thirteen at `:46`. `location` and `target` ride about 99% of these tags.
`Frame::StreamWindow` lifts `id`, `title` and `subtitle` and keeps the whole tag in `attrs`.

---

## 4. Update semantics

Each of these looks like a bug from the code alone. They are the protocol's rules.

### 4.1 `dialogData` merges by control id; it does not replace

The wiki (`:166`, `:173-174`) says a re-sent `dialogData` carries only the controls that changed.
Two patterns appear:

| dialog | pattern | count |
|---|---|---|
| `Buffs`, `Cooldowns`, `Active Spells`, `Debuffs` | `clear='t'` then a full refill, on one line | 409/409, 193/193, 150/150, 145/145 |
| `minivitals` | one bar per tag, never cleared | |

A consumer that replaced wholesale would drop health, stamina and spirit on every mana tick.
`GameState` merges by id. A buff list cannot read empty between clear and refill: `clear='t'`
pairs one to one with its refill on the same line.

### 4.2 `component` is not a delta

The wiki calls `compDef` "full replacement" and `component` "incremental replacement"
(`:97-98`), which reads like a diff. It is not. Every `component` body on the wire carries the
complete line: in one capture, all 722 `<component id='room objs'>` bodies begin `"  You also
see"`. Empty `<component id='room players'></component>` (183 in that capture) means the roster is
now empty; they precede a room header or teleport.

So "incremental" means **this one named part, leaving the others alone**, as against `compDef`,
which redefines all five parts together. Both replace their own part whole, and `GameState`
overwrites for both.

Distribution in one file: `compDef` room desc/exits/objs/players/sprite 516 each (a complete set
per room change); `component` room objs 1,543, room players 782 (in-room changes).

### 4.3 The room-change sequence is not fixed

`:120` describes a fixed order: `nav`, then components, then `compass`, then `streamWindow`, then
`resource`. The wire disagrees: a captured room change runs `nav` -> `streamWindow` -> `compDef` x5
-> `resource` -> `compass`. Never depend on that order. The model is order-independent.

---

## 5. Character status: three channels

### 5.1 The prompt is a display, and it gives onset only

`<prompt time='...'>` carries status letters before the `>`:

```
W Webbed   I Immobilized   i Invisible   P Prone    S Stunned
s Sitting  J Joined        K Kneeling    U Unconscious
H Hidden   C Calmed        R In round-time delay
! Losing HP to bleed/disease/poison      DEAD Dead
```

A prompt arrives when something happens: a command is sent, output is emitted. Nothing announces a
condition ending. The last prompt keeps saying `R>` until the next one, which comes only when the
character acts. So a prompt flag can mark onset, never offset. Using it as a live gate ("wait
until not `R>`") deadlocks.

While prompts keep arriving, `R>` does track live state: in one capture 28 `R>` against 30 plain
`>`, and the flag dropped on the prompt at the end second. But an idle client receives no prompts
and sees a stale `R>` indefinitely.

### 5.2 `<indicator>` has both edges

`<indicator id= visible=>` becomes `Frame::StatusIndicator { id, active }`. `visible='y'` and
`visible='n'` announce onset and offset, which the prompt cannot.

Indicator ids seen:

```
IconKNEELING  IconPRONE   IconSITTING  IconSTANDING  IconSTUNNED  IconHIDDEN
IconINVISIBLE IconDEAD    IconWEBBED   IconJOINED    IconBLEEDING
IconPOISONED  IconDISEASED
```

The wiki (`:363-373`) lists ten and omits `IconPOISONED`, `IconDISEASED` and `IconBLEEDING`, which
are on the wire. The parser passes ids through as sent.

Indicators are state declarations, not an event stream. At login all of them arrive in one bulk
declaration, negatives included:

```text
<indicator id="IconSTANDING" visible="y"/>
<indicator id="IconSTUNNED"  visible="n"/>
```

After that, an indicator is re-sent only when it changes; one capture saw no indicator traffic in
75 seconds of play. Absence of an update means unchanged, never "not happening".

Hydra's model (`status.rs`) normalises ids (`Icon` stripped, lowercased), reads an unreported id
as `false`, and keeps `StatusInfo::is_known` to tell "reported inactive" from "never reported".

### 5.3 Conditions with no indicator

| Prompt code | Indicator? |
|---|---|
| `W` `P` `s` `S` `K` `H` `i` `J` `DEAD` `!` | yes |
| `I` Immobilized, `U` Unconscious, `C` Calmed, `R` roundtime | no |

A condition known only from text has the prompt's problem: text says it started and does not say
it stopped. Derive such a condition from the text and confirm it against state that does have an
end, such as the effect still being listed in the Debuffs dialog. Bound, calmed, silenced,
sleeping and similar conditions are of this kind.

### 5.4 Roundtime: an exact end instant, computed in server time

`R` has no indicator, so roundtime has no stateful channel at all. It is computed:

```
<c>search
<roundTime value='1789775126'/>You don't find anything of interest here.
Roundtime: 3 sec.
<prompt time="1789775123">R&gt;</prompt>
```

`1789775126 - 1789775123 = 3`, matching "Roundtime: 3 sec.". So:

- `roundTime value` is an absolute end time in server epoch seconds.
- The prompt in the same exchange carries the server's time now.
- Their difference is the duration, computed entirely in server time, which cancels clock skew.

`value` is the exact end instant. In three independent roundtimes the first plain `>` prompt
landed exactly on `value`:

| `roundTime value` | prompt at onset | stated | first `>` again |
|---|---|---|---|
| 1789775819 | 1789775809 | 10 sec | 1789775819 |
| 1789775824 | 1789775821 | 3 sec | 1789775824 |
| 1789775833 | 1789775827 | 6 sec | 1789775833 |

So a comparison of game time now against the end time is exact. Hydra's model keeps the game clock
from the latest prompt and extrapolates it locally (`clock.rs`, `game_time_now`).

### 5.5 The exchange: tag at the front, prose at the back, prompt at the end

When an action incurs roundtime there is a `<roundTime>` or `<castTime>` tag near the start of the
exchange and the `Roundtime:` prose at the end. Every exchange ends with a prompt. Taking an
exchange to be the text between two prompts, six captures held 1,712 exchanges with `Roundtime:`
prose, and every one also carried the tag. No prompt ever fell between a tag and its prose.

The tag and the prose can be tens of lines apart (36 to 50 in one file), because the previous
action's aftermath (a worn-inventory refresh, a room update, a dialog rebuild) lands between them.
Line distance is not the relationship; membership in the same exchange is. Pairing them by
distance mispairs under load, and requiring adjacency never pairs them.

---

## 6. Creatures: `<crtrStatus>`

`<crtrStatus>` reports a creature's state by `exist` id. It can arrive inside a `<component>` body,
several to a line. The parser lifts the id and carries every other attribute raw in
`Frame::CreatureStatus { id, attrs }`. It does not map flag names. That is why a server change
adding attributes needed no parser change.

### 6.1 Health

The server began sending `health` and `maxhealth` in September 2026. Before that, 235,476
`<crtrStatus>` in a 1,547-file sample carried none. Since, every hostile creature carries both
(331 of 331 in one capture). The same creature shows the change: one NPC appears 236 times without
health in older files and 7 times with it in newer ones.

- **`health` is signed.** A dead creature reads `health="-10" maxhealth="360" dead="1"`. The observed
  range is -10 to 900. An unsigned field loses exactly the dead creatures.
- **`maxhealth="0"` means no health model**, not "not hostile". All zero-max rows seen were
  non-hostile, but the reverse does not hold: a shopkeeper carries a real `240/240`. Hydra's
  `health_percent()` returns `None` for a zero max.
- Whether `health` is absolute or a percentage is inferred, not stated: `maxhealth` varies per
  creature, which argues absolute.

Hydra's model treats stated health as truth and keeps its own damage tally as a check:
`damage_discrepancy()` is signed, and a negative value means the creature lost health no parsed
line accounts for.

Not game facts: `hpest`, `injuries` and `condition` on a creature. `injuries` was a test injection,
and `condition` has 0 hits. The player's own injuries arrive in `<dialogData id='injuries'>`, a
different thing.

### 6.2 The flag vocabulary

Flags are attribute names. They split into two disjoint groups:

**Transient states (13):** `immobile`, `webbed`, `sleeping`, `disoriented`, `stunned`, `rooted`,
`calmed`, `kneeling`, `prone`, `sitting`, `flying`, `hovering`, `hidden`.

**Classifications (11):** `hostile`, `disengaged`, `dead`, `sympathetic`, `ascended`, `inferior`,
`AscensionBoss`, `MiniBoss`, `challenging`, `rider`, `mount`. Note the two CamelCase names.

Attribute frequency, 1,547-file sample (before `health` existed):

```
exist 235476, hostile 201106, inferior 147378, ascended 43268, prone 36660, stunned 20553,
dead 19000, rooted 8326, flying 7696, disoriented 4917, sitting 4068, challenging 3354,
sleeping 3042, MiniBoss 2172, hovering 1947, immobile 1852, rider 872, sympathetic 583,
disengaged 233, kneeling 34, mount 7, webbed 2, calmed 2
```

In one capture all 331 `ascended` creatures were also `hostile`. A single capture carried 13 of
the 24 flags, so traffic alone will not teach the full list.

### 6.3 The tag is a snapshot of the states it reports

A `<crtrStatus>` is a full snapshot of what is currently active, not a delta. A missing flag, or a
flag set to `"0"`, means inactive even if it was active a moment ago.

That snapshot covers only the flags the tag reports. Many creature conditions arrive only in
messaging and never in the tag: `amputated`, `bind`, `blind`, `breeze`, `crippled`, `dazed`,
`entangle`, `hypnotism`, `limb_favored`, `mass_calm`, `poisoned`, `roundtime`, `silenced`,
`sleep`, `slowed`, `sunburst`, `web`. A consumer that cleared every condition on each tag would
wipe these on the next update. Clear only the transient-state flags.

Durations of message-derived conditions are not in the stream. A crit-derived duration comes from
the crit table entry (which carries roundtime and stun rounds), a spell-derived one from the
spell, and a typical constant only when no source says. Tangleweed's entangle, for example, lasts
as long as the critical it lands says.

**Absent classification versus no report.** Within a tag, a classification that is not set means
false. But a creature with no `<crtrStatus>` at all has not been reported: a ridden mount carries
a bold creature link and never a `<crtrStatus>` of its own.

---

## 7. Command output tables

These are plain text, not tags, but their shapes are protocol a parser must know.

### 7.1 PSM lists: two header forms, decided by the command

The `list` and `info` commands for `cman`, `feat`, `armor`, `shield`, `weapon` and `ascension`
print the same table under two headers:

| Command | Header |
|---|---|
| `cman list`, `ascension list all all`, ... | `<Name>, the following Combat Maneuvers are available:` |
| `cman info`, `ascension info`, ... | `<Name>, your Combat Maneuvers are as follows:` |

The split is by command, for every category alike. Both are followed by the same
`Skill / Mnemonic / Ranks / Type / Category / Subcategory` table.

**The terminators differ too:**

```text
   Subcategory: all                          <- LIST form: a filter footer, three leading spaces
Available Ascension Abilities Points: 21     <- INFO form: no such footer
```

**An empty table is a real shape.** `ascension info` on a character with no ascension ranks prints
the header and the rule and stops:

```text
Baelor, your Ascension Abilities are as follows:
  Skill                Mnemonic        Ranks Type           Category        Subcategory
  -------------------------------------------------------------------------------------
```

Zero rows is an answer, distinct from a table never asked for. Hydra's `PsmSet::has_table` tells
them apart.

**`list` versus `list all all`.** Plain `cman list` printed 27 rows against `list all all`'s 80,
with a footer reading `Availability: profession`. Header, terminator and columns are identical;
the suffix changes only which rows appear.

**The Skill column is truncated to 20 characters; Mnemonic is not.** `Spiritual Lore - Ble`,
`Weighting, Padding,`. So the mnemonic, not the display name, is the key. Mnemonics matched the
known short names exactly (27 of 27 combat maneuvers, including `acrobatsleap`, `cmovement`,
`sidebyside`; ascension's irregular `trandest` and `slblessings`). Three 15-character mnemonics
(`resistdisintegr`, `resistdisruptio`, `twohandedweapon`) are a game-side column width, not typos.
Predator's Eye's mnemonic is `predator`.

Row counts with `list all all`: cman 80, armor 11, shield 33, weapon 24, ascension 76, feat 32.
Weighting, Padding and Sighting is one feat on one row (`wps`, max rank 1), so names like
"weighting" and "padding" are aliases of one feat, not two feats.

### 7.2 `INVENTORY ENHANCIVE TOTALS`: two forms

**Section order** on the wire:

```text
Stats:   Skills:   Resources:   Self Knowledge Spells:   Martial Knowledge Skills:   Statistics:
```

Sections may be absent (a character with no enhancive skills has no `Skills:` section), so a
parser must accept any section after any other. Section headers arrive bolded:
`<pushBold/>Stats:`. Only non-zero values are shown, so a parse starts from all zeros.

**The `DETAILS` form attributes each bonus to its item:**

```text
Stats:
  Wisdom (WIS): 15/40
    +10: a veniom-bound witchwood badge
    +5: a gilded locus
```

**The martial line changes shape between forms:**

```text
  Coup de Grace: +2 ranks                                      <- TOTALS
  +2 Ranks Coup de Grace: a pallid jade green dragonfly tattoo  <- DETAILS
```

A parser built for the `TOTALS` shape (`name: +N ranks`) reads no martial enhancives from
`DETAILS`. Hydra reads both shapes (`state/character/enhancive.rs`).

The key space: stats 10, skills (ranks and bonus) 92, resources 5, martial (all 80 maneuvers) 80,
spells and statistics 4; 191 in all.

### 7.3 The `skill` table prints skills and spell circles in one shape

Both look like `  <name>....|  <numbers>`:

```text
  Two Weapon Combat..................|     312     212
  Perception.........................|     302     202
  Minor Spiritual....................|      40
  Ranger.............................|     162
```

The discriminator is the field count: a skill line carries two numbers (bonus, then ranks), a
spell-circle line carries one (rank). Key on the count, not on match order.

**Bold marks an enhanced value:**

```text
  Two Weapon Combat..................|   <pushBold/>  312<popBold/>     <pushBold/>212<popBold/>
  Armor Use..........................|     302     202
```

A bolded row is several text frames with one `ends_line`, and the bold state says which numbers
are enhanced without a regex.

There are 46 skill names, and their spellings are not mechanical: `Two-Handed Weapons` is
hyphenated while `Multi Opponent Combat` is not, and the lores use ` - ` as a separator.

---

## 8. Rewards, objectives, menus and inventory

### 8.1 `<reward>` carries a payload that must be kept

```
624 <reward>, all 624 of the form  <reward type='X' amount='X'/>
  0 carrying id=          0 carrying time=        type: fame 312, experience 312
```

It is self-closing, with no id, no time and no body. A handler that reads an effect's id, text and
time from it gets an empty value and loses `type` and `amount`. The parser carries `<reward>` as
an attribute bag (`Frame::WindowHints`), which also keeps a third form,
`<reward type='custom' label='…'/>`, if it arrives; that form has 0 hits in sampled traffic.

`<celebration>` has 0 hits in sampled traffic, so its shape is unattested.

### 8.2 `<objectives>`

`<objectives action=…>` wraps `<objective>` rows. `action` is `full-refresh` (this is the list
now), `patch-objective` (add or update these) or `delete-objective` (remove these). The parser
captures `<objectives>` whole and emits one `Frame::ObjectivesUpdate { action, entries }`; an
action it does not know is kept as `Other`, not dropped.

`<objective>` carries:

| Attribute | Values |
|---|---|
| `id`, `type` | on every row. Type is quest, bounty or society (`QUEST`, `BOUNTY` seen) |
| `state` | active, offered, available, complete or cooldown |
| `name`, `description`, `location` | `description` carries newlines as `&#10;`; `location='variable'` means no fixed place |
| `cadence` | daily, weekly or monthly |
| `expires`, `cooldownuntil` | epoch seconds (§2.3); `expires` seen once in 1,067 rows |

Other children of the objectives tree:

- `<task>`: progress text, optional count and max, optional units, a `done` flag. Rare: 4 files of
  10,849.
- `<reward>`: as §8.1.
- `<action>`: a type (accept, abandon or complete), a command to send, and a tooltip.
- `<group>`: `<group id= type= state= cmd= name=>`, sometimes with `expires=`, or the short
  `<group id= type=/>`. This objectives form appears from June 2026 on. An older, unrelated
  `<group id='Left' open='t'>` is a client-settings container (`:476`, `:482`); the two never
  appear in the same file.

A `<prompt>` arriving mid-tree ends it. The parser forces any open stream closed at `<prompt>` for
the same reason (`Frame::StreamPopForced`).

### 8.3 Menus and the command dictionary

Right-click menus are coordinate lookups. `<menu>` carries coordinates and no labels; the client
resolves each `coord` to a label and a command template in a dictionary. In the templates `@` is
the object's noun and `#` its exist id (`:28`). `%id%` substitution in `cmd` (`:293`) is an
outbound obligation: the client substitutes before sending.

`<menu>` is a paired tag: a menu and its `<mi>` items are one `Frame::MenuResponse`, even at 60
items on one line. Split into a frame per `<mi>`, every coordinate would be orphaned from the menu
it answers.

**The dictionary is not sent at login**, despite `:28`. Six recent logins carried 0 `cmdlist` and 0
`<cli>`, against 2 `<menu>` and 60 `<mi>`. Instead the server pushes changes mid-session, well
after `<endSetup/>`, and stamps a version:

```text
<cmdlist><cli coord="2524,12785" menu="sense @" command="sense #" menu_cat="5_roleplay"/>
         <cli coord="2524,12784" menu="whisper @ about %" command="whisper # about %"
              menu_cat="9_questions"/>
</cmdlist><cmdtimestamp data='1788300900.1.1.1'/>
```

That timestamp matches the header of the Wrayth client's `cmdlist1.xml`, which identifies that file
as the client's cache of these pushes. The dictionary is over a thousand rows and the one captured
push carried 2, so it is a delta. With one push seen, the parser's `Frame::CmdListUpdate` is
merged additively.

`nomenu` (`:429`) is a negative answer to a menu request, not an absence.

### 8.4 `<i>` is an inventory row, not italics

GemStone has no italic tag. In captured traffic every `<i>` (5,364 of 5,364) is an item row inside
`<inventoryManager>`. A parser that treats `<i>` as styling loses every row. `<b>` is real: 91,254
occurrences, balanced, wrapping bold creature names.

A sample of 60 files held 0 `<i>`, a true zero that meant nothing: none of those files held an
`<inventoryManager>` reply. A measured zero over a sample that cannot contain the case is not
evidence of absence.

### 8.5 `<inventoryManager>` and `<inventoryViewItem>`

Measured over one month of captures, and reproduced exactly by the parser:

```text
snapshots=36  items=5364  views=13  sections=52  links=132  strays=0
```

**`<inventoryManager>`** is one line carrying the whole nested tree, about 149 items per snapshot.
Each `<i>` has `id`, `loc`, `name`, `weight` and optionally `long`, `in_max`, `on_max`, `flags`. The
parser captures it whole into `Frame::InventoryManager`. Conventions:

- `loc="in,309585706"` is a relation and the parent's exist id. Bare `room` has no parent.
- `name="a scorched,glowbark long,bow"` is three comma fields: article, adjective, noun. All 149
  names in a sampled snapshot carried exactly two commas.
- `in_max` and `on_max` are packed: `v / 10` is pounds, `v % 10` the maximum item count, with 0
  meaning unlimited.
- `weight="-1"` marks a fixture that cannot be picked up, so the field is signed.

A snapshot can be paged. A `<continuation>` row is a cursor the client answers with
`_inventory manager <token> continue <room> <root> <last>`. It has 0 hits in captures, but the
parser types it, and Hydra's `InventorySnapshot::is_complete()` reports false when one arrives, so
a page boundary is never mistaken for the whole inventory.

**`<inventoryViewItem>`** spans 7 to 50 lines and carries four `<result>` sections per item (`look`,
`inspect`, `analyze`, `recall`): 13 responses, 52 sections. The parser captures it across lines,
bounded by line count (`MAX_VIEWITEM_LINES = 200`, four times the observed maximum), and a
`<prompt>` still ends the block. It keeps the typed links in the prose, so nouns in a description
stay clickable. Two shapes a capture must handle: the first `<result>` on the same line as the
envelope, and a second envelope arriving while one is open.

---

## 9. Connection lifecycle

### 9.1 What the login burst sends

Counted from `<app>` to the first client command, across two captures:

```text
nav rm   left   right   spell   indicator x10   compDef x5   crtrStatus x4
dialogData: expr, injuries, minivitals, combat, espMasterData
progressBar x10   streamWindow x5   deleteContainer x4
```

Plus `playerID`, inventory (`<inv>`) and the window and layout definitions (`streamWindow`,
`openDialog`, `cmdButton`, about 50).

**Absent: `compass`, `prompt`, `roundTime`.** That is the whole list. Everything else a client
displays at login is pushed. The `<cmdlist>` dictionary is not in the burst either (§8.3), and
container contents are not re-sent.

The burst populates the UI. It is not a signal to delete anything it does not mention.

**Unknown:** whether a reconnect inside the linkdead grace window re-sends more than a cold login.
Every login measured was cold. Until measured, treat every reconnect as cold.

### 9.2 State on disconnect: keep by default

A logged-off character is out of the world. Time stops for nearly everything; the character cannot
change rooms. The one exception is experience, absorbed very slowly offline if that option is on,
and the burst carries `dialogData id='expr'` with the current values, so it needs no special
handling.

When Hydra's connection drops it ends the game session, and reconnecting is a fresh login. So the
model keeps what the drop could not have changed and forgets what it could:

- **Forgotten:** who and what is in the room (creatures, players, objects: other people kept
  playing, and each entry carries a targetable `exist` id); the game clock (extrapolated from a
  local instant, which breaks across a gap); the idle warning; open streams and half-assembled
  lines; the last prompt; container contents; and what was under way (cooldowns, preparing a
  spell, targeting).
- **Kept:** the room's id, description and exits (the place cannot have changed); hands; vitals;
  roundtime; objectives; the character's stats, skills and standing. The burst restates most of
  these anyway.
- **Effects** keep their remaining time, and the next prompt dates them again.

`GameState::invalidate_for_reconnect` names every field, so a new field must be placed on one
side.

### 9.3 A reconnect must start a fresh parser

The parser holds an unterminated trailing fragment (`Parser::pending`) until its newline arrives.
A connection dropped mid-tag leaves bytes there. Fed into the next connection, the first read would
be joined onto them and produce one corrupt frame at the start of every reconnect. The defect
appears only on a real mid-tag disconnect, so it is rare and confusing. A new connection gets a new
`Parser`; parser state is per session, never global, which is also what lets many sessions share
one process.

---

## 10. Parsed but not modelled

These tags reach a consumer but are not modelled:

| Wiki | What it is | Note |
|---|---|---|
| `:445-463` | `flag` and ten named settings | three control whether the room title and description are sent at all |
| `:496-498` | `monopolize` | a state machine, not a flag |
| `:507-508` | `pushInputState` / `popInputState` | input-mode stack |
| `:137` | `stow` | a symbolic container id, not a literal one |
| `:400-402` | `output class="mono"` | fixed-width regions |
| `:248-270` | dialog controls: `cmdButton`, `dropDownBox`, `editBox`, `radio`, `upDownEditBox`, `streamBox` | the layout and anchor system (`top`/`left`/`align`/`anchor_*`, `justify`'s bit encoding) is not modelled |

`injuries-{existID}` (`:243`), an appraised target's injury dialog, is modelled.

**Client-to-server traffic is out of scope.** `stgupd` (`<w>`, `<dialog>`, `<panels>`, `<font>`, …)
uploads window state from client to server inside `<!-- CLIENT -->` markers (`:529`). The parser
reads the inbound stream only.

---

## 11. Open questions

1. **Newline suppression's second exception** (§2.1). The captured wiki copy lost it.
2. **Does `ifClosed='<window>'` ever occur?** Never seen (§3.3). The chaining rule is unverified.
   A window being open is not enough to see a stream; the events have to happen, and rare streams
   (`thoughts`, `speech`, `logons`, `death`) need long captures.
3. **Is `component` ever a true append?** Every body sampled carried the complete line (§4.2). An
   appending `component` would turn the model's overwrite into a bug.
4. **How often do `<a char=>`, `nomenu`, `monopolize`, `flag` and `pushInputState` appear?** All
   zero in samples so far.
5. **What does a linkdead resume re-send?** (§9.1.)
6. **Is creature `health` absolute?** Inferred, not stated (§6.1).
