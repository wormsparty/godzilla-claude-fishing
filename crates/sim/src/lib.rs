//! Pure game rules: no rendering, no audio, no clock, no file access.
//!
//! The only way in is [`Sim::step`] with [`PlayerCommand`]s; the only ways out are the returned
//! [`SimEvent`]s and read-only [`Snapshot`]s. Time is a tick number.

mod act;
mod command;
mod config;
mod event;
mod player;
mod replay;
mod rng;
mod world;

pub use act::{Act, ActState};
pub use command::{Buttons, PlayerCommand, PlayerId};
pub use config::{PlayerConfig, SimConfig};
pub use event::SimEvent;
pub use replay::{Replay, ReplayRecorder};
pub use rng::SimRng;
pub use world::{PlayerState, Sim, SimSetup, Snapshot};

/// Simulation steps per second.
pub const TICK_RATE: u32 = 60;
/// Duration of one step, in seconds.
pub const TICK_SECONDS: f32 = 1.0 / TICK_RATE as f32;
