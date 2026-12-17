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

* Eating takes a whole item, however little is missing, and takes no time.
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

## Inventory and loose items

* A load costs nothing in speed or stamina, and one grown weaker keeps
  everything. Being heavily laden or over the limit could slow and tire.
* Everything walked onto is picked up. Once there is more junk about, a say in
  what to take (or a key to take it) may be wanted.
* Only weight limits what fits. Bulk, bags and containers are open.
* A pack cannot be sorted, nor stacks split or merged by hand.
* Equipment never stacks (`ItemKind::new` without `stacking()`), and there is
  nowhere to wear or wield anything yet.
* Items of one kind are all alike. Wear, quality or spoiling would make them
  differ, and then differing ones must not share a stack.
* The dead keep their things; there is no dropping them or getting them back.
* Items under fallen rocks wait to be dug out, and those flooded stay put. A
  river could carry things off.
* Loose items are scattered at random, as a stand-in for placed finds and
  treasure. Value (`ItemKind::value()`) has no use yet.

## Experience and levels

* Only kills give experience. Finds, digging, reaching new places or crossing a
  river could too, as could using a skill for the skill's own sake.
* An enemy pays by its size (`Build::experience()`), whatever its strength and
  however far the player has outgrown it. Payment could scale with both.
* Critters pay a little and come back whenever the map is populated afresh, so
  they could be farmed.
* A level adds hit points and attack by itself. Strength stays as set (it
  settles pushing and carrying). Choosing what grows, and skills such as
  swimming, are open.
* Enemies do not grow with the player or with how far on the map is.
* There is a top level (`MAX_LEVEL`).
* A new seed or starting over begins at level 1 again. Nothing is saved.
* Dying costs nothing beyond that.

## Traders and money

* Every new visit is a fresh trader, with new wares and a new purse. What was
  sold to the last one is gone for good. Returning traders who remember are
  open.
* Buying back costs what a trader pays now (`price_paid()`), which is what was
  got for it only while prices stay put. Should they come to vary, each sale
  has to remember its own price.
* A trader never puts what they bought up for sale among their own wares.
* A trader appears and vanishes on the spot rather than walking in and out.
* Nothing harms a trader: enemies ignore them, and falling rocks or water only
  send them off.
* The world carries on while trading. Whether to pause it, or to have a blow
  close the window, is open.
* Prices are flat: a trader pays an item's value and asks `MARKUP` times that.
  Haggling skill, kinds of traders, and prices that go by supply are open.
* Worthless things are refused.
* Money only changes hands with traders. Finding it, or losing it, is open.
  It weighs nothing.
* One trader at most is about at a time. What they have to sell is picked from a
  fixed list (`OFFERS`).
* Knowing where the trader is (a distance and direction, for now) may be more
  than the game should give away.

## Equipment and digging

* Equipment never wears out or breaks, and has no quality: all of a kind are
  alike. Nothing is cursed, enchanted or too heavy to wield.
* Weapons add to attack, scale attack speed and add to reach (`Fitting::Weapon`);
  there are no damage kinds, so armor cannot be better against some blows than
  others. Strength settles nothing about wielding.
* Armor takes a flat percent off every blow, at least 1 hit point is always
  lost, and all of it together stops at `MOST_PROTECTION`. A piece in a place
  replaces what was there. There are only head, body and feet; hands, legs, a
  shield and rings are open.
* Equipment weighs as it does in the pack and counts towards the load. Putting
  on and taking off cost no time, even in a fight.
* There is no second weapon, and no way to tell what is better besides the
  numbers in the lists. Being able to compare with what is worn is open.
* Equipped things cannot be sold or dropped until taken off; the dead keep
  theirs. Nobody but the player has equipment: enemies carry nothing and
  leave nothing.
* What is wielded and worn is not shown on the figure.
* Digging goes by the tool: bare hands do 1 effort every 0.8 seconds, the
  tools more of it and faster. Strength and skill do not come into it.
* Holding the mouse button keeps digging at whatever rubble is under the
  pointer. Rubble out of reach is only mentioned on the click, not while held.
* A pickaxe is no better against rock than a shovel is against rubble: no
  other tool has a use yet. Digging for buried treasure, and a tool's wear, are
  open.
