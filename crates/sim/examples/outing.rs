//! Writes a replay for captures: walk down the pier, board, sail out of the bay.
//!
//! cargo run -p sim --example outing -- captures/outing.ron

use bevy_math::Vec2;
use sim::{Act, Buttons, PlayerCommand, ReplayRecorder, Sim, SimConfig, SimSetup};

fn main() {
    let path = std::env::args().nth(1).expect("usage: outing FILE.ron");
    let text = std::fs::read_to_string("assets/config/sim.ron").expect("run from the workspace");
    let config: SimConfig = ron::from_str(&text).expect("sim.ron is valid");
    let setup = SimSetup {
        seed: 1,
        act: Act::Calm,
        players: 1,
        config,
    };
    let mut sim = Sim::new(&setup);
    let mut recorder = ReplayRecorder::new(setup);
    // Seconds, walk or rudder, button, look relative to the body.
    let script = [
        (3.0, Vec2::Y, Buttons::default(), 0.0),
        (4.6, Vec2::Y, Buttons::RUN, 0.0),
        (1.0, Vec2::ZERO, Buttons::default(), -0.6),
        (0.1, Vec2::ZERO, Buttons::INTERACT, -0.6),
        (1.5, Vec2::ZERO, Buttons::default(), 0.0),
        (1.5, Vec2::new(0.6, 0.6), Buttons::default(), 0.0),
        (9.0, Vec2::Y, Buttons::default(), 0.0),
        (3.0, Vec2::new(0.8, 1.0), Buttons::default(), 0.5),
        (20.0, Vec2::Y, Buttons::default(), 0.3),
    ];
    let start = sim.snapshot().players[0].yaw;
    for (seconds, movement, buttons, look) in script {
        for _ in 0..(seconds * 60.0) as u32 {
            let player = sim.snapshot().players[0];
            let heading = if player.aboard.is_some() {
                player.yaw
            } else {
                start
            };
            let command = PlayerCommand {
                movement,
                buttons,
                yaw: heading + look,
                ..Default::default()
            };
            sim.step(&[command]);
            recorder.record(&[command]);
        }
        println!("tick {}: {:?}", sim.tick(), sim.snapshot().players[0]);
    }
    let text = ron::to_string(recorder.replay()).expect("serializable");
    std::fs::write(path, text).expect("writable file");
}
