//! Static definitions: resources, wagons, industries, stations, track tiers, locomotives, upgrades
//! and the scenario description. These are data, supplied by `rail-data`; the engine never
//! hard-codes a commodity or locomotive.

use crate::num::Money;
use alloc::string::String;
use alloc::vec::Vec;

/// Index into `Definitions::resources`.
pub type ResourceId = u16;
/// Index into `Definitions::industries`.
pub type IndustryTypeId = u16;
/// Index into `Definitions::locos`.
pub type LocoId = u16;
/// Index into `Definitions::upgrades`.
pub type UpgradeId = u8;

/// Bit set of the scenarios something belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Regions(pub u8);

impl Regions {
    /// England only.
    pub const ENGLAND: Self = Self(1);
    /// USA only.
    pub const USA: Self = Self(2);
    /// Both scenarios.
    pub const BOTH: Self = Self(3);

    /// True if the two sets share a region.
    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

/// What kind of good a resource is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// Mined, grown or felled.
    Raw,
    /// Needs another factory before it reaches a city.
    Intermediate,
    /// Ready for a city to consume.
    Finished,
    /// People.
    Passenger,
    /// Letters and parcels.
    Mail,
}

/// The kind of wagon a resource travels in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WagonClass {
    /// Coal, ore, grain, clay.
    OpenHopper,
    /// Timber, steel, machinery.
    Flat,
    /// Cloth, flour, furniture.
    Box,
    /// Sheep and cattle.
    Livestock,
    /// Liquids.
    Tank,
    /// Milk and meat.
    Refrigerated,
    /// People.
    Passenger,
    /// Mail.
    MailVan,
}

impl WagonClass {
    /// All classes, in definition order.
    pub const ALL: [Self; 8] = [
        Self::OpenHopper,
        Self::Flat,
        Self::Box,
        Self::Livestock,
        Self::Tank,
        Self::Refrigerated,
        Self::Passenger,
        Self::MailVan,
    ];

    /// Index of the class in `ALL`.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// A perishable cargo loses value once its age passes `grace_ticks`.
#[derive(Clone, Copy, Debug)]
pub struct Perish {
    /// Ticks before value starts to fall.
    pub grace_ticks: u32,
    /// Ticks over which it falls from 100 % to the floor.
    pub span_ticks: u32,
    /// Lowest value, in basis points.
    pub floor_bp: i64,
}

/// A commodity.
#[derive(Clone, Debug)]
pub struct ResourceDef {
    /// Display name.
    pub name: &'static str,
    /// Category.
    pub category: Category,
    /// Mass of one unit in kg.
    pub unit_mass_kg: i64,
    /// Price per unit per 100 km at the reference distance, before modifiers.
    pub base_price: Money,
    /// Wagon class needed.
    pub wagon: WagonClass,
    /// Loading speed multiplier (10 000 = 1.0).
    pub load_bp: i64,
    /// Decay, if perishable.
    pub perish: Option<Perish>,
    /// First year available.
    pub intro_year: u16,
    /// True if cities consume it.
    pub city_demand: bool,
    /// The least people a town must have to want it.
    pub town_min_pop: i64,
    /// How hearty a town's appetite for it is, against its appetite for passengers.
    pub town_share_bp: i64,
    /// Scenarios where it exists.
    pub regions: Regions,
}

/// A wagon type (one per class in v1).
#[derive(Clone, Debug)]
pub struct WagonDef {
    /// The class served.
    pub class: WagonClass,
    /// Display name.
    pub name: &'static str,
    /// Empty mass in kg.
    pub tare_kg: i64,
    /// Capacity in units.
    pub capacity: u32,
    /// Purchase price.
    pub cost: Money,
}

/// A kind of industry: a farm, mine, mill or factory.
#[derive(Clone, Debug)]
pub struct IndustryDef {
    /// Display name.
    pub name: &'static str,
    /// Units consumed per cycle at level 1.
    pub inputs: Vec<(ResourceId, u32)>,
    /// Units produced per cycle at level 1.
    pub outputs: Vec<(ResourceId, u32)>,
    /// Ticks per cycle.
    pub cycle_ticks: u32,
    /// Year from which it works.
    pub intro_year: u16,
    /// Highest level it can grow to.
    pub max_level: u8,
    /// Buffer size per resource per level.
    pub storage_cap: u32,
    /// Map letter used by the terminal front end.
    pub glyph: char,
}

/// Station sizes.
#[derive(Clone, Debug)]
pub struct StationClassDef {
    /// Display name.
    pub name: &'static str,
    /// Trains that can dock at once.
    pub platforms: u8,
    /// Wagons that fit on a platform before loading slows by half.
    pub platform_wagons: u8,
    /// Units loaded or unloaded per tick before commodity modifiers.
    pub rate: u32,
    /// Warehouse limit per resource.
    pub storage_cap: u32,
    /// Catchment radius in tiles.
    pub radius: i32,
    /// Build (or upgrade-to) price.
    pub cost: Money,
    /// Upkeep per year.
    pub upkeep_year: Money,
    /// First year available.
    pub intro_year: u16,
}

/// A grade of permanent way.
#[derive(Clone, Debug)]
pub struct TierDef {
    /// Display name.
    pub name: &'static str,
    /// Price per km on flat open ground.
    pub cost_per_km: Money,
    /// Maintenance per km per year.
    pub maint_per_km_year: Money,
    /// Speed limit in mm/s.
    pub max_speed_mms: i64,
    /// Heaviest axle the rail will bear, kg.
    pub max_axle_kg: i64,
    /// First year available.
    pub intro_year: u16,
}

/// How a locomotive is powered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Traction {
    /// Coal- or wood-fired steam.
    Steam,
    /// Diesel-electric.
    Diesel,
}

