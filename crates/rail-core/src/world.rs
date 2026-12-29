//! World state: terrain, track, stations, industries, cities, companies and trains, plus the
//! `Game` that owns them, the `Command` and `Event` vocabularies and the read-only snapshot.

use crate::defs::{
    Definitions, Handicap, LocoId, Regions, ResourceId, ScenarioDef, UpgradeId, WagonClass,
};
use crate::num::{Hasher, Money, Rng, TICKS_PER_DAY, TICKS_PER_YEAR};
use crate::replay::LogEntry;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

/// Track node id.
pub type NodeId = u32;
/// Track segment id.
pub type SegmentId = u32;
/// Signal block id.
pub type BlockId = u32;
/// Station id.
pub type StationId = u32;
/// Industry id.
pub type IndustryId = u32;
/// City id.
pub type CityId = u32;
/// Train id.
pub type TrainId = u32;
/// Company id.
pub type CompanyId = u32;

/// Why a command was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// No such company, or it is bankrupt.
    BadCompany,
    /// Not available in this year or region, or not allowed for this locomotive.
    NotAvailable,
    /// Outside the map.
    OutOfBounds,
    /// A tile that cannot be built on.
    Water,
    /// Both ends are the same tile.
    SameTile,
    /// Steeper than the rules allow.
    TooSteep,
    /// That track already exists.
    AlreadyBuilt,
    /// Not enough cash.
    CannotAfford,
    /// No such node, segment, station or train.
    NoSuchThing,
    /// Belongs to another company.
    NotOwner,
    /// Something is already there.
    TileTaken,
    /// A train is in the way.
    Busy,
    /// Too short for that.
    TooShort,
    /// Too many wagons for the locomotive, or none.
    BadConsist,
    /// Orders are empty, too short or refer to a station the company does not own.
    BadOrders,
    /// A number out of range.
    BadAmount,
    /// Already installed or already that size.
    AlreadyDone,
    /// The engine is too heavy for the rail on the way.
    TooHeavy,
}

/// Player or AI actions. Every change to the world other than time passing is one of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Lay track between two tiles.
    BuildTrack {
        /// Start tile.
        from: (i32, i32),
        /// End tile.
        to: (i32, i32),
        /// Track tier index.
        tier: u8,
    },
    /// Replace a stretch with heavier rail.
    RelayTrack {
        /// The segment.
        segment: SegmentId,
        /// The new tier, higher than the old.
        tier: u8,
    },
    /// Pull up a stretch of track, recovering some of the iron.
    RemoveTrack {
        /// The segment.
        segment: SegmentId,
    },
    /// Close and demolish a station no train calls at.
    RemoveStation {
        /// The station.
        station: StationId,
    },
    /// Lay a second track beside a stretch; each then carries one direction only.
    DoubleTrack {
        /// The segment.
        segment: SegmentId,
    },
    /// Restrict running on a stretch to one direction, or lift the restriction.
    SetDirection {
        /// The segment.
        segment: SegmentId,
        /// The end trains run towards, or `None` for both ways.
        toward: Option<NodeId>,
    },
    /// Turn a node into a signal.
    PlaceSignal {
        /// The node.
        node: NodeId,
    },
    /// Split a segment in thirds and lay a passing siding beside the middle third.
    BuildSiding {
        /// The segment.
        segment: SegmentId,
    },
    /// Build a station at a tile.
    BuildStation {
        /// The tile.
        tile: (i32, i32),
        /// Station class index.
        class: u8,
    },
    /// Replace a station with a bigger one.
    UpgradeStation {
        /// The station.
        station: StationId,
        /// New class index.
        class: u8,
    },
    /// Buy a train at a station.
    BuyTrain {
        /// Where it starts.
        station: StationId,
        /// Locomotive type.
        loco: LocoId,
        /// Wagons, in order.
        wagons: Vec<WagonClass>,
    },
    /// Give a train its schedule.
    SetOrders {
        /// The train.
        train: TrainId,
        /// The stops.
        orders: Vec<Order>,
    },
    /// Fit an upgrade.
    UpgradeTrain {
        /// The train.
        train: TrainId,
        /// The upgrade.
        upgrade: UpgradeId,
    },
    /// Change what a train is made up of. Wagons of a kind it already has stay, with their loads.
    Reform {
        /// The train.
        train: TrainId,
        /// Wagons, in order.
        wagons: Vec<WagonClass>,
    },
    /// Sell a train for half its price.
    SellTrain {
        /// The train.
        train: TrainId,
    },
    /// Borrow.
    TakeLoan {
        /// Amount.
        amount: Money,
    },
    /// Repay.
    RepayLoan {
        /// Amount.
        amount: Money,
    },
    /// Set the freight tariff (5 000 to 15 000 basis points).
    SetTariff {
        /// Tariff.
        bp: i64,
    },
}

