# Railbaron — Project Plan

A historically grounded railway management game: commodity-chain trading plus track, signal and siding engineering, played against computer-run rival companies. Two scenarios: **England** and **USA**.

This is a clean-room design. See §11.

---

## 0. Review of the earlier chat: what to keep, what to change

| Topic | Chat said | Decision |
|---|---|---|
| Numerics | Mixed `f64` and `i64` | **Integers only in the engine.** No `f32`/`f64` anywhere in `rail-core` (enforced by lint and a CI grep). All maths is fixed-point `i64` with named scales (§2). |
| Time | 0.1 s tick | Keep a fixed tick. Define **1 tick = 1 game-minute** for the economy, and run physics at a sub-step (§4.1). A 100-year game must be affordable headless. |
| Crate names | `rail-*` and `sim-core` used interchangeably | Use `rail-*` consistently (§1). |
| Block compilation | Junctions merge segments into one block | Wrong for a real switch. Blocks are bounded by signals, stations and **track ends**. Junctions are *interlocked* (a route reserves the junction), not merged into one block. See §5. |
| Standoff rule | Both trains stop, the heavier proceeds | Keep as a deterministic **fallback** for unsignalled single track, but model it as a time penalty, not physics. Add a deadlock watchdog (§5.4). |
| Wagon/resource model | `Vec<Carriage>` each with one resource | Keep, plus an explicit wagon-class compatibility table (§3.2). |
| Snes-rs process | Described from memory | **Now read** (`~/snes-rs`: `plan.md`, `CLAUDE.md`, `ci.yml`, `check_coverage.sh`). Differences from the chat: coverage uses **per-module floors that only ratchet up**, not one threshold; tests run under nextest; there are badges, a manual sharded mutants workflow, and strict working conventions. Adopted in §9 and §13. |
| Copyright | Good guidance | Adopted in §11 and made a repository rule. |
| Milestone 1 code in chat | `f64`, truncated, junction merge, `HashMap` iteration | **Do not paste it in.** Treat it as a sketch. Re-implement with integers, `BTreeMap`, and the tests below. `HashMap` iteration order is non-deterministic, so use `BTreeMap` or `Vec` indexed by id. |

---

## 1. Architecture

Cargo workspace. The engine knows nothing about graphics, audio, OS or wall-clock time.

```
railbaron/
├── Cargo.toml                 # workspace + [workspace.lints]
├── rust-toolchain.toml
├── clippy.toml
├── deny.toml                  # cargo-deny: licences + advisories
├── plan.md
├── docs/                      # design docs, historical sources (no game assets)
├── scripts/check_coverage.sh
├── .github/workflows/{ci,mutants,release}.yml
└── crates/
    ├── rail-core/       # no_std + alloc. Rules, world state, tick. Zero rendering.
    ├── rail-data/       # Scenario data (RON/JSON -> validated typed defs)
    ├── rail-ai/         # Computer companies: read snapshot, emit Commands
    ├── rail-cli/        # Headless runner, replay, hash-verify, balance sims
    ├── rail-tui/        # First frontend: terminal map (cheap, proves the boundary)
    └── rail-bevy/       # Later: 2D/3D multi-platform frontend (desktop, web, iOS)
```

Rules:
- `rail-core` depends only on `alloc`, `serde` (feature-gated), `thiserror`-like no_std error enums. No `std` by default.
- `rail-data` may use `std`. It produces plain `rail-core` definition structs.
- `rail-ai` depends on `rail-core` only. It uses the same `Command` path as humans.
- Frontends depend on `rail-core` (and `rail-data`). Nothing depends on a frontend.

### Boundary contract

```rust
pub struct Game { /* private */ }
impl Game {
    pub fn new(defs: &Definitions, scenario: &ScenarioDef, seed: u64) -> Self;
    pub fn submit(&mut self, company: CompanyId, cmd: Command) -> Result<(), Reject>; // validate + queue
    pub fn tick(&mut self) -> TickReport;      // advance exactly one tick, return events
    pub fn snapshot(&self) -> Snapshot;        // read-only, render-friendly
    pub fn state_hash(&self) -> u64;           // determinism checks
}
```

Humans and AI both call `submit`. Commands are queued and applied at a fixed point in the tick, ordered by `(company_id, sequence)`.

