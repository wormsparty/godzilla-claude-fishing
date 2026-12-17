//! Writes a replay of the last two acts, from the lighthouse to the credits, for captures.
//! Prints the tick and the place of what happens.
//!
//! cargo run -p sim --example finale -- captures/finale.ron [SEED]

use sim::{Act, ReplayRecorder, Sim, SimEvent};

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/common/gunner.rs"]
mod gunner;
#[allow(dead_code)]
#[path = "../tests/common/survivor.rs"]
mod survivor;
use common::{flat, shipped, towards};
use gunner::{Gunner, Hand};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: finale FILE.ron [SEED]");
    let mut setup = shipped(1);
    setup.act = Act::Counterattack;
    setup.seed = args.next().and_then(|a| a.parse().ok()).unwrap_or(1);
    let config = setup.config.clone();
    let mut sim = Sim::new(&setup);
    let mut recorder = ReplayRecorder::new(setup);
    let mut gunner = Gunner::new(Hand::Wise);
    let mut ended = None;
    while sim.tick() < 60 * 60 * 12 {
        let command = gunner.command(&mut sim, &config);
        let place = sim.snapshot().players[0].position.round();
        for event in sim.step(&[command]) {
            match event {
                SimEvent::Cracked(_) | SimEvent::Toppled(_) | SimEvent::FootFell { .. } => {}
                _ => println!("{:6} {place} {event:?}", sim.tick()),
            }
            if event == SimEvent::Ended {
                ended = Some(sim.tick());
            }
        }
        recorder.record(&[command]);
        if ended.is_some_and(|at| sim.tick() > at + 60 * 20) {
            break;
        }
    }
    let text = ron::to_string(recorder.replay()).expect("serializable");
    std::fs::write(path, text).expect("writable file");
}
