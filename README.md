<p align="center"><a href="https://asciiverse.sh"><img src="https://asciiverse.sh/img/logo.png" alt="Asciiverse: where text comes alive" width="396"></a></p>

> Part of [Asciiverse](https://asciiverse.sh), a free collection of over 400 terminal games and programs, old and new, installed and launched by one small client, [av](https://asciiverse.sh/get-av.html). To play this one: `av install grid-prix`

# Grid Prix

**PENCILS DOWN, ENGINES UP. THE TRACK IS ON THE PAPER AND THE PAPER IS ON FIRE.**

Somebody drew a racetrack across a sheet of graph paper, and now six cars
are lined up at the chequered line. Every car keeps moving the way it moved
last turn. Each turn you may nudge that by one square, in any direction,
or leave it alone: nine choices, laid out around the square you would
coast to. Speed builds up square by square, and so does the trouble,
because a car doing seven squares a turn does not stop in one.

Leave the road and you spin out right where you left it, stopped dead, and
sit out a turn while everyone else goes by. No two cars may stop on the
same square, so the inside line belongs to whoever gets there first. First
across the line after the last lap takes the flag, and when two cars cross
in the same round, the one that got there earlier in its move wins.

- **Hot-seat for up to six** at one keyboard, passing the turn round the table
- **Computer drivers** in three strengths who plan their lines through the
  bends, and an easy one who sometimes lets you have the corner
- **Ten hand-drawn tracks**, from the wide Coffee Ring around its stain to
  the twisty Eraser Crumbs, plus endless **random tracks** from a seed
- **Races on your local network**: host, and friends find you under Join;
  an invite ticket works across the internet too
- **Your own tracks**: save any track as text, draw your own with `.` and
  `F`, and it joins the list
- The whole track at a glance with **Tab**, sound made in code, a gamepad,
  best times per track

## Controls

- **7 8 9 / 4 5 6 / 1 2 3** on the keypad or number row, or **Q W E / A S D
  / Z X C**: the nine moves, laid out like the squares they lead to (5
  keeps your speed and direction)
- **Arrows** and **Enter**, or **click** a square, or a gamepad's d-pad and A
- **Tab**: the whole track; **H**: how to race; **M**: sound; **Esc**: menu

## Options

- `--race`: straight to the start line with the last setup
- `--demo`: six computer drivers race while you watch
- `--host`, `--join`, `--join TICKET`: race on the local network or by ticket
- `--track FILE`: race on a track from a file; `--check FILE`: check one
- `--seed N`: the random track and the demo start from seed N
- `--mute`: no sound

## Your own tracks

On the setup screen, **E** saves the chosen track to
`~/.local/state/grid-prix/tracks/` as text. Edit it or draw a new one:
`.` is road, `F` the finish line (one straight row or column across the
road), `~` ink and `*` doodles, and the `direction` line says which way the
race crosses the line. Every `.txt` file in that folder appears in the
track list; `grid-prix --check FILE` says what is wrong with one.

```
name = Back of the Envelope
laps = 2
direction = east
map:

    ..........F...........
  ............F.............
 .............F..............
 .....                  .....
 ....                    ....
 .....                  .....
  ..........................
    ......................
```

## History

Racetrack is a pencil-and-paper game, played on squared paper at the back
of classrooms for generations and known in some places as Vector Rally:
draw a circuit, then race it one vector at a time. Martin Gardner showed it
to the readers of his Mathematical Games column in Scientific American in
1973. Grid Prix brings it to the terminal with tracks of its own, named
after the things that end up on a school desk.

## Building

Rust 1.88 or newer: `cargo build --release`. On Linux, sound and gamepads
need the ALSA and udev development files (`libasound2-dev`,
`libudev-dev`). Settings, best times, your tracks and the session log live
in `$XDG_STATE_HOME/grid-prix` (`~/.local/state/grid-prix`);
`GRIDPRIX_LOG=debug` makes the log chatty.

## Credits

- Grid Prix: Asciiverse
- After Racetrack, the paper-and-pencil game
- Networking: iroh (n0); terminal: Ratatui; sound: rodio; gamepads: gilrs
- License: MIT