---

## 2. Determinism rules (hard requirements)

1. No floats. Fixed-point `i64` newtypes with explicit scales:
   - `Money` = pence/cents ×1 (`i64`), displayed as £/$ in the frontend.
   - `Mass` = kg. `Length` = millimetres. `Speed` = mm/s. `Force` = newtons. `Power` = watts.
   - `Grade` = parts per 10,000 (1.5 % = 150).
   - Ratios/multipliers = basis points (10,000 = 1.0×) and use `i128` for intermediate products.
2. Integer square roots and trig via lookup tables or integer algorithms. Gradient resistance uses `mass * g * grade` with small-angle approximation (valid to ~10 %).
3. Deterministic PRNG implemented in-crate (e.g. PCG32 or xoshiro256**), seeded from the game seed. One stream per subsystem (events, breakdowns, AI) so adding calls in one does not perturb another.
4. Iteration order fixed: `Vec` indexed by newtype ids or `BTreeMap`. No `HashMap` in core.
5. Saturating or checked arithmetic everywhere money/quantities are touched. Overflow is a tested rejection, never a panic.
6. Same seed + same command log ⇒ same `state_hash()` on every platform. CI verifies on Linux x86_64, macOS arm64, Windows x86_64 and a 32-bit target (§9).

---

## 3. The Engine: Rules and Types

### 3.1 Time

| Unit | Value |
|---|---|
| Tick | 1 game minute |
| Day | 1,440 ticks |
| Year | 365 days (leap days ignored, calendar is cosmetic) |
| Physics sub-step | 1 tick = 6 sub-steps of 10 s (configurable) |
| AI cadence | Each AI acts every N ticks, staggered by company id |

### 3.2 Resources (commodities)

Resources form a DAG: raw → intermediate → finished. Passengers and mail are a separate category with different rules.

```rust
pub struct ResourceDef {
    pub id: ResourceId,
    pub name: &'static str,
    pub category: Category,           // Raw | Intermediate | Finished | Passenger | Mail
    pub unit_mass_kg: u32,            // per cargo unit (1 unit = 1 tonne-equivalent by default)
    pub base_price: Money,            // per unit at reference distance
    pub wagon_class: WagonClass,      // required wagon type
    pub load_rate_bp: u16,            // loading speed multiplier (10_000 = 1.0)
    pub perishability: Option<Decay>, // value starts falling after N ticks, floor at F bp
    pub intro_year: u16,
    pub regions: RegionMask,          // England | USA
}
```

Wagon classes: `OpenHopper`, `CoveredHopper`, `Flat`, `Box`, `Livestock`, `Tank`, `Refrigerated`, `Passenger`, `MailVan`, `Bullion`. A wagon class carries tare mass, capacity, intro year and drag.

### 3.3 Resource catalogue

**Shared (both scenarios)**

| Chain | Raw | Intermediate | Finished |
|---|---|---|---|
| Textiles | Sheep | Wool | Cloth |
| Iron & steel | Coal + Iron ore | Pig iron → Steel | Machinery, Tools |
| Construction | Timber | Lumber | Furniture, Building supplies |
| Food | Grain | Flour | Bread / Food |
| Fuel (late) | Crude oil | Refined fuel | Chemicals |
| People | — | — | Passengers, Mail |

**England only**: Clay → Pottery (with Coal); Grain + Hops → Beer; Cattle → Milk (perishable) / Beef; Steel + Timber → Ship parts (export at ports); Cotton (imported via port) → Cotton cloth.

**USA only**: Cattle → Livestock → Packed meat (reefer from ~1880); Cotton → Cotton cloth; Gold/Silver ore → Bullion; Steel + Rubber (imported) → Automobiles (1900+); Wheat → Flour (long haul); Oil.

Final names and values live in data files, not code, and are validated by tests (§9.3).

### 3.4 Industries (factories, farms, mines, ports, cities)

```rust
pub struct IndustryDef {
    pub id: IndustryTypeId,
    pub name: &'static str,
    pub recipe: Recipe,          // may have zero inputs (primary producers)
    pub max_level: u8,
    pub storage_cap: u32,        // per resource, per level
    pub intro_year: u16,
    pub regions: RegionMask,
}

pub struct Recipe {
    pub inputs:  Vec<(ResourceId, u32)>,
    pub outputs: Vec<(ResourceId, u32)>,
    pub cycle_ticks: u32,
}
```

