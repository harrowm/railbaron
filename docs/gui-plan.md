# Interim 2D front end: plan

**Status:** all four stages built (2026-12-29). Run with `cargo run --release -p rail-gui`.

A windowed, mouse-driven front end to use until the Bevy one (plan.md M9). The terminal game stays.

## Choice of library
`eframe`/`egui`: menus, buttons, tables, simple vector drawing and several real windows, on macOS, Windows,
Linux and later the web. It built offline on this Mac (0.38, features `default_fonts` and `glow`).

- It ends the "no external dependencies" rule (D1) for the new crate only. The engine, AI and terminal stay
  dependency-free. To be recorded as a new decision, with the lock file committed.
- Alternatives: Bevy (planned for M9, far bigger, weak at menus and tables); a browser page served by the game
  (no dependencies, but separate windows and live updates are clumsy).

## Layout

```
+-- Railbaron -------------------------------------------------------------+
| Game   Build   Trains   Advice   View   Windows   Help                   |
| 3 May 1834   Cash £507,469   [Pause] [>] [>>]   Level: Rising            |
+-------------------------------------------------+------------------------+
|                                                 | Liverpool              |
|   map: land, water, hills, track in company     | station, goods waiting |
|   colours, icons for towns, works, stations,    | what it buys and sells |
|   moving trains, jams in red                    | [Run a service from..] |
|                                                 |                        |
+-------------------------------------------------+------------------------+
| text screen: news and replies, as in the terminal                        |
| > _                                                                      |
+--------------------------------------------------------------------------+
   separate windows: Rivals | Ideas | Trains | Money
```

## How it works
- **One set of commands.** Every menu item and click builds the same command line the terminal accepts and
  shows it on the text screen. Saves, logs and replays work unchanged, and you can still type.
- **Shared logic.** Advice, estimates, news and reports move from `rail-tui` into a new `rail-app` crate,
  used by both front ends.
- **Icons** are drawn by the game (no image files, so the clean-room rule holds): town (houses, bigger for
  cities), mine, mill, farm, port, station, signal, and a train coloured by company. Hover shows the name.
- **Clock** runs as now, with trains moving along the track between frames.

## Menus
| Menu | Items |
|---|---|
| Game | New (country, level), Load, Save, Quit |
| Build | Line between two places, Station, Enlarge, Siding, Second track, Signal, Demolish |
| Trains | New service (from, to, goods, wagons), Sell, List |
| Advice | Ideas (buttons: Do it, Test) |
| View | Zoom, Jams, Labels |
| Windows | Rivals, Trains, Money, Engines |
| Help | Commands, About |

Building with the mouse: choose "Line", click the start, click the end, see the price, click Build.

## Stages
Each ends with the gate, a push and something to try.

| Stage | Contents | You can then |
|---|---|---|
| G1 | `rail-app` split; window with text screen, command line and live clock | play as now, in a window |
| G2 | Map with icons, zoom, drag, hover and click for details; moving trains | see the railway and jams |
| G3 | Menus and dialogs, including click-to-build | play with the mouse |
| G4 | Rivals, Ideas, Trains and Money windows | watch rivals beside the map |

## Checks
- Menus and dialogs are tested by asserting the command lines they produce. Drawing is checked by eye.
- `rail-gui` is left out of coverage, as other front ends are. `rail-app` keeps the current tests.
- CI: licence check allows the new libraries' licences (including the bundled fonts'); Linux runner may need
  extra system packages.

## Not in this version
3D, sound, artwork files, web and iOS builds, and undo.
