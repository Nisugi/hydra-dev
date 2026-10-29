# Keybinds, macros and hotbars

One thing with three faces. A **macro** is a chain of commands with the
logic: it waits for the roundtime, it puts you in a stance only when you
are not in it, it keeps a reserve back. A **keybind** is a key for your
hands. A **hotbar** is buttons for your eyes. Both run macros, and a
macro also answers to a word of its own on the command line. Nothing is
written twice: the macro holds the chain, and the key, the button and the
word all point at it.

Macros are made on the **Macros** page of the Editors window, in an editor with
every field explained on hover. This chapter goes through [the chain
language](#the-chain-language), [macros](macros.md) and what they keep,
and [keybinds and hotbars](hotbars.md), the faces.

## Aliases

An **alias** is the plainest of the words: a trigger typed in place of one
or more commands, with no logic. `ls` for `look`; `s` for `get \1 from my
\2`, `sell \1`, `stow all`, typed as `s sword back`. Its target is the
chain language below, less the behaviour words: commands, waits, `rt` and
`ct`, with `\?` for everything typed after the trigger and `\1`, `\2`...
for its first, second... word. An alias runs typed with Hydra's symbol
too, `.s sword back`, when the word is not one of Hydra's commands.

Aliases are kept for everyone and for each character over that, in
`aliases.json`. The **Aliases** page of the Editors window lists both,
with a search; an alias opens as its steps on lines, with a **Try with**
box that shows what a line would send without sending it, **Save**, a
switch between the character's own and everyone's, and **Take away**.
`.alias edit <trigger>` opens the page at a trigger, and `.alias` on the
command line adds, removes and lists without the window.

## The chain language

A chain is pieces with a comma between them. Each piece is one of:

| Piece | What it does |
|---|---|
| `weapon barrage` | A command, sent to the game as if you typed it. |
| `s1.5` | A wait of so many seconds. |
| `rt` | Wait until your roundtime is over. |
| `ct` | Wait until your cast roundtime is over. |
| `stance offensive` | A behaviour word: Hydra does it with intelligence. |

```text
stance off, rt, weapon barrage
```

reads as *stance offensive, then wait for roundtime, then weapon
barrage*. Hydra sends nothing for the stance when you already stand in
it, waits out any roundtime, and only then sends the attack.

A comma inside quotes or brackets is kept, so a Lich command keeps its
Ruby: `;e cast(901, "a rat"), look` is two pieces. A comma in speech is
cut, so write it `'Hello\, friend`. A line break or `\r` cuts as a comma
does, as the files Wrayth wrote them did.

Hydra waits on its own clock, which the game keeps: `rt` ends when the
roundtime the game stated does, not after a guess. A wait is at most a
minute. `.stop` stops a chain wherever it is.

## The behaviour words

A behaviour word is a command Hydra carries out by reading the game
first and the game's answer after. The first is **stance**.

`stance <x>` takes any of the six stances, or the first letters of one:
`stance off`, `stance def`, `stance gua`.

1. Already in the stance asked for: nothing is sent.
2. In roundtime: it is waited for, then the stance asked.
3. In cast roundtime and asked for anything beyond guarded: the game
   would refuse it and put you in guarded itself. Hydra sends `stance
   guarded` first, sees it taken, waits the cast roundtime out, then asks
   for the stance you wanted. A roundtime begun meanwhile is waited for.
4. Sent, the stance bar is the truth. The step is done when the bar shows
   the stance. If the game does not show it within a few seconds, the
   chain stops and the story says why.

Assault words come next, each with the same shape: read, wait, send,
confirm, and each knowing its own cost so it never sends with less in the
tank than the manoeuvre takes.