Industry instance state machine, evaluated each tick in id order:

```
Idle/Starved  --(all inputs present and output room)--> Producing{remaining}
Producing     --(remaining==0)--> deposit outputs --> Idle/Starved (try next cycle at once)
Producing/Idle--(output buffer full)--> OutputBlocked
OutputBlocked --(room appears)--> Idle/Starved
```

Rules:
- Primary producers (farm, mine, forest, oil well) have zero inputs and a seasonal/stochastic output multiplier.
- Output is pushed to the **catchment stations** around the industry, split by station Service Score (§3.6). Inputs are pulled from the same catchment.
- **Levels**: an industry grows when it is consistently served (deliveries and pickups within the last N months) and shrinks or closes when neglected. Level multiplies batch size and storage.
- **Cities** are industries with demand: they consume Food, Cloth, Furniture, etc., and generate Passengers and Mail proportional to population. Population grows with service and the era.
- **Ports** are both source (imports like Cotton, Rubber) and sink (exports).

### 3.5 Pricing and payouts

Payout per delivered cargo batch:

```
payout = units × base_price
       × distance_factor_bp      // concave in distance (long hauls pay more, with diminishing returns)
       × demand_factor_bp        // falls as the destination is saturated; recovers over time
       × freshness_factor_bp     // perishables decay after N ticks, floor at e.g. 20 %
       × era_inflation_bp
       × tariff_bp               // company-chosen freight rate (§7)
```

Every term is a pure integer function with golden tests. Tariffs interact with competition via Service Score (§3.6).

### 3.6 Stations

```rust
pub enum StationClass { Halt, Depot, Terminal, Hub }   // gated by era and cost

pub struct StationClassDef {
    pub platforms: u8,
    pub platform_len_mm: u32,
    pub load_rate_per_tick: u32,    // units/tick before commodity multiplier
    pub storage_cap: u32,
    pub catchment_radius_tiles: u8,
    pub build_cost: Money,
    pub upkeep_per_year: Money,
    pub intro_year: u16,
}
```

Rules:
- **Loading speed** = `class.load_rate × resource.load_rate_bp × upgrade_bp`. Bigger stations load faster. Upgrades such as cranes, coaling stages, silos and cold stores add multipliers.
- **Platform length**: a consist longer than the platform loads at 50 % (overhang penalty).
- **Platforms** limit simultaneous docked trains; others queue outside (`WaitingForPlatform`).
- **Warehouse** per resource has a cap. Cargo held waiting ages (perishables decay).
- **Catchment** decides which industries and houses feed and draw from the station.
- **Service Score** (competition): station size + frequency of service + condition − tariff. Contested industries split output by relative score.
- Facilities: water tower and coaling stage (steam), later fuelling point (diesel). Without these, steam trains run out of range (§4.3).

### 3.7 Locomotives and rolling stock

```rust
pub struct LocoDef {
    pub id: LocoId,
    pub name: &'static str,
    pub wheel_arrangement: &'static str,   // "4-4-0"
    pub traction: Traction,                // Steam | Diesel | Electric
    pub regions: RegionMask,
    pub intro_year: u16,
    pub retire_year: u16,
    pub mass_kg: u32,                      // loco + tender
    pub tractive_effort_n: u32,            // starting TE
    pub power_w: u32,                      // sustained at the rail
    pub max_speed_mms: u32,
    pub adhesion_mass_bp: u16,             // fraction of weight on driven wheels
    pub fuel_cap: u32, pub water_cap: u32, // range
    pub fuel_per_mj: u32,                  // burn per unit of work
    pub purchase_cost: Money,
    pub running_cost_per_tick: Money,
    pub reliability: u8,                   // 0..=100
    pub max_wagons: u8,                    // coupling limit
}
```

**Upgrades** (era-gated, one-time purchase per train, listed with intro years):

| Upgrade | Effect |
|---|---|
| Superheater | +power, −fuel |
| Improved boiler | +reliability |
| Streamlining | −aero drag at speed |
| Continuous brakes (vacuum / Westinghouse air) | Higher safe downhill speed, shorter stopping distance (needed for long freight) |
| Mechanical stoker | +power for large steam engines |
| Roller bearings | −rolling resistance |

