use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

/// Tunable rules, read from `assets/config/sim.ron` and stored in replays.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimConfig {
    pub player: PlayerConfig,
    pub boat: BoatConfig,
    pub sea: SeaConfig,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerConfig {
    /// m/s
    pub walk_speed: f32,
    /// m/s
    pub run_speed: f32,
    /// How fast the velocity reaches the requested one, in 1/s.
    pub acceleration: f32,
    /// How fast the body turns towards its movement, in rad/s.
    pub turn_speed: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoatConfig {
    /// Acceleration at full throttle, in m/s².
    pub thrust: f32,
    /// Share of the thrust available backwards.
    pub reverse: f32,
    /// How fast the engine follows the command, in 1/s.
    pub throttle_rate: f32,
    /// Water resistance along the hull: linear (1/s) and quadratic (1/m) parts.
    pub drag: f32,
    pub drag_squared: f32,
    /// Resistance to sideways slip, in 1/s.
    pub keel: f32,
    /// Turn rate at cruising speed, in rad/s.
    pub turn_rate: f32,
    /// From how far one can board or leave, in metres.
    pub reach: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeaConfig {
    /// At most [`MAX_WAVES`](crate::MAX_WAVES) are used.
    pub waves: Vec<WaveConfig>,
    /// Horizontal share of the motion: 0 gives rounded waves, 1 sharp crests.
    pub choppiness: f32,
    /// Share of the open sea's waves that remains inside the bay.
    pub shelter: f32,
    /// The waves weaken between these two `z` coordinates, in metres.
    pub shelter_outer: f32,
    pub shelter_inner: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveConfig {
    /// Where the wave goes, in degrees from north (-Z) towards east (+X).
    pub heading: f32,
    /// From crest to crest, in metres.
    pub length: f32,
    /// Half of the height from trough to crest, in metres.
    pub amplitude: f32,
}
