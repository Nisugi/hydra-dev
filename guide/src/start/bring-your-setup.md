# Bring your setup from Wrayth or Vellum

Hydra reads what Wrayth and Vellum keep, so your keys, highlights and bars
come with you. Some of it comes over with a command typed in a play window,
some by copying a file into Hydra's `data` folder.

Each command answers in the play window: how many came over, and every one
that did not, with why.

## Keys

`.keys import <file>` brings another front end's keys into this
character's keys. Add `global` to bring them into every character's:
`.keys import global <file>`.

- **Wrayth**: a Wrayth settings file. Its ten macro sets come into Hydra's
  sets 0 to 9.
- **Vellum**: a `keybinds.toml`, or a set you saved with Vellum's
  `.savekeybinds`. Or give it your whole Vellum folder, `.vellum-fe` in
  your home folder:

  ```text
  .keys import C:\Users\you\.vellum-fe
  ```

  Its global keys come into every character's, and each character's own
  into that character's, for every character Hydra knows by that name.

Vellum writes its own default keys into your file, so the import leaves
those to Hydra: only the keys you made yourself come over. Tab, for one,
keeps targeting the next creature, as it does in Hydra.

What a key does comes over too: commands sent, the history, scrolling,
Find, the tabs, targeting. A key that does something Hydra's keys have no
action for is named in the answer, and so is a key that would type a
letter: a key bound in Hydra holds Ctrl, Alt or Cmd, or is one that types
nothing, like F5.

Keys you bring in show on the **Keybinds** page of the Editors window,
where you change them like any other.

## Triggers

`.trigger import <file>` brings highlights in as triggers.

- **Wrayth**: a Wrayth settings file's highlights, names and ignores.
- **Vellum**: a `highlights.toml`, or the whole `.vellum-fe` folder, every
  character's at once.

Importing the same again replaces what it brought rather than adding a
second copy. Triggers you bring in show on the **Triggers** page of the Editors window:
Wrayth's in the categories *Wrayth strings*, *Wrayth names* and *Wrayth
ignores*; Vellum's in their own category, or *Vellum* when they had none.

## Hotbars and the controller

Hydra reads Vellum's `hotbars.toml` and `controller.toml` as they are:
copy them, no command needed.

| Vellum keeps | Copy it to |
|---|---|
| `.vellum-fe\global\hotbars.toml` | `data\hotbars.toml`, every character's |
| `.vellum-fe\global\controller.toml` | `data\controller.toml`, every character's |
| `.vellum-fe\profiles\Ashryn\hotbars.toml` | `data\layouts\prime_ashryn.hotbars.toml`, Ashryn's own |
| `.vellum-fe\profiles\Ashryn\controller.toml` | `data\layouts\prime_ashryn.controller.toml`, Ashryn's own |

A character's own files are named for the game and the character:
`prime_` on Prime, `shattered_` on Shattered. Hydra reads the hotbars
files again within a second of one changing, so a bar copied in shows at
once; `.controller reload` reads the controller files again.

## The Injuries doll

`.doll import <folder>` brings a folder of doll pictures into Hydra's
`dolls` folder, each with the calibration Vellum keeps beside it. Pick one
on the Injuries widget's page.

## Your scripts

Lich comes with you whole: Hydra runs your own Lich behind each character
you ask it to, with your scripts and their settings. See
[Run your own Lich](lich.md).