**Roster (initial, to be verified against sources)**

*England*: Rocket-class 0-2-2 (1829), Samson-type 0-6-0 (1830s), a Victorian 2-4-0/4-4-0 express, LSWR T9 4-4-0 (1899), LNER A3 4-6-2 (1928), GWR King 4-6-0 (1927), LNER A4 4-6-2 (1935), WD Austerity 2-8-0 (1943), BR Britannia 4-6-2 (1951), early diesel shunters/mainline (1950s).

*USA*: Tom Thumb / John Bull class 0-4-0 and 2-2-0 (1830s), 4-4-0 American (1840s–), 2-8-0 Consolidation (1866–), 4-6-2 Pacific, NYC Hudson 4-6-4 (1927), SP AC-4 Cab-Forward 4-8-8-2 (1928), UP Big Boy 4-8-8-4 (1941), EMD E/F-series diesels (1937–).

> Correction to the chat's table: a few dates were off (e.g. the A3 and King entered service in 1927–28 but the 1923 date applies to the Grouping, not the locomotives). All dates must be cited in `docs/sources.md` and validated before data is committed.

**Physics (per sub-step, integers)**

```
mass     = loco_mass + Σ(wagon_tare + load_units × unit_mass)
F_avail  = min( TE × adhesion(weather,grade) , power / max(v, v_min) ) × throttle
F_roll   = c_roll × mass + c_air × wagons × v²
F_grade  = mass × g × grade
a        = (F_avail − F_roll − F_grade) / mass
v'       = clamp(v + a·dt, 0, v_limit)      v_limit = min(loco, track class, curve, brake-limited downhill)
```

Consequences to test: heavy consist stalls on a steep grade; adding wagons lowers top speed; a Consolidation climbs where a Rocket stalls; downhill speed is capped without continuous brakes.

### 3.8 Train state machine

```
Idle(depot) -> Moving <-> WaitingAtSignal
                 |  \-> WaitingForPlatform -> Loading -> Moving
                 |  \-> Standoff{remaining, priority}
                 |  \-> NeedsWater / NeedsFuel -> (crawl) -> Servicing
                 \-> BrokenDown{remaining}
```

Orders: a list of stops, each with `Load(any | if available | wait full | wait N ticks)` and `Unload`. Pathfinding is per-order over the signal-aware graph.

### 3.9 Companies and economy

- Cash, loans (interest by era), bonds, bankruptcy (assets sold or taken over).
- Shares and stock market are **post-1.0**; leave the data model open.
- Yearly costs: track maintenance (by tier and age), station upkeep, wages, interest.
- Track tiers: `Wood/strap`, `Iron`, `Steel`; they set speed limit and axle-load limit; upgrading is a command.
- Terrain build costs: cut/fill, bridges (timber trestle vs iron/steel), tunnels, curves.

---

## 4. Map and Track Model

- **Terrain**: heightmap grid, plus land-use (water, forest, farmland, urban, mountain). Tile = fixed edge length (e.g. 1 km).
- **Track graph**: nodes (junction, signal, station, buffer-stop) and segments (length, grade, track tier, curvature class, `Single | Double`). Built along tile paths so cost, grade and terrain are well defined.
- Each segment stores a `block_id` computed by the compiler (§5.1).
- **Level crossings / roads**: cosmetic or small time penalty in v1.

---

## 5. Signals, Sidings and Congestion

### 5.1 Block compilation
Run after any track or signal edit, deterministic order by id:
- Blocks are maximal connected track groups bounded by **signals, stations, and buffer stops**.
- Junctions do not join blocks; each junction is an interlocked **route element** reserved with the block that leads through it.
- A siding that rejoins the main via two junctions with signals gives **two parallel blocks**.

### 5.2 Reservation rule
Before entering a new block the train requests it:
- Free → lock (`Occupied(train)`) and proceed.
- Occupied → decelerate to the signal, `WaitingAtSignal`.
- Release on tail clearing the block.
- Directional (one-way) signals are an upgrade on double track.

