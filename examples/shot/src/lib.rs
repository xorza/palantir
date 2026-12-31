//! The command line the example apps share: [`Program`] opens one in its window, or plays a script on
//! it with no desktop, its pictures written as PNGs and a report of each step printed, for an agent
//! that checks a change by looking at it. One process a script, so a run never shows a stale build.

mod against;
mod error;
mod folders;
mod mode;
mod program;
mod report;
mod script;
mod shot_name;

pub use crate::program::Program;
