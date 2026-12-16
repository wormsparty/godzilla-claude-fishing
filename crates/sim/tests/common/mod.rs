#![allow(dead_code)]

use bevy_math::{Vec2, Vec3};
use sim::{Act, PlayerCommand, SimConfig, SimSetup};

/// A game with the shipped configuration.
pub fn setup(players: u8) -> SimSetup {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/config/sim.ron");
    let config: SimConfig = ron::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    SimSetup {
        seed: 42,
        act: Act::Calm,
        players,
        config,
    }
}

pub fn flat(position: Vec3) -> Vec2 {
    Vec2::new(position.x, position.z)
}

/// Looks and walks towards a place.
pub fn towards(from: Vec3, to: Vec2) -> PlayerCommand {
    let d = to - flat(from);
    PlayerCommand {
        movement: Vec2::Y,
        yaw: f32::atan2(-d.x, -d.y),
        ..Default::default()
    }
}
