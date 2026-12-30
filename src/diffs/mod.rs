//! What changed between two states of the code: commits, runs of them and branches.

pub mod branch;
mod cache;
pub mod changed;
pub mod commits;
#[cfg(test)]
mod fixture;
pub mod patch;
pub mod ranges;
mod trim;
