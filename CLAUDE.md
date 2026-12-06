# Grid Prix

Our own vector racing game, after Racetrack (the paper-and-pencil game on
squared paper, in Martin Gardner's Scientific American column, 1973):
every turn a car keeps its velocity and may change it by one square in
each axis; leave the road and you spin out. Rust + Ratatui, MIT, repo
theasciiverse/grid-prix (created private; going public is David's step).
Job 3 ("Racetrack", job 16 of 2026-11-16) of
`~/code/ASSIGNMENTS-2026-12-06-backlog.md`.

**Name:** Grid Prix (id `grid-prix`) is a working name chosen by Claude on
2026-12-06; David has the last word. Checked: web search found no game
called "Grid Prix" (Codemasters' GRID racing series is the nearest name).
Not checked: Steam, itch.io, trademark registers.

## Status

- 2026-12-06: 0.1.0 built in one session on rover. Hot-seat for 1 to 6,
  computer drivers (easy, normal, hard), ten hand-made tracks, random
  tracks from a seed, tracks from text files (`tracks/*.txt` in the
  state folder, `E` on the setup screen exports one, `--check FILE`),
  LAN and ticket play over iroh, sound, gamepad, demo, best times.
  Not yet played by a person.

## Layout

- `src/track.rs`: the grid, the finish line (a straight row or column
  with a direction), the distance field (BFS from the line's approach
  with the line closed, so the far side measures the whole lap), the
  text format, rasterising a spec (Catmull-Rom through points with a
  half-width), the generator (a random-radius blob), checks.
- `src/tracks.rs`: the ten hand-made tracks as control points.
- `src/race.rs`: the rules: options in keypad order, crash (stop at the
  last road square, velocity 0, sit out a turn; or out with the Wreck
  rule), no two cars on one square, lap counting by signed line
  crossings, finish time = turns + fraction of the move, standings.
- `src/ai.rs`: weighted A* over (position, velocity, laps) with a
  lower bound from the distance field and the speed; first moves must be
  able to brake to a stop (`can_stop`); other cars only block the first
  move; a per-driver tie-break taste; budgets 3k/40k/250k states; easy
  fumbles 12% of moves. Hard takes up to about 60 ms a move.
- `src/app.rs`: screens (title, setup which is also the host's lobby,
  browse, guest lobby, race, results), turn flow, pacing, net glue.
- `src/ui.rs`: drawing: close view 2 columns per square with the camera
  on the car to move; Tab gives the whole track in half blocks.
- `src/net.rs`, `src/lan.rs`: from tspace (iroh, LAN beacon on UDP
  31461, tickets prefixed `gridprix`). `src/proto.rs`: the host sends
  the whole `Race` after every move; a guest sends `Move { acc, moves }`.
  A guest who leaves mid-race is replaced by a normal computer driver.
- `src/store.rs`: `$XDG_STATE_HOME/grid-prix` (settings.txt,
  records.txt, tracks/, session.log); `None` under `cfg(test)`.
- `src/audio.rs`: rodio, all sound synthesised; never opened in tests.

## Rules for this repo

House rules in `~/code/asciiverse-CLAUDE.md` and `~/code/games-CLAUDE.md`:
no em or en dashes anywhere; commit as `David <sandquist@gmail.com>` with
the Co-Authored-By line; builds and tests under `systemd-run --user
--scope -p MemoryMax=4G`; sound off in tests; 0.x.0 until done.

## Release

`.github/workflows/release.yml` (Rust 1.93.1, Linux gnu x86_64 and
aarch64, macOS on macos-15 and macos-15-intel, Windows x86_64 and
aarch64). Default branch `asciiverse`. Preview: `asciiverse/record-preview.sh`
(needs pyte for hub's `tools/casttrim.py`). Catalog drafts:
`asciiverse/grid-prix.toml` and `.md`, copied to `hub/catalog/`.

## Next

- An in-game track editor (stretch goal; text files cover it for now).
- Play-testing by people: AI strength per level, track widths, pacing.
- More hand-made tracks; perhaps track packs and a "championship" of
  several races with points.