/// What a train does at a stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadMode {
    /// Load what is there and go.
    IfAvailable,
    /// Wait until every wagon is full (up to a week).
    WaitFull,
    /// Wait at least this many ticks.
    WaitTicks(u32),
}

/// One stop on a schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    /// Where.
    pub station: StationId,
    /// How long to stay.
    pub mode: LoadMode,
}

/// Things that happened during a tick, for the interface and the AI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A command was refused.
    CommandRejected {
        /// Who sent it.
        company: CompanyId,
        /// Why.
        reason: Reject,
    },
    /// A company's turn has come round.
    TurnDue {
        /// Whose.
        company: CompanyId,
    },
    /// Cargo was delivered and paid for.
    Delivered {
        /// Who was paid.
        company: CompanyId,
        /// Where.
        station: StationId,
        /// What.
        resource: ResourceId,
        /// How much.
        units: u32,
        /// The payment.
        payout: Money,
    },
    /// Two trains met head-on on unsignalled track.
    StandoffStarted {
        /// The block.
        block: BlockId,
        /// The train that goes on.
        priority: TrainId,
        /// The train that gives way.
        shunted: TrainId,
        /// Ticks of delay.
        penalty: u32,
    },
    /// A train broke down.
    TrainBrokeDown {
        /// The train.
        train: TrainId,
        /// Ticks of delay.
        ticks: u32,
    },
    /// A train reached a scheduled stop.
    Arrived {
        /// Which.
        train: TrainId,
        /// Where.
        station: StationId,
    },
    /// An engine could not take its train up a grade and crawls for want of power.
    Stalled {
        /// Which.
        train: TrainId,
    },
    /// A dated headline.
    Milestone {
        /// Year.
        year: u16,
        /// Text.
        title: &'static str,
    },
    /// A new year began.
    NewYear {
        /// The year.
        year: u16,
    },
    /// An industry changed level.
    IndustryLevel {
        /// Which.
        industry: IndustryId,
        /// New level.
        level: u8,
    },
    /// A company went bankrupt.
    Bankrupt {
        /// Which.
        company: CompanyId,
    },
}

/// Elevation and water.
#[derive(Clone, Debug)]
pub struct Terrain {
    /// Width in tiles.
    pub w: i32,
    /// Height in tiles.
    pub h: i32,
    /// Tile edge in metres.
    pub tile_m: i64,
    heights: Vec<i16>,
    water: Vec<bool>,
}

impl Terrain {
    /// Builds terrain from a scenario.
    #[must_use]
    pub fn new(sc: &ScenarioDef) -> Self {
        let n = usize::try_from(sc.width.max(0)).unwrap_or(0)
            * usize::try_from(sc.height.max(0)).unwrap_or(0);
        let mut heights = sc.heights.clone();
        heights.resize(n, 0);
        let mut water = sc.water.clone();
        water.resize(n, false);
        Self {
            w: sc.width,
            h: sc.height,
            tile_m: sc.tile_m,
            heights,
            water,
        }
    }

