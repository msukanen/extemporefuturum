# Extempore Futurum

This may (or may not) someday be a game-ish rogue-lite-like thingamabob.

More precisely, for now: a 2.5D dungeon crawler. The world is real 3D, seen
through a fixed top-down camera. Maps are generated from a seed, and handmade
locations are meant to join them later. A run is one life, with no going back:
saving writes over the run's own save, and death deletes it.

What's in so far:

- maps of rooms and corridors, with underground rivers, cave-ins, props and
  rubble to dig through
- chasms, bridged with planks or fallen into, which takes you one depth down
- stairs between depths, with each level kept as you left it
- a quest on every level: gather things and deliver them, or find what opens the way down
- enemies to fight, critters to hunt, loot lying about, and equipment to wear
- treasure maps and buried hoards, a trader who drops by, and fishing
- secret rooms behind ordinary-looking walls, and a skill for searching
- stamina, swimming, carrying capacity and experience levels
- saving and loading, one file per run
- touch controls for Android

## How it's made

In this project, code itself is largely

- AI-generated (Claude Code) and
- AI-tested (Claude Code),
- supervised by yours truly (human, presumably)

Ideas themselves pop up from a human mind and
actual play testing is manual "labor".

The game logic is plain Rust with no engine types, so it can be tested on its
own. Godot only draws things and takes input.

## Building

You'll need Godot 4.7.2 and Rust (edition 2024). Builds here run in WSL; without
it, `extfut/sodll2godot.ps1` does the same from PowerShell, with the same flags
bar `-l`.

```sh
cd extfut
./sodll2godot.sh -w        # Windows .dll
./sodll2godot.sh -l        # Linux/WSL .so
./sodll2godot.sh -a        # Android, arm64 (phones)
./sodll2godot.sh -e        # Android, x86_64 (the emulator)
./sodll2godot.sh -w -r     # any of the above as a release build
```

The libraries go to `godot/bin/`. Then open `godot/` in the Godot editor and
run it.

For Android you'll also need the NDK and `cargo-ndk`. The NDK path is read from
`ANDROID_NDK_HOME`, or failing that from `.cargo/config.toml`. Mobile uses the
Compatibility (OpenGL) renderer. In the emulator, start it with `-gpu host`.
`export_presets.cfg` is kept out of the repo on purpose; set up your own
Android preset in the editor.

## Testing

```sh
cargo test -p extfut
```

The soak test builds many worlds on random seeds and has a bot play each one.
It's slow, so it's left out of the usual run:

```sh
SOAK_SEEDS=300 cargo test -p extfut --release --test soak_test -- --ignored --nocapture
```

If it fails, it prints a `SOAK_BASE` value; set that to repeat the same run.

## Playing

WASD to walk, right mouse to strike, left mouse to dig, lay planks or click a
trader, I for the inventory, O to trade, E to search for secret rooms. Tab shows all the keys in the game,
and F1 opens a window of test options (seed, rivers, chasms, enemies, and
more).

## The repo

| Where | What |
| --- | --- |
| `extfut/` | The game: logic, and the Godot side of it (`view.rs` and the windows) |
| `extfut/tests/` | Tests, the soak test among them |
| `extfut-pm/` | Procedural macros, not in use at the moment |
| `godot/` | The Godot project |
| `later-notes.md` | Decisions put off until later |
| `sound-notes.md` | Sounds the game will want, and where they belong |

## License

Not settled yet. (`extfut-pm` alone says MIT OR Apache-2.0.)
