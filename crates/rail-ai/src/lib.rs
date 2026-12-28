//! Computer-run railway companies. They see what a player sees and act only through
//! `Game::submit` (plan 7): open the most profitable new route, keep busy ones supplied with
//! trains, ease congestion with sidings, replace old engines and trim rates against rivals.

mod director;
mod opportunity;
mod upkeep;

pub use director::{Ai, Director, Profile};
pub use opportunity::{Idea, ideas};
