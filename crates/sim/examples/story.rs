//! Writes a replay of the first three acts, from the first cast to the lances, for captures.
//! Prints the tick of the great moments.
//!
//! cargo run -p sim --example story -- captures/story.ron [SEED]

use sim::{Bay, ReplayRecorder, Sim, SimEvent};

#[path = "../tests/common/mod.rs"]
mod common;
use common::{Fisher, Style, go_to_the_end, shipped};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: story FILE.ron [SEED]");
    let mut setup = shipped(1);
    setup.seed = args.next().and_then(|a| a.parse().ok()).unwrap_or(1);
    let mut sim = Sim::new(&setup);
    let mut recorder = ReplayRecorder::new(setup);
    for command in go_to_the_end(&mut sim) {
        recorder.record(&[command]);
    }
    let mut fisher = Fisher::new(Bay::new().comforts.yaw, Style::Careful);
    loop {
        let mut command = fisher.command(&mut sim);
        let story = sim.snapshot().story;
        if story.hush_tick.is_some() {
            // Puts the rod down and looks.
            command.buttons = Default::default();
            command.yaw = -0.1;
            command.pitch = 0.12;
        }
        for event in sim.step(&[command]) {
            if matches!(
                event,
                SimEvent::ActStarted(_)
                    | SimEvent::Caught { .. }
                    | SimEvent::LineTaken(_)
                    | SimEvent::Hushed
                    | SimEvent::Rose(_)
                    | SimEvent::CriedOut(_)
                    | SimEvent::Unleashed
            ) {
                println!("{:6} {event:?}", sim.tick());
            }
        }
        recorder.record(&[command]);
        // Long enough for every layer of the music.
        if (story.drop_tick).is_some_and(|drop| sim.tick() > drop + 75 * 60) {
            break;
        }
    }
    let text = ron::to_string(recorder.replay()).expect("serializable");
    std::fs::write(path, text).expect("writable file");
}
