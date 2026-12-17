//! The fourth act, from the pier to the lighthouse, on foot and by boat.

use bevy_math::Vec2;
use sim::{Act, Buttons, Cause, PlayerCommand, Sim, SimEvent, SimSetup, TICK_RATE};

mod common;
#[path = "common/survivor.rs"]
mod survivor;
use common::{flat, go_to_the_end, shipped, towards};
use survivor::{BY_BOAT, ON_FOOT, Survivor, THROUGH_TOWN};

fn setup(seed: u64) -> SimSetup {
    let mut setup = shipped(1);
    setup.act = Act::Devastation;
    setup.seed = seed;
    setup
}

/// The game as it goes on after the third act: the creature sets off at once.
fn begin(seed: u64) -> (Sim, SimSetup) {
    let setup = setup(seed);
    let mut sim = Sim::new(&setup);
    let walks = |sim: &mut Sim| sim.snapshot().creature.unwrap().mood == sim::Mood::Walking;
    while !walks(&mut sim) {
        sim.step(&[]);
    }
    (sim, setup)
}

#[derive(Default, Debug)]
struct Outcome {
    seconds: f32,
    arrived: bool,
    downs: Vec<(f32, Cause, Vec2)>,
    longest_down: f32,
    attacks: usize,
    fallen: usize,
}

fn flee(sim: &mut Sim, setup: &SimSetup, survivor: &mut Survivor) -> Outcome {
    let mut outcome = Outcome::default();
    let start = sim.tick();
    let mut down_at = None;
    while sim.tick() < start + 60 * 60 * 8 {
        let command = survivor.command(sim, &setup.config);
        let events = sim.step(&[command]);
        let seconds = (sim.tick() - start) as f32 / TICK_RATE as f32;
        let at = flat(sim.snapshot().players[0].position);
        for event in events {
            match event {
                SimEvent::Downed(_, cause) => {
                    outcome.downs.push((seconds, cause, at));
                    down_at = Some(seconds);
                }
                SimEvent::Recovered(..) => {
                    let since = down_at.take().unwrap();
                    outcome.longest_down = outcome.longest_down.max(seconds - since);
                }
                SimEvent::Raked { .. } | SimEvent::Struck(_) => outcome.attacks += 1,
                SimEvent::Crumbled { .. } => outcome.fallen += 1,
                SimEvent::ActStarted(Act::Counterattack) => {
                    outcome.arrived = true;
                    outcome.seconds = seconds;
                    return outcome;
                }
                _ => {}
            }
        }
    }
    outcome.seconds = 480.0;
    outcome
}

/// Walks to the boat and takes the tiller.
fn board(sim: &mut Sim) {
    let dock = flat(sim.snapshot().boats[0].position);
    while flat(sim.snapshot().players[0].position).distance(dock) > 3.2 {
        let from = sim.snapshot().players[0].position;
        sim.step(&[towards(from, dock)]);
    }
    let mut command = PlayerCommand::default();
    sim.step(&[command]);
    command.buttons.set(Buttons::INTERACT, true);
    sim.step(&[command]);
    assert!(sim.snapshot().players[0].aboard.is_some());
}

#[test]
fn one_can_flee_on_foot() {
    for way in [&ON_FOOT[..], &THROUGH_TOWN[..]] {
        for seed in 0..8 {
            let (mut sim, setup) = begin(seed);
            let outcome = flee(&mut sim, &setup, &mut Survivor::new(way, true));
            println!("{seed} {outcome:?}");
            assert!(outcome.arrived, "{outcome:?}");
            assert!(outcome.downs.len() <= 4, "{outcome:?}");
            assert!(outcome.longest_down < 3.0);
            assert!(outcome.attacks >= 6 && outcome.fallen >= 3, "{outcome:?}");
        }
    }
}

#[test]
fn one_can_flee_by_boat() {
    let (mut careful, mut careless) = (0, 0);
    for seed in 0..8 {
        for wise in [true, false] {
            let (mut sim, setup) = begin(seed);
            board(&mut sim);
            let outcome = flee(&mut sim, &setup, &mut Survivor::new(&BY_BOAT, wise));
            println!("{seed} {wise} {outcome:?}");
            assert!(outcome.arrived, "{outcome:?}");
            *if wise { &mut careful } else { &mut careless } += outcome.downs.len();
        }
    }
    println!("careful {careful}, careless {careless}");
    assert!(careful <= 10 && careful <= careless);
}