### 5.3 Unsignalled single track: the meet penalty
If two opposing trains are in one block (no signals):
- Both enter `Standoff`. Penalty = `base + lighter_mass × shunt_factor`.
- Priority: heavier train, tie-break by lower train id (deterministic).
- Both burn running costs; perishables age; a `CongestionEvent` is emitted for UI and AI.

This is an intentional, simple abstraction. Players avoid it with signals and sidings.

### 5.4 Deadlock handling
- Cycle detection in the wait-for graph each tick. A cycle triggers a deterministic timeout shunt (the youngest train in the cycle backs out).
- A watchdog test fuzzes 3-train junction bottlenecks.

### 5.5 Pathfinding
A* over the block graph. Cost = distance/time + occupied-block penalty + grade penalty for heavy trains. Replanning only at signals and stations, so the cost stays bounded.

---

## 6. Scenarios

Data-driven. Each scenario: start/end year, map (heightmap, land-use, cities, industries), tech/era unlocks, scripted events, AI rosters, starting cash, track cost table.

### England (1830–1960)
Compact map with dense cities and steep Pennine/Scottish grades. High congestion pressure. Key cities: London, Birmingham, Manchester, Liverpool, Leeds, Sheffield, Newcastle, Glasgow, Cardiff, Bristol, Edinburgh.
Timeline (events validated against sources before being added): Liverpool & Manchester opens (1830), Railway Mania (mid-1840s), standardised gauge decision (1846), steel rails and block signalling (1870s), continuous brakes legally required (1889), Grouping into the Big Four (1923), wartime freight (1939–45), Nationalisation (1948), BR Modernisation (1955).

### USA (1830–1960)
Vast map, cheap flat track, mountain passes. Water/fuel stops matter. Key cities: New York, Boston, Philadelphia, Baltimore, Pittsburgh, Chicago, St. Louis, Omaha, Denver, San Francisco, Kansas City.
Timeline: B&O begins (1830), Civil War surge (1861–65), Pacific Railway Acts and Transcontinental completion (1862 / 1869), Westinghouse air brake (1869), standard time zones (1883), Consolidations and reefers (1880s), super-power steam (1920s), diesel transition (1940s–50s).

### Validation (tests on the data, §9.3)
Every industry and city is reachable under the scenario's gradient limit; every recipe input has a producer by the year it is first needed; every resource has a compatible wagon class unlocked on time; no locomotive's retire year precedes its intro year; all dates are listed in `docs/sources.md`.

---

## 7. AI Opponents (`rail-ai`)

- Same `Command` interface as the human. No cheating on cost, physics, or fog of war (they read the public snapshot).
- **Utility-based planner** with personality parameters: aggression, engineering bias, siding threshold, cash reserve, tariff behaviour.
- Loop (every N ticks, staggered): evaluate candidate routes by ROI = (revenue − running cost) / (build + loco cost), pick above a threshold, emit `BuildTrack`, `BuyTrain`, `SetOrders`.
- Prioritise completing partially-served chains (e.g. a mill with wool supply but no cloth outlet).
- **Reactive congestion handling**: per-block `CongestionEvent` counters; at threshold, build a siding plus signals at a flat midpoint.
- Fleet renewal by age and by value of newer models.
- Rate wars via tariff cuts.
- Historical names (Stephenson, Brunel, Hudson / Vanderbilt, Hill, Huntington) used as profile names; no other game's rosters or portraits.
- Parity test: AI commands pass through the single `submit` validator.

---

## 8. Frontends

- **`rail-tui`** first: proves the boundary, easy to run in CI as a smoke test, and good for balancing.
- **`rail-bevy`** later: 2D-first top-down map, upgrade to 3D with LODs. Wraps `Game` in a resource, `tick()` in `FixedUpdate`, interpolates in `Update`. iOS via static lib and Xcode wrapper; Bevy handles keyboard, mouse and multitouch. Input is mapped into an intermediate tool-action layer so desktop and touch share the same track-building logic.
- Other targets (WASM, Godot via `cdylib`, native mobile) stay possible because the engine only exposes `Command`, `Snapshot`, `Event`.
- Snapshots expose `distance_travelled` and `wheel_angle` so renderers can animate valve gear without engine involvement.
- The interface layer has a stable serialisation format (versioned) for save games, replays, and any later network play.