/// A locomotive type.
#[derive(Clone, Debug)]
pub struct LocoDef {
    /// Display name.
    pub name: &'static str,
    /// Wheel arrangement, e.g. "4-4-0".
    pub wheels: &'static str,
    /// Power source.
    pub traction: Traction,
    /// Scenarios where it was built.
    pub regions: Regions,
    /// First year available.
    pub intro_year: u16,
    /// Last year it can be bought.
    pub retire_year: u16,
    /// Mass with tender, kg.
    pub mass_kg: i64,
    /// Heaviest axle, kg: light rail cannot carry heavy engines.
    pub axle_kg: i64,
    /// Starting tractive effort, newtons.
    pub te_n: i64,
    /// Sustained power at the rail, watts.
    pub power_w: i64,
    /// Top speed, mm/s.
    pub max_speed_mms: i64,
    /// Work the fuel store can supply, in megajoules.
    pub fuel_cap_mj: i64,
    /// Purchase price.
    pub cost: Money,
    /// Wages, oil and repairs per day in service.
    pub running_cost_per_day: Money,
    /// Reliability, 0 to 100.
    pub reliability: i64,
    /// Most wagons it may haul.
    pub max_wagons: u8,
}

/// A retrofit.
#[derive(Clone, Debug)]
pub struct UpgradeDef {
    /// Display name.
    pub name: &'static str,
    /// First year available.
    pub intro_year: u16,
    /// Scenarios where it is offered.
    pub regions: Regions,
    /// Only steam locomotives can take it.
    pub steam_only: bool,
    /// Price.
    pub cost: Money,
    /// Power multiplier in basis points (10 000 = none).
    pub power_bp: i64,
    /// Fuel use multiplier.
    pub fuel_bp: i64,
    /// Air drag multiplier.
    pub drag_bp: i64,
    /// Rolling resistance multiplier.
    pub roll_bp: i64,
    /// Added reliability points.
    pub reliability_add: i64,
    /// Continuous brakes: lifts the downhill speed cap.
    pub brakes: bool,
}

/// Tunable rules shared by all scenarios.
#[derive(Clone, Debug)]
pub struct Rules {
    /// Rolling resistance, newtons per tonne.
    pub c_roll_n_per_t: i64,
    /// Air drag, newtons per wagon at 1 m/s squared, times 100.
    pub c_air_x100: i64,
    /// Downhill speed cap without continuous brakes, mm/s.
    pub downhill_cap_mms: i64,
    /// Grade (bp) from which the downhill cap applies.
    pub downhill_grade_bp: i64,
    /// Crawl speed when the fuel is gone, mm/s.
    pub crawl_mms: i64,
    /// Fuel price per gigajoule of work.
    pub fuel_price_per_gj: Money,
    /// Base standoff time in ticks.
    pub standoff_base: u32,
    /// Extra standoff tick per this many tonnes of the lighter train.
    pub standoff_tonnes_per_tick: i64,
    /// Ticks waiting at a signal before the deadlock watchdog lets a train in.
    pub deadlock_ticks: u32,
    /// Steepest grade a track may be built at, basis points.
    pub max_grade_bp: i64,
    /// Bridge cost multiplier for water crossings, basis points.
    pub bridge_bp: i64,
    /// Price of bored track as a share of open line, basis points; 0 forbids tunnels.
    pub tunnel_bp: i64,
    /// Earthwork: metres of ascent per this many pence per km of tier cost, divisor.
    pub earthwork_div: i64,
    /// Most a company may borrow.
    pub max_loan: Money,
    /// Yearly interest on loans, basis points.
    pub loan_rate_bp: i64,
    /// Longest unbroken stretch of water that can be bridged, metres.
    pub max_bridge_m: i64,
    /// Price of a signal.
    pub signal_cost: Money,
    /// Days of negative cash before bankruptcy.
    pub bankrupt_days: u32,
    /// Passengers a town sends out each day per 100 000 inhabitants.
    pub pax_per_100k: i64,
    /// Mail per 100 000 inhabitants per day.
    pub mail_per_100k: i64,
}

