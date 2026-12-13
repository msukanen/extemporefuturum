# Sound Notes

Things that will need a sound effect eventually. There is no sound in the game
yet.

**Status** says where the thing that makes the sound stands:

* **built**: it exists in the map code, so a sound has something to hook into
* **planned**: discussed, not yet built
* **suggested**: only an idea from these notes, drop freely

## Collapses and traps

| Sound | When | Hook | Status |
|---|---|---|---|
| Rumble, growing louder | A collapse has given warning | `Map::threats()`; urgency from `remaining_ms()` / `warning_ms()` | built |
| Trickling grit and pebbles | Same, from the danger zone | `Threat::tiles()` | built |
| Rockfall crash | Rocks land | `rocks` tiles returned by `Map::tick()` | built |
| Trap springing | A trap is set off, just before the fall | a threat with `warning_ms()` of 0 | built |
| Hit by falling rocks | Someone stands where rocks land | `Map::tick()` against `Player::overlaps()` | built |

## Digging and finds

| Sound | When | Hook | Status |
|---|---|---|---|
| Dig strike (varies with tool) | Each bout of digging | `Player::dig()` gives `Dug::Bout`; `Player::digger()` for the tool | built (tools planned) |
| Dig strike that did nothing: a dull thud, or a tool bouncing | Held on rubble out of reach | `Dug::Far` | suggested |
| Rubble giving way | A tile is cleared | `Map::dig()` gives `Dig::Cleared` | built |
| Digging into soil or sand | Digging for buried things | - | planned |
| Treasure found | Something buried is uncovered | - | planned |
| Junk find (a spoon's sad clink) | Only odds and ends turn up | - | planned |
| Rubble dumped into water | Building a bridge or footing | - | planned |

## Stamina and swimming

| Sound | When | Hook | Status |
|---|---|---|---|
| Splashing, heavier the worse the swimmer | Moving through deep water | `swimming::pace()`, `Player::swimming()` | suggested |
| Wading splash | Moving through shallows | `Cover::Shallow` | suggested |
| Labored breathing, rising | Stamina running low | `Player::stamina()` | suggested |
| Gasp, then choking | Exhausted in deep water | `Player::is_exhausted()` | suggested |
| Pant and slowed footsteps | Exhausted on land | `Player::is_exhausted()` | suggested |
| Breath recovered: a long exhale | Exhaustion ends | `Player::is_exhausted()` | suggested |
| Small chime | Swimming level gained | `Player::walk()` returning levels | suggested |

## River and water

| Sound | When | Hook | Status |
|---|---|---|---|
| Flowing water, louder when close | Near a river (a deeper tone near deep water) | `Map::cover()` around the listener | built |
| Distant roar, growing louder | A river has given warning | `Map::river_threats()`; urgency from `remaining_ms()` / `warning_ms()` | built |
| Water seeping and gurgling | Same, from the danger zone | `RiverThreat::tiles()` | built |
| River bursting in | The water arrives | `water` tiles returned by `Map::tick()` | built |
| Swept up by the flood | Someone stands where water arrives | the same tiles against `Player::overlaps()` | built |
| Wading splashes | Moving in shallow water | `Cover::Shallow` at `Player::tile()` | built |
| Swimming strokes | Moving in deep water | `Cover::Deep` at `Player::tile()` | built |
| Struggling and gasping | Poor swimmer, or running out of stamina | swimming skill, stamina | planned |

## The player and others

| Sound | When | Hook | Status |
|---|---|---|---|
| Footsteps per surface | Location floor, corridor, wet floor | `Map::tile()`, `Map::cover()` at `Player::tile()` while moving | built |
| Bumping into things | Walking into a wall or rubble | `Player::walk()` | suggested |
| Out of reach | Trying to dig too far away | `Player::can_reach()` | suggested |
| Slip on wet floor | Moving or fighting on it | `Cover::Wet` | suggested |
| Heavy breathing | Stamina low | stamina | suggested |
| Recovered | Stamina full again | stamina | suggested |
| Hurt (worse as hit points run low) | Taking damage | a `Blow` at `Target::Player` from `Horde::fight_with()`; `Player::hit_points()` | built |
| Unarmed hit | The player's blow lands | a `Blow` at `Target::Enemy` or `Target::Critter` | built |
| Swing at thin air | Trying to strike with nothing in range | `Horde::fight_with()` while attacking, no blow | suggested |
| Death of the player | Hit points run out | `Blow::fatal` with `Target::Player` | built |
| Eating (munch, then a content sigh) | Food gives hit points back | `Used::Ate` from `Player::use_item()` | built |
| Not hungry grunt, or "what do I do with this?" | Using an item to no effect | `Used::NotHurt`, `Used::Useless` | built |
| Weapons (swing and hit, by kind) | Fights, once there is equipment | - | planned |
| Soft chime | A kill brings experience | `Blow::experience` above 0 | built |
| Fanfare | A level is reached | `Player::level()` rising | built |

## Enemies

| Sound | When | Hook | Status |
|---|---|---|---|
| Alerted cry | One takes notice of the player | `Enemy::mood()` turning to `Mood::Chasing` | built |
| Giving up grumble | One loses the trail | `Enemy::mood()` turning back to `Mood::Wandering` | suggested |
| Idle muttering, shuffling | Wandering within earshot, even unseen | `Horde::enemies()` positions | built |
| Pursuing footsteps (and splashes) | Chasing | the same, with `Map::cover()` | built |
| Hit by rocks or swept up | Caught by a hazard | `Map::tick()` against `Enemy::overlaps()` | planned |
| Attacking (heavier the bigger it is) | Its blow lands | `Target::Player`; `Enemy::build()` | built |
| Being hit | The player's blow lands on it | a `Blow` at `Target::Enemy`, at its position | built |
| Dying (squeak to bellow, by size) | It is killed | `Blow::fatal`; `Enemy::build()` | built |
| Shoving and straining (heavier the closer the match) | Pushing against one | `Player::strength()` against `Enemy::strength()` through `give_way()` | built |
| Dull thud, no give | Pushing one that cannot be budged | `give_way()` of 0 | built |
| Brushed aside with a yelp | Pushing past one far weaker | `give_way()` of 1 | built |

## Critters

| Sound | When | Hook | Status |
|---|---|---|---|
| Rustling, snuffling | Pottering within earshot, even unseen | `Flock::critters()` positions | built |
| Nervous chirp | One grows wary | `Critter::temper()` turning to `Temper::Wary` | built |
| Squeal and scampering | One bolts | `Critter::temper()` turning to `Temper::Bolting` | built |
| Panting | Out of breath after bolting | `Temper::Winded` | built |
| Yelp | The player's blow lands on it | a `Blow` at `Target::Critter` | built |
| Death squeak | It is killed | `Blow::fatal` with `Target::Critter` | built |
| Soft plop | Meat drops where it fell | `Flock::take_remains()` | built |

## Equipment

| Sound | When | Hook | Status |
|---|---|---|---|
| Buckles and a rattle, by material | Equipping or taking off | `Used::Equipped`, `Player::unequip()` | suggested |
| Swish, by weapon | A blow is struck | a `Blow` landing on an enemy or critter | suggested |
| Thump on armor, duller the better it is | A blow lands on the player | a `Blow` with `Target::Player`; `Equipment::gear()` | suggested |
| Armor rattle while moving | Walking in heavy armor | `Equipment::gear().protection` | suggested |

## Traders

| Sound | When | Hook | Status |
|---|---|---|---|
| Jingling pack and a call of wares | One arrives, louder when close | `News::Arrived` from `Visits::update()` | built |
| Wandering whistle or hum | While one is about, to find them by ear | `Visits::trader()` position | suggested |
| "Best be off soon" | About to leave | `News::LeavingSoon` | built |
| Pack hoisted, footsteps fading | One leaves | `News::Left` | built |
| Greeting | The trade window opens | `MapView::open_trade()` | built |
| Clink of coins | A deal is made | a `Deal` | built |
| Grumble or headshake | A deal is refused | a `NoDeal` | built |
| Tick of the hold filling up | The mouse is held on an item | `TradeWindow::tick()` | suggested |

## Large props

| Sound | When | Hook | Status |
|---|---|---|---|
| Knock or thud (by what it is made of) | Walking into one | `Prop::kind` | suggested |
| Searching, rummaging a shelf | Looking through one | `PropKind::Shelf` | suggested |

## Items

| Sound | When | Hook | Status |
|---|---|---|---|
| Pick up (by material) | Walking onto items | a `Pickup` from `Ground::collect()`; `ItemKind::materials()` | built |
| Put down (by material and weight) | Dropping items | `Ground::drop_from()`; `ItemKind::grams()` | built |
| Strained grunt | Too heavy to take along | a `Pickup` with `left` over | built |
| Rummaging, buckles | Opening and closing the inventory | `MapView::toggle_inventory()` | built |
| Clank, creak and jingle of a load | Walking heavily laden | `Inventory::grams()` against `Player::capacity()` | suggested |
| Salvage and smelting | Crafting | `ItemKind::materials()` | planned |
| Treasure map unfolding | Reading a map | `Used::Chart`, `MapView::read_chart()` | built |
| Spade in soft earth | A bout of digging at the ground | `Dug::Ground(Unearthing::Digging)` and `Barren` | built |
| Hollow knock, a muffled clink | Digging where something is buried (could play a little before it comes up) | `Unearthing::Digging { left }` | suggested |
| Coins and a bright chime | A hoard comes up | `Hoards::take_spoils()`, `MapView::unearthed()` | built |
| Hammer on wood | A plank laid on a chasm, a fuller knock when the bridge is done | `Laid::Plank`, `Laid::Bridged` | built |
| A yell fading down, then a thud | Falling into a chasm, and landing below | `Player::fall()`, `MapView::fall_into_chasm()` | built |
| Gravel trickling over an edge | Teetering at a chasm's edge, a moment before going over | `Edge::Teetering` from `Player::press_at_edge` | built |
| Line cast, a plop | Starting to fish | `Fished::Waiting` after `Fished::Not` | built |
| Splash and a flapping fish | A catch | `Fished::Caught` | built |
| Hollow echo from behind a wall | Fighting close to a hidden room; replaces or joins the text "There's a secret nearby" | `MapView::go_seeking()`, `clue` | planned |
| Stone grinding open, then a small fanfare | A secret room is found | `MapView::open_secret()` | built |
| Knuckles tapping along a wall | A search under way | `Searching::Busy` | built |
| Steps on stone stairs, climbing or descending | Taking the stairs to another level | `MapView::climb` | built |
| A small chime | Taking up a thing for a quest | `News::Gathered` | built |
| A short fanfare | A quest done | `News::Paid`, `News::Unbarred` | built |
| Iron bars rattled, then grinding open | Trying barred stairs, and their opening | `MapView::climb`, `News::Unbarred` | built |

## General thoughts

* Sounds in the world should come from their position, so a rumble or a river
  tells the player which way it is.
* Like the visual warnings, the collapse and flood warnings must stay audible
  whatever else is going on, and sound distinct from each other.