---

## 9. Testing and CI (snes-rs-style discipline)

> Modelled on `~/snes-rs` (which itself copies `apple2gs-rs`): `ci.yml`, `mutants.yml`, `release.yml`, `scripts/check_coverage.sh`, `coverage-floors.txt`, `scripts/make_badge.sh`. Copy those files and adapt, rather than writing new ones.

### 9.1 Gates, all required on every PR
1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets --all-features -- -D warnings` with workspace lints: `unsafe_code = forbid`, `unwrap_used`, `expect_used`, `panic`, `todo`, `float_arithmetic` (in `rail-core`), `indexing_slicing` (warn → deny), `arithmetic_side_effects` (deny in money/mass modules).
3. `cargo test --workspace --all-features` (unit, integration, doc tests).
4. `no_std` check: `cargo build -p rail-core --no-default-features --target thumbv7em-none-eabi`.
5. Coverage: `cargo llvm-cov nextest --workspace --no-report`, then `scripts/check_coverage.sh` (copied from snes-rs). `coverage-floors.txt` lists a path prefix and a minimum line % per module (e.g. `crates/rail-core/src/economy/ 95`). **Floors only go up**: `--raise` rewrites them to what was reached minus 1 point; a drop fails CI unless the floor is lowered deliberately with a reason in the commit. Frontends (`rail-tui`, `rail-bevy`) and `examples/` are excluded from the measure; the engine and AI are not. Clear stale data with `cargo llvm-cov clean --workspace` before local runs. The total is written to `$GITHUB_OUTPUT` for a badge.
6. Determinism: `rail-cli --scenario <s> --ticks N --seed S --verify-hash tests/golden/<s>.hash` on a CI matrix (Linux, macOS, Windows, one 32-bit target).
7. `cargo deny check` and `cargo audit`.
8. Data validation: scenario tests in §9.3.

Also from snes-rs: a second clippy run with `--no-default-features` so the library builds without any UI; `REQUIRE_TEST_DATA=1` in CI (tests that need optional data print SKIPPED locally and fail in CI); the test job writes a pass/fail summary to `$GITHUB_STEP_SUMMARY` and commits test-count and coverage badges to `badges/` on pushes to main (`continue-on-error`, retry on rebase).

### 9.2 Mutation testing (`mutants.yml`)
`cargo-mutants`, **manual (`workflow_dispatch`), sharded round-robin** across runners, run by hand before each release. Equivalent mutants are listed in `.cargo/mutants.toml` with a reason each; any other survivor in `rail-core` must be killed by a new test.

### 9.3 Test layers
- **Unit**: every formula (payout, physics step, loading rate, penalty) with boundary and overflow cases.
- **Property** (`proptest`): conservation of cargo (units in = units out + decayed), cash accounting balances, no negative stocks, block reservations never double-book, commands never panic on garbage input.
- **Scenario/integration**: head-on meet vs signalled siding, hill stall vs consolidation, station size bottleneck, multi-input starvation, perishable decay during standoff, chain completion by AI, deadlock fuzz.
- **Golden replays**: command logs with expected state hashes; changing a rule requires an explicit golden update in the PR.
- **Data validation tests**: §6.
- **Fuzz** (`cargo-fuzz`, nightly job): command stream decoder and save-game loader.

### 9.4 Process
See §13 (working conventions). Short form: every milestone ends with fmt, clippy `-D warnings`, tests and coverage floors met; CHANGELOG `## X.Y.Z` section is the release notes.

### 9.5 Releases (`release.yml`)
- Tag `vX.Y.Z` → build `rail-cli`, `rail-tui`, and (when it exists) `rail-bevy` for Linux x86_64, macOS arm64 and x86_64, Windows x86_64, plus a WASM bundle; attach archives and SHA-256 sums to a GitHub Release; notes from the changelog.
- Release checklist (manual, as in snes-rs): CI green on main, mutants workflow run and clean, CHANGELOG section added, version bumped only for crates that changed; then tag. Tag, GitHub release and any `cargo publish` happen only on the owner's explicit go-ahead.
- GitHub's macOS runners are sometimes unavailable and cancel that job; rerun failed jobs (`gh run rerun <id> --failed`). Fallback: build macOS locally with `RUSTFLAGS="--remap-path-prefix=$HOME=/build"` so no personal paths leak, and tar with `--uid 0 --gid 0`.
- iOS: separate job on macOS runners, behind a manual dispatch until signing is configured.