/// Every definition the engine needs.
#[derive(Clone, Debug)]
pub struct Definitions {
    /// Commodities.
    pub resources: Vec<ResourceDef>,
    /// One wagon per class, in `WagonClass::ALL` order.
    pub wagons: Vec<WagonDef>,
    /// Industry kinds.
    pub industries: Vec<IndustryDef>,
    /// Station sizes, smallest first.
    pub station_classes: Vec<StationClassDef>,
    /// Track grades, cheapest first.
    pub tiers: Vec<TierDef>,
    /// Locomotives.
    pub locos: Vec<LocoDef>,
    /// Upgrades.
    pub upgrades: Vec<UpgradeDef>,
    /// Rules.
    pub rules: Rules,
}

impl Definitions {
    /// Checks internal consistency and returns a message for each problem found.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        let nres = self.resources.len();
        for (i, ind) in self.industries.iter().enumerate() {
            for &(r, n) in ind.inputs.iter().chain(ind.outputs.iter()) {
                if usize::from(r) >= nres {
                    errs.push(alloc::format!(
                        "industry {} refers to unknown resource {r}",
                        ind.name
                    ));
                }
                if n == 0 {
                    errs.push(alloc::format!("industry {} has a zero quantity", ind.name));
                }
            }
            if ind.outputs.is_empty() {
                errs.push(alloc::format!("industry #{i} {} has no output", ind.name));
            }
            if ind.cycle_ticks == 0 || ind.max_level == 0 {
                errs.push(alloc::format!(
                    "industry {} has a zero cycle or max level",
                    ind.name
                ));
            }
        }
        if self.wagons.len() != WagonClass::ALL.len() {
            errs.push(alloc::format!(
                "expected {} wagon defs",
                WagonClass::ALL.len()
            ));
        }
        for (w, c) in self.wagons.iter().zip(WagonClass::ALL) {
            if w.class != c {
                errs.push(alloc::format!("wagon {} is out of order", w.name));
            }
        }
        for l in &self.locos {
            if l.retire_year < l.intro_year {
                errs.push(alloc::format!(
                    "loco {} retires before it is introduced",
                    l.name
                ));
            }
            if l.mass_kg <= 0 || l.te_n <= 0 || l.power_w <= 0 || l.max_speed_mms <= 0 {
                errs.push(alloc::format!("loco {} has a non-positive figure", l.name));
            }
        }
        if self.station_classes.is_empty() || self.tiers.is_empty() {
            errs.push(String::from("no station classes or track tiers"));
        }
        errs
    }
}

/// A city placed on the map.
#[derive(Clone, Debug)]
pub struct CityInit {
    /// Name.
    pub name: &'static str,
    /// Tile column.
    pub x: i32,
    /// Tile row.
    pub y: i32,
    /// Population.
    pub pop: i64,
}

/// An industry placed on the map.
#[derive(Clone, Debug)]
pub struct IndustryInit {
    /// Kind.
    pub kind: IndustryTypeId,
    /// Name.
    pub name: &'static str,
    /// Tile column.
    pub x: i32,
    /// Tile row.
    pub y: i32,
}

/// How hard the game is on one company. All but the pace are basis points of the standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handicap {
    /// Takings from carriage.
    pub income_bp: i64,
    /// Upkeep and running costs.
    pub cost_bp: i64,
    /// Interest on debt.
    pub interest_bp: i64,
    /// Borrowing limit.
    pub credit_bp: i64,
    /// Days between a computer company's decisions; 0 leaves it to the player of the computer.
    pub think_days: u16,
}

impl Handicap {
    /// The standard terms.
    pub const NONE: Self = Self {
        income_bp: 10_000,
        cost_bp: 10_000,
        interest_bp: 10_000,
        credit_bp: 10_000,
        think_days: 0,
    };
}

/// A company at the start of a scenario.
#[derive(Clone, Debug)]
pub struct CompanyInit {
    /// Name.
    pub name: &'static str,
    /// True if the AI plays it.
    pub is_ai: bool,
    /// AI personality index.
    pub profile: u8,
    /// Starting cash.
    pub cash: Money,
    /// Terms it trades on.
    pub handicap: Handicap,
}

/// A dated headline.
#[derive(Clone, Debug)]
pub struct Milestone {
    /// Year it happens.
    pub year: u16,
    /// Text.
    pub title: &'static str,
}

/// A scenario: map, places, companies and dates.
#[derive(Clone, Debug)]
pub struct ScenarioDef {
    /// Name.
    pub name: &'static str,
    /// Region for availability checks.
    pub region: Regions,
    /// First year.
    pub start_year: u16,
    /// Last year.
    pub end_year: u16,
    /// Tile edge in metres.
    pub tile_m: i64,
    /// Width in tiles.
    pub width: i32,
    /// Height in tiles.
    pub height: i32,
    /// Elevation in metres, row-major.
    pub heights: Vec<i16>,
    /// Water, row-major.
    pub water: Vec<bool>,
    /// Cities.
    pub cities: Vec<CityInit>,
    /// Industries.
    pub industries: Vec<IndustryInit>,
    /// Companies; the first is the human's.
    pub companies: Vec<CompanyInit>,
    /// Dated headlines.
    pub milestones: Vec<Milestone>,
}
