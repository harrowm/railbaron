//! Building with the mouse: a tool is chosen from a menu, the places it needs are clicked one by
//! one, and it ends as the same command line that would have been typed.

use crate::view::Thing;
use rail_core::world::Game;

/// The company the player runs.
pub const ME: u32 = 0;

/// What the next clicks on the map are for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tool {
    /// A line and its stations between two places.
    Line,
    /// A line, stations and a train between two places.
    Service {
        /// What the train carries: goods, and the wagons for each.
        load: Vec<(String, u32)>,
    },
    /// A station at a town or works.
    Station {
        /// Halt, depot or terminal.
        size: String,
    },
    /// Enlarge one of the player's stations.
    Enlarge,
    /// A signal on the track at a point.
    Signal,
    /// A passing loop on the line nearest a point.
    Siding,
    /// A second track between two of the player's stations.
    Double,
    /// One direction for each of two tracks.
    OneWay,
    /// Better rail between two stations.
    Relay {
        /// Iron or steel.
        rail: String,
    },
    /// Pull up the line between two stations.
    DemolishLine,
    /// Close a station.
    DemolishStation,
}

/// What a click on the map led to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The tool wants another click.
    More,
    /// The command is complete.
    Run(String),
    /// The click was no use to this tool, which waits for a better one.
    Wrong(&'static str),
}

/// What kind of thing a tool is pointed at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wants {
    /// A town, works or station.
    Place,
    /// One of the player's stations.
    MyStation,
    /// Any spot on the land.
    Spot,
}

impl Tool {
    const fn wants(&self) -> (Wants, usize) {
        match self {
            Self::Line | Self::Service { .. } => (Wants::Place, 2),
            Self::Station { .. } => (Wants::Place, 1),
            Self::Enlarge | Self::DemolishStation => (Wants::MyStation, 1),
            Self::Signal | Self::Siding => (Wants::Spot, 1),
            Self::Double | Self::OneWay | Self::Relay { .. } | Self::DemolishLine => {
                (Wants::MyStation, 2)
            }
        }
    }

    /// Whether the command acts at once and destroys something, so is worth a second thought.
    #[must_use]
    pub const fn destroys(&self) -> bool {
        matches!(self, Self::DemolishLine | Self::DemolishStation)
    }
}

/// A tool in use and what it has been given so far.
#[derive(Clone, Debug)]
pub struct Building {
    /// The tool.
    pub tool: Tool,
    picks: Vec<String>,
}

/// A list of wagons as typed in one word: `Passengers:3,Mail:1`.
#[must_use]
pub fn load_list(load: &[(String, u32)]) -> String {
    let parts: Vec<String> = load.iter().map(|(g, n)| format!("{g}:{n}")).collect();
    quoted(&parts.join(","))
}

/// The end of a `service` command: one kind of goods and a number, or a list.
#[must_use]
pub fn load_words(load: &[(String, u32)]) -> String {
    match load {
        [(goods, wagons)] => format!("{} {wagons}", quoted(goods)),
        _ => load_list(load),
    }
}

/// A name as typed on the command line.
#[must_use]
pub fn quoted(name: &str) -> String {
    if name.contains(' ') {
        format!("\"{name}\"")
    } else {
        name.to_string()
    }
}

impl Building {
    /// Starts using a tool.
    #[must_use]
    pub const fn new(tool: Tool) -> Self {
        Self {
            tool,
            picks: Vec::new(),
        }
    }

    /// What to tell the player to do next.
    #[must_use]
    pub fn prompt(&self) -> String {
        let (wants, count) = self.tool.wants();
        let what = match wants {
            Wants::Place => "a town, works or station",
            Wants::MyStation => "one of your stations",
            Wants::Spot => "a spot on your line",
        };
        let which = match (count, self.picks.len()) {
            (1, _) => format!("Click {what}."),
            (_, 0) => format!("Click the first: {what}."),
            _ => format!("Now the other end, from {}.", self.picks[0]),
        };
        which + " Esc cancels."
    }

    /// Takes a click: on `thing`, if it was on something, at map position `at`.
    pub fn click(&mut self, game: &Game, thing: Option<Thing>, at: (f32, f32)) -> Step {
        let (wants, count) = self.tool.wants();
        let w = game.world();
        let pick = match wants {
            Wants::Spot => {
                #[allow(clippy::cast_possible_truncation)]
                let tile = (at.0.floor() as i32, at.1.floor() as i32);
                Some(format!("{} {}", tile.0, tile.1))
            }
            Wants::Place => match thing {
                Some(Thing::City(i)) => w.cities.get(i).map(|c| quoted(c.name)),
                Some(Thing::Industry(i)) => w.industries.get(i).map(|n| quoted(n.name)),
                Some(Thing::Station(id)) => w.stations.get(id as usize).map(|s| quoted(&s.name)),
                _ => None,
            },
            Wants::MyStation => match thing {
                Some(Thing::Station(id))
                    if w.stations.get(id as usize).is_some_and(|s| s.owner == ME) =>
                {
                    Some(format!("s{id}"))
                }
                _ => None,
            },
        };
        let Some(pick) = pick else {
            return Step::Wrong(match wants {
                Wants::MyStation => "That is not one of your stations.",
                _ => "Click a town, works or station.",
            });
        };
        if self.picks.last() == Some(&pick) {
            return Step::Wrong("That is the same place; click another.");
        }
        self.picks.push(pick);
        if self.picks.len() < count {
            return Step::More;
        }
        let picks = self.picks.join(" ");
        self.picks.clear();
        Step::Run(match &self.tool {
            Tool::Line => format!("line {picks}"),
            Tool::Service { load } => format!("service {picks} {}", load_words(load)),
            Tool::Station { size } => format!("station {picks} {size}"),
            Tool::Enlarge => format!("enlarge {picks}"),
            Tool::Signal => format!("signal {picks}"),
            Tool::Siding => format!("siding {picks}"),
            Tool::Double => format!("double {picks}"),
            Tool::OneWay => format!("oneway {picks}"),
            Tool::Relay { rail } => format!("relay {rail} {picks}"),
            Tool::DemolishLine => format!("demolish line {picks}"),
            Tool::DemolishStation => format!("demolish station {picks}"),
        })
    }
}