### 9.6 Oracles for a game with no test ROMs
snes-rs leans on external test ROMs. We have no equivalents, so the oracles are:
- **Historical figures** (published tractive effort, boiler power, typical journey times, freight rates, wage and price data) as tolerance-banded tests: e.g. a Flying Scotsman-class engine with a 500 t train on level track should reach a plausible speed. Each cited in `docs/sources.md`.
- **A floating-point reference model inside tests only**, compared with the integer physics within a stated tolerance.
- **Golden replays/hashes** (committed, small), updated only with `UPDATE_GOLDEN=1`; a mismatch writes the actual output beside the expected one.
- **Ratchet files** (as snes-rs `accuracysnes_failing.txt`): any known-failing balance/scenario check is listed in a committed file that may only shrink.

---

## 10. Milestones

| # | Goal | Done when |
|---|---|---|
| **M0** | Repo, workspace, CI, lint, coverage, release skeleton, `docs/sources.md`, clean-room policy. | CI green on an empty-ish engine; coverage and no_std jobs run; a dummy tag produces a release. |
| **M1** | Engine foundation: fixed-point types, PRNG, ids, `Game`/`Command`/`Snapshot`/`Event`, state hash, replay log. | Golden determinism test passes on all CI platforms. |
| **M2** | Resources, industries, recipes, stations, loading rates, pricing (no trains yet: cargo is moved by a test harness). | Chain Sheep→Wool→Cloth→City works; station-size and starvation tests pass. |
| **M3** | Track graph, terrain, build costs, blocks, signals, reservation, meet penalty, deadlock watchdog, pathfinding. | Meet/siding/deadlock tests pass. |
| **M4** | Locomotives, wagons, physics, fuel/water, upgrades, breakdowns, orders; full train-to-station loop. | Hill-stall, brake-limit, range tests pass; a trade route earns money end to end. |
| **M5** | Company finance: loans, upkeep, bankruptcy, tariffs, Service Score, industry growth. | Multi-company economy test is stable over 20 simulated years. |
| **M6** | Scenario data: England and USA maps, timelines, rosters, events, validation suite. | Data validation tests pass for both scenarios. |
| **M7** | AI: route planning, siding building, fleet renewal, rate wars. | 100-year AI-vs-AI headless run completes; AI self-heals congestion; balance reports. |
| **M8** | `rail-tui` playable end to end. | A complete scenario can be played to the end. Alpha release `v0.1.0`. |
| **M9** | `rail-bevy` 2D, desktop + web; input abstraction. | Playable in browser. Release `v0.2.0`. |
| **M10** | 3D LOD pipeline, original art/audio, iOS build, polish, balance. | Beta. |

**Status M0 (2026-12-28):** done except the dummy-tag release, which needs the owner's go-ahead to tag.
**Status M1 (2026-12-28):** done. `Game`, commands, events, snapshot, state hash, versioned save/replay, golden hash.
**Status M2 (2026-12-28):** done. Production, catchment, warehouses, payouts, growth; chain, station-size and starvation tests pass.
**Status M3 (2026-12-28):** done. Track, costs, blocks, signals, sidings, meets, watchdog, pathfinding.
**Status M4 (2026-12-28):** done. Physics, loading, fuel, upgrades, breakdowns, orders; water towers and weather adhesion deferred (D13).
**Status M5 (2026-12-28):** done. Upkeep, interest, bankruptcy, tariffs, Service Score, growth; 20-year two-company run balances.
**Status M6 (2026-12-28):** done. England and USA maps, rosters, timelines and validation tests. Figures remain *(verify)*.
**Status M7 (2026-12-28):** done. Route planning, sidings, fleet renewal, rate cuts, headless balance reports. Balance is rough: see D18.
**Status M8 (2026-12-28):** terminal game playable; scripted sessions tested. `v0.1.0` is not tagged (needs go-ahead).

Each milestone row gets a **Status:** note as it completes (snes-rs style), and ends with fmt, clippy, tests and coverage floors met.

