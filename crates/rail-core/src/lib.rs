//! railbaron engine: a deterministic, integer-only railway management simulation.
//!
//! The engine has no graphics, audio, clock or operating-system dependencies and builds without
//! `std`. A front end (or an AI) changes the world only through [`Game::submit`] and advances it
//! with [`Game::tick`]; it reads the world through [`Game::world`] or [`Game::snapshot`].

#![no_std]
#![deny(clippy::float_arithmetic)]

extern crate alloc;

// Unit tests share the integration tests' world, which names the crate from outside.
#[cfg(test)]
extern crate self as rail_core;
#[cfg(test)]
mod economy_tests;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod testbed;

mod company;
pub mod defs;
pub mod industry;
mod loading;
pub mod num;
pub mod physics;
pub mod pricing;
pub mod replay;
mod running;
pub mod sim;
pub mod station;
pub mod track;
pub mod train;
pub mod world;