* Gear lies about as loose loot (`LOOT`) and turns up among a trader's wares
  (`OFFERS`) with no thought for what the player lacks; none is made for
  placed finds yet.

## Stamina and swimming

* Only water uses stamina up. Fighting, digging, running and carrying a load
  cost nothing, and a heavy load or heavy armor does not make swimming harder.
* Stamina comes back at a flat rate on dry or wet floor, and not at all in
  water, shallows included. Eating or resting by choice does not help it.
* Exhaustion (stamina ran out, and a quarter of it must be back) slows the
  player everywhere, not only in water. Nothing else tires them.
* Drowning is a flat loss while exhausted in deep water, ignoring armor. It
  can kill. There is no air to hold, and nothing pulls anyone under.
* Swimming improves by seconds spent in deep water (a quarter as fast wading),
  with levels further apart as they climb. A river can be crossed without any
  skill, but a long way along one in deep water kills a poor swimmer.
* Nobody but the player swims better or worse: enemies and critters keep the
  old flat slowdowns and never tire.
* Items are not lost to water, and nothing is rubble-bridged yet.
* Stamina grows with the level; swimming has no other stat behind it
  (strength, say). Neither is saved.

## How much a flood warning reveals

A pending river currently marks its **whole course**, even through solid rock
(`RiverThreat::tiles()`, drawn by `MapView`). That is handy for testing.

For the game, consider showing only the part near the player and letting sound
carry the rest (see the distant roar in [sound-notes.md](sound-notes.md)).

* The map can keep reporting the full danger zone; how much of it to show is the
  view's business.
* Whatever is shown must still give the player enough notice to get clear.

## Item icons

- Items show a picture of their category before the name (weapon, tool, armor, food, other), so lists do not rely on English words. For now they are emoji from the engine's fallback font; real icon art could replace them later, ideally one per kind and not only per category.
- The category of an item follows from what it does (`ItemKind::category`), so new kinds get the right picture without being told.

## Touch controls

- Still missing on a touchscreen: buttons for the trade window's quantity keys, and the Android back gesture (it would quit the game; it should close a window like Esc).
- The help text still names keyboard keys; on a touchscreen it should tell of the stick and buttons instead.
- Worth a look on a real phone: button sizes and spacing, and whether the Vulkan (Mobile) renderer can be used there instead of the Compatibility one the emulator forces.
- Tried on a real phone (2026-12-07): works, but the controls need quite a bit of tuning. Left until there is more content to play with.
- Two-finger pan to move the camera, and a free-floating stick (appearing where the thumb lands), were left out for now.

## Treasure maps and hidden treasure