    /// True if the tile is on the map.
    #[must_use]
    pub const fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }

    fn idx(&self, x: i32, y: i32) -> Option<usize> {
        if !self.in_bounds(x, y) {
            return None;
        }
        usize::try_from(y * self.w + x).ok()
    }

    /// Elevation of a tile in metres (0 off the map).
    #[must_use]
    pub fn height(&self, x: i32, y: i32) -> i64 {
        self.idx(x, y)
            .and_then(|i| self.heights.get(i))
            .map_or(0, |&h| i64::from(h))
    }

    /// True if the tile is water (false off the map).
    #[must_use]
    pub fn is_water(&self, x: i32, y: i32) -> bool {
        self.idx(x, y)
            .and_then(|i| self.water.get(i))
            .copied()
            .unwrap_or(false)
    }
}

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// Corner or junction.
    Plain,
    /// Block boundary needing a reservation to enter.
    Signal,
    /// A station.
    Station(StationId),
}

/// A point on the track network.
#[derive(Clone, Debug)]
pub struct Node {
    /// East, metres.
    pub x_m: i64,
    /// South, metres.
    pub y_m: i64,
    /// Elevation, metres.
    pub elev_m: i64,
    /// Kind.
    pub kind: NodeKind,
}

/// Owner of track and stations that have been pulled up. Their slots stay so that ids never move.
pub const NOBODY: CompanyId = CompanyId::MAX;

/// A stretch of track between two nodes.
#[derive(Clone, Debug)]
pub struct Segment {
    /// One end.
    pub a: NodeId,
    /// The other end.
    pub b: NodeId,
    /// Length in metres.
    pub len_m: i64,
    /// Grade from `a` to `b`, basis points, positive uphill.
    pub grade_bp: i64,
    /// Track tier.
    pub tier: u8,
    /// Built as a passing siding.
    pub siding: bool,
    /// Permitted running: 0 both ways, 1 only from `a` to `b`, -1 only from `b` to `a`.
    pub dir: i8,
    /// Owner.
    pub owner: CompanyId,
    /// Signal block, set by the compiler.
    pub block: BlockId,
}

impl Segment {
    /// True if a train may set out along this segment from the given end.
    #[must_use]
    pub const fn runs_from(&self, node: NodeId) -> bool {
        match self.dir {
            0 => true,
            1 => self.a == node,
            _ => self.b == node,
        }
    }
}

/// Days between a company's turns where its handicap does not say.
pub const TURN_DAYS: u64 = 10;

/// Anything due at a set time. Things due the same minute happen in the order listed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Due {
    /// A works finishes its batch.
    Works(IndustryId),
    /// A train needs attention: it has arrived, finished loading, been repaired and so on.
    Train(TrainId),
    /// The hourly despatch of goods from works to stations.
    Despatch,
    /// The end of a day: towns, breakdowns and accounts.
    Day,
    /// The end of a year.
    Year,
    /// A company's turn to take stock; the computer companies act on it.
    Turn(CompanyId),
}

/// How far along a run of `len_mm` a train is at `now`, taking it to move evenly.
pub(crate) fn along(len_mm: i64, depart: u64, arrive: u64, now: u64) -> i64 {
    let whole = arrive.saturating_sub(depart).max(1);
    let gone = now.saturating_sub(depart).min(whole);
    let part = i128::from(len_mm) * i128::from(gone) / i128::from(whole);
    i64::try_from(part).unwrap_or(len_mm)
}

/// Cargo of one kind from one origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Batch {
    /// What.
    pub res: ResourceId,
    /// How many units.
    pub units: u32,
    /// Where it was loaded.
    pub origin: StationId,
    /// Tick it was produced.
    pub born: u64,
    /// Tick it was put aboard a train; of no meaning while it waits.
    pub boarded: u64,
}

