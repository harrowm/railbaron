//! railbaron engine: a deterministic, integer-only railway management simulation.
//!
//! The engine has no graphics, audio, clock or operating-system dependencies and builds without
//! `std`. A front end (or an AI) changes the world only through [`Game::submit`] and advances it
//! with [`Game::tick`]; it reads the world through [`Game::world`] or [`Game::snapshot`].

#![no_std]
#![deny(clippy::float_arithmetic)]

extern crate alloc;

mod company;
pub mod defs;
pub mod num;
pub mod replay;
pub mod sim;
pub mod world;
