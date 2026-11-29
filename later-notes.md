# Notes for Later

Decisions put off for now.

## What else fighting should take into account

Blows are plain: `Stats` alone decides them (`combat.rs`).

* Water and wet floor are meant to slow or hinder combat; so far they only slow
  walking.
* Falling rocks and floods catch people but take no hit points.
* Only food gives hit points back, short of starting over.
* Strength settles pushing only, not how hard a blow lands.
* Weapons would change attack, attack speed and melee range. The attacker's
  size may need to count on top of the weapon's.

## Critters and food

* Food is eaten where it lies, as soon as someone hurt walks onto it, however
  little they are missing. Carrying it for later needs an inventory.
* Raw meat does as well as anything cooked would. Cooking, spoiling and getting
  sick are open.
* Critters leave only meat. Hide, bone and such for crafting would be further
  items with their own materials.
* There is one kind of critter. More kinds could differ in size, speed, nerve
  and what they leave.
* Enemies ignore critters, beyond shoving them aside, and critters mind only the
  player.
* Critters killed stay gone until the map is populated afresh.
* A critter notices only what it can see, with nothing about noise or sneaking.

## How much a flood warning reveals

A pending river currently marks its **whole course**, even through solid rock
(`RiverThreat::tiles()`, drawn by `MapView`). That is handy for testing.

For the game, consider showing only the part near the player and letting sound
carry the rest (see the distant roar in [sound-notes.md](sound-notes.md)).

* The map can keep reporting the full danger zone; how much of it to show is the
  view's business.
* Whatever is shown must still give the player enough notice to get clear.
