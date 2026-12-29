# Decisions

Each decision made while building, with the reason. Newest last.

- **D1 No external dependencies.** The build sandbox has no network, and a dependency-free engine is simplest to keep
  deterministic. The terminal front end uses plain ANSI text and a line-based command prompt, not a TUI crate.
- **D2 Commands apply immediately on `submit`.** The command log is the ordered sequence of `submit` calls and ticks;
  replaying it gives the same state hash. No separate queue.
- **D3 One tick is one game minute; physics runs in six 10-second sub-steps.** A year is 525 600 ticks.
  Headless runs are measured in simulated years.
- **D4 Tile size is a scenario parameter.** England 8 km, USA 50 km. Positions are in metres.
- **D5 Blocks.** Segments joined at a plain node (not a signal, not a station) belong to one block (conservative).
  Signal nodes and station nodes bound blocks. Only entering a block *through a signal* needs a reservation. Entering any
  other way is free, and an opposing train already on that segment causes a head-on **standoff**.
  A siding is a parallel segment between two signal nodes; `BuildSiding` splits a segment in thirds.
- **D6 Standoff abstraction.** Both trains stop for `base + lighter_mass_t / 2` minutes; the heavier (tie: lower id)
  goes on; the lighter is set back to the entry of its segment and waits until the segment is clear.
- **D7 Deadlock watchdog.** A train waiting at a signal for more than `deadlock_ticks` enters anyway; if that is head-on
  it becomes a standoff, so no wait is ever permanent.
- **D8 No braking curves in v1.** Trains stop instantly at a node when they must (station, red signal). Downhill speed is
  capped without continuous brakes.
- **D9 Money is game-balanced, not historical.** Prices and costs are tuned so a sensible route pays back in a few
  years. Historical figures are an input to the balance, not a constraint (V3).
- **D10 Cargo is paid on delivery** to a station whose catchment holds an industry that needs it (or a city that
  demands it). Payout uses distance from the station where it was loaded, demand saturation, freshness and tariff.
- **D11 Coastlines are simplified.** The map rectangle is the coastline; rivers and lakes are small hand-placed water
  tiles that cost bridge money to cross (V6). Tunnels, ports and imports are deferred.
- **D12 AI uses `Game::submit` directly** (same validation as a human) rather than returning a command list, because
  building a route needs the ids created by earlier commands.
- **D13 Deferred to later milestones:** shares, rate wars and fleet renewal in the AI, seasons, weather adhesion, water towers,
  multiple track tiers upgrade command, ports, save files (the replay log plus state hash is the v1 save).
- **D14 Leaving a station into a signalled section is signalled.** Revises D5: without this a passing siding could
  not prevent meets, because a train could set out from a station against one already on the single line.
  A section with no signal anywhere stays free to enter, and trains meet head on.
- **D15 Trains following each other on unsignalled track do not conflict.** Only opposing movements are penalised.
- **D16 Deadlock is broken by timeout (D7), not by wait-for cycle detection** as plan 5.4 first proposed.
- **D17 Scenario data is Rust tables in `rail-data`**, not RON files: no parser dependency (D1) and the compiler checks
  the shape. Coastlines are rough polygons (revises D11's rectangle) and water wider than a scenario's longest
  bridge cannot be crossed.
- **D18 AI limits and open balance points.** A rival keeps at most three trains through any point of its own line,
  because single lines gridlock beyond that. Still to tune: American companies grow very rich, and English ones
  level off early and can fail.

## Track, operating and difficulty (2026-12-28)

- D19: Rail has three tiers, each with an axle-load limit. Engines refuse rail too light for them.
  Pulled-up track and stations keep their slot, owned by nobody, so that ids never move.
- D20: Trains going the same way queue with a headway; this replaces D15. Double track is a second
  segment with each running one way. Curves cap speed at the node. A leg too steep to grade is bored if
  its two ends are within the grade limit.
- D21: Difficulty changes the player's cash, takings, costs, interest and credit, and how often rivals
  think. Rivals never get money or takings the player could not have. The level is part of the scenario
  name (`england@steep`), so saves carry it.
- D22: Balance is measured by net worth over several seeds, the seat taking each temperament in turn.
  The levels rank correctly on average. Seeds differ little and single games can still cross over, so the
  figures are a first pass, not a tuned result.
- D23: Freight earns a terminal charge on top of mileage (more for bulk) and passenger pay tapers with
  distance. The terminal game logs every accepted command of every company as a replayable save in
  `logs/`; analysis is derived from it by replay, so there is one record and no second format to drift.
- D24: One event queue of `(minute, Due)` holds everything that is going to happen: works batches,
  trains, despatch, day and year ends and company turns. The game jumps from event to event. Ties
  resolve by the order of `Due`, then by id, so replays match. A run between junctions is worked out
  once when the train sets off; waiting trains are woken by whatever releases them. This replaces
  per-minute updating. Company turns are core events that the computer players act on.
- D25: Passenger pay follows a curve by year (`pricing::travel_bp`): a premium in 1830, falling with the
  motor car, eight years sooner in the USA. Goods are not affected. The curve's points are estimates.
  Rivals prefer a paying passenger route while under a third of their trains carry people.
- D26: A tariff above standard sends trade by road (`pricing::willing_bp`: 16% less for every 10% on the
  rate), both as it arrives at a station and in how full a train can load, so overcharging does not pay
  except where a glutted town makes carrying less worth more. A town's
  saturation discount applies only to the part of a delivery the town buys. Save version 7.
- D27: An interim windowed front end, `rail-gui`, uses `eframe`/`egui`. It is the one exception to D1:
  the engine, computer players, shared game logic (`rail-app`) and terminal game stay dependency-free.
  Menus and clicks build the same command lines the terminal accepts, so saves and logs are shared.
- D28: Towns want goods according to size (`catalogue.rs town_want`): everyday goods anywhere, finer goods
  and workshop materials only above a population. A town's appetite, the units it takes before the price
  reaches its floor, is population / 250 times the good's share. Thresholds are low enough for American
  towns of 1830. Rivals plan with the same figures. Save version 8.
- D29: Trains may mix wagon kinds and be remade (`couple`, core `Reform`): kept wagons keep their loads, new
  ones are bought, removed ones refund half. Passengers on a train with goods wagons pay 75% (mail vans do
  not count as goods). Passengers and mail pay 70% to 140% by journey speed: straight-line distance over
  time aboard, against a usual 20 km/h in 1830 rising to 80 km/h in 1960. Every wagon adds tare and load to
  the train's weight. Save version 9.
- D30: Once a year a rival charges each train its engine's running cost plus its share of the maintenance of
  the track and stations it uses (split among the trains using them), sells any train that took less than
  twice that, and pulls up track and closes stations no train uses. In four 30-year computer games on Rising
  the rivals ended 23% (England) and 43% (USA) richer than under the old rule. (Measured before D31.)
- D31: Net worth counts track and stations no train uses at what pulling them up would bring (a fifth and a
  quarter of cost), not at cost. A newly built line counts at sale value until a train is ordered over it.
- D32: A day takes 1 s on Rising, 0.6 s on Steep and 0.4 s on Summit (10, 3 and 1 s before), with a player
  speed of 1 to 10. The clock stops after five idle minutes. The standings are taken on 1 January 1960 and
  play may continue.
- D33: Every rival may borrow. The careful one did not, and after selling its first losing trains could not
  afford to build again. A test holds that within ten years, on every level, at most one rival is behind an idle player.
