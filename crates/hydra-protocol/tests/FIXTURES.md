# Committed wire fixtures

Small, real, run every build. This file lives one level up, in `tests/`, not in
`tests/fixtures/`: it names `Inochi` and `druby://` in order to document them,
and `fixtures_are_scrubbed.rs` scans every file in the fixture directory
without exception. An exclusion list would be a hole; keeping the prose out is
not.

Each fixture is cut from a recorded session log and passed through
`hydra_protocol::scrub::Scrubber` by
`cargo run -p hydra-protocol --example scrub_fixture -- <path>...`.

The raw excerpts are **not** committed: they are unscrubbed wire logs. The
sources below are what make a cut reproducible.

## The core fixtures

| Fixture | Source file | Lines | Bytes |
|---|---|---|---|
| `room.xml` | `GSIV-Nisugi/2025/11/xml/2025-11-29_22-03-30.xml` | 150-153, 244-247, 271-275 | 2,745 |
| `prompt.xml` | same | 247, 252-255, 1307 | 343 |
| `vitals.xml` | same, plus `GSIV-Dicate/2025/09/xml/2025-09-22_01-49-25.xml` | 92-93, 154, 1286 / 15353 | 6,213 |
| `vitals_secondary.xml` | same as `room.xml` | 94, 423, 1287-1288, synthesised `<roundTime>` | 2,866 |
| `m2_model.xml` | `GSIV-Monstr/2025/09/xml/2025-09-07_16-15-48.xml` | 54, 56, 102, 106-111, 116-120, 192, 204-214 | 9,731 |

The source files contain zero `vellumImg`, zero `druby://` and zero
timestamp-prefixed lines (`grep -cE '^[0-9]{2}:[0-9]{2}:[0-9]{2}: '` returns
0), so the content is raw wire and not a client's rendering of it.

### Selection

The two room sources came from a **stratified sample of 227 files** over 37
strata (character-directory x year). Within each stratum, paths were sorted and
every *n*th taken to a quota of 8 — deterministic, and not `head`, which would
return only one character's year. Of the 227, only **39 contained a room at
all** (`<compass>`); most logs are hunting streams. The two chosen are the
cleanest of those 39.

### `m2_model.xml` — the model golden

Read by `hydra-model`, not by the parser goldens:
`crates/hydra-model/tests/golden_model.rs` folds it all the way into
`GameState`, so the model is tested against real wire rather than
hand-written snippets.

Its source was chosen by scoring a 48-file sample across 8 characters for how
many model families each carries; this is the **smallest** file scoring 12/12,
at 143 KB. It is raw wire with no line prefixes, so the cut needed no
unwrapping.

**Line 56 is in the cut for one reason**: `<dialogData id='combat'>` carrying
`pbarStance`. With only the `stance` dialog's copy, a model that read stance
from one dialog alone would pass every test.

## What each core fixture covers

- **`room.xml`** — `<nav rm=>`, `<streamWindow id='main'|'room'>`,
  `<clearStream>`, `<pushStream>`/`<popStream>`,
  `<compDef id='room desc'|'room objs'|'room players'|'room exits'|'sprite'>`,
  `<component id='room objs'|'room players'>`, `<a exist noun>`, `<d>`,
  `<compass><dir value>`, `<style id="roomName"|"roomDesc">`,
  `<resource picture>`, `<b>`, `<pushBold>`/`<popBold>`, and the `<a exist
  coord noun>` exit form. Also the **arrival/departure** pair, where
  `room players` goes non-empty then empty again.
- **`prompt.xml`** — `<prompt time="…">&gt;</prompt>`, including two
  consecutive prompts with only bold-wrapped text between them. The frame
  boundary.
- **`vitals.xml`** — `<dialogData id='minivitals'>` with `<skin>` and
  `<progressBar id='health'|'mana'|'stamina'|'spirit'>`, plus
  `<dialogData id='injuries'>` (`health2`) and `<dialogData id='expr'>`
  (`yourLvl`, `mindState`, `nextLvlPB`).
  **The parse trap this exists for:** the number lives in `text=`, not
  `value=`. `text='health 225/226'` with `value='99'`, and
  `text='spirit 8/9'` with `value='88'` — 88 is a percent, not 8.
- **`vitals_secondary.xml`** — `<dialogData id='expr'>` labels (`PTPs`,
  `MTPs`), `<dialogData id='encum'>` (`encumlevel`, `encumblurb`),
  `<dialogData id='stance'|'combat'>` (`pbarStance`), `<castTime value=>`,
  `<roundTime value=>`, `<left>`/`<right>`.

## Scrubbing

Enforced by `tests/fixtures_are_scrubbed.rs`, which goes RED on each hazard.
Applied here:

- `Inochi` -> `Alderin`, consistently, at both the `noun=` and text sites.
  `exist="-11047747"` is **kept**, so `exist=`-to-name correlation is still
  under test.