- A hoard can only be found by digging the right tile, which in practice means a map. Something to put the player on the trail without one (a glint, a hollow sound when digging near, a clue on a prop or in a trader's talk) is open.
- A map marks the nearest hoard not yet marked, as seen from the player. Maps that point to a particular hoard, far ones, or maps found in a hoard that lead to a bigger one would give more to follow. A map is used up only when it has something to show.
- What a hoard holds comes from one short table (`TROVE` in `hoard.rs`) and is not scaled by how far into the map, or how far along, the player is.
- Digging bare ground for nothing leaves a patch of dug earth and takes one bout; ground already dug costs nothing to skip. Digging does not tire the player.
- Hoards lie on dry floor that can be walked to when the map is made. Rubble that falls on one later has to be cleared first, and a river that floods one keeps it out of reach.
- The loose items scattered about are still random junk; placed finds in handmade locations are open (see "Inventory and loose items").

## Saving and loading

- Built: one JSON file per run in `user://saves/run-N.json`, written over on every save (on closing the window, when Android puts the game aside or the back gesture is used, and every 60 seconds). At the start, saved runs are offered; closing the window or "Start a new run" goes on with a fresh one.
- Death ends a run and deletes its save, in keeping with there being no going back. Change `forget_run` in view.rs if dead runs should be kept (to look back on, or for a graveyard list).
- A new run still uses the seed set in the test options (1 by default), so every new run has the same map. A real game would pick a fresh seed for each.
- Items are saved by name: renaming an item kind breaks saves that hold it. Old saves of another `SAVE_VERSION` are listed but cannot be taken up; there is no migration.
- Not yet: a "save and quit" button or menu, a way to delete a run by hand, and the test window's changes (seed, counts) are saved along with the run like anything else.

## Stairs between depths

- Built: every level has a way down, in the location farthest to walk to from the way in; every level below the top has a way up at the way in. Walking onto them takes you, and they are not taken again until stepped off. A level is kept as it was left (and saved with the run); nothing moves or happens on it meanwhile.
- Changing a test window setting, or starting over, forgets the other levels.
- Not yet: enemies following on the stairs, a surface above the top level, more than one way down, or levels getting harder with depth. The stairs are one tile; a bigger figure or a mark on screen may be wanted.

## Quests

- Built: one per level, made from the level seed (`quest.rs`). Either gather `GATHER_FEWEST`..`GATHER_MOST` of something and hand it to a handcart or a stranded scholar (coins and experience, optional), or find a lever, key or seal before the stairs down will open (experience). Quest things weigh nothing and cannot be sold or dropped; handing over may be done in parts.
- A chasm still gets past barred stairs, at the risk of dying in the fall (decided: fine). One can climb back up through them, but they stay barred from above until what opens them is found.
- Not yet: more kinds (kill, escort, deliver between levels), words from the quest giver, a mark or arrow pointing the way, quest things in secret rooms or behind enemies, rewards that grow with depth.

## Chasms, depths and fishing

- Built: a chasm across the map (like the river, but only on floor), crossed by laying planks (`PLANKS_PER_TILE` each tile, at digging pace) or by walking into it, which costs `FALL_DAMAGE_PERCENT` of the most hit points and lands the player on a new map one depth down, near where they fell. The pack comes along; nothing on the level above does.
- Each depth is its own map from the run's seed; the test window's settings apply to all of them alike. Deeper levels could be harder (more enemies, wider chasms), which is a later decision.
- Traders arrive only where the player can walk to, and bring `PLANKS_FOR_CHASM` planks wherever a chasm is unbridged.
- A chasm leaves the floor around the way in, and takes no more than 40% of the floor (narrowed, or left out, if it would): found by the soak test, where a wide one swallowed a small map whole.
- Walking into a chasm first has the player teeter at the edge (a sway and a quiet "careful!") for `TEETER_SECONDS`; stepping back or stopping in that time saves them. Walking along an edge at a slant counts as walking into it, so it teeters too.
- Fishing: a rod in the tool place, standing still within reach of deep water; a raw fish every so many seconds (`Fitting::Rod { interval }`). Raw fish is food worth twice raw meat. No bait, fish kinds or luck yet. Rod and digging tool share the tool place, so fishing means taking the shovel off.
- Partly bridged tiles show as planks a little below the floor; there is no count shown on them beyond the text that floats up.

## Secret rooms and searching

- Built: up to `secrets.count` small rooms per map behind a stretch of wall as wide as the corridors. Nothing shows until one is opened.
- Found by leaning on the wall (`LEAN_SECONDS`), noticed in passing (at `PASSIVE_PERCENT` of the Search skill), or by searching with E (the full skill, takes `SEARCH_SECONDS` and `SEARCH_STAMINA`).
- Each door has a fixed difficulty, so trying again is of no use until the skill has gone up. At 0% only leaning works.
- Search ranks up by `SEARCH_RANK_PERCENT` of what is left: each level gained, each room leant open, each hoard dug up that no map had marked. Rooms the skill finds teach nothing.
- Fighting close to a hidden door floats "There's a secret nearby", until there is a sound for it.
- Still to think about: what a secret room holds (now a few things from the hoard list, no coins), shapes other than a small rectangle, and traps or dwellers inside.

## Stamina in combat

Every blow struck costs stamina (`BLOW_COST`) and holds off regaining it for a
moment (`BLOW_PAUSE`), so holding a choke point drains it and stepping out of
reach is the breather. Below `WINDED_SHARE` of the capacity blows weaken, down
to `WEAKEST_BLOW` of their damage at nothing; exhausted, they stop until a
quarter is back, as for swimming. All of these are first guesses, to be
tuned with the rest of the numbers. Not yet decided: whether enemies should
tire too.