/// Steers to keep the bow at an angle from what raises the waves; returns whether it capsized.
/// `wait`: ticks before leaving, for other waves.
fn meet_waves(angle: f32, height: f32, wait: u32) -> bool {
    let mut setup = setup(3);
    setup.config.havoc.rest = (1e5, 1e5);
    // What is left of it after 400 m.
    setup.config.creature.wave = height * 2.6;
    let mut sim = Sim::new(&setup);
    for _ in 0..wait {
        sim.step(&[PlayerCommand::default()]);
    }
    board(&mut sim);
    let mut held = 0;
    for _ in 0..60 * 150 {
        let now = sim.snapshot();
        let boat = now.boats[0];
        let at = flat(boat.position);
        let middle = Vec2::new(-25.0, 10.0);
        let d = now.creature.unwrap().position - at;
        // Any closer, waves would be higher than asked.
        if d.length() < 330.0 {
            break;
        }
        let aim = if at.distance(middle) > 60.0 {
            held = 0;
            middle - at
        } else {
            held += 1;
            Vec2::from_angle(angle).rotate(d)
        }
        .normalize();
        let bow = flat(boat.rotation * bevy_math::Vec3::NEG_Z).normalize_or(Vec2::X);
        let side = aim.dot(Vec2::new(-bow.y, bow.x));
        let steer = if aim.dot(bow) < 0.0 {
            side.signum()
        } else {
            side * 3.0
        };
        let command = PlayerCommand {
            movement: Vec2::new(steer.clamp(-1.0, 1.0), 0.5),
            ..Default::default()
        };
        let events = sim.step(&[command]);
        if (events.iter()).any(|e| matches!(e, SimEvent::Downed(_, Cause::Capsized))) {
            // Turning back does not count.
            if held > 150 {
                return true;
            }
            held = 0;
        }
    }
    false
}

#[test]
fn great_waves_must_be_faced() {
    let aside = std::f32::consts::FRAC_PI_2;
    let capsized = |angle, height| (0..8).filter(|i| meet_waves(angle, height, i * 7)).count();
    // Two waves may cross: the bow does not face both.
    let ahead = capsized(0.0, 5.0);
    assert!(ahead <= 2, "bow first: {ahead} of 8");
    assert_eq!(capsized(aside, 5.0), 8, "from the side");
    assert_eq!(capsized(aside, 1.8), 0, "small ones are harmless");
}

/// On the pier, under a wave: those who run are taken, those who stand still are not.
#[test]
fn holding_on_saves_from_waves() {
    for holds in [true, false] {
        let mut setup = setup(1);
        setup.config.havoc.rest = (1e5, 1e5);
        setup.config.creature.wave = 12.0;
        let mut sim = Sim::new(&setup);
        go_to_the_end(&mut sim);
        let (mut swept, mut soaked) = (false, 0.0f32);
        for tick in 0..60 * 80 {
            let command = PlayerCommand {
                // Back and forth.
                movement: Vec2::Y * if holds { 0.0 } else { 1.0 },
                yaw: if tick / 90 % 2 == 0 { -0.5 } else { 2.6 },
                ..Default::default()
            };
            let events = sim.step(&[command]);
            swept |= (events.iter()).any(|e| matches!(e, SimEvent::Downed(_, Cause::Swept)));
            let now = sim.snapshot();
            let sea = now.sea.frame(&setup.config.sea, now.tick as f64);
            let at = now.players[0].position;
            soaked = soaked.max(sea.height(flat(at)) - at.y);
        }
        assert!(soaked > 1.2, "{soaked}");
        assert_eq!(swept, !holds);
    }
}

#[test]
fn two_players_go_through_it_and_a_replay_agrees() {
    let mut setup = setup(5);
    setup.players = 2;
    let mut sim = Sim::new(&setup);
    let mut recorder = sim::ReplayRecorder::new(setup.clone());
    let mut runner = Survivor::new(&ON_FOOT, false);
    let mut down = [0, 0];
    for _ in 0..60 * 110 {
        let command = runner.command(&mut sim, &setup.config);
        for event in sim.step(&[command]) {
            if let SimEvent::Downed(id, _) = event {
                down[usize::from(id.0)] += 1;
            }
        }
        recorder.record(&[command]);
    }
    let end = sim.snapshot();
    assert!(
        end.havoc
            .buildings
            .iter()
            .any(|b| b.phase == sim::Phase::Ruin)
    );
    // Each has their own fate: the one who stayed has not moved.
    assert!(end.players[0].position.distance(end.players[1].position) > 100.0);
    println!("{down:?}");
    assert_eq!(recorder.replay().run(), end);
}