- CRLF normalised to LF; the log's header line is not part of any cut range.
- No `druby://` and no `<vellumImg>` were present in the source ranges; the
  scrubber ran regardless, and the test asserts their absence rather than
  trusting the cut.

## Six frame families from newer traffic

Read by `tests/golden_m2_corpus.rs` for vocabulary breadth.

**These come from newer logs than the core fixtures**, and that is the point:
`crtrStatus` is absent from three sampled older months and occurs **2,342**
times in one of these files.

| Fixture | Source | Lines | Bytes |
|---|---|---|---|
| `login_burst.xml` | `GSIV-Nisugi/2026/09/xml/2026-09-01_15-13-56.xml` | 2-13 | 2,145 |
| `room_populated.xml` | same | 1682-1693, 240 | 2,456 |
| `combat_exchange.xml` | same | 1945, 1978-1992 | 2,064 |
| `creature_status.xml` | same | 15416, 1886, 2758 | 2,203 |
| `inventory_container.xml` | same | 14-20, 44-45 | 2,425 |
| `effect_dialogs.xml` | `…/2026-09-04_09-15-47.xml` | 822-825 | 6,414 |

Line 1 of each source is the log's file header, not wire traffic, and is in no
cut range.

### A second timestamp prefix

The newer logs prefix lines with a full date and a spelled-out zone:

```text
2026-09-01 15:13:58 Central Standard Time: <component id='room objs'>...
```

on nearly every line, always line-anchored. Kept, it yields a spurious
`Text("2026-09-01 15:13:58 Central Standard Time: ")` frame ahead of the real
component — a fact the game never sent, baked into a golden. `scrub.rs` strips
both prefix shapes.

### `combat_exchange.xml` is one blob

A roundtime action's wire unit is a **blob**: a `<roundTime>`/`<castTime>` tag
at the front, the exchange, the `Roundtime: N sec.` prose at the back,
terminated by a prompt (1,712 blobs across six files, zero exceptions).

A cut that began at the exchange prose would carry the close without the open.
The cut spans the blob, **1945 + 1978-1992**: the tag, then the target dialog
and the full exchange.

**The middle is elided deliberately.** Lines 1946-1977 are a worn-inventory
refresh flushed mid-blob, already covered by `inventory_container.xml`; the
whole blob is **11,174 bytes**, over the 10 KB per-fixture budget. The elision
leaves no dangling stream: it takes the `pushStream id='inv'` at 1948 along with
the lines it wrapped, and that push has no `popStream` in the blob at all — the
prompt closes it, which is the `StreamPopForced` resync already under test.

So the fixture is two contiguous regions of one blob, not two unrelated regions
spliced together, and the elision is recorded rather than silent.

### Scrubbing — eleven players, not one

`room_populated.xml`'s roster is a public arena: **eleven** players, several
behind titles (`Arena Icon`, `Captain of the Falcon`, `Legendary Lady`). All
eleven are pseudonymised in `examples/scrub_fixture.rs` and asserted absent by
`fixtures_are_scrubbed.rs`.

They are pseudonymised rather than dropped because the line's **value is its
shape** — eleven links, some behind titles, which is the form a room roster
takes and which no hand-written snippet would get right. Titles are game data
and stay. `exist=` ids are **kept**, so id-to-name correlation is still tested;
each pseudonym appears exactly twice, at `noun=` and in the text.

### What these pin

**`<crtrStatus>` inside a `<component>` body.** Of 2,568 lines carrying one,
**2,537 (98.8%)** carry it inside a component, so it must be typed there as
well as standing alone; as `Frame::Structural { raw }` every flag would be
trapped in an unparsed string.

Across all six: **267 frames, zero unknown or malformed tags**. The 126-tag
vocabulary has no hole in current traffic.

## The character model — two command blobs

Both are **blobs**: a client echo, the command's output, and a terminating
prompt. That boundary is why they are cut whole rather than as excerpts — the
prompt is what a consumer uses to know the report is complete, so a fixture
without one would test a shape that cannot occur.

### `character_info.xml` — the `info` stat block

Cut from `GSIV-Nisugi/2026/09/xml/2026-09-01_15-13-56.xml:28249-28266`.
Ten stat lines, two of them enhancive. Read by
`hydra-model/tests/character_stats.rs`.

The enhancive lines are the point: `<pushBold/>106<popBold/>` makes one stat
line **five frames** with a single `ends_line`, which is why line reassembly
lives in the consumer rather than the parser.

### `character_skills.xml` — the `skills full` table

Cut from `GSIV-Nisugi/2026/09/2026-09-18_15-49-13.xml:11197-11266`. 3,895
bytes. Read by `hydra-model/tests/character_skills.rs`.

