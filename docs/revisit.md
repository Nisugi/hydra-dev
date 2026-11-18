# To revisit

Work that is built but not yet used, and questions still open. Nothing here
is to be deleted: each piece is on the plate, waiting for what will use it.
When something here is taken up, take it off the list.

## Built, not yet used

Each of these is tested and kept current, but nothing in Hydra calls it
yet. The tests are its only users.

### Creature boons (`hydra-model/src/state/creatures/boons.rs`)

What a creature's adjectives say it can do: 34 traits (flickering, robust,
and the rest), each with the adjectives that name it. `trait_of` names the
trait for an adjective, and `assessed` reads an `assess` line (*"The troll
appears to be flickering and robust."*) into its traits. Waiting for the
creature model to record a creature's boons, so a hunting script can ask
about them.

### `CreatureInstance::reset_damage` (`hydra-model/src/state/creatures/instance.rs`)

Forgets the damage seen dealt to one creature: for a creature healed, or
one that respawned under the same id. Nothing yet notices either, so
nothing calls it.

### The creature-message classifier (`hydra-model/src/state/creature_message.rs`)

Matches a game line against the bestiary's 7,158 messages: arrival, flee,
death, decay, each attack, each trigger, casting preparations, standing up,
shaking off a stun, searching, descriptions, ambience. For an attack or a
trigger it also names which one -- the attack, or the effect (`bind`, `web`,
`silence`) the creature is about to land. The story uses it to mark a
creature's death, spell prep, special and recovery for the theme to colour
(`hydra-ui/src/creature_line.rs`), and a stream rule to take a creature's
messages of the kinds it names (`hydra-session/src/stream_rules.rs`); the
rest of what it tells -- arrivals, flees, which attack, which special --
waits to be wired into the chunk reader, so the model knows what a
creature is doing and about to do.

### Spellsong (`hydra-model/src/state/character/spellsong.rs`)

A bard's songs worked out from the character: how long a song lasts at a
level (`base_duration`) and with the lores, what each costs to sing and to
renew (Mirrors, Valor, Luck, and the constant-cost songs in `cost`), and
what each is worth (the sonic weapons' bonuses and durability, Tonis' haste
and dodge, Depression's pushdown and slow, Holding's targets, Valor's
bonus). `to_bonus` turns ranks into a bonus. The model's spell timers use
the spell list's own expressions instead, so none of this is called yet.
See *Bard song costs* below: its costs disagree with the spell list's.

### Society membership lines (`hydra-model/src/state/societies/membership.rs`)

A second reader of society membership: `MembershipLine` classifies a line as
joining, advancing or leaving, one pattern per society (the Council's join
line, *"Welcome to the Lodge"*, never says *Council*). The reader the
character actually uses is `society_line` in `character/standing.rs`, which
reads `society` reports and the same events into `Standing`. Two readers of
one thing: when one is taken up, the other folds into it.

### `psm_change` (`hydra-model/src/state/character/standing.rs`)

Reads a PSM rank trained or unlearned (*"You have now achieved rank 5 of
Shield Bash, costing 20 Combat points."*) into the PSM and its new rank. It
is not called on game lines, so a rank trained in play stays as the last
full PSM list said until the next list.

### Why a move failed (`hydra-model/src/state/movement.rs`)

A second home for what a refused move means: `classify` reads the line that
ended a move into one of fourteen causes (injured, encumbered, engaged, the
wrong position, hidden, hands full, closed, not on the map, denied, a climb,
a swim, a drag, roundtime, unknown), from plain phrases, first match winning.
Travel uses the other home, `hydra-model/src/movement.rs`, whose
`MoveFeedback` is read from regular expressions and says what to do about
each refusal. The two cover different lines and name some of the same lines
differently. When `state/movement.rs` gets a reader, the two fold into one,
the lines each knows kept.

### Character facts by age (`hydra-model/src/state/character/snapshot.rs`)

`stale_groups` names the groups of stored character facts -- stats,
skills, standing and the rest -- too old to trust, so a login could send
`info`, `skills` and the rest to bring them up to date. Nothing calls it:
sending commands the player did not type at login is a decision not yet
made. Until then a stored snapshot is applied whatever its age, as the
last facts known, and replaced as the game tells them again.

### The ocean (`hydra-map/src/ocean.rs`)

The 2,200 rooms a ship sails, each on a cell of one chart, with the room
each heading leads to, and the twelve ports with their piers. The Southern
Ocean's 950 rooms are all as the game showed them, in nineteen seas, named
as the captain's map names them; six seas (rooms 7143651 to 7143950) wait
for a `look map` in them to be named. Where two rooms lie a square apart
and each has open water toward the other, they are joined, though no ship
was seen to cross. No room is odd: every one the first data flagged was
sailed to and peered from, and three links the game answers with the
wrong room (7143434 northeast, 7143371 northwest, 7116102 northwest) are
kept as the author says they should be, pending the game's correction.
Muirne Cailt's 7137080 is placed north of 7137081 and west of 7137084 on
the author's word, not a capture. Sailor's Grief, on Talon Isle, has no dock
handler's room or look from the water known, and every room of its docks is
taken for a pier. Icemule's shoreline berth is not among its piers.

`Navigator` (`hydra-map/src/sailing.rs`) follows one character's ship
across it: docked at a port, at an ocean room stated or reckoned, or lost.
It is lost when it is first asked with the ship already at sea and no room
number shown, and when a move leads where the table has no link. The
captain's map could place the ship then: the table would need each room's
drawing to match it against.

### The ship (`hydra-model/src/state/ship.rs`)

`GameState::ship`: where the ship is as the game last stated it, its moves,
what `PEER` showed, the captain's map, the fittings (wheel, anchor, sails,
gangplank, cannons, supplies, hull, flag, crew), each ship owned, and the
character's reputation, roles, task and fines. The minimap's ocean chart
reads where the ship is and its moves; nothing yet shows the fittings, the
ships owned or the standing.

Not read, because the game has not been seen to say them: a heading the
ship cannot take and the drift that follows, the captain's map in a storm,
a sail looked at when it is not raised, a cannon loaded and fired, a room
damaged and mended, and a boarding from the first shot to the razing. A
ship sighted is an event and nothing more is kept of it.

### Hydra on the phone (`hydra-ios`, `ios/`)

Built, its Rust checked and its library built for iOS on Windows; the app
not yet compiled or run on a phone. To see on the device: the app builds and
links `libhydra_ios.a`; a login from the page keeps its password in the iOS
Keychain through `keyring` (if it does not, a sealed file of Hydra's own is
the fallback); Hydra's lines reach the system log as `dev.hydrafe.core`;
after a long lock the page's listener is dialled and listened for again;
and whether three seconds of hush after waking covers the text caught up
on, as the wake lines' counts will say.

Seen on an iPhone 12 Pro (the author, 2026-10-09; two characters on the
phone, `.every 30` whispering): under Xcode's debugger the app is never
frozen. Without it, Hydra runs about 30 seconds after leaving the screen
(the grace it asks for), then is frozen. Frozen with the screen on, another
app in front, the game connection lived on (10.5 minutes, until the screen
went off) and the overdue whisper went the moment Hydra came back. With the
screen off, the connection was gone shortly after the grace, and Hydra
reconnected quickly on waking and sent it then. So the screen being on, not
the length of the freeze, keeps a connection: iOS closes a frozen app's
sockets once the screen is off. Not yet read from the log: the error the
connection ended with, which would say iOS closed it rather than the game.

## Open questions

### Updating on Linux and macOS

Hydra updates itself on Windows alone (`hydra-update`'s `BUILD`). On Linux,
the release is `hydra` in a `.tar.gz`: unpacking it needs `tar` and
`flate2`, and putting it in place is simpler than on Windows, since a
running program can be replaced at once. On a Mac, the release has the bare
program zipped and `Hydra.app` on a dmg, and neither replaces an app: the
release would also need `Hydra.app` zipped (`ditto -c -k --keepParent`),
and Hydra would swap the whole app, which keeps its signature whole. The
tray offers *Update* but not *Restart now*, which asks a question a menu
cannot.

### Letting go of what Hydra holds at rest

Hydra rests between its windows and can run all day, but the heavy data it
reads on first use stays for the life of the process: the map
(`hydra-map`'s shared load, the ocean and the courses), the bestiary, the
spell tables, the creature prose and ally tables, all statics, and the crit
tables once the first character has started (`Table::crit`). A process that
played in the evening holds them all night with nothing playing.

To build: hold each where it can be dropped instead of in a static; drop
it once no character has run and no window has been open for ten
minutes, a time the player sets; read it again on next use. Begin with
whatever is biggest: the `[hydra] memory:` lines in the log say what Hydra
holds at rest, with each character playing, with the windows open and
after they close.

The first figures, committed memory. With nothing playing: 4 MB resting,
about 293 MB with the windows open, about 101 MB once they closed, the same
again after a second open and close, so nothing grows from one opening to
the next. Those 100 MB kept are most likely the graphics driver, which stays
loaded once the windows have started it; what is in RAM falls to about
10 MB within a minute. With one character playing: 91 MB with no window,
724 MB with its windows open, 452 MB once they closed. The 350 MB more kept
than with nothing playing is what the play window read into statics: the
minimap's map and laid-out areas, and the Infinite doll's art. Those come
first.

By part, from a build with `measure` (`hydra-mem`), four characters
hunting with their windows open: about 2.4 GB committed, of which the
parts Rust allocates hold about 1.65 GB and the graphics driver and the
system the rest, about 730 MB. Combat 348 MB, the doll 232 MB, the map
222 MB, game text 98 MB, everything else together about 40 MB, and 726 MB
outside every part marked so far. With the windows closed: 1.79 GB
committed, the driver's share down to about 266 MB and the map's to
121 MB (the laid-out areas let go; the map itself kept for travel). The
doll's 202 MB stay with no window to draw it; combat, game text and the
726 MB unmarked do not move. Combat climbs as a hunt shows its matching
new lines, then levels off, the shape of the lazy-DFA caches of the
attack, flare, outcome and crit gates filling, never given back. Not yet
split from what combat keeps between lines.

Why it climbs, found since: with the `regex` Hydra builds with, every
thread that ever runs a pattern keeps its own copy of that pattern's
caches until the pattern is dropped, and a new thread never takes an old
copy. The model's patterns are statics, and each character's game text
runs on whichever of the runtime's workers is free (one per core, 24 on
the author's PC), so the copies climb toward one per worker over a long
session. Replaying a four-character afternoon's recordings, a thread's
copy was about 90 MB: the gates about 50, the single combat and crit
patterns about 35. The patterns now read `\w`, `\d`, `\s` and `\b` as
ASCII, as Lich's Ruby does, the single patterns keep no lazy DFA, and the
gates' budget is 8 MB, not 32 (`hydra-model/src/pattern.rs`): about 42 MB
a copy. And each character's session now runs on a runtime of its own,
two threads (`hydra/src/gui.rs`, `game_runtime`), so there are two copies
at most however many characters play. Run live: start-up and shut-down
are clean. Still to see, in a build with `measure`: combat and its gates
levelling off at two copies' worth over a long hunt. Still on the main runtime's workers:
each character's feed, its highlights matched there, their copies small
since they are one shared set of plain words and few patterns. And any
pattern used on `spawn_blocking`'s threads, which come and go, keeps a
copy for each one that ever ran it.

Split further: the gates alone grow to about 290 MB over a hunt, the rest
of combat to about 200 MB. The sessions, the windows' feeds, the Lich
relay, the web page, Hydra's commands, the windows' own threads, the
runtime's threads outside every part and the main thread each hold under
2 MB. What stays unmarked, about 560 MB, is made on threads Hydra did not
start: it jumps as the characters first see creatures, steps up as a hunt
shows new families, then holds, windows closed or not. The likeliest are
`gs_field_egui`'s own loaders (`puppet_cache.rs`, `creature_light.rs`),
which load a creature family's figure with its 2048-pixel skins on
threads of their own and keep it; `gs_field_egui::set_texture_detail` sets
that size. A build with `measure` now splits *other* by the name of the
thread that made it, not yet run. The doll would then be the most held of
all, about 380 MB drawn plus what its loaders keep.

Built: Hydra starts fresh. Once nothing has played and no window has been
open for a minute (*Start fresh after* on Hydra's General page, in
seconds, 0 never), after
a character has played or the windows have been open, it starts the next
Hydra in the background, resting, and leaves; the next waits for its lock
and the web page's port. Everything goes, the doll's library and the
graphics driver's leftovers included. Not yet run live. To see: the
memory line after it, the tray icon coming back, a phone on the hub
finding the next, the log of Hydra run from a terminal going on in the
data folder's `hydra.log`.

Not built: while other characters still play, a character whose session
is over for good keeps its seat, state and story until it starts again or
Hydra starts fresh.

### Bard song costs

Two sources give a different mana cost for two songs:

| Song | Spell list (`hydra-model/data/spell_extras.tsv`) | `Spellsong` (`spellsong.rs`) |
|---|---|---|
| 1006 Song of Luck | cast `6 + (ranks - 6) / 4`, renew `3 + (ranks - 6) / 8` | cast `6 + (ranks - 6) / 4`, renew `6 + (ranks - 6) / 8` |
| 1010 Song of Valor | cast `10 + (ranks - 10) / 4`, renew `3 + (ranks - 10) / 10` | from Valor's bonus, `10 + (ranks - 10) / 2` capped by level: cast `10 + bonus / 2`, renew `3 + bonus / 5` |

`ranks` is Bard circle ranks, never below the song's own number. Luck's
renew base is 3 in one and 6 in the other; Valor's cast is 5 more and its
renew 2 more in `Spellsong` for a bard whose ranks do not pass their level.
The model's spell timers use the spell list's. Settled by watching mana in
play: cast each song, and renew it.

### Shadow essence (`hydra-model/src/state/character/shadow.rs`)

`essences_for` estimates how many essences a Shadow Essence cast spent,
from the mana it gave. Its own description -- the first essence gives the
level plus 20, each after half that plus a share by Mana Control -- and its
arithmetic agree only with no Mana Control ranks. Which is right needs the
game: the mana each essence gives, at a known level and Mana Control.

### Which prompt answers which line

The command queue gives each line written the next prompt as its answer.
The game also prompts after output nobody asked for -- someone arriving, a
spell wearing off -- and does not echo commands, so a prompt that comes
while a line is owed its answer cannot be told apart for certain: such a
prompt closes the line's round trip early, and the line's real answer goes
to the next. Ignoring a prompt sooner than the quickest round trip yet seen
would catch some of these, and be fooled by the rest. Open: whether anything
on the wire tells an answer from a prompt nobody asked for.

The same limit the other way: a line the game never prompts for -- a
client command it answers silently -- holds the next queued command's
answer until it is forgotten, 30 seconds on. A shorter wait would
misread a slow answer instead.

### The name table beside the fixtures

`PSEUDONYMS` in `hydra-protocol/tests/fixtures_are_scrubbed.rs` turns real
names into the pseudonyms the fixtures use, beside fixtures that keep the
game's real `exist` ids. Harmless while the repository is private; before it is made
public, decide whether the table goes, and whether the ids are scrubbed too.

### A saved name against a map tag

`.go2 bank`, with `bank alley` saved, goes to the alley: a saved name
that begins with the words typed is preferred to a map tag that is them
exactly. The order is written down as intended; a review asked whether
it should be. Yours to say.

### Sailing

`.sail <port>` makes the ship ready, puts to sea and sails it to the port
(`hydra-travel/src/sail.rs`), and so does `.go2 <port>` typed aboard: the white flag, the gangplank, the sail, wind
called into it, the anchor, `DEPART`; then the wheel turned where the
course bends (`Ocean::course_holding`), an anchor dropped, a sail come loose
and a wheel spun free put right, wind called again by the clock, the wheel
turned to the port, and the gangplank put out. Its course is on the chart
as it goes. `.sail route <port>` sends nothing: it keeps the course on the
chart for a player who sails, taken afresh from where the ship is. A click on a port on the chart shows
the course there, and a click on the port the course rings sails it.

`.go2` to a place no way by land reaches goes by the ship
(`hydra-table/src/travel_command/sea.rs`): a walk to the nearest port, the ship
asked of its dock handler when no pier is known for it, each room of the
pier named walked until the ship is seen, the voyage to the port from which
the place can be walked to with the shortest voyage, and the walk on. It
takes the ship only when there is no way by land, never because the sea is
shorter, and only for a character whose Travel page lets it (`use_own_ship`). A character without the handler's fee walks to the bank for it and
back; whether the room the map calls the bank is one a withdrawal can be
made in has not been seen in every town. Not handled: a ship that lies in another port than the nearest. The journey has no test of its own: it is a chain of
walks and a voyage that each have theirs.

What goes wrong at sea has been seen on the wire: a swell letting the
anchor go, ropes coming free of the rigging, and the wheel spinning out of
control. One wording read for the wheel is not yet seen: `wheel slowly
turns off course.`

Making ready knows a sloop: one sail, on the main deck. A ship with more
masts has a sail on other decks, which it does not lower, and the way
between decks other than the main deck, helm, crow's nest, hold and
captain's quarters is not known to it.

The wheel stays where it is turned, and the ship keeps its heading from
room to room. A turn is made while the ship crosses a room and costs no
time, so the course of fewest rooms wins, and turns only choose between
courses as short. Open with it:

- A ship sailed for its captain flies the white flag, so no enemy ship is
  sent against it: `SHIP FLAG WHITE` before departing, from the crow's
  nest, the only deck it can be raised from. The flag flown and the wait
  before it can be changed again are read (`Gear::flag`, `flag_wait`).
  When the wait has not run out, or a ship is sighted all the same, it
  sails on: a sloop outruns them.
- A character who knows it casts Breeze (612) at the sail before departing
  and as it lapses, for speed: `The surface of the canvas sail ripples and
  billows with the sudden gust of wind.` Breeze lasts three seconds a
  level in whole nine-second waves (297 at level 100), and its ending is
  said at the sail, not at the wheel, so it is cast again by the clock, at
  the room it would not outlast. How long Call Wind (912) lasts is not
  known: it is taken as five minutes, the same as a caster whose level is
  not known, until someone times it. The sail is a deck
  away from the wheel, and a room of the ocean takes ten seconds and more
  to cross: the walk there, the cast and the walk back fit in one room,
  begun as the ship enters it, and the cast's roundtime does not hold the
  walk back.
- Whether `.go2` should take the character's own ship as a leg when the
  place asked for is across the sea: walk to the pier the ship lies at
  (`Ship::berth` names it), sail port to port, walk on from the pier the
  ship is brought in to.
- `WATCH OCEAN` is sent once the ship is at sea, so every move states its
  room: the game refuses it at a pier. The ship is followed without it.
- A ship that left from the flotilla, a port that moves: its room of the
  ocean is not in the table, so the ship is lost until a room is stated.
- Aboard another captain's ship of the same hull the rooms have the same
  numbers. Nothing yet tells the two apart.

### Lines still to see on the wire

- **The character's own speech to someone** (`You say to ...`, or
  `Speaking to ..., you say`): no line in the logs, so it is read as it
  falls, and may name the listener as the speaker.
- **The shipboard herb bounty** (`... aboard the <ship> ...`): no line in
  the logs; its town is read by the same rule as the culls', untested.
- **Verse recited or sung**: a recited or sung line comes in pieces the
  chunk readers do not yet put back together, so a fact said in verse is
  not read.

## The ledger and its reports: left for later

- **Recordings archived and kept** (`hydra_net::sink`, the `.bytes`
  files under `logs/<day>/`): a closed week's sessions are not yet
  gzipped on the weekly reset, and nothing yet drops the oldest months.
  Wanted: archive on the weekly reset by default, keep the current and
  the previous month by default, a setting for how many; `hydra import`
  reads plain and gzipped alike.
- **Silver and bounty points** (`hydra-silver`): run live 2026-10-28 (coin
  and note deposits, a coin withdrawal, a note withdrawal off the typed
  `withdraw`). `deposit note` states no amount (`You deposit your note into
  your account.`) where `deposit all` states it (`They add up to N
  silvers`): everything Hydra itself banks uses `deposit all`, and a note
  deposited by name at a bank (`deposit note|scrip|chit`) is sent as
  `deposit all`
  (`hydra-table`'s `deposit_rule`, built, not yet run live; a bank is a
  room the map tags `bank`). Silver found (own search or mug, charm, box, bounty), sold (shop
  named), bought and paid are recorded too, with `party` and `found_by`
  columns. Coin piles are followed by exist id across the household
  (`hydra_silver::Piles`, one table a process): a search or mug states its
  silver to the one who did it, the room then shows the pile, and whoever
  of the household picks it up, by hand or charm, records it as `picked`
  with the finder in `found_by`, not as new silver; a pile nobody here
  dropped counts for the charm's stated amount and for nothing by hand.
  Run live 2026-10-28 on a group hunt: the game sends the room's objects
  at the head of the blob, before the search's line, so a pile shown
  since the last prompt is the drop's and the prompt forgets any pile
  nobody claimed (it was waited for after the line alone, and the
  unanswered drop hung on the next unrelated pile); a
  drop no pile answers within ten seconds grows the one pile in the room
  (the game keeps a search and a mug landing together as one pile), the
  first finder's; the searcher's own `You gather the remaining N coins.`
  is the pile taken, not box coins (it was counted twice). The fix is
  built, not yet run live. Left for later: silver handed to you by a player
  (`X hands you N silvers`); `hydra import` reading transactions out of a
  recording (a note withdrawal's amount is the `withdraw` typed, which a
  recording holds among its sent bytes); silver picked up or sold, which
  the model does not yet read.
- **Wizard import** (`.wizard import <folder>`): built 2026-10-28, not
  run live, on an unpacked `Wizard Scripts.7z` and `Wizardfe Configs.7z`.
  Read as the files say: a `.His`/`.Nam` line's leading `$` is taken as
  "Highlight Entire Line" (the dialog's other two boxes leave no mark in
  the file, so whole words and capitals aside are assumed); a `.Mac`
  line's `{token}` has no Hydra action and is said. A script that
  runs another has its lines put in; one loop (label, pause, goto back)
  is an alias to run as `.every`; `%1`/`%2` are the alias's ``/``
  (new in the alias language). Matching, other labels, counters and
  variables are refused with a word that Lich runs Wizard scripts as they
  are. `.wizard import global <folder>` makes the aliases everyone's and
  the keys every character's. An alias runs typed with Hydra's symbol too
  (`.s sword back`) when the word is not a command; the import names a
  clash. The Aliases page of the Editors window (`alias_editor.rs`): list
  with search, one alias as steps on lines, a try-out of words typed,
  save, move between mine and everyone's, take away; `.alias edit
  [trigger]` opens it. Built, not run live.
- **The Uberbar widget** (`hydra_board::uberbar`, `hydra-gui`'s
  `widget/uberbar.rs`): the doll with the day's labels beside it and the
  bars under them, each row a look of its own on its page
  (`hydra_board::rows`); the day's numbers read
  from the ledger every ten seconds on a thread of their own
  (`FactsKeeper`), the rest the model's. Built, not run live. The doll
  wears the first Injuries widget's picture, not one of its own. Not on
  the web page or in the terminal yet (the terminal says so in words): the page's panels are its own
  (`layout.js`), so an Uberbar panel there is a step of its own, reading
  the same look and facts. The panel is laid out as uberbar_eo's dialog, bar
  texts included; the capped bar waits on `experience` for the total.
- **Loot tracked**: `hydra-loot` holds item identity (an item row and
  the ids it has worn: `items`, `item_ids`), tested; the model reads loot
  (`state/loot.rs`): a search's creature, silver and items, a mug's
  silver, a box opened and its coins, a shop appraisal, a sale with its
  item, a box dropped at the locksmith pool (the thing a hand held last
  by that noun) and handed back; each a `LootEvent` the session sends as
  `Event::Loot`; `hydra-loot`'s recorder (a thread a session) writes each
  as `loot_events` rows against item rows the keeper makes, links a box
  back from the pool to the one dropped by short name and order (the pool
  rebuilt from the rows when the recorder opens), and forgets the
  session's ids on a reconnect. The whole inventory is asked of the game
  quietly once the login burst is over and again when `quit` or `exit`
  is typed alone (`hydra-table`'s `quit_rule`, up to three seconds), kept
  in `carried`, and the new one walked against the last so each item
  carried through a relog keeps its row under its new id. Not run live.
  A session that ends without a quit keeps the login inventory: what was
  found in it is a new item next time. Pages of a big container are not
  asked for (no recorded answer ever had one). Not read: what a mug
  scatters (only the room's objects after it say), gem and skin
  appraisals by the character (none in the logs), the furrier. The rare
  finds are read too (`dust_found`, `gemstone_found` and `gemstone_seen`
  at another's feet, `legendary_found` and `legendary_seen`, `fled` for
  an evil eye's creature, `bauble_smashed` with its contents `found`),
  each off the creature searched last, and reported against the searches
  they took (`.loot gems|dust|keys|legendary`, `hydra-loot`'s `finds`);
  the ascension creatures are the crate's `data/ascension.txt`, the
  Onslaught's invaders apart until the game says whether they count. Not
  run live. No key or lock drop line was ever logged: a key is a `found`
  item by its name. `.loot`
  (today, all, creatures, cap) and the Reports window's Loot family read
  it; the keeper adopts an item another character of the household saw
  under the same id within a day, so a find sold by another is credited
  to the finder. Every item row carries a `type`, one word from its noun
  and name by the rules in `hydra-loot`'s `data/item_types.tsv` (a name
  the rules know outranks its noun; nothing known is `other`), set as the
  keeper makes the row and given to older rows when a recorder opens;
  `.loot types` is the month by type. A noun the rules miss shows in that
  report as `other`: add it to the file. Every `loot_events` row carries
  the room (`room`, from each `<nav>`), and a sale's or an appraisal's the
  `town` (the map's location for the room, asked through a closure the
  table builds over `hydra_travel::shared_map`), the `bonus` in percent
  (trading: a twelfth of the influence and trading bonuses, at most 28;
  racial: 5 in a favouring town, `facts::FAVOURED`) and the `shop_kind`
  (gem for a jeweler or gem dealer, furrier, pawn for a pawnbroker or a
  keeper named bare, else other); `character_facts` is one row a change
  (account, level, race, profession, influence bonus, trading ranks and
  bonus, the percent they make), taken from the session's snapshot at
  each sale or appraisal and at the first search of a session, since the
  cap is an account's by who searches. The facts come from the state as
  it stands: a sale before `info` and `skills` have been read gets a
  bonus of 0, and the next sale after they are read writes a new facts
  row. Reports are blocks (`hydra-report`): `.loot` is a card, silver by
  source stacked and the last ten paths; `all`, `creatures` and `types`
  tables with a Rows chart; `boxes` (`hydra-loot`'s `boxes`) the last
  twenty with contents, coins, fetched, fee and tip, `box <id>` one whole;
  `cap` (`value`): every item of the instance valued by the rules in
  `value.rs` (own value from loresong, gem shop, refusal, appraisal or sale
  with the bonus divided out; a box its coins and contents; else the price
  book's average by name, boxes by noun), credited to the finder and
  grouped by the finder's account from `character_facts` (a character with
  none stands in for one; the account is named by its characters, never
  itself), facts, by-type table, bars and a cumulative
  Lines chart, `cap last` and `cap all`; `book` lists the book; `pace`
  (`pace.rs`): searched rows a window of a hundred, three signals (silver
  a search, empty share, value a search), each looter normalised to its
  own first window, the knee marked in the chart's notes, a facts card a
  looter, a table and the last eight weeks' totals. A Lines chart is a
  real polyline in the window now (`draw.rs`'s `lines`, NaN breaking a
  series that ends early; the text form prints a dash). `skin_failed`
  rows carry what was ruined in `note` (migration 13). Not run live: every
  report is exercised over a seeded ledger
  (`report::tests::every_word_answers...`) but no live row has been seen.
  The value lines are read (`state/loot.rs`'s `read_trade`, from the
  2026-02 archive logs of Nisugi and Hypate and loottracker's patterns):
  `loresong` (worth, quality in `note`, the gem bound by the "faint
  resonating vibration" line), `purified`/`shattered` (the song's gem,
  outcome in `note`), `skin_appraised` and `bundle_valued` (`worth`),
  `bundled` (bundle id in `exist`, container in `subject`), `gem_refused`,
  `worthless`, `sold_bulk` (the container, the silver for all), `duplicated`
  (the source wand; the copy is met as an item when next seen), `ransomed`
  (the Chronomage's discount), the furrier's sale as `sold` with
  `shop_kind` furrier; a sale's or an appraisal's `shop_kind` now comes from
  the line's shape (`Trade`), the shop's name only when the shape is new.
  The cap values a skin or a bundle by its hand appraisal first. No live
  row of any of these yet; the botched-skin line is matched by its opening
  words alone, the full text never logged. Loot is never read out of
  recordings: a fresh month gives fresh data. Left: the web page and
  terminal draw reports as text only; the pace signal that predicts the swap best is to be judged on a
  week of real rows. Next, in order: the value lines (loresong, gemshop,
  purify, duplicate); skins
  and the furrier; boxes whole; the cap by account with a learned price
  book; loot pace; the reports as blocks with charts.
- **The experience baseline across sessions** (`hydra-exp`'s `Tracker`):
  the first bar of a session sets the baseline, so a gain between a
  session's end and the next's first bar is not counted; seeding it from
  the character's last pulse on file would count it.
- **A paged listing's pages are read off its title** (`hydra-gui`'s
  Reports window, `hydra_combat_log::paged`): the window learns the page
  and the pages from the listing's first line rather than from a value
  the report returns beside its lines.

- **Inbound attacks with no outcome** (`cstats intercepts`' Unresolved
  column): of 1,176 inbound attacks on Prime in the recordings on file,
  19 stay unresolved and 2 unnamed, and none of them is a line the tables
  lack. An attack on us while we lie dead ends as `already_dead` with no
  roll of ours, and the inbound counts leave it out. Fifteen fall in a server hiccup of 2026-10-09 10:32:36 to 10:33:21
  (GS3_Nisugi-2026-10-09_10-13-03-000.bytes lines 33814 to 34404, bracketed
  on the Help channel by "Something just break?" and "Appears to be back
  now"): eleven plunderer swings, three thought lashes and a mastodon's
  tusks the game printed nothing after. Two are a diviner's meteor
  swarm ("throws his arms skyward", then "Several flaming meteors light
  the nearby sky!" eight seconds on), cast as we left the room. Two are a gesture with no spell:
  one lost to a knockdown, one cast at nobody while we hid. A thorns block
  with no swing line before it is a swing of its own, named by the block
  line: a two-weapon creature's second swing prints no line of its own.
- **Gear is one name across logins** (`hunt_gear`, `names` of kind
  `gear`): an item's `exist` id changes with each login, so the ledger
  keys a piece of gear by its full name and keeps the session's id beside
  the span. Two items of one name are one to the reports until something
  better than the name tells them apart.
- **The hands are kept per swing, the worn list as spans** (`attacks`'
  `right_gear`/`left_gear`, `hunt_gear`): a swap between two swings of one
  chunk is seen on the swings; the worn spans are at chunk time.
- **An evanescent shield's absorb with no attack line before it** (Dicate,
  five rows): only the "ethereal necrotic film ... shrivels away" line
  that follows names the attacker; an anomaly, left as it is.

## Effect chips: left for later

- **Named effects are typed, not searched** (`hydra-gui/src/widget/chip.rs`
  `rows`): the chip's page takes names a comma apart; the search box over
  every effect Hydra knows, planned for the chip editor, is not built.
- **A chip's widget is titled "Chip"** (`widget/kind.rs` `name`): the
  chip's own name is on its page and in its popup, not on the widget.
- **The page's chips know no missing effects** (`hydra-web/src/wire.rs`
  `chips_out`): the tracked effects live with the window, so a chip that
  gathers Missing lists none on the phone.
- **Marks are symbols** (`hydra_board::chips::Chip::mark`): an icon from
  the asset packs, as a hotbar button takes one, comes later.

## Smaller findings not yet taken up

- **`hydra-gui`'s bar picture tests crash in a full workspace run**: `tests/bar.rs` ends
  with an access violation (0xc0000005) when every test program runs at once, twice in a row;
  run alone it passes. The crash is in drawing on the graphics card, not an assertion. Not yet
  looked into.
- **`hydra-web`'s socket tests time out now and then**: a different test each
  run (`a_paired_page_plays_the_character_from_the_hub`,
  `the_phones_own_are_kept_on_the_computer_and_read_back`), about one run in
  four, on the committed code too. A 10 s wait ran out while the machine was
  busy building. Not yet looked into.
- **A session's handle held after it ends.** Something keeps a clone of a
  character's `SessionHandle` once its session is over -- the board's seat,
  a window, the page, or a task such as `.every` or a walk -- and with it
  the session's player log and the rest the handle holds. The log's writer
  no longer waits for it (`PlayerLog::close` as the session ends), so Hydra
  exits at once; what holds the handle, a little memory each ended session,
  is not yet found.

- **`<crtrStatus>` flags the model keeps but does not read**
  (`hydra-model/src/state/creature/status.rs`, `CreatureStatus::unknown`):
  the game's traffic carries `challenging` and `sympathetic`, which land
  in `unknown`; neither is a status or a classification yet.
- **Routines that send again on an answer they do not know**
  (`hydra-travel/src/walk/routines`): the rune staircase, the altar
  levers, the signposts, the mirror and the bronze gate each send their
  command again when the answer is not one they know, each with its own
  loop and limit, rather than one rule shared by all.
- **Where a batch left off**: during a batch of moves, locating the
  character trusts "left room X" across several arrivals at once; a move
  the game dropped in between could place it a room off.
- **Tests on the shipped map** (`hydra-map/src/lay.rs`, travel's
  reachability): tests name areas and room numbers of the map Hydra ships,
  so a new map can fail them without a fault in the code. The check that
  `.go2` finds a way before it stops the walk under way has no test,
  since it needs a map with a known way and a known dead end.
- **GPU pictures in tests**: picture tests are taken one at a time, since
  several wgpu devices at once crashed the test run (an access violation).
  Why they crash is not known; the lock hides it.
- **A preset keeps widgets, not their settings** (`hydra-gui/src/layout/preset.rs`):
  a custom window saved as a preset keeps which widgets it holds and
  where, and none of what their pages set -- a bar's look, an indicator's
  icon, a custom indicator's name and rule. A custom indicator placed from
  a preset has no rule until one is set again on its page.
- **Pictures** (`hydra-gui/src/pictures.rs`): a picture is decoded on the
  window's thread the first time it is drawn and each time its file
  changes, which a large one makes a pause; and its texture is freed when
  replaced, not when it is no longer shown.

Found by a code review and not yet checked against the code, so each is
what the review said, to be confirmed first:

- **Recordings**: a flush in the middle of a stream would write a secret
  split across the flush in the clear (nothing flushes mid-stream today).
- **Protocol**: closed XML comments make no frame.
- **Lich**: the one-character-per-account guard has a 10-second gap during
  a goodbye.
- **Tests**: `Table::start`, reconnecting and taking a character off the
  table are not tested.

## Built, not yet run live

- **A chunk shown whole.** A live seat's story holds each chunk until the session says its
  word is done (`Event::ChunkDone`), or in Lich's view until Lich's prompt, a quarter second
  at most; sorts and marks find lines by the words the game sent, so a line a highlight
  rewrote still reaches combat. A chunk moved to combat takes its blanks and prompt out of
  the story with it. The combat widget's right-click menu has *Keep fights in the story*,
  the rule's copy switch, saved as the Streams page saves. Check a hunt in both views, with
  fights kept and moved.
  Commands go with the chunk that answers them (`feed::Cause`, `Rules::command`): the
  oldest command still waiting for an answer is the cause of a chunk that said anything in
  the main window, unless the combat reader found only others' attacks in it; a command
  waits 15 seconds and eight deep at most. A script's echo whose first word the Combat rule
  lists (`commands`, built in `FIGHT_COMMANDS`) goes with a fight; a stance or target
  (`setup`, `SETUP_COMMANDS`), typed or a script's, takes its chunk while `targets()` finds
  a hostile creature. The story keeps echoes and typed lines two chunks for the sort to
  find. A stance right after the last kill finds no hostile and stays. Check bigshot's
  `fire`, `stance` and `target`, two commands typed at once, and eloot's stance after a
  kill. On Test one archive chunk held three answers (a look, an inventory, a creature's
  swing) with no prompt between them: the cause is then the first command alone, and the
  rest wait for later chunks until their 15 seconds run out.
  A room told in a fight's chunk is copied, never moved (`SortedLine::kept`): every Prime
  archive chunk with an attack and a room was a forced flight (168 fear-flees and bolts);
  on Test a wyrm's teleport and a group led away did the same.
  The chunk kinds (`chunk_kinds`) count every chunk the readers know and judge those they
  do not; `hydra chunks learn` (Hydra stopped) counts afresh from the recordings. Not yet
  run on the real recordings: run it once, then check a briar's and a hail of arrows'
  lines go to combat alone. A pick from the line menu (*Part of this fight*) records the
  moment it was made, not the line's own time, which the window's line does not carry.
  A fight told briefly (`brief`, `Event::Brief`, `story::fights`): another player's and a
  companion's are brief by default, the character's own and creatures' full. The block is
  built from the lines and the combat reader's attackers and deaths; a chunk the chunk
  kinds made a fight, with no attack the reader found, is shown as it came. In Lich's view
  a brief waits for its lines until a prompt of Lich's states a later second than its own, then the fight is shown as it came.
  A line before the attack's first (a spell's preparation) is kept before the block. The
  combat widget's *Keep fights in the story* switch shows and sets every character's
  choice, not a character's own from its Fights page. Check a group hunt with each kind of
  attacker brief and hidden, and in Lich's view.
  The Loot rule built in (`Rule::looting`) copies a chunk the loot reader found a search or
  a skin in (`LootEvent::is_search_or_skin`), prompt and `loot`/`search`/`skin` included, to
  `loot`; a file without `loot_given` is given it once as it is read. The reader knows only
  the skin that worked (`You skinned the X, yielding Y.`): learn a botch's and a
  can't-be-skinned line the first time one is seen. Skins are kept in the ledger as
  `skinned` rows; no loot report counts them yet.
  Left for later: the slide that scrolls a chunk in, its length a setting (0 off); the
  web page and terminal sliding too; the Fights pages drawn as a guide picture (the window
  crate cannot reach the table's pages); and the web page's and terminal's own line menus
  offering *Part of this fight*.

- **The terminal and the programs beside Hydra updated together.** A release now carries
  `hydra-tui` beside `hydra`; an update writes both, sets each old one aside (`.old`, or
  `.old-1` and on while a terminal still runs the one set aside before) and puts both back
  if any step fails. A Hydra that finds `hydra-tui` missing fetches its own version's release
  and puts it back, saying so on the hub. Check an update from beta.7 brings `hydra-tui`, and
  an update with a terminal attached.
- **Performance in a terminal.** Menu > Performance in the TUI switches the one Performance
  switch the windows' hub also has, now on the board (`Sessions::perf`), and the log is the
  board's upkeep's (`hydra_board::perf_log`). Each live card on the TUI hub shows its stages,
  the drawing ones a terminal's own (`Story::terminal`, timed once a frame is sent); the CSV
  gains `terminal_*` columns. Check the numbers read sensibly beside the windows'.
- **Overlays fitted to what they draw.** Every TUI overlay without its own size is drawn aside,
  measured, and fitted, its foot (a hint at the bottom) kept under the body. Check each editor.

- **Hydra updating itself** (`hydra-update`, `hydra/src/update.rs`, the
  hub's update line, the tray's entry, `Table::resume`): tested against a
  recorded listing, a test key and a running program, but not yet against
  a signed release, since none is out. To run it: build with
  `HYDRA_VERSION=0.1.0-beta.1.v2`, release beta.2, and let that build
  update to it. To see: the look, the fetch and its bar, the swap beside a
  running `hydra.exe`, `hydra.old.exe` gone on the next start, starting
  fresh into the new program, and *Restart now* -- whether the hub of the
  process it starts comes to the front or waits behind other windows, and
  whether every character, with its team, logs back in.
- **The Ebon Gate merchants** (`hydra-protocol`'s `egMerchant` arm,
  `hydra-model/src/state/world/merchants.rs`, `hydra-board/src/merchants.rs`,
  `hydra-gui/src/widget/merchants.rs`, the web page's `renderMerchants`):
  the tag is read, the merchants kept and shown by the *Ebon Gate
  merchants* widget and the page's module of that name (hidden until put
  in place, in both the wide layout and the phone's drawers), and an opening
  called to
  attention: a banner in each character's window and one notification from
  the computer, each behind its switch on the Window page. Not yet seen in
  recorded traffic. To see live: that the game sends `<egMerchant>` to
  Hydra under its banner (`hydra-net`'s `CLIENT_BANNER`), what `room=`
  holds (a room's name or a number), whether `time=` is the epoch second
  the merchant opened (the one notification goes by it), and whether a
  body ever runs past its line, which would make it a `MalformedTag`.
  The switches reach the characters from the window: Hydra resting with
  no window open has both on until one opens.
- **Pictures in the story** (`hydra-protocol`'s `sagaImage`,
  `hydra-ui/src/picture.rs`, `hydra-gui/src/story_picture.rs`): a picture a
  Lich script places is drawn between the story's lines, from an https
  address, a data URI or a file in the Window page's pictures folder.
  Tested on data URIs and files; an https fetch has no test, since tests
  reach no network. To see live: a script's https picture coming, a slow
  host holding up only pictures, and a redirect. The web page draws them
  too (`hydra-web`'s `story_line`, the page's `lineEl`): an https picture
  fetched by the phone or browser itself, a data URI as written, and a
  file of the folder read by Hydra and sent in its line as a data URI, at
  most 2 MB. A highlight places one too (its `picture`, set in either
  editor): after the line it found, named by the highlight; in Lich's view
  that is after the game's line, which Lich's copy may follow. Known
  limits: a stream's own widget shows no pictures (the
  story does, unless the stream goes nowhere); a data URI is held to the
  parser's 256 KB line; the newest 64 pictures are kept per window.
- **A play window while the hub is hidden** (`hydra-gui/src/app.rs`,
  `App::close_or_hide`): the hub closed with another window open is hidden,
  and the play windows are drawn inside its frame. eframe repaints a hidden
  window at most every 100 ms when only it asked, so whether a play window
  stays smooth -- typing, the story scrolling, the roundtime bar -- with
  its hub hidden is to be seen.
- **One map laid out for every front end** (`hydra-map/src/laid.rs`): the
  windows and every terminal draw their minimaps from one atlas, closed
  when the last of them lets it go. A map laid out again from the Map
  Explorer is to be seen reaching a terminal's minimap on its next draw,
  and the atlas to be seen closing once the windows and the terminals are
  all shut.
- **Hydra's own title bar** (`hydra-gui/src/play/titlebar.rs`): the
  window without its system frame, moved by its bar and resized by its
  edges through egui's viewport commands. Not yet seen on a real window:
  whether Windows gives the undecorated window a shadow and a snap, and
  whether a press at an edge reaches the resize before a widget there
  takes it, are to be checked. The right side's buttons are words; icons
  for them are still to come.
- **The room survey** (`hydra-survey`, `.survey`): built against a stand-in
  game only. To see live: whether a move's arrival is told before its
  prompt every time (the walk waits two seconds for the room's text), how
  `anal room` words exits in other places, what `go <noun>` does on a
  noun that names two things, and how long a room's six verbs take with
  their roundtimes. `hydra_session::ask::Listener` is the shared way to
  send a line and collect its answer; the caster, the travel deeds driver,
  the sailing runner and the sea legs each still keep a private copy of
  the same loop, to move onto it.
- **The hub's cards** (`hydra-gui/src/card.rs`): every card drawn from one
  design, arranged in the cards' editor (Settings' *Cards* page, on the
  Menu), a *Field* among its widgets: any one value of the game state, by
  its path through the state's print (`widget/field.rs`). The print has no names of
  its own, so a field the model renames shows "not found" until picked
  again. Still to build: a design of a character's own over the shared
  one; and the web page's cards drawn from the design. A widget on a card has
  none of a play window's own -- its options, hotbars, map, travel -- and
  draws as it does with none; a click on one sends only a plain line (a
  compass's direction), not a link's menu. A custom indicator is left off
  the cards' list: its rule is set on a play window's page, which a card
  has none of.
- **Per-character zoom** (`Play::zoom`, `Layout::zoom`): a play window's
  − and + set its own zoom, kept with its layout and brought by a named
  one; the egui fork draws that window at it
  (`Context::set_viewport_zoom_factor`) and reads its pointer at it, its
  size and place staying in Hydra's zoom. The hub and Settings keep
  Hydra's zoom. Not yet seen on a screen: clicks in two play windows at
  different zooms, a window moved to a monitor of another scale while
  zoomed, and a named layout's zoom brought by `.loadlayout`.
- **Gauge art** (`hydra-gui/src/bar/`): orbs in three layers with the
  level by area and the shipped glass; strip fills wrapped round rings and
  laid along bars; tracks drawn by Hydra (tube, tinted, ghost) and strip
  backgrounds that repeat or span; rail-and-cap kits over rings and bars;
  vessels whose orb fill shows through their mask, level by the mask's
  area; emblem panels, a fifth shape, the stat's emblem over a fill rising
  from the bottom, the words above and in the corner; the Vitals stack
  widget; and an indicator style for the whole layout, each indicator's
  icon shown while lit and nothing while off. Each is picked on a bar's page from the packs installed. Not yet
  seen on a screen with published packs: every kind at several sizes, an
  upright bar's turned strip and kit, a graduated background spanning a
  ring, the cost of a vessel's inside made the first time it is drawn, and
  a published emblem over a panel, and a published indicator style. The
  Group leader indicator is the model's `leader` status, lit only once a
  line says who leads (being made leader, the `group` listing's "You are
  leading"): someone joining your group says only that they joined, so a
  group begun that way reads unknown, and so off, until then. Still to build: bar art on the web
  page; Roundtime and Cast time, text timers, given a background, a fill
  and an overlay as bars have, so their emblems can be shown.
- **Frames** (`hydra-ui/src/frame.rs`, `hydra-gui/src/frames.rs`): a theme
  names a frame kit (`frame = "pack/style"`) installed under
  `data/global/images/frames/kits/`, drawn at `[shape] frame_thickness`
  round the play window, the hub's cards and each holder window, flush
  with its edge, the runs repeated from each side's start and the corners
  over the ends. A holder window wears it as its border, round its title,
  egui's edge and rounding dropped. Decoration reaches inward only in a
  window's top half; below the middle everything is cut to the thickness,
  the bottom corners to an L. Not yet seen on a screen: a published kit at
  several thicknesses, the seams between a run's repeats, a kit with
  overhang over a story, a window narrower than two corners, and a theme
  title height with a frame. A layout fitted before a frame was worn keeps
  its windows' sizes, so each holds the frame's thickness less on every
  side. A custom window's cells are not framed where they meet: a kit has
  no pieces for that. Still to build: per-window frames; frames
  on the web page, where four corners and four runs fit CSS
  `border-image`.
- **Vellum's keybinds import** (`hydra-gui/src/keys/vellum.rs`, `.keys
  import`): tested against the keybinds file Vellum ships and made-up
  players' files, not yet against a player's own `.vellum-fe`. The keys
  Vellum ships are a list in the reader, so a key Vellum adds to its
  defaults later comes over as the player's own until the list has it
  too. To see: a whole folder, its profiles matched to Hydra's characters
  by name, and keys spelled in ways the reader has not met.
- **The combat reader's marks** (`hydra-model/src/state/combat/marks.rs`,
  `hydra-ui/src/combat_line.rs`, the story's `marked`): a flare, a status
  landing on the character and a killing blow are coloured from what the
  combat reader found when the prompt closed the chunk, `flare:<name>`,
  `status_you:<name>` and `creature_death`; checked on a recording, not
  yet on a screen. A line a highlight hid or rewrote is not found and
  keeps what it has. In Lich's view the marks come before Lich's copy of
  the chunk does, and each waits for its line (at most 32 wait); to see
  live: whether a Lich far behind the game, or one rewriting a combat
  line, leaves marks waiting that never find theirs. A theme colours a
  flare or a status by its name over its kind (`[names.flare]`,
  `[names.status_you]`, the Pins' *Each flare by name*), in the window and
  on the page; the editor's list is the combat tables' names, so a flare
  the tables gain is listed with the build that has it.
- **The log viewer and the stream rules** (`hydra-gui/src/logs/`,
  `hydra-session/src/stream_rules.rs`, `hydra-gui/src/stream_editor.rs`,
  the story's `sorted`, `hydra-board/src/stream_rules.rs`): commands logged
  by sender, the viewer's filters, Find, search by day and class, the
  lines around a result, today followed live, Go to and copying lines; the
  rules sorting each line in the session, the log written `main/ambients`,
  the windows told; the Streams page, *Send lines like this to* in the
  play window and the log, past days sorted again as read, and a trigger's
  redirect made a stream rule. Tested, not yet on a screen. To see live:
  the built-in Combat rule's window through a hunt, and the login lines no
  longer `combat`; a moved line leaving the story once its stream's window
  is open; in Lich's view, sorts waiting for Lich's copy (at most 32), as
  the marks do; a rule made from a right-click catching the next line like
  it. A line a highlight hid or rewrote is not found by the rules' word and
  stays where it was. A trigger made a stream rule loses its characters and
  its condition: the rules are every character's.
- **The lookout** (`hydra-lookout`, `hydra-session`'s feed and
  `lookout_seed`, the story's `lookout` copy, `hydra-board/src/lookout.rs`,
  the Editors window's Lookout page, `.lookout`, `hydra lookout seed`): every
  line not yet learned copied to the `lookout` stream, the Lookout trigger
  and its chime added once, the settings page, forget and always from a
  line's right-click. Seeded from the Prime and Test player logs to
  2026-10-22; replaying those logs, it would have shown about one main line
  in a hundred on the busiest days (Oct 19: 5,815 of 633,104). Tested, not
  yet on a screen. To see live: the stream's window through a hunt and in
  Lich's view; how noisy the trigger's sound is in the first days; whether
  a room's description, which the game styles `roomDesc`, is always caught
  (the seeding takes the line after a room's title instead); new loot and
  strangers coming and going, which show as new things by design; and a
  real script check, the line it exists for, which no log here holds.
- **Triggers of a stream** (`Rule::stream`, `Matcher::respond_streamed`,
  the story's `put_in_stream`): a trigger naming a stream acts only on the
  lines as they reach it -- the game's, a stream rule's, the lookout's --
  and with no words takes every line there. Tested on the lookout's stream
  only.

- **Hydra in a terminal** (`hydra-tui`, its own console program): built against
  loopback sockets and drawn screens only. To see live:
  - a terminal attaching to Hydra while it runs, and starting it when it is
    not; two at once; one closed while its characters play on; resizing;
  - over SSH to the PC: whether Hydra started from an SSH session outlives
    it (Windows may keep it in the session's job), the clipboard through
    OSC 52, and the numpad with `--kitty`;
  - Windows Terminal: whether a character whose *Shown in* is the terminal
    opens there (`cmd /c start`), and whether it keeps the numpad's own
    keys;
  - the keys: Hydra's defaults, the macro sets, Tab finishing a command,
    `.keys vellum`, `.layout import` of a Vellum layout;
  - the minimap's braille, the injury figure, the hub's cards from
    `cards.json`, the web page's code in half blocks.

  Still to build or settle: the keys file's `numpad = "numlock"` (with
  NumLock on, the numpad types its digits). The client now hears NumLock's
  state from the Windows console, but the wire's key does not carry it, so
  a bound numpad key fires whether NumLock is on or not. A character started,
  logged in or reconnected from a terminal's hub is shown in that terminal;
  from anywhere else, one shown in a terminal opens another, and launching
  a terminal team again opens one more each time: Hydra does not know a
  terminal is already on a character. With Hydra's hub set to a terminal, a
  character with no *Shown in* of its own started from the windows' hub
  opens a terminal too: the windows say nothing of where a start came
  from. A `%` in Hydra's folder or exe path would be expanded by
  `cmd` as a terminal is opened. The hotbar editor writes a bar through
  `HotbarFile`, losing the file's comments, where the windows' writer
  keeps them. Per-widget options the windows keep in their layouts (the
  Quick bar's pages, a hotbar chosen on its page, the Timers' options, the
  room's parts, roster thresholds, reserve labels) have no page in a
  terminal yet; nor do right-click tracking of effects, moving hotbar
  buttons, or clickable links in the log viewer.

  Vellum's layout format (V1 of the parity plan): a terminal layout is a
  Vellum `layout.toml`, its windows drawn with their chrome (border sides,
  style and colour, title and where it sits, background) and fitted to the
  terminal as Vellum fits them. Still to come: a window's text colour,
  which the widgets do not yet take; the tab
  bar of tabbed text, its tabs still named on the top edge; Vellum's window
  editor in place of arranging, which still adds a tab only to text. A
  terminal much smaller than a layout's minimum sizes overlaps windows, as
  Vellum's does.

  The mouse arranges at any time, as in Vellum: an edge with its border
  drawn sizes a window, its top edge moves it, the layout kept when let
  go; `.lockwindows`/`.unlockwindows` (`.lockall`/`.unlockall`), `.lock`
  and `.unlock <window>`; `.sharededges on|off` sizes the windows an edge
  met with it; `.arrange` is F2. Vellum's window commands, each keeping
  the layout: `.windows`, `.addwindow` (alone, the catalog; or `<name>
  <kind> <col> <row> <width> [height]`), `.deletewindow`/`.delwindow`
  (kept in `deleted_windows`), `.hidewindow`/`.hidewin` (shown again the
  same way), `.resize`, `.rename <window> <title>`, `.border <window>
  <style> [colour]`, `.layouts`. Not yet seen live. Still to come: a
  window drawn without borders can be sized only by arranging; `.resize
  <name>` taking a saved layout's places; putting back a deleted window.
  `.editwindow [window]` (`.editwin`, or `e` while arranging) edits a
  window as a form of its layout file's own keys: place, least and most
  sizes, frame, title, colours, shown, locked, and its widget's single
  values. Not yet on it: what the file holds as lists of tables (tabs, a
  dashboard's indicators, a custom window's cells).

  `.vellum import [folder]`, in the windows and a terminal: Vellum's
  folder (`~/.vellum-fe` unless named) into Hydra -- keys, global and each
  profile's; highlights, through `.trigger import`; terminal layouts, a
  character's and those kept by name; the hotbars and controller when
  Hydra has none; each character's history, not one in play
  (`hydra_board::vellum_import`). Not yet seen live; the windows' command
  has no test of its own beyond the files'. Not imported: `colors.toml`
  (spell colours, colour presets), `spell_abbrev.toml`, `macros.toml`,
  `cmdlist1.xml`, the windows' `layouts/*.json`, sounds and images; hotbars
  copied in are read at the next start or `.hotbars`.

  Over a character's screen the main menu holds *Windows* (show or hide
  each, *Add a widget*, edit one, arrange) and *Layouts* (load one kept,
  *Save as* putting `.savelayout ` on the command line, fit to the
  terminal). Not yet seen live.

  A terminal's *Add a widget* (`.addwidget` or `.addwindow` alone, `a`
  while arranging, the main menu, a window's right-click menu) is the windows' catalog as menus within menus: kinds
  already shown marked, typing finds in every group, and *Advanced* adds
  one following another character. Not yet in it: the windows' presets,
  and a value of the game state as a field.

  An object's menu nests as the game names its categories
  (`hydra_ui::menu_tree`): in the windows and a terminal, `roleplay >`
  opens its verbs beside it, `swear >` within it the next; on the web
  page each category folds within the one it is under. Not yet seen live;
  the windows' nesting has no test of its own beyond the shared tree's.

  A window's top row, pressed with the right button, offers Edit window,
  Hide window (never the story or the command line), Lock or Unlock,
  Arrange and the Main menu; `.menu` opens the main menu. A terminal's
  title is Hydra's *Terminal title* (Settings, Window, Terminals),
  `{character} - Hydra` unless chosen, its `{character}`, `{room}`,
  `{health}`, `{mana}`, `{stamina}` and `{unread}` filled in; empty leaves
  it alone. Not yet seen live. Not built: Vellum's alert overlay, banners
  at a chosen place and a flash round the screen's edge; Hydra's highlight
  banners show across the top of the windows.

  An effects window's `time_format` (Hydra's own) writes each time left
  as `vellum` (`[HH:MM]` from an hour, `[MM:SS]` under, the default),
  `units` (`[2h39]`, `[2m39]`) or `clock` (`2:39:12`); `.editwindow`
  offers it. Not yet seen live. The Timers panel keeps the default.

  The command line is drawn in the layout's `command_input` window, with
  its prompt icon and colours and Hydra's own `completion_color` for the
  rest of a command offered; with none, at the screen's foot. Its
  `cursor_color` and `cursor_background_color` are not taken: the cursor
  is the terminal's own.

  A custom window (`widget_type = "custom"`, Hydra's own): one frame
  holding several windows as `[[windows.cells]]`, each placed from the
  inside's top left and cut to it, drawn after every window of the layout's
  own. Fitted as one window, never smaller than its cells reach; it grows
  only where a cell on its right or bottom edge grows with it (not a
  compass, the doll, a bar or a countdown), and that cell takes the room.
  The default layout's doll, dashboard, countdowns and compass are one.
  Still to come: a cell taking keys (focus, scroll by keys, find,
  arranging reach only the layout's own windows); a design read from the
  windows' custom window, its pixels scaled to cells; and an editor for it.

  Vellum's own widgets (V2): bars, countdowns, hands, the compass,
  indicators, the dashboard, the injury doll, minivitals, encumbrance and
  spacers are Vellum's widget files, filled from the character's state
  (`hydra-tui/src/vellum/feed.rs`). Still to see live: a hand's link click
  takes its whole window; dashboard icons are the layout's own, which may
  need a Nerd Font; a countdown's colours and icon when the layout sets
  none. Vellum's highlights over a list's rows are not taken yet.

  Vellum's text windows (V4): a text or tabbed text window is Vellum's
  own (`vellum/text.rs`), fed the story's and each stream's new lines with
  the time each was said; its tab bar, unread tabs, word wrap, timestamps
  and scrollback are Vellum's. Still to see live: Hydra's scroll keys move
  it by lines heard, which are fewer screen rows than a wrapped line takes;
  a find looks through it with Hydra's find line, drawn in place of it while
  open, not Vellum's search; Vellum's highlights and selection freezing are
  not yet taken.

  Vellum's lists and panels (V3): targets, players, items, the room, the
  experience panel, the quick bar (`vellum/lists.rs`), and the missing
  effects, quests, spells, inventory, a container, the containers tree,
  the Betrayer and a dialog panel (`vellum/panels.rs`). Still open:
  - Containers (the windows and the terminal): arranged by the
    character's choices (`hydra_board::containers`): list or tabs, labels
    by full name (shared ones too), folded, hidden, moved; a hidden one back
    when looked in, with show-on-look. Not yet seen live: the tabs, the
    whole inventory's weight and closed on a header, and the terminal's
    drawing, whose choices load in the background. A Vellum layout's
    `containers` tree reads as Hydra's Inventory, its `container` as
    Containers.
  - A dialog is laid out by its parts' anchors and offsets
    (`hydra_ui::dialog_layout`), in the windows and the terminal alike;
    tried on labels made as UberBar makes them, not yet on UberBar live,
    nor its bars under `ubbars`. The terminal's dialog panel is not yet
    clicked. The windows draw a skin or a picture with no command as
    nothing, so UberBar's doll is an empty space its labels hang beside.
  - The spells window reads the `Spells` stream; whether the story keeps
    it, or `known_spells` takes it all, is to be seen live.
  - `ScrollableContainer` (bars in a scrolled list) has no window yet; it
    is what an effects list drawn as Vellum's would use.
  - `CreatureFlags::from_xml_attrs` reads `<crtrStatus>`, and
    `ManagedInventoryItem::from_attrs` an inventory item's `<i>`, as the
    model already does; the terminal fills both from the model and calls
    neither.
  - A list's scroll keys and a quest's action lines past the window's
    height are untried.

  Two of each, until the terminal takes the shared one:
  - Vellum keybinds: the board reads them (`hydra_board::keys::vellum`,
    the windows' `.keys import`), and the terminal's `.keys vellum` still
    has a reader of its own.
  - The targets list: the windows draw it with the board's look
    (`hydra_board::targets`); the terminal's widget still works it out from
    `hydra_ui::room`, with none of the look's choices.
  - The story's drawing: the windows' `widget/lines.rs` and the terminal's
    `hydra_ui::lines` each decide which lines show.

  Not in a terminal yet: the Vitals stack is drawn as its four bars;
  Notes, a chip, a custom indicator and the Ebon Gate merchants say they
  are shown in the windows; an indicator the game has not reported is
  shown as not known, where the windows draw it off; a picture a script
  places takes no line; the history keeps what is typed whatever the
  General page's history rows say; a card's size from `cards.json` is held
  to the editor's bounds by the windows alone. Rows built by a picker or a
  builder (an icon, its look, a condition, a game value) say they are set
  in the windows. A macro bound to a key runs on the session, as the
  windows run it, so a window command in it (`.savelayout`) is sent to the
  game.

## The swims of Sailor's Grief

`.go2` swims between Talon Isle, the wrecks, the Seat of Storms and the
Contempt (`hydra_travel::swim`, `travel_command/sea/swim.rs`). Seen on the
wire: the water is one room to the game as well, `[Spicers' Sea, Waters]`
(7150401), twenty squares each way, with no exits listed; `swim water` from a
shore and `jump water` from the Contempt's deck; `sense <place>` answering
`You intuit that you are somewhere to the <way> of <place>.` and
`<Place> is just a short swim away.`; and `swim <place>` landing. Not yet
seen: the answer when a place cannot be sensed, and a whole swim made by
Hydra rather than by hand.

The three still places lie where the swims assume: the Seat of Storms at
the north-west corner, the wrecks twelve squares east and south of it, Talon
Isle nineteen east and ten south. The Contempt moves between anchorages
(two squares east and sixteen south of the Seat, late one evening); a swim
to or from it senses before every stroke, and nothing yet learns its
anchorages.

Left for later: a journey that begins with a swim and then takes the ship
(from the Seat of Storms to the mainland) is not found; walk to Talon Isle's
docks first. Stamina spent in the water is only waited for, never restored.
An item that teleports between the places is not used.

- **Emoji are drawn in one colour.** A `:shortcode:` in game text and in a hand's label becomes its emoji (`hydra-ui`'s `emoji`), drawn by egui's own emoji fonts, which are monochrome. Colour emoji would need the glyphs drawn as images; custom emoji from a folder would come with that.

- `hydra-gui` `app/keyed.rs` `Later` and `send_due`: the window's own queue for a key
  macro's commands after a wait. Since 2026-10-17 a key's chain runs on the session
  (`SessionHandle::run_steps`), which sleeps its waits itself; the queue is kept, never
  filled.
- `hydra-travel` `Key::on_word`: a travel switch whose on-word the map asks for is not `true`
  (`yes`). Annoy Ylandra was the one such switch and was taken off the page on 2026-10-15;
  the builder stays for the next.

- **Login rewards and the store** (`hydra-rewards`, `hydra_net::store`): recorded, reported by
  `.rewards`, listed in the Reports window, set on the Rewards page of Settings (the login reward and the store are separate switches), and
  claimed on a schedule (`hydra-table` `reward_claim`, `store_claim`). None of it is run
  live, and no test reaches the game or the store, so the login in `reward_claim::claim_one`
  and the visit in `hydra_net::store::visit` are the parts only a live run proves. The
  store's pages are read by the marks they carry (`#login`, `.RewardMessage`, `.balance`),
  checked against a signed-in page saved on 2026-10-20; the countdown it shows (`Next
  Subscription Bonus in 3d, 20h`) is read by `page::next_in`. Not yet seen: the page
  when the bonus is claimable (the claim form is taken to carry `/Store/ClaimReward`),
  the answer to the claim post, and a page for an account with no subscription. Save
  each and add it to the page
  tests. The recorder joins its session just after it is made; the login lines come well
  after the connection opens, so none should be missed, but a first live login is the check.

- **Fights, next**: a bare name in a chunk with no link takes the creature of that name last linked, which may be the wrong one of several alike; tall empty gaps where a fight's lines were; the rare attack-shaped lines `brief/left_over` still names, to teach the combat reader; a rogue's silent strike from hiding, named as a shot from hiding is ([`hydra_session::shots`] holds shots only), once its lines are seen.

- **Enhancives** (`hydra-enhancives`, `hydra_model`'s `enhancive_items`): the list read, every charge lost kept, `.enhancives` reported, the list asked for quietly on an interval while the benefits are on, and the General page's switches. Not run live. Built on the list's own lines from a recording and the pour lines seen (a short potion charges an item for seconds of in-game time, a long one until a time, from the author's 2026-11-04 paste and the 2026-09-01 Lich log; the confirm line names the item, the pour line its noun; a pour asks for the list at the next calm moment). An armoire opened, flying items onto or off the character, is taken on faith until seen first-person (only others' were in the logs) and is not read: the list after it is what moves the readings. The hub cards' field colours are the GUI's; the phone's and the terminal's cards draw fields plain.

- **window.toml's `player_log` and `record_sessions`** (`hydra-board` `own.rs`): read and kept so an older file still opens, and `keeps_player_log` and `records_sessions` still answer from it, but nothing asks them: both switches are each character's, on its Logs page, since 2026-11-04. Drop the keys and the two readers once no file from before is expected.