/// A station.
#[derive(Clone, Debug)]
pub struct Station {
    /// Name.
    pub name: String,
    /// The node it sits on.
    pub node: NodeId,
    /// Tile column.
    pub tx: i32,
    /// Tile row.
    pub ty: i32,
    /// Owner.
    pub owner: CompanyId,
    /// Class index.
    pub class: u8,
    /// Cargo waiting, oldest first.
    pub warehouse: Vec<Batch>,
    /// Trains docked now.
    pub docked: Vec<TrainId>,
    /// Industries within reach.
    pub industries: Vec<IndustryId>,
    /// Cities within reach.
    pub cities: Vec<CityId>,
    /// Recent visits, decays daily (feeds the service score).
    pub visits: i64,
}

/// What an industry is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndState {
    /// Waiting for inputs.
    Starved,
    /// Working; tick the batch is finished.
    Producing(u64),
    /// Output buffer is full.
    OutputBlocked,
}

/// An industry on the map.
#[derive(Clone, Debug)]
pub struct Industry {
    /// Kind index.
    pub kind: u16,
    /// Name.
    pub name: &'static str,
    /// Tile column.
    pub tx: i32,
    /// Tile row.
    pub ty: i32,
    /// Level, from 1.
    pub level: u8,
    /// Input stock, parallel to the recipe inputs.
    pub input: Vec<u32>,
    /// Output stock, parallel to the recipe outputs.
    pub output: Vec<u32>,
    /// State.
    pub state: IndState,
    /// Stations in reach.
    pub stations: Vec<StationId>,
    /// Services (pickups and deliveries) this year.
    pub served: u32,
    /// Consecutive years without service.
    pub idle_years: u8,
    /// Output produced over all time.
    pub produced_total: u64,
}

/// A city.
#[derive(Clone, Debug)]
pub struct City {
    /// Name.
    pub name: &'static str,
    /// Tile column.
    pub tx: i32,
    /// Tile row.
    pub ty: i32,
    /// Population.
    pub pop: i64,
    /// Recent deliveries per resource (saturation), decays daily.
    pub saturation: Vec<(ResourceId, i64)>,
    /// Services this year.
    pub served: u32,
    /// Stations in reach.
    pub stations: Vec<StationId>,
}

/// A company.
#[derive(Clone, Debug)]
pub struct Company {
    /// Name.
    pub name: &'static str,
    /// True if the AI plays it.
    pub is_ai: bool,
    /// AI personality.
    pub profile: u8,
    /// Cash.
    pub cash: Money,
    /// Debt.
    pub loan: Money,
    /// Freight tariff, basis points.
    pub tariff_bp: i64,
    /// Gone bust.
    pub bankrupt: bool,
    /// Consecutive days below zero.
    pub negative_days: u32,
    /// Income this year.
    pub income_year: Money,
    /// Spending this year.
    pub spend_year: Money,
    /// Income last year.
    pub income_last: Money,
    /// Spending last year.
    pub spend_last: Money,
    /// Terms it trades on.
    pub handicap: Handicap,
}

/// A loaded wagon.
#[derive(Clone, Debug)]
pub struct Wagon {
    /// Class.
    pub class: WagonClass,
    /// Cargo, all one resource.
    pub cargo: Vec<Batch>,
}

impl Wagon {
    /// Units aboard.
    #[must_use]
    pub fn units(&self) -> u32 {
        self.cargo.iter().map(|b| b.units).sum()
    }
}

/// Where a train is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loc {
    /// Standing at a node.
    AtNode(NodeId),
    /// Running on a segment. The run is worked out when the train sets off, so its place at any
    /// moment follows from the two times.
    OnSegment {
        /// The segment.
        seg: SegmentId,
        /// Travelling from `a` to `b`.
        forward: bool,
        /// Tick it set off (later than now while it is delayed).
        depart: u64,
        /// Tick it reaches the far end.
        arrive: u64,
    },
}

