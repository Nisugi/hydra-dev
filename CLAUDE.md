# Hydra

A multi-session GemStone IV client in Rust. One process holds every character's game
connection, parses the stream and keeps each character's game state. Automation is done by
**Lich**, run per character behind Hydra, with Hydra giving Lich scripts live access to
every companion's state.

This is a rebuild of **Cena** (`G:\dev\Cena`, read-only reference). Cena's login, parser and
game-state model were good and are ported from it; its hand-written Rust behaviors were not
and are not carried over.

## Read

- [docs/rules.md](docs/rules.md): engineering and testing rules. Short; follow them.
- [docs/](docs/): protocol knowledge (eAccess login, the Wrayth XML stream).
- The plan: `C:\Users\shawn\.claude\plans\ok-i-think-we-polished-mitten.md`.

## Crates (lowest first)

| Crate | Layer | Ported from |
|---|---|---|
| `hydra-net` | eAccess login, game connection, recording | `cena-platform` (minus web-login, Eastern calendar) |
| `hydra-protocol` | bytes → `Frame` (stateful parser) | `cena-protocol` (unchanged) |
| `hydra` | the binary: `hydra login` (raw), `hydra play` (text), `hydra replay` | new |

## Known issues

- Corpus test `no_line_is_left_open_at_a_prompt_on_real_traffic` fails on 2024 archive files
  whose lines carry a `HH:MM:SS: ` log-timestamp prefix. Fails identically in Cena; not a
  parser regression. Run: `HYDRA_CORPUS='E:\Gemstone\data\log archive' cargo test -p
  hydra-protocol --test corpus_replay -- --include-ignored`.

## How work happens

- One step at a time; the author runs each step live before the next starts.
- Before committing: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- Never push unless the author asks for that push.
- Keep this file short. Add only what is settled.
