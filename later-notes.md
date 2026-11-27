# Notes for Later

Decisions put off for now.

## How much a flood warning reveals

A pending river currently marks its **whole course**, even through solid rock
(`RiverThreat::tiles()`, drawn by `MapView`). That is handy for testing.

For the game, consider showing only the part near the player and letting sound
carry the rest (see the distant roar in [sound-notes.md](sound-notes.md)).

* The map can keep reporting the full danger zone; how much of it to show is the
  view's business.
* Whatever is shown must still give the player enough notice to get clear.