/// What a train is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainState {
    /// Under way.
    Moving,
    /// Held at a signal.
    WaitingSignal,
    /// Held outside a full station.
    WaitingPlatform,
    /// At a platform.
    Loading {
        /// Tick it drew in.
        since: u64,
        /// Tick goods were last moved.
        worked: u64,
    },
    /// Head-on delay.
    Standoff {
        /// Tick the delay ends.
        until: u64,
        /// Goes on afterwards.
        priority: bool,
    },
    /// Set back and waiting for the line to clear.
    Yielding,
    /// Broken down.
    BrokenDown {
        /// Tick repairs finish.
        until: u64,
    },
    /// No orders or no route.
    Idle,
}

/// A train.
#[derive(Clone, Debug)]
pub struct Train {
    /// Owner.
    pub owner: CompanyId,
    /// Locomotive type.
    pub loco: LocoId,
    /// Upgrades fitted, as a bit set.
    pub upgrades: u32,
    /// Wagons.
    pub wagons: Vec<Wagon>,
    /// Schedule.
    pub orders: Vec<Order>,
    /// Current stop.
    pub order_idx: usize,
    /// State.
    pub state: TrainState,
    /// Position.
    pub loc: Loc,
    /// Remaining nodes on the way to the current stop.
    pub path: Vec<NodeId>,
    /// Speed, mm/s.
    pub v_mms: i64,
    /// Fuel left, megajoules of work.
    pub fuel_mj: i64,
    /// Tick it was first held where it stands, or 0.
    pub waiting_since: u64,
    /// Tick it next needs attention.
    pub wake: u64,
    /// Revenue earned.
    pub earned: Money,
    /// Part of a unit loaded so far, basis points.
    pub progress: i64,
}

/// All mutable simulation state.
#[derive(Clone, Debug)]
pub struct World {
    /// Ticks since the start.
    pub tick: u64,
    /// First year.
    pub start_year: u16,
    /// Map.
    pub terrain: Terrain,
    /// Nodes.
    pub nodes: Vec<Node>,
    /// Segments at each node.
    pub node_adj: Vec<Vec<SegmentId>>,
    /// Node created for a tile.
    pub node_by_tile: BTreeMap<(i32, i32), NodeId>,
    /// Segments.
    pub segments: Vec<Segment>,
    /// Stations.
    pub stations: Vec<Station>,
    /// Industries.
    pub industries: Vec<Industry>,
    /// Cities.
    pub cities: Vec<City>,
    /// Companies.
    pub companies: Vec<Company>,
    /// Trains.
    pub trains: BTreeMap<TrainId, Train>,
    /// Next train id.
    pub next_train: TrainId,
    /// Trains on each segment.
    pub on_seg: Vec<Vec<TrainId>>,
    /// Trains in each block.
    pub block_count: Vec<u32>,
    /// Blocks that have a signal somewhere on them.
    pub block_signalled: Vec<bool>,
    /// Head-on meets per segment since the start.
    pub congestion: BTreeMap<SegmentId, u32>,
    /// The event queue: everything that is going to happen, soonest first.
    pub queue: BTreeSet<(u64, Due)>,
    /// Trains held at a signal or a full station, to be woken when something clears.
    pub blocked: BTreeSet<TrainId>,
}

/// A train as a front end draws it.
#[derive(Clone, Debug)]
pub struct TrainView {
    /// Id.
    pub id: TrainId,
    /// Owner.
    pub owner: CompanyId,
    /// East, metres.
    pub x_m: i64,
    /// South, metres.
    pub y_m: i64,
    /// Speed, mm/s.
    pub v_mms: i64,
    /// State.
    pub state: TrainState,
    /// Units carried.
    pub load: u32,
}

/// Read-only summary for front ends.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// Tick.
    pub tick: u64,
    /// Calendar year.
    pub year: u16,
    /// Day of the year, from 0.
    pub day: u16,
    /// Trains.
    pub trains: Vec<TrainView>,
}

