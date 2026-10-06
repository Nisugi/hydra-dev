# Ships and the ocean

What the game sends about a player's ship and the ocean it sails, and what
Hydra makes of it. Every line quoted here was seen on the wire; what has not
been seen is listed at the end and is not read.

The readers are in `hydra-model/src/state/ship.rs` and the files beside it;
the ocean's rooms and the ship's place on them are in
`hydra-map/src/ocean.rs` and `sailing.rs`; the chart is drawn by
`hydra-gui/src/widget/minimap/ocean.rs`.

## Where things are

- **A pier** is a land room. A ship lies at one and is boarded from it. A
  port has many: Solhaven's are five piers of five rooms.
- **A port** is one room of the ocean. Departing from any of its piers puts
  the ship there; turning the wheel to the port there brings it back to
  whichever pier has space.
- **A ship's rooms** have the same numbers on every ship of a hull, all
  negative: a sloop's are -7117010 to -7117014. Their titles name the hull
  and the room: `[Sloop, Helm]`. `<nav>` names the deck the character is
  on, never the water.
- **The ocean's rooms** are numbered as land rooms are. Solhaven's port is
  7116362. A room's title is its ocean (`[The Great Western Sea]`); its sea
  (`Kestrel Sea`) is named only on the captain's map.

## A room seen from the deck

The game shows the water the ship is in as a second room, in the room's own
styles, with no `<nav>`:

```
<style id="roomName" />[The Great Western Sea] (7116362)
<style id=""/><style id="roomDesc"/>At the mercy of the wind, ...  <style id=""/>Potential docking options include a <a ...>diverse port</a>.

Open waters: <a ...>north</a>, <a ...>northwest</a>
<compass><dir value="n"/><dir value="nw"/></compass>
```

- The number is there only when the player shows room numbers.
- `Open waters:` is the sea. In port the room shown is the pier, with
  `Obvious paths:`.
- `Potential docking options include a diverse port.` marks a port's room;
  the word before `port` tells which port.
- **The `<compass>` after it is that room's, not the deck's.** Hydra holds
  it back, so the deck keeps its own exits.

It is sent:

| When | Where |
|---|---|
| `DEPART`, once confirmed, after `The <ship> starts to rock as it drifts out into the open sea...` | main window |
| `LOOK OCEAN`, from a deck open to the sky | main window |
| `PEER <heading>`, twice, for the room that way | main window |
| every move, and on docking, after `WATCH OCEAN` | the `familiar` stream |

Below decks `LOOK OCEAN` answers `I could not find what you were referring
to.`

## Moves

```
The mistwood sloop cuts through the ocean, heading north at full speed.
```

One line a move, in bold, on the main window. `at full speed` is said with
the sails fully open. Coming in:

```
The mistwood sloop drifts steadily toward the diverse port.  Shouts are heard from the piers nearby directing the sloop to North 'Haven Quay, Green Pier.  As the mistwood sloop sails toward the designated pier, a pair of workers swing aboard from a nearby platform.  They race about the deck to lower the anchor and raise the sails.  ...
```

which names the port by its look and the pier by its title, and leaves the
anchor down and the sails raised.

Hydra follows the ship from the port it departed by these lines alone; a
room number, when one is shown, corrects the reckoning.

A wheel turned where there is no water lets go, a move's time later, and
the ship stops:

```
The wooden wheel slowly turns off course.
Aimless, the mistwood sloop rocks idly in the ocean waters.
```

The first move after departing comes about a minute on; each after it,
some twenty seconds, at full speed.

## The captain's map

`LOOK MAP` in the Captain's Quarters, at sea:

```
Scribbled at the top of the map is the name, "Kestrel Sea."
-----------------------------------------------
| \  |  /  \  |                               |
| -  O  -  -  O                               |
  ...fifteen rows, X the ship, O open water, P a port...
-----------------------------------------------
 X Your Ship
 O Nearby Ocean
 P Nearby Port
There is a line drawn West to the name, "Sea of Lazuli."
```

In port: `You gaze at the map intently.  You're pretty sure you're not on
the ocean, but one can never be too certain!`

## Fittings

