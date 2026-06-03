# Ship Design and Stuff

## Ship Sizes

10 categories as per:

```rust
pub enum ShipSize {..}
```

### Tier 1

Personal ships, starter buckets, and small civilian craft.

```rust
    Tiny,         // starter #1
    Small,        // starter #2
    SmallMedium,  // starter #3
    Medium,       // avg. bucket
    LargeMedium,  // *...borderline 1-2
```

* Operable by one person
* Minimal crew requirements
* Limited subsystem slots
* Cheap to repair, cheap to rebuild

Often used as/for couriers, scouts, personal travel, and light combat.

### Tier 2

These (and even some `LargeMedium` of Tier-1) are generally **not** operable
by a single person under any circumstances whatsoever, ever.

```rust
    LargeMedium,  // *...borderline 1-2
    Large,
    VeryLarge,
```

* Require multi‑person crews
* Have real engineering sections
* Support multiple decks and compartments
* Can mount heavier reactors, drives, and weapons

Drydock requirements increase sharply, and even
Frontier drydocks may refuse them under some circumstances.

### Tier 3

The mega-corp / nation scale ships …which require **vast** crews.

```rust
    Huge,
    Gigantic
```

* Require vast crews from hundreds to thousands
* Multiple redundant subsystems
* Dedicated reactor rooms, hangars, fabrication bays
* Cannot dock at most civilian stations
* Rebuilds are monumental undertakings

Often serve as flagships, carriers, or mobile bases.

### Tier 4

… megaships, or megastructures in some cases — the largest class. These are not "ships" so much as **mobile nations**.

```rust
    Megaship
```

* Crews that dwarf small countries
* Internal ecosystems, cities, or arcologies
* Require specialized megadocks or orbital construction rings
* Rebuilds are effectively reconstruction projects
* Employ *fleets* of smaller ships — up to and including **Gigantic**-class vessels — for "menial" tasks
  like patrol, logistics, and even wars

Notably: unique, one‑of‑a‑kind vessels (as far as anyone knows).

## Combat

### Ship Health

***TODO*** Self-explanatory…?

### Ship Armor

All ships come with basic armoring value that depends heavily on their size class.
The armoring can be of …

* DIY / Cheap
* Civilian
* Patrol/Police Grade
* Military Grade
* Experimental¹

…materials, in order of effectiveness.

¹) experimental materials maybe quirky and situationally either *very effective* or *useless*…

### Weapon Damage

Weapons have two (or three, depending on opinion) categories: *energy* and *kinetic* weapons.

#### Energy Weapons

Electric, laser, solar conveyor, etc.

#### Kinetic Weapons

Rapid fire small munitions, railguns, kinetic missiles, etc.

#### AoE Weapons

Area-of-effect weapons are a bit of a jolly mix between kinetic and energy…

### Damage Delivery

```text
weapon/dmg_model → ship → model resolving
                   - AoE
                     → distribute `secondary` between subsys
                     → secondary-based DamageModel::HP on each
                   - EMP carrier
                     → distribute
                   - Direct/AoE primary
                     → select subsys
                     → primary-based DamageModel::HP on the subsys
```

## Ship Subsystems

Ships have a variety of subsystems, at times redundant or multiply redundant,
but not every ship has everything — size of the ship and size of the subsystem(s)
affect what *can* be fitted.

### Subsystem Slots

It'd be way too complex for our purposes to try map ship subsystems with
precision and thus they're simplified into "slots" (or "body locations" in
case of entities).

#### Subsystem Slots by Ship Size

***...TODO...***

* Tiny
  * x
* Sm0l
  * xx