/// The game: definitions, world, random streams and pending events.
#[derive(Clone, Debug)]
pub struct Game {
    pub(crate) defs: Definitions,
    pub(crate) w: World,
    pub(crate) rng: Rng,
    pub(crate) events: Vec<Event>,
    pub(crate) region: Regions,
    pub(crate) milestones: Vec<(u16, &'static str)>,
    pub(crate) end_year: u16,
    pub(crate) seed: u64,
    pub(crate) log: Vec<LogEntry>,
}

impl Game {
    /// Starts a game.
    #[must_use]
    pub fn new(defs: Definitions, sc: &ScenarioDef, seed: u64) -> Self {
        let terrain = Terrain::new(sc);
        let cities = sc
            .cities
            .iter()
            .map(|c| City {
                name: c.name,
                tx: c.x,
                ty: c.y,
                pop: c.pop,
                saturation: Vec::new(),
                served: 0,
                stations: Vec::new(),
            })
            .collect();
        let industries = sc
            .industries
            .iter()
            .map(|i| {
                let def = defs.industries.get(usize::from(i.kind));
                let (ni, no) = def.map_or((0, 0), |d| (d.inputs.len(), d.outputs.len()));
                Industry {
                    kind: i.kind,
                    name: i.name,
                    tx: i.x,
                    ty: i.y,
                    level: 1,
                    input: alloc::vec![0; ni],
                    output: alloc::vec![0; no],
                    state: IndState::Starved,
                    stations: Vec::new(),
                    served: 0,
                    idle_years: 0,
                    produced_total: 0,
                }
            })
            .collect();
        let companies = sc
            .companies
            .iter()
            .map(|c| Company {
                name: c.name,
                is_ai: c.is_ai,
                profile: c.profile,
                cash: c.cash,
                loan: 0,
                tariff_bp: 10_000,
                bankrupt: false,
                negative_days: 0,
                income_year: 0,
                spend_year: 0,
                income_last: 0,
                spend_last: 0,
                handicap: c.handicap,
            })
            .collect();
        let w = World {
            tick: 0,
            start_year: sc.start_year,
            terrain,
            nodes: Vec::new(),
            node_adj: Vec::new(),
            node_by_tile: BTreeMap::new(),
            segments: Vec::new(),
            stations: Vec::new(),
            industries,
            cities,
            companies,
            trains: BTreeMap::new(),
            next_train: 1,
            on_seg: Vec::new(),
            block_count: Vec::new(),
            block_signalled: Vec::new(),
            congestion: BTreeMap::new(),
            queue: BTreeSet::new(),
            blocked: BTreeSet::new(),
        };
        let mut game = Self {
            defs,
            w,
            rng: Rng::new(seed),
            events: Vec::new(),
            region: sc.region,
            milestones: sc.milestones.iter().map(|m| (m.year, m.title)).collect(),
            end_year: sc.end_year,
            seed,
            log: Vec::new(),
        };
        game.schedule_calendar();
        game.poke_works();
        game
    }

    /// The definitions.
    #[must_use]
    pub const fn defs(&self) -> &Definitions {
        &self.defs
    }

    /// The world, read-only.
    #[must_use]
    pub const fn world(&self) -> &World {
        &self.w
    }

    /// The scenario's region.
    #[must_use]
    pub const fn region(&self) -> Regions {
        self.region
    }

    /// Last year of the scenario.
    #[must_use]
    pub const fn end_year(&self) -> u16 {
        self.end_year
    }

    /// Current calendar year.
    #[must_use]
    pub fn year(&self) -> u16 {
        let years = u16::try_from(self.w.tick / TICKS_PER_YEAR).unwrap_or(u16::MAX);
        self.w.start_year.saturating_add(years)
    }

    /// Day of the year, from 0.
    #[must_use]
    pub fn day_of_year(&self) -> u16 {
        u16::try_from(self.w.tick % TICKS_PER_YEAR / TICKS_PER_DAY).unwrap_or(0)
    }

