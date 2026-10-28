# Silver and bounty points

Hydra keeps what the bank's teller, a locksmith's attendant and the bounty
office say about your silver and bounty points, one row a line in the
ledger: every deposit and withdrawal, a note's surcharge, a locksmith's fee
and tip, and the bounty points a task earned. Nothing is ever sent to the
game to learn this; the rows come from the lines you would have read anyway.

A note withdrawal is the one line that never states its amount. Hydra takes
it from the `withdraw` you typed just before, so a note written for a
withdrawal typed elsewhere (by a script behind Hydra, say) records only its
surcharge.

Because of that, a note you deposit by name while standing in a bank
(`deposit note`, `deposit scrip`, `deposit chit`) is sent as `deposit all`.
Coins deposited by amount, and anything typed outside a bank, go as typed.
A bank is a room the map knows as one.

Ask for it on the command line:

- `.silver` shows today's sums for this character: what was banked
  (deposits less withdrawals), then each kind, and the last ten lines.
- `.silver all` shows every character's sums today.

The game's day turns at midnight Eastern. Both are in **Menu → Reports**,
under **Silver and bounty points**.

Silver picked up in the field, or paid by a pawnbroker, is not yet
recorded: the sums are what passed through the bank, the fees you paid, and
the points you earned.
