//! Writes a replay of the fourth act, from the pier to the lighthouse, for captures.
//! Prints the tick and the place of what happens.
//!
//! cargo run -p sim --example flight -- captures/flight.ron [quay|town|boat] [SEED]

use sim::{Act, Buttons, Mood, PlayerCommand, ReplayRecorder, Sim, SimEvent};

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/common/survivor.rs"]
mod survivor;
use common::{flat, shipped, towards};
use survivor::{BY_BOAT, ON_FOOT, Survivor, THROUGH_TOWN};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: flight FILE.ron [quay|town|boat] [SEED]");
    let way = args.next().unwrap_or("town".into());
    let mut setup = shipped(1);
    setup.act = Act::Devastation;
    setup.seed = args.next().and_then(|a| a.parse().ok()).unwrap_or(1);
    let config = setup.config.clone();
    let mut sim = Sim::new(&setup);
    let mut recorder = ReplayRecorder::new(setup);
    let mut survivor = Survivor::new(
        match way.as_str() {
            "boat" => &BY_BOAT,
            "quay" => &ON_FOOT,
            _ => &THROUGH_TOWN,
        },
        true,
    );
    let mut arrived = None;
    while sim.tick() < 60 * 60 * 8 {
        let now = sim.snapshot();
        let player = now.players[0];
        let dock = flat(now.boats[0].position);
        let mut command = if arrived.is_some() {
            // Turns round, and looks.
            PlayerCommand {
                yaw: if way == "boat" { 0.4 } else { 2.9 },
                ..Default::default()
            }
        } else if now.creature.is_none_or(|c| c.mood != Mood::Walking) && sim.tick() < 1500 {
            PlayerCommand {
                yaw: -0.1,
                ..Default::default()
            }
        } else if way == "boat" && player.aboard.is_none() {
            let mut command = towards(player.position, dock);
            if flat(player.position).distance(dock) < 3.2 {
                command.movement = Default::default();
                command
                    .buttons
                    .set(Buttons::INTERACT, sim.tick().is_multiple_of(20));
            }
            command
        } else {
            survivor.command(&mut sim, &config)
        };
        if let Some(aboard) = player.aboard
            && let Some(boat) = now.boats.iter().find(|boat| boat.id == aboard.boat)
        {
            let bow = boat.rotation * bevy_math::Vec3::NEG_Z;
            command.yaw = f32::atan2(-bow.x, -bow.z);
        }
        command.pitch = 0.05;
        for event in sim.step(&[command]) {
            if !matches!(event, SimEvent::FootFell { .. } | SimEvent::Lanced { .. }) {
                println!("{:6} {} {event:?}", sim.tick(), player.position.round());
            }
            if event == SimEvent::ActStarted(Act::Counterattack) {
                arrived = Some(sim.tick());
            }
        }
        recorder.record(&[command]);
        if arrived.is_some_and(|at| sim.tick() > at + 60 * 25) {
            break;
        }
    }
    let text = ron::to_string(recorder.replay()).expect("serializable");
    std::fs::write(path, text).expect("writable file");
}