    /// A read-only summary for front ends.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let trains = self
            .w
            .trains
            .iter()
            .map(|(&id, t)| {
                let (x_m, y_m) = self.train_xy(t);
                TrainView {
                    id,
                    owner: t.owner,
                    x_m,
                    y_m,
                    v_mms: t.v_mms,
                    state: t.state,
                    load: t.wagons.iter().map(Wagon::units).sum(),
                }
            })
            .collect();
        Snapshot {
            tick: self.w.tick,
            year: self.year(),
            day: self.day_of_year(),
            trains,
        }
    }

    /// Map position of a train in metres.
    #[must_use]
    pub fn train_xy(&self, t: &Train) -> (i64, i64) {
        match t.loc {
            Loc::AtNode(n) => self
                .w
                .nodes
                .get(n as usize)
                .map_or((0, 0), |n| (n.x_m, n.y_m)),
            Loc::OnSegment {
                seg,
                forward,
                depart,
                arrive,
            } => {
                let Some(s) = self.w.segments.get(seg as usize) else {
                    return (0, 0);
                };
                let (from, to) = if forward { (s.a, s.b) } else { (s.b, s.a) };
                let (Some(f), Some(g)) = (
                    self.w.nodes.get(from as usize),
                    self.w.nodes.get(to as usize),
                ) else {
                    return (0, 0);
                };
                let len_mm = (s.len_m * 1000).max(1);
                let p = along(len_mm, depart, arrive, self.w.tick);
                (
                    f.x_m + (g.x_m - f.x_m) * p / len_mm,
                    f.y_m + (g.y_m - f.y_m) * p / len_mm,
                )
            }
        }
    }

