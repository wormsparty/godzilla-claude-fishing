//! Writes a replay for captures: walk to the end of the pier, sit down, pour a coffee, fish.
//! Prints the tick of everything that happens.
//!
//! cargo run -p sim --example fishing -- captures/fishing.ron [MINUTES] [SEED] [boat]

use sim::{Bay, Buttons, PlayerCommand, ReplayRecorder, Sim, SimEvent};

#[path = "../tests/common/mod.rs"]
mod common;
use common::{Fisher, Style, flat, go_to_the_end, setup, towards};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: fishing FILE.ron [MINUTES] [SEED]");
    let mut number = |default: f32| args.next().and_then(|a| a.parse().ok()).unwrap_or(default);
    let minutes = number(3.0);
    let mut setup = setup(1);
    setup.seed = number(1.0) as u64;
    let mut sim = Sim::new(&setup);
    let mut recorder = ReplayRecorder::new(setup);
    let by_boat = args.next().is_some();
    if !by_boat {
        for command in go_to_the_end(&mut sim) {
            recorder.record(&[command]);
        }
    }

    let mut play = |sim: &mut Sim, command: PlayerCommand| {
        for event in sim.step(&[command]) {
            if !matches!(event, SimEvent::ActStarted(_)) {
                println!("{:6} {event:?}", sim.tick());
            }
        }
        recorder.record(&[command]);
    };
    let comforts = Bay::new().comforts;
    if by_boat {
        // Board, sail ahead for a while, stop the engine.
        let boat = flat(sim.snapshot().boats[0].position);
        while flat(sim.snapshot().players[0].position).distance(boat) > 3.2 {
            let command = towards(sim.snapshot().players[0].position, boat);
            play(&mut sim, command);
        }
        for tick in 0..1500 {
            let mut command = PlayerCommand {
                yaw: -0.4,
                ..Default::default()
            };
            command.buttons.set(Buttons::INTERACT, tick == 10);
            if (60..900).contains(&tick) {
                // Away from the pier first.
                let rudder = if tick < 150 { 0.6 } else { 0.0 };
                command.movement = bevy_math::Vec2::new(rudder, 1.0);
            }
            play(&mut sim, command);
        }
    }
    let things = [comforts.seats[0], comforts.radio, comforts.coffee];
    for target in things.into_iter().filter(|_| !by_boat) {
        let d = flat(target) - flat(sim.snapshot().players[0].position);
        let mut command = PlayerCommand {
            yaw: f32::atan2(-d.x, -d.y),
            ..Default::default()
        };
        for _ in 0..40 {
            play(&mut sim, command);
        }
        command.buttons.set(Buttons::INTERACT, true);
        play(&mut sim, command);
    }
    let mut fisher = Fisher::new(if by_boat { -0.4 } else { comforts.yaw }, Style::Careful);
    for _ in 0..(minutes * 3600.0) as u32 {
        let command = fisher.command(&mut sim);
        play(&mut sim, command);
    }
    let text = ron::to_string(recorder.replay()).expect("serializable");
    std::fs::write(path, text).expect("writable file");
}
