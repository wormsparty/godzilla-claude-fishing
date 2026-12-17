//! Pure game rules: no rendering, no audio, no clock, no file access.
//!
//! The only way in is [`Sim::step`] with [`PlayerCommand`]s; the only ways out are the returned
//! [`SimEvent`]s and read-only [`Snapshot`]s. Time is a tick number.

mod act;
pub mod bay;
mod boat;
mod command;
mod config;
mod creature;
mod event;
mod fishing;
pub mod havoc;
mod player;
mod replay;
pub mod riposte;
mod rng;
mod sea;
mod story;
mod world;

pub use act::{Act, ActState};
pub use bay::Bay;
pub use boat::{BoatId, SEATS};
pub use command::{Buttons, PlayerCommand, PlayerId};
pub use config::{
    BoatConfig, FishingConfig, PlayerConfig, SeaConfig, SimConfig, SpeciesConfig, WaveConfig,
};
pub use creature::{BPM, Creature, CreatureConfig, Foot, Lance, Mood, Rake, STANCE};
pub use event::SimEvent;
pub use fishing::{Catch, Fight, Lure, Rod, Shoal, Species, aim};
pub use havoc::{Building, Cause, Chunk, Havoc, HavocConfig, Phase};
pub use player::{Aboard, Offer, STATIONS};
pub use replay::{Replay, ReplayRecorder};
pub use riposte::{Cable, Riposte, RiposteConfig, Winch};
pub use rng::SimRng;
pub use sea::{MAX_SHOCKS, MAX_WAVES, SeaFrame, SeaState, Shock};
pub use story::{Glow, Story, StoryConfig, glow};
pub use world::{BoatState, PlayerState, Sim, SimSetup, Snapshot};

/// Simulation steps per second.
pub const TICK_RATE: u32 = 60;
/// Duration of one step, in seconds.
pub const TICK_SECONDS: f32 = 1.0 / TICK_RATE as f32;
