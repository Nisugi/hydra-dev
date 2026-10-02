# Engineering rules

Condensed from Cena's `plan/05-engineering-rules.md` and `plan/06-testing-strategy.md`.
Only what Hydra actually follows. If a rule here gets in the way of a working client,
change the rule.

## Simplicity

- **Build the simplest thing that works, then stop.** Before adding an abstraction, name
  the concrete thing you need *today* that it makes possible.
- **Rule of three.** Write it once, twice; abstract on the third, when the real shape of
  the variation is visible.
- **No speculative generality:** no trait with one implementor (test injection aside), no
  config option nobody sets, no forwarding "manager" layers, no plugin points without
  plugins.
- **DRY is about knowledge, not text.** Each fact (a protocol rule, a game constant) has one
  home. Two similar-looking functions that change for different reasons stay separate.
- **Prefer deleting to adding.**

## Layers

- One crate per layer; dependencies point **down** only:
  `hydra-net → hydra-protocol → hydra-model → hydra-session → hydra-host → ui/gui → hydra`.
- **Nothing above `hydra-protocol` sees raw wire text.** The `Frame` is the boundary.
- **Unknown tags survive.** The game changes without notice; an unmodelled tag becomes
  `Frame::UnknownTag`, never a panic, never silently dropped.
- **The model drops nothing the parser preserved** without a stated reason.
- **No automation vocabulary in the core.** Hunting, looting, herbs, travel and Lich do not
  appear in net/protocol/model/session. Automation is Lich's job, wired in at the top.
- **A panic kills at most one session.** No `unwrap`/`expect`/`panic!` outside tests
  (clippy-enforced); `panic = "unwind"` in release.

## Testing

- **Golden tests over real captures** are the parser's main safety net. Fixtures are real
  wire bytes (scrubbed), not hand-written approximations. Regenerating a golden file is a
  deliberate act; review the diff, never regenerate to make a test pass.
- **Replay tests** feed a recorded session through parser → model and assert state.
- **A bug found in live play becomes a replay fixture before it is fixed.**
- **Property test:** the parser never panics on arbitrary input.
- **Game logic tests need no socket and no UI.** If one does, the layering is wrong.
- **No mocking the game** (replay real transcripts), **no coverage targets**, **no flaky
  tests** (fix or delete the day it flakes).

## Process

- One step at a time. A step is done when tests pass, the author has run it, and the
  author can explain it. Then commit.
- `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` are green before every commit.
- Never push without the author asking, in that conversation.
