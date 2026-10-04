# Combat replay fixtures

`tests/fixtures/combat/*.txt` -- **71 files, 85 blobs, 192 KB** -- are a slim,
curated corpus of real combat feed: the single most-common real-feed shape per
attack definition, plus extra flare-bearing shapes. They are used verbatim.

Licence: these fixtures are third-party test data from the Lich project,
distributed under the GPL.

Each blob is one prompt-bounded chunk of real feed, markup intact, with a
header recording the facts expected of it:

```text
##### attack 5110a6c49c3f7711
# expect: attacks=attack | res=as_ds | flares=ensorcell | outcomes=none | dmg=1 | statuses=
You swing a perfect mithril war-hammer at <pushBold/>a <a exist="37507821" noun="construct">greater construct</a><popBold/>!
  AS: +351 vs DS: +299 with AvD: +22 + d100 roll: +88 = +162
   ... and hit for 20 points of damage!
```

## The contract

The header is a **floor**. `dmg` matches exactly; every named fact in the set
fields must be present; extras are tolerated.

- `tests/combat_replay_lines.rs` reads the three line-level fields --
  `res`, `flares`, `outcomes` -- plus `attacks`, against the classifiers alone.
- `tests/combat_replay_events.rs` reads the event-level facts from the state
  machine.

## Not scrubbed, and why that is fine

`hydra-protocol/tests/FIXTURES.md`'s goldens were cut from a private log
archive and scrubbed by `Scrubber`. These were not: they are already public,
so using them creates no new exposure. MEASURED: zero whisper lines, zero
`<playerID>` tags, nine distinct negative `exist` ids (players in view).

## Size

Under the 10 KB per-fixture budget individually (largest: `fire.txt`, 6,921
bytes). The set is larger than the protocol goldens together because it covers
329 attack definitions.

## Adding fixtures

A file that exceeds one chunk (200 lines) is refused by
`tests/combat_bench.rs` and must be split.
