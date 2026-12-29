# Changelog

## Unreleased

- Deterministic integer engine: commodity chains, stations, track, signals, sidings, head-on meets, train
  physics, fuel, upgrades, breakdowns, company finance and versioned save/replay.
- England and USA scenarios, 1830 to 1960.
- Computer-run rival companies and a headless balance runner.
- Terminal game.
- Windowed game (`rail-gui`): menus, a text screen and a live clock.
- Its map: zoom and drag, signs for towns, works, stations and moving trains, jams ringed, and details of
  whatever is clicked.
- Menus and forms for building, trains and money; lines and stations are built by clicking the map, and
  quoted prices are confirmed with a button.
- Separate windows for rivals, ideas, trains, money and engines.
- A much faster clock with speed settings, and a final ranking on 1 January 1960.
- Every rival may borrow, so none is left stranded; all of them beat a player who does nothing.
- Net worth counts idle track and stations only at what they would fetch if sold.
- Rivals judge each train against its full upkeep, and pull up track and stations they no longer use.
- Trains can carry mixed loads, and their wagons can be changed (`couple`, or the Wagons button). Passengers
  pay less on a mixed train; fast passenger and mail journeys pay more. Older saved games no longer load.
- Towns want goods according to their size, and hovering shows what each wants a day and what it and the
  works beside it can supply. Older saved games no longer load.
- A sign for each kind of goods, shown beside the works that makes it, with a key; resting the mouse on a
  town, works or station shows what it takes, makes or holds, and what carrying it pays.
- Wooden, iron and steel rail with axle-load limits; relaying and demolition.
- Double track, one-way running, trains queuing behind one another, curve speed limits and tunnels.
- Four difficulty levels (Level, Rising, Steep, Summit), net worth as the score, and a many-seed balance table.
- Bulk freight pays a terminal charge and long passenger runs pay less; rivals skip schemes that cannot pay and sell losing trains.
- Games are logged as they are played, with a JSON Lines analysis export.
- The simulation runs from an event queue, about five times faster on long games. Saves from earlier builds no longer load.
- The clock runs while the player thinks, faster at harder levels.
- Passenger fares follow the years, falling as cars arrive; more people and mail travel, and rivals keep passenger trains.
- `ideas` is a numbered list, including congestion fixes and extra trains; `idea N` carries one out. Jams are marked % on the map.
- `ideas` estimates what each suggestion makes over five years; `test N` measures one on a copy of the game.
- A high tariff now drives trade away; the town discount no longer touches goods a works takes. Older saves do not load.
