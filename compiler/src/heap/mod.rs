// SPDX-License-Identifier: MPL-2.0
//! The heap of the compiler itself (`README.md`).

mod cache;
mod classes;
mod counting;
mod glibc;
mod pool;
mod region;
mod shared;
#[cfg(test)]
mod tests;

pub use counting::{enable, live, take_peak, Counting};
pub use glibc::{release_free_pages, setup};
