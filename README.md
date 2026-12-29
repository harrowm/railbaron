# railbaron

![tests](https://raw.githubusercontent.com/harrowm/railbaron/main/badges/tests.svg)
![coverage](https://raw.githubusercontent.com/harrowm/railbaron/main/badges/coverage.svg)

A historically grounded railway management game: commodity chains (sheep, wool, cloth; coal and iron,
steel), track, signals and sidings, locomotives that feel the grade and the load, and rival companies run
by an AI. Two scenarios: **England** and **USA**, 1830 to 1960.

The engine (`rail-core`) is deterministic and integer-only, with no graphics, so it can sit behind any
front end. The first front end is a terminal game. Licence MIT OR Apache-2.0; clean room (see `plan.md`).

**Status:** playable alpha in the terminal. Balance is rough and historical figures are estimates.

## Play

In a window, with menus and a text screen (needs Rust 1.96 or later):

```sh
cargo run --release -p rail-gui -- --scenario england --level rising
```

In the window:

- **Map:** drag to move, scroll or pinch to zoom, click anything for its details and actions.
- **Hover** over a town, works or station for what it takes and makes, and what carrying it pays.
  **Windows > Map key** names the goods signs.
- **Build menu:** choose what to build, then click the places. Esc cancels.
- **Trains > New service:** choose the places from lists, or click them on the map. A price is quoted
  first, with `Build` and `Cancel`.
- **Windows menu:** rivals, ideas, trains, money and engines, each in a window of its own.
- The text screen and command line take every terminal command too.

Or in the terminal:

```sh
cargo run --release -p rail-tui -- --scenario england   # or usa
cargo run --release -p rail-tui -- --level summit       # level, rising, steep or summit
```

Above the Level level the clock runs while you think: a game day every second on Rising, every 0.6 s on
Steep and every 0.4 s on Summit. `speed 2` to `speed 10` runs it faster, `pause` works on Level and Rising,
and it stops after five minutes without a word from you. The game is judged on 1 January 1960.

A first few minutes:

```
ideas                                  numbered suggestions, best first, with five-year estimates
idea 1                                 do number 1 at once
test 1                                 try number 1 on a copy of the game and measure it
service London Birmingham passengers   quote a line, two stations and a train
yes                                    build it
watch 5                                watch five days go by
month                                  run on, with a summary
trains    money    rivals    help
```

Passenger fares are high while the railway has no rival and fall as motor cars arrive, sooner in
America than in Britain.

`tariff <percent>` sets your rates from 50 to 150. Above 100, trade goes elsewhere faster than
the price rises. Where a town is glutted, carrying less can still pay.

## Game logs

Every game played in the terminal is logged to `logs/`, with your commands and the rivals'. The log is
an ordinary save: `load` it to carry on, or turn it into one JSON object per line (commands, goods
carried, and each year's company books and trains) for analysis:

```sh
cargo run --release -p rail-cli -- --replay logs/FILE.sav --analyse game.jsonl
```

Start with `--no-log` to keep no record. Nothing is sent anywhere.

## Headless

```sh
cargo run --release -p rail-cli -- --scenario usa --years 20 --every 5 --seed 7
cargo run --release -p rail-cli -- --level steep --years 10 --seeds 6   # balance table
cargo test --workspace
```

See `plan.md` for the design and milestones, `docs/decisions.md` for decisions made along the way.