    /// Hash of the whole simulation state, for determinism checks.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut h = Hasher::default();
        h.write_u64(self.w.tick);
        h.write_u64(self.rng.clone().next_u64());
        for c in &self.w.companies {
            h.write_i64(c.cash);
            h.write_i64(c.loan);
            h.write_i64(c.income_year);
            h.write_i64(c.tariff_bp);
            h.write_u64(u64::from(c.bankrupt));
        }
        for s in &self.w.segments {
            h.write_u64(u64::from(s.a));
            h.write_u64(u64::from(s.b));
            h.write_i64(s.len_m);
            h.write_u64(u64::from(s.block));
            h.write_u64(u64::from(s.tier));
            h.write_u64(u64::from(s.owner));
            h.write_i64(i64::from(s.dir));
        }
        for s in &self.w.stations {
            h.write_u64(u64::from(s.class));
            for b in &s.warehouse {
                h.write_u64(u64::from(b.res));
                h.write_u64(u64::from(b.units));
            }
        }
        for i in &self.w.industries {
            h.write_u64(u64::from(i.level));
            for &v in i.input.iter().chain(i.output.iter()) {
                h.write_u64(u64::from(v));
            }
        }
        for c in &self.w.cities {
            h.write_i64(c.pop);
        }
        for (id, t) in &self.w.trains {
            h.write_u64(u64::from(*id));
            h.write_i64(t.v_mms);
            h.write_i64(t.fuel_mj);
            h.write_i64(t.earned);
            h.write_i64(t.progress);
            match t.loc {
                Loc::AtNode(n) => h.write_u64(u64::from(n)),
                Loc::OnSegment {
                    seg,
                    forward,
                    depart,
                    arrive,
                } => {
                    h.write_u64(u64::from(seg) + (1 << 40));
                    h.write_u64(u64::from(forward));
                    h.write_u64(depart);
                    h.write_u64(arrive);
                }
            }
            for w in &t.wagons {
                h.write_u64(u64::from(w.units()));
            }
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{CompanyInit, Definitions, Rules};

    fn empty_game() -> Game {
        let rules = Rules {
            c_roll_n_per_t: 0,
            c_air_x100: 0,
            downhill_cap_mms: 0,
            downhill_grade_bp: 0,
            crawl_mms: 0,
            fuel_price_per_gj: 0,
            standoff_base: 0,
            standoff_tonnes_per_tick: 1,
            deadlock_ticks: 0,
            max_grade_bp: 0,
            bridge_bp: 0,
            tunnel_bp: 0,
            earthwork_div: 1,
            max_loan: 0,
            loan_rate_bp: 0,
            max_bridge_m: 0,
            signal_cost: 0,
            bankrupt_days: 0,
            pax_per_100k: 0,
            mail_per_100k: 0,
        };
        let defs = Definitions {
            resources: Vec::new(),
            wagons: Vec::new(),
            industries: Vec::new(),
            station_classes: Vec::new(),
            tiers: Vec::new(),
            locos: Vec::new(),
            upgrades: Vec::new(),
            rules,
        };
        let sc = ScenarioDef {
            name: "empty",
            region: Regions::BOTH,
            start_year: 1830,
            end_year: 1960,
            tile_m: 1_000,
            width: 2,
            height: 1,
            heights: Vec::new(),
            water: Vec::new(),
            cities: Vec::new(),
            industries: Vec::new(),
            companies: alloc::vec![CompanyInit {
                name: "a",
                is_ai: false,
                profile: 0,
                cash: 0,
                handicap: Handicap::NONE,
            }],
            milestones: Vec::new(),
        };
        Game::new(defs, &sc, 0)
    }

    #[test]
    fn trains_are_placed_along_their_segment_and_change_the_hash() {
        let mut g = empty_game();
        for x_m in [0, 1_000] {
            g.w.nodes.push(Node {
                x_m,
                y_m: 0,
                elev_m: 0,
                kind: NodeKind::Plain,
            });
        }
        g.w.segments.push(Segment {
            a: 0,
            b: 1,
            len_m: 1_000,
            grade_bp: 0,
            tier: 0,
            dir: 0,
            siding: false,
            owner: 0,
            block: 0,
        });
        let empty = g.state_hash();
        let batch = Batch {
            boarded: 0,
            res: 0,
            units: 3,
            origin: 0,
            born: 0,
        };
        let train = Train {
            owner: 0,
            loco: 0,
            upgrades: 0,
            wagons: alloc::vec![Wagon {
                class: WagonClass::Box,
                cargo: alloc::vec![batch]
            }],
            orders: Vec::new(),
            order_idx: 0,
            state: TrainState::Idle,
            loc: Loc::OnSegment {
                seg: 0,
                forward: false,
                depart: 0,
                arrive: 4,
            },
            path: Vec::new(),
            v_mms: 5,
            fuel_mj: 6,
            waiting_since: 0,
            wake: 0,
            earned: 7,
            progress: 0,
        };
        g.w.trains.insert(1, train);
        // A quarter of the run is done.
        g.w.tick = 1;
        let view = g.snapshot().trains.remove(0);
        assert_eq!((view.x_m, view.y_m, view.load), (750, 0, 3));
        assert_ne!(g.state_hash(), empty);
        let moving = g.state_hash();
        if let Some(t) = g.w.trains.get_mut(&1) {
            t.loc = Loc::AtNode(1);
        }
        assert_ne!(g.state_hash(), moving);
        g.w.stations.push(Station {
            name: String::from("s"),
            node: 0,
            tx: 0,
            ty: 0,
            owner: 0,
            class: 0,
            warehouse: alloc::vec![batch],
            docked: Vec::new(),
            industries: Vec::new(),
            cities: Vec::new(),
            visits: 0,
        });
        g.w.cities.push(City {
            name: "c",
            tx: 0,
            ty: 0,
            pop: 1,
            saturation: Vec::new(),
            served: 0,
            stations: Vec::new(),
        });
        assert_ne!(g.state_hash(), moving);
    }
}