### Immediate next step (M0 → M1)
1. Copy snes-rs `ci.yml`, `mutants.yml`, `release.yml`, `check_coverage.sh`, `make_badge.sh`, `rustfmt.toml` and adapt.
2. Create the workspace, `coverage-floors.txt`, `AGENTS.md` (working conventions, §13) and CI skeleton.
3. Write the fixed-point types, PRNG and state hash with tests first.
4. Define and review the first data files (`resources.ron`, `industries.ron`, `stations.ron`, `locomotives.ron`) with cited sources.

---

## 11. Clean-room and IP policy

- No code, data tables, images, sounds or names from any commercial railway game are used or consulted as a specification. Design references are real railway history and engineering.
- Never commit screenshots or assets from other games.
- Original title, UI language, icons, art and audio. Real person and place names are used as historical facts; rival names come from the historical record.
- Locomotive specs come from books, museum records and published engineering data, cited in `docs/sources.md`. Formulas and numbers are original and tuned by our own balance tests.
- Keep a short `docs/clean-room.md` stating this policy; contributors acknowledge it in the PR template.
- Obtain legal advice before commercial release (trademark check on the final title).

---

## 12. Risks (see also §13)

| Risk | Mitigation |
|---|---|
| Integer physics inaccuracies | Fixed scales, `i128` intermediates, property tests against a floating-point reference **in tests only**. |
| Block/signal graph complexity | Keep the model small (blocks, route reservation); test with scenario fuzzing. |
| Economy balance | Headless balance sims in CI, reports tracked per release. |
| AI performance over 100 years | Staggered cadence, cached path costs, bench in CI. |
| Scope creep | Milestones are shippable; frontends and shares/stock market are deferred. |
| Data accuracy | Every date and spec cited; validation tests. |
| Bevy API churn | Pin versions; keep Bevy confined to one crate. |

---

## 13. Working conventions (adopted from snes-rs `CLAUDE.md` and plan)

- **`AGENTS.md`** at the repo root holds the rules below, the exact gate commands and notes for the next session. Keep it short and current.
- **Layers**: `frontends -> rail-ai / rail-data -> rail-core`. Nothing points the other way. `rail-core` builds with `--no-default-features`.
- **Module doc comment on every file** saying which rule or part of railway operations it models.
- **`docs/decisions.md`**: each design decision and each rejected alternative, with the source consulted. **`docs/verify.md`**: every unconfirmed historical fact or number, tagged *(verify)* in code and docs and given an id (V1, V2, ...). Nothing tagged *(verify)* may ship in a release scenario without being resolved or explicitly accepted.
- **Gate before each commit**: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo build -p rail-core --no-default-features --target thumbv7em-none-eabi`. Do not pipe a gate through `tail`.
- **Check CI after each push** (`gh run list`). Local green does not mean CI green; the no-std job in snes-rs once failed unnoticed for a day.
- **Commits**: message via `git commit -F file`; push to main after each milestone only once the owner has authorised that; tags, releases and `cargo publish` need an explicit go-ahead each time.
- **Save format** carries a version number; bump it when any serialised struct changes. Replays record the engine and data version.
- **Rust version pinned** (`rust-version`, `rust-toolchain.toml`). `rustfmt.toml` committed.
- **Test data**: scenario data lives in the repo (it is ours). Any third-party reference data is fetched by `scripts/fetch_refs.sh` into git-ignored paths and never committed; tests needing it skip locally and fail under `REQUIRE_TEST_DATA=1`.
- **Plan is a living document**: update milestone status and the list of open items in `plan.md` as work lands.
- **Library reuse**: where a piece is generic (fixed-point, PRNG, deterministic graph) and useful alone, consider publishing it as its own small crate later (snes-rs publishes `spc700-dsp`, `superfx-gsu`, `sa1-chip`). Not before v1.

### Open items for the owner
1. Game title (must not echo any existing railway game) and repo name; GitHub repo to be created? Nothing is pushed without your say-so.
2. Licence: MIT OR Apache-2.0 as in snes-rs?
3. Tick length and physics sub-step (proposed: 1 tick = 1 game minute) and map tile size (1 km).
4. First frontend: `rail-tui` (proposed) or go straight to 2D Bevy?
5. Authorise pushing to main after each milestone, as in snes-rs?
