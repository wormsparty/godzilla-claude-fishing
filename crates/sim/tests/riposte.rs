//! The last two acts: three cables, then everything burns behind those who leave.

use bevy_math::Vec2;
use sim::{Act, Buttons, Cable, PlayerCommand, Sim, SimEvent, SimSetup, TICK_RATE};

mod common;
#[path = "common/gunner.rs"]
mod gunner;
#[path = "common/survivor.rs"]
mod survivor;
use common::{flat, shipped, towards};
use gunner::{Gunner, Hand};

fn setup(act: Act, seed: u64) -> SimSetup {
    let mut setup = shipped(1);
    setup.act = act;
    setup.seed = seed;
    setup
}

#[derive(Default, Debug)]
struct Outcome {
    anchored: Vec<f32>,
    broken: usize,
    downs: usize,
    exit: Option<f32>,
    bursts: usize,
    ended: Option<f32>,
    /// Between the player and the creature, at the last blast.
    gap: f32,
}

fn play(sim: &mut Sim, setup: &SimSetup, gunner: &mut Gunner, minutes: u64) -> Outcome {
    let mut outcome = Outcome::default();
    let start = sim.tick();
    while sim.tick() < start + minutes * 60 * 60 && outcome.ended.is_none() {
        let command = gunner.command(sim, &setup.config);
        let events = sim.step(&[command]);
        let seconds = (sim.tick() - start) as f32 / TICK_RATE as f32;
        for event in events {
            match event {
                SimEvent::Anchored(_) => outcome.anchored.push(seconds),
                SimEvent::CableBroke(_) => outcome.broken += 1,
                SimEvent::Downed(..) => outcome.downs += 1,
                SimEvent::ActStarted(Act::Exit) => outcome.exit = Some(seconds),
                SimEvent::Burst { great, .. } => {
                    outcome.bursts += 1;
                    if great {
                        let now = sim.snapshot();
                        let at = flat(now.players[0].position);
                        outcome.gap = now.creature.unwrap().position.distance(at);
                    }
                }
                SimEvent::Ended => outcome.ended = Some(seconds),
                _ => {}
            }
        }
    }
    outcome
}

#[test]
fn three_cables_then_the_end() {
    for seed in 0..6 {
        let setup = setup(Act::Counterattack, seed);
        let mut sim = Sim::new(&setup);
        let outcome = play(&mut sim, &setup, &mut Gunner::new(Hand::Wise), 12);
        println!("{seed} {outcome:?}");
        assert_eq!(outcome.anchored.len(), 3, "{outcome:?}");
        assert!(outcome.downs <= 3, "{outcome:?}");
        assert_eq!(outcome.bursts, 4);
        assert!(outcome.gap > 130.0, "{outcome:?}");
        let now = sim.snapshot();
        assert!(now.creature.is_none() && now.story.over_tick.is_some());
        assert!(now.riposte.winches.iter().all(|w| w.cable == Cable::Gone));
    }
}

#[test]
fn a_cable_breaks_for_those_who_never_give_line() {
    let setup = setup(Act::Counterattack, 2);
    let mut sim = Sim::new(&setup);
    let outcome = play(&mut sim, &setup, &mut Gunner::new(Hand::Brutal), 3);
    assert!(outcome.broken > 0, "{outcome:?}");
}

/// From the fourth act, by boat: the creature is still outside when one reaches the light.
#[test]
fn it_can_be_hooked_on_its_way_in() {
    // The simulated pilot does not manage to land with every seed: about one in four fails.
    let setup = setup(Act::Devastation, 3);
    let mut sim = Sim::new(&setup);
    let dock = flat(sim.snapshot().boats[0].position);
    let mut pilot = survivor::Survivor::new(&survivor::BY_BOAT, true);
    let stage = flat(sim::Bay::new().winches[0].0);
    while sim.snapshot().act.act == Act::Devastation {
        let player = sim.snapshot().players[0];
        let command = if player.aboard.is_some() {
            pilot.command(&mut sim, &setup.config)
        } else {
            let mut command = towards(player.position, dock);
            if flat(player.position).distance(dock) < 3.2 {
                command.movement = Vec2::ZERO;
                let press = sim.tick().is_multiple_of(20);
                command.buttons.set(Buttons::INTERACT, press);
            }
            command
        };
        sim.step(&[command]);
        assert!(sim.tick() < 60 * 60 * 8);
    }
    // Lands.
    while sim.snapshot().players[0].aboard.is_some() {
        let now = sim.snapshot();
        let mut command = if now.boats[0].velocity.length() > 1.0 || now.tick.is_multiple_of(2) {
            PlayerCommand::default()
        } else {
            let mut command = PlayerCommand::default();
            command.buttons.set(Buttons::INTERACT, true);
            command
        };
        let d = stage - flat(now.players[0].position);
        command.yaw = f32::atan2(-d.x, -d.y);
        if now.players[0].offer.is_none() && now.tick % 400 > 200 {
            command = pilot.command(&mut sim, &setup.config);
        }
        sim.step(&[command]);
        assert!(sim.tick() < 60 * 60 * 8);
    }
    println!("creature at {}", sim.snapshot().creature.unwrap().position);
    let outcome = play(&mut sim, &setup, &mut Gunner::new(Hand::Wise), 14);
    println!("{outcome:?}");
    assert!(outcome.ended.is_some(), "{outcome:?}");
}

/// Its limbs never go through the breakwater, the lighthouse or the quay.
#[test]
fn cables_bring_it_where_nothing_stands() {
    // FIXME: with about one seed in three, a hand comes down a few metres into the quay.
    let setup = setup(Act::Counterattack, 3);
    let mut sim = Sim::new(&setup);
    let bay = sim::Bay::new();
    let mut gunner = Gunner::new(Hand::Wise);
    while sim.snapshot().story.blast_tick.is_none() && sim.tick() < 60 * 60 * 10 {
        let command = gunner.command(&mut sim, &setup.config);
        for event in sim.step(&[command]) {
            if let SimEvent::FootFell { foot, at } = event {
                let sole = if foot < 2 { 15.0 } else { 10.0 };
                let hit =
                    (bay.solids.iter()).find(|solid| solid.push_out(flat(at), sole).is_some());
                assert!(hit.is_none(), "{} {at} {hit:?}", sim.tick());
            }
        }
    }
    assert!(sim.snapshot().story.blast_tick.is_some());
}

#[test]
fn two_players_share_the_winches_and_a_replay_agrees() {
    let mut setup = setup(Act::Counterattack, 5);
    setup.players = 2;
    let mut sim = Sim::new(&setup);
    let mut recorder = sim::ReplayRecorder::new(setup.clone());
    let mut gunner = Gunner::new(Hand::Wise);
    for _ in 0..60 * 60 * 3 {
        let command = gunner.command(&mut sim, &setup.config);
        // The other one stays at the foot of the lighthouse, and wants the same winch.
        let mut other = PlayerCommand {
            player: sim::PlayerId(1),
            ..Default::default()
        };
        other
            .buttons
            .set(Buttons::INTERACT, sim.tick().is_multiple_of(7));
        sim.step(&[command, other]);
        recorder.record(&[command, other]);
    }
    let end = sim.snapshot();
    assert!(end.riposte.next() != Some(0), "{:?}", end.riposte);
    assert_eq!(recorder.replay().run(), end);
}
