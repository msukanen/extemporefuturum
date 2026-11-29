# Notes for Later

Decisions put off for now.

## What else fighting should take into account

Blows are plain: `Stats` alone decides them (`combat.rs`).

* Water and wet floor are meant to slow or hinder combat; so far they only slow
  walking.
* Falling rocks and floods catch people but take no hit points.
* Nothing gives hit points back, short of starting over.
* Strength settles pushing only, not how hard a blow lands.
* Weapons would change attack, attack speed and melee range. The attacker's
  size may need to count on top of the weapon's.

## How much a flood warning reveals

A pending river currently marks its **whole course**, even through solid rock
(`RiverThreat::tiles()`, drawn by `MapView`). That is handy for testing.

For the game, consider showing only the part near the player and letting sound
carry the rest (see the distant roar in [sound-notes.md](sound-notes.md)).

* The map can keep reporting the full danger zone; how much of it to show is the
  view's business.
* Whatever is shown must still give the player enough notice to get clear.
