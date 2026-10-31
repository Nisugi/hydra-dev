# Loot

Hydra keeps what the game says of loot, one row an event in the ledger: a
creature searched, with its silver and every item it had; a creature
mugged, with the silver rifled; a box opened, with what it held, and the
coins gathered out of it; an item appraised at a shop, with what was said
and offered; an item sold, with what it fetched. Nothing is ever sent to
the game to learn this.

An item is one thing throughout. The game names it by an id that lasts one
session, so Hydra keeps the item as its own row and the ids it has worn,
and the ruby found on a berserker, appraised at the jeweler's and sold there
is one item with three events. Items are shared across your characters by
those ids: the game names one thing by one id for everyone in the room, so
what Zoleta found and Nisugi sold is one item, found by her and sold by him.

Ask for it on the command line:

- `.loot` shows today for this character: searches, mugs and boxes, the
  silver and items found, what was sold, and the last ten items with their
  paths (found on what, appraised for how much, sold for how much where,
  and by whom when it was another of your characters).
- `.loot all` shows every character today: items found and sold, and for
  each seller, how many of the items were found by someone else and what
  those fetched.
- `.loot creatures` shows this month's creatures by what they carried:
  searches, silver, items, and what the items sold for.
- `.loot cap` shows this month's items as appraised against what they sold
  for.
- `.loot gems` shows your ascension gemstones against the searches it took:
  this week's and this month's searches and finds, the searches since the
  last gemstone, the average a gemstone, whether you may still find one
  (the game allows one a week and three a month; the week turns Sunday
  midnight Eastern, the month on the first), everyone's standing, and the
  last ten found, each with the creature it came off and the searches
  before it.
- `.loot dust` shows gemstone dust the same way.
- `.loot keys` shows keys and locks found, and `.loot legendary` legendary
  treasures, each against every creature searched.

For gemstones and dust only a creature of the ascension hunting grounds
counts as a search, by the list Hydra carries; the Empyrean Onslaught's
invaders are counted beside it, `(+12 onslaught)`, since whether they count
is not settled. A creature sent fleeing by an evil eye counts as searched.
A gemstone at a companion's feet is recorded as seen, not found; it is
theirs, and their own Hydra records it as found.

The game's day and month are Eastern. All of these are in **Menu →
Reports**, under **Loot**.

An item that comes back from the locksmith pool, or that you carry through
a logout, is a new id to the game and the same item to Hydra. A box handed
back is the box dropped, by its name and the order the boxes went in. For
the logout, Hydra asks the game for your whole inventory once you are in
and again when you type `quit` or `exit`, quietly, and matches the two:
the same thing in the same container keeps its history. A session that
ends without a quit keeps the inventory from its login, so what you found
in it starts afresh next time.

Not yet read: what a mug scatters to the ground beyond its silver, gem and
skin appraisals you do by hand, and the furrier.
