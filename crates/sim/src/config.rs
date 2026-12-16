use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

/// Tunable rules, read from `assets/config/sim.ron` and stored in replays.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimConfig {
    pub player: PlayerConfig,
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
    /// Half side of the walkable square, in metres. Replaced by the bay's terrain in M2.
    pub area_half_extent: f32,
}
