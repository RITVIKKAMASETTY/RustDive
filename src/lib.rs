//! RustDive: an agent that sees the screen and uses the mouse and keyboard to do a task.
//!
//! Everything lives in this library, so the command line and a desktop app can share it.

pub mod agent;
pub mod bench;
pub mod capture;
pub mod executor;
pub mod inference;
pub mod log;
pub mod memory;
pub mod notify;
pub mod perception;
pub mod safety;
pub mod setup;
pub mod voice;
pub mod worker;