| Command | Answer read |
|---|---|
| `TURN WHEEL <heading>` | `You grab hold of the wooden wheel and do your best to steer the ship to the north.` |
| `TURN WHEEL PORT` | `... steer the ship toward the diverse port.` |
| `LOOK WHEEL` | `The wooden wheel is currently turned nowhere in particular.` / `to the north.` / `toward a port.` |
| `PUSH CAPSTAN` (also `TURN`) | `... give it one final push.  The wooden capstan clicks audibly into a locking position as the anchor settles against the hull.` |
| `KICK CAPSTAN` | `... a solid kick, releasing the anchor.` / `The anchor is already released from the wooden capstan!` |
| `LOOK CAPSTAN` | `The wooden capstan's chain is unfurled and the anchor is deployed.` |
| `LOWER SAIL` | `... until it is at half mast.` / `... until it is fully open.` / `The canvas sail is already lowered as far as it can go!` |
| `RAISE SAIL` | `... until the canvas sail is raised halfway.` / `... is fully raised.` / `The canvas sail is already raised as far as it can go!` |
| `LOOK SAIL` | `The canvas sail is currently raised.` |
| `PULL GANGPLANK` | `You grab the mistwood gangplank in both hands and pull it back up on the deck.` |
| `PUSH GANGPLANK` | `You give the mistwood gangplank a good shove, deploying it below.` / from the pier, `... sending it back up on the deck of the mistwood sloop.` |
| `GO <ship>` from the pier | `A shadowy black mistwood gangplank suddenly protrudes from the side of the sloop before slamming down.`; with it already out, `As you approach the mistwood sloop you realize there is already a shadowy black mistwood gangplank deployed!`, and `GO GANGPLANK` boards |
| `DEPART` with it out | `You can't set sail without retracting your gangplank!` |
| `LOOK CANNON`, on a deck with cannons | `You take a moment to glance over the cannons on the deck.` then `Cannon 1: Unloaded` ... |
| `LOOK WOOD` / `LOOK BALLS` | `You glance through the supplies and see the following:` then `Wooden Planks: 35/70` / `Cannon Balls: 35/70` |
| `ASSESS` | `You take a moment to assess the structural integrity of this part of the ship.  You cannot seem to find any damage.`, a line a room for those who see them all, then `[Health of your ship: 400/400]` |
| `SHIP FLAG` | `The mistwood sloop is currently flying no flag.` |
| `SHIP FLAG WHITE`, from the crow's nest | `Ashryn just raised a white flag atop the mistwood sloop.` |
| `SHIP FLAG <colour>`, too soon after | `Time until flag can be changed: 14 minutes` |
| `SHIP FLAG <colour>`, from any other deck | `You can only raise a different flag from the crow's nest.` (nothing changes) |
| `SHIP CREW` | `Displaying crew aboard the The Wild Maroon Tempest:` then a line each |
| `CONSIDER`, at sea | `With a keen eye you take a look out at the horizon and see cloud-filled skies with moderate wind.` |

A sail and a deck's cannons are told of the deck the character stands on.

## Reports

- `SHIP INFO`: `Ships you own:` then `SLOOP    Docked at: Solhaven` a ship.
- `SHIP INFO <hull>`: `SHIP INFO`, then `Label: value` lines under headings
  (`Ship Status`, `Mechanical Upgrades:`, `Customization:`, `Captain's
  Chambers`). `You do not own that ship.` for one not owned.
- `OSA INFO`, `OSA FINES`: `Label: value` lines.
- `OSA TASK`: under `Current Task`, the task in sentences, then `New Task
  Eligibility:` and `Total Bounties Completed:`.
- `OSA ROLE`: `Current Role:`, `Active Bonuses` and a line each, then for
  each role its name, `Rank:` and `Total Experience: 3,000/3,000`.
- `REPUTATION KRAKEN`: `Reputation Rank:` and `Total Reputation:`.
- A dock handler, `ASK <handler> ABOUT WEATHER`: `..."here is what the ocean
  is lookin' like as of right now."` then each ocean and under it each sea
  and its weather.
- A dock handler retrieving a ship: `"Looks like we have some space around
  the North 'Haven Quay, Green Pier."`; asked again, `"What?  You already
  have a ship docked at the North 'Haven Quay, Green Pier!"`.
- Asked first, the handler names the fee: `"You're about to launch your
  sloop.  It'll cost about 5,000 silvers to get it ready.  I'll take silvers
  or a note.  Are you ready for adventure?"`. Without it: `"Hey, come back
  to me when you have enough money for our arrangement!"`.
- Storing a ship, `ASK <handler> TO STORE <hull>`, twice: `Are you sure you
  would like to STORE your mistwood sloop?  This will clear out everyone
  and everything on it!`, then `"Consider your ship stored here at Kraken's
  Fall!"`. Hydra never stores one: a ship left at its pier lies there for
  half an hour and more, and may be wanted again.
- `SHIP HELP` and `OSA HELP` list help topics and say nothing of the ship.

## Another ship

```
A dark battle-marred sloop carves through the ocean toward your mistwood sloop like a cutlass on flesh!
```

In bold, the other ship a link. Kept as an event.

## Not yet seen

No reader exists for these; each needs its wording from the wire first.

- The ship drifting off its course, a swell, and the sails coming loose.
  These three are read, by wording
  taken on trust, because a ship sailed for its captain must answer them.
- The captain's map in a storm.
- A sail looked at when half open or fully open.
- The wheel turned at another ship.
- A cannon loaded and fired, and a deck's cannons when loaded.
- A room damaged, and mended.
- A boarding: the ships closing, the fight, the search, the razing.
- A floating crate, the net-launcher, and salvage turned in.
- The ocean's rooms beyond the thirteen seas of the Southern Ocean the table has.
