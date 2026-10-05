# Ship fixtures

`fixtures/ship/*.xml` are cut from two recorded sessions aboard a sloop at Solhaven, with
the lines Hydra's recorder adds for sent commands taken out, then passed through
`cargo run -p hydra-protocol --example scrub_fixture -- <path>...`.

The raw recordings are not committed. `A` is
`logs/2026-10-05/GST_Nisugi-2026-10-05_00-49-40-000.bytes`, `B` is
`logs/2026-10-05/GST_Nisugi-2026-10-05_01-06-08-000.bytes`.

| Fixture | Source | Lines | Holds |
|---|---|---|---|
| `reports.xml` | A | 536-848 | `ship`, `ship info` (owned and not), `osa`, `osa info`, `osa task`, `osa role`, `reputation` |
| `weather.xml` | A | 946-1012 | the dock handler's weather by sea |
| `retrieve_and_board.xml` | A | 1013-1074 | retrieving the ship, the pier, `go sloop` |
| `deck_walk.xml` | A | 1075-1340 | every ship room; wood, balls, capstan, sail; `look map`, `look ocean` and `consider` docked; `assess` |
| `depart.xml` | A | 1341-1455 | gangplank in, sail lowered, wind cast at it, anchor raised, `depart` |
| `voyage.xml` | A | 1456-1881 | `watch ocean`, the wheel, three moves, `look map` at sea, `look ocean` on and below deck, `peer`, an enemy sighted, docking |
| `make_fast_and_leave.xml` | A | 1882-1968 | anchor raised and dropped, gangplank out, leaving |
| `aboard_looks.xml` | B | 237-432 | `ship flag`, `ship crew`, `look wheel`, `look cannon`, `osa fines`, sail raised and lowered, `depart` refused |
| `second_voyage.xml` | B | 493-693 | `depart`, `consider` at sea, the wheel turned and looked at, docking, the help topics |