One edit at cut time, recorded because the fixture is meant to be reproducible:
the source line glues a `<dialogData id='minivitals'>` burst onto the front of
the table header, so that prefix is stripped. Keeping it would make a 4 KB
fixture into a vitals dump that happens to contain a skill table.

### What the table says

| Easy to assume | On the wire |
|---|---|
| columns are `Ranks` then `Bonus` | **`Bonus` then `Ranks`** — the header says so |
| untrained skills are omitted | all 46 arrive, untrained ones as explicit `0 0` |
| spell circles are rows of the same table | each has its own repeated `Spell Lists` header and **one** number |

The third shapes the classifier: the discriminator is the field count, so a
circle and a skill are told apart by their own form rather than by which
pattern was tried first.

A hand-written snippet would encode all three assumptions and pass.

## `spells_known.xml` and `character_profile.xml`

Both from `GSIV-Nisugi/2026/09/xml/2026-09-06_13-23-16.xml`, a live session.
Timestamps stripped; bytes otherwise verbatim.

| Fixture | Lines | What it is | Read by |
|---|---|---|---|
| `spells_known.xml` | 65 | one login's `Spells` stream: 5 circle links, 5 headers, **53** spells | `hydra-model/tests/known_spells.rs` |
| `character_profile.xml` | 48 | one `profile` run: four bold sections | `hydra-model/tests/character_profile.rs` |

```sh
grep -c 'noun="[0-9]' spells_known.xml                 -> 53
grep -c 'pushStream id=.charprofile' <the live log>    -> 0
grep -c 'exposeStream id=.charprofile' <the live log>  -> 1
```

### What these pin

**The spell NUMBER is on the wire.** Each spell row is a link whose `noun` is
the number (`noun="101"`), and a circle link carries `noun=""`. So the list is
typed without looking a name up in the spell table, and the empty noun is the
only thing separating a menu entry from a spell.

**`profile` does not use its own stream.** It prints into the MAIN window, not
a `charprofile` stream buffer, and is read as an ordinary chunk beside the
`info` report.

**`profile` words its affiliations differently from the reports**
(`Master of the Guardians of Sunfist` against
`   You are a Master of the Guardians of Sunfist.`), so it needs readers of its
own.

## Further fixtures

What reads each:

| Fixture | Read by |
|---|---|
| `login_setup.xml` | `tests/fixed_defects.rs`, `hydra-model/tests/login_told.rs` |
| `login_burst_full.xml` | `tests/golden_m2_corpus.rs`, `hydra-model/tests/login_told.rs`, `hydra-model/tests/reconnect_invalidation.rs`, `hydra-model/tests/inventory.rs` |
| `psm_list.xml` | `hydra-model/tests/psm_list.rs`, `hydra-model/tests/psm_cost.rs` |
| `psm_armor.xml` | `hydra-model/tests/psm_list.rs`, `hydra-model/tests/psm_cost.rs` |
| `psm_feat.xml` | `hydra-model/tests/psm_list.rs`, `hydra-model/tests/psm_cost.rs` |
| `ascension_info.xml` | `hydra-model/tests/psm_list.rs` |
| `enhancive_totals.xml` | `hydra-model/tests/enhancive_totals.rs` |
| `enhancive_details.xml` | `hydra-model/tests/enhancive_totals.rs` |
| `enhancive_list.xml` | `hydra-model/tests/enhancive_list.rs` |

Each passes `fixtures_are_scrubbed.rs`, which reads every file in the
directory.

## `experience_report.xml`

| Fixture | Source file | Lines | Bytes |
|---|---|---|---|
| `experience_report.xml` | `GSIV-Dicate/2026/09/2026-09-30_21-19-36.xml` | 524-537 | 823 |

One `experience` run between two prompts, then the `encum` dialog that followed.
Read by `hydra-model/tests/experience.rs`. Scrubbed with `scrub_fixture`
(unchanged: the report names no one); no timestamp prefix, no `vellumImg`.

At level 100 the report's last lines are `Exp to next TP: 970` and
`PTPs/MTPs: 428/0`, not an `Exp until lvl:` line. Both forms are read.

## `panel_whitespace.xml`

| Fixture | Source file | Lines | Bytes |
|---|---|---|---|
| `panel_whitespace.xml` | `logs/2026-10-12/GS3_Nisugi-2026-10-12_14-57-39-000.bytes` (a Hydra recording) | 138-139, 2718-2723 | 999 |

Two panels opened at login, each holding a space (`<openDialog ...> </openDialog>`),
then a Blood Points panel update ending `/> </dialogData>`, the story line after
it, and its prompt. Read by `tests/panel_whitespace.rs`. Scrubbed with
`scrub_fixture` (unchanged: it names no one).

The update's space before its close is in every one of the panel's updates: 1,013
lines in three days' recordings, and the panel tags opened at login hold 232 more.
Read as text, each was a line of the story holding one space, drawn as a blank row.
