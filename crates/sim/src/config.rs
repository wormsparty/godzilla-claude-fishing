use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

use crate::{CreatureConfig, HavocConfig, RiposteConfig, Species, StoryConfig};

/// Tunable rules, read from `assets/config/sim.ron` and stored in replays.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimConfig {
    pub player: PlayerConfig,
    pub boat: BoatConfig,
    pub sea: SeaConfig,
    pub fishing: FishingConfig,
    pub creature: CreatureConfig,
    pub story: StoryConfig,
    pub havoc: HavocConfig,
    pub riposte: RiposteConfig,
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
pub struct FishingConfig {
    /// Time to reach full power, in seconds.
    pub charge_seconds: f32,
    /// Shortest and longest casts, in metres.
    pub cast: (f32, f32),
    /// Length of line that can be out, in metres.
    pub line_max: f32,
    /// Shortest and longest waits for a fish, in seconds.
    pub wait: (f32, f32),
    /// Seconds saved by a well-timed pull on the bait.
    pub tug_gain: f32,
    /// Time to strike once the float is under, in seconds.
    pub bite_window: f32,
    /// Seconds without a move to reach complete tranquillity.
    pub calm_seconds: f32,
    /// m/s
    pub reel_speed: f32,
    /// Tension added by reeling in. The line breaks above 1.
    pub reel_tension: f32,
    /// How long the line holds above its limit, in seconds.
    pub break_seconds: f32,
    /// Below this tension, the hook comes loose.
    pub slack_tension: f32,
    pub slack_seconds: f32,
    /// Strength of the first fish of a game, as a share of the usual one: time to learn.
    pub ease: Vec<f32>,
    /// How long a catch is shown, in seconds.
    pub show_seconds: f32,
    pub species: Vec<SpeciesConfig>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpeciesConfig {
    pub species: Species,
    /// How common it is, relative to others.
    pub weight: f32,
    /// Smallest and largest, in centimetres.
    pub length: (f32, f32),
    /// Tension it can put on the line.
    pub strength: f32,
    /// Seconds before it tires.
    pub stamina: f32,
    /// Where it lives, in metres under the surface.
    pub depth: (f32, f32),
    /// How much tranquillity attracts it.
    pub calm: f32,
    /// Catches needed before it shows up.
    pub after: u32,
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
