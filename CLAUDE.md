# Hydra

A multi-session GemStone IV client in Rust. One process holds every character's game
connection, parses the stream and keeps each character's game state. Automation is done by
**Lich**, run per character behind Hydra, with Hydra giving Lich scripts live access to
every companion's state. Hydra's own travel (`.go2`, `.route2`) walks the built-in map.

## Read

- [docs/rules.md](docs/rules.md): engineering and testing rules. Short; follow them.
- [docs/](docs/): protocol knowledge (eAccess login, the Wrayth XML stream).
- [docs/revisit.md](docs/revisit.md): built but not yet used, and open questions. Keep it
  current: add what is left for later, take off what is done.
- [guide/](guide/): the player's guide, mdBook; `docs.ps1` builds it with rustdoc into the
  public site. Guide pictures are drawn by `hydra-gui`'s tests from the fixture scenes.
- The plan: `C:\Users\shawn\.claude\plans\ok-i-think-we-polished-mitten.md`.

## Code comments

Comments and docs describe Hydra on its own terms: no pointers to other codebases or to
documents outside this repo, no design history or dated quotes. Keep the *why* as a plain
statement. Lich, the game and the Wrayth protocol are named where Hydra works with them.

## Crates (lowest first)

| Crate | Layer |
|---|---|
| `hydra-mem` | what each part of Hydra holds, counted in a build with `measure` |
| `hydra-net` | eAccess login, game connection, recording and replay |
| `hydra-update` | Hydra updating itself: a newer release found, fetched, its signature checked, and put in place |
| `hydra-protocol` | bytes → `Frame` (stateful parser) |
| `hydra-model` | `GameState`: what each character knows, from the frames |
| `hydra-session` | one character: connection, parser, state, command queue, events |
| `hydra-host` | many sessions in one process |
| `hydra-lich` | the Lich process behind a character, and its relay |
| `hydra-map` | the built-in map, its layout and the minimap's views |
| `hydra-travel` | routes and walking them (`.go2`, `.route2`) |
| `hydra-cast` | typed spells cast: a spell number or spell alias typed becomes a cast (`.ec`) |
| `hydra-ledger` | the ledger: one database file shared by every character, written by one thread and read by the reports |
| `hydra-report` | a report as blocks: headings, facts, tables, charts and notes, said by a report crate and drawn by each front end its own way, or rendered as text |
| `hydra-exp` | experience tracked: every absorption pulse recorded as the mind-state bar states it, and reported on |
| `hydra-rewards` | the daily login reward: the game's two login lines recorded once a character a day (Eastern), and reported on (`.rewards`) |
| `hydra-loot` | loot recorded: items as things, one row however many ids the game gives one, and what happened to each (searched, mugged, found, boxed, appraised, sold) |
| `hydra-silver` | silver and bounty points: every deposit, withdrawal, fee and bounty the teller, the locksmith and the bounty office state, kept in the ledger and reported on (`.silver`) |
| `hydra-enhancives` | enhancive items tracked: every charge lost and charged-until time the list states, kept in the ledger, their rate and run-out reported on (`.enhancives`); the list asked for quietly when the room is calm |
| `hydra-combat-log` | combat recorded: every attack, flare, hit and status the reader found, kept as hunts in the ledger, and reported on (`.cstats`) |
| `hydra-import` | a recording read back into the ledger: every hunt and pulse a `.bytes` file holds, never twice (`hydra import`) |
| `hydra-lookout` | the lookout: every line not yet learned, put in its own stream, so a script check stands out (`.lookout`) |
| `hydra-push` | the push relay, on the author's server: a desktop's sealed trigger alerts handed to Apple for HydraFE ([docs/push-relay.md](docs/push-relay.md)); never in a release |
| `hydra-survey` | the room survey: every reachable room walked, asked and logged on a map of its own (`.survey`) |
| `hydra-ui` | toolkit-free views |
| `hydra-board` | what the windows, the page and the table share: every character seated, the highlights, the hotbars and wheel as their files say; no window toolkit |
| `hydra-table` | the session table, roster, teams, accounts, and Hydra's commands; Lich behind the `lich` feature (default) |
| `hydra-gui` | the egui front end |
| `hydra-web` | the web page for a phone or another browser on the home network, over a running Hydra |
| `hydra-tui` | Hydra in a terminal: each attached terminal's screen drawn here, and `hydra tui`'s own side |
| `hydra-ios` | Hydra inside the HydraFE app (`ios/`): the table and the page served to the phone, through C calls; `unsafe` here and in the binary's one console call |
| `hydra` | the binary: `hydra login`, `hydra play`, `hydra replay`, `hydra serve`, the windows, the tray |

## Known issues

- Corpus test `no_line_is_left_open_at_a_prompt_on_real_traffic` fails on 2024 archive files
  whose lines carry a `HH:MM:SS: ` log-timestamp prefix; not a parser regression. Run:
  `HYDRA_CORPUS='E:\Gemstone\data\log archive' cargo test -p hydra-protocol --test
  corpus_replay -- --include-ignored`.

## How work happens

- One step at a time; the author runs each step live before the next starts.
- Run cargo through `cargo-half.cmd` (`cmd //c ".\cargo-half.cmd test -p hydra"` from a
  POSIX shell): it pins the build to twelve of the twenty-four cores, shared by every
  session, so Hydra being played keeps the rest.
- Before committing: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, all through the wrapper.
- Never push unless the author asks for that push.
- Keep this file short. Add only what is settled.
