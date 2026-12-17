use bevy_math::Vec2;
use sim::{Act, Bay, Creature, Mood, STANCE, Sim, SimEvent, TICK_RATE, bay::SolidKind};

mod common;
use common::{flat, setup};

fn awake() -> Sim {
    let mut setup = setup(2);
    setup.act = Act::Devastation;
    Sim::new(&setup)
}

fn creature(sim: &mut Sim) -> Creature {
    sim.snapshot().creature.unwrap()
}

#[test]
fn the_creature_is_absent_while_one_fishes() {
    let mut sim = Sim::new(&setup(1));
    sim.step(&[]);
    assert!(sim.snapshot().creature.is_none());
}

/// From the open sea to the town: feet hold, limbs can reach them, the pier and the breakwater are
/// spared.
#[test]
fn it_walks_without_slipping_or_falling() {
    let mut sim = awake();
    let bay = Bay::new();
    let mut before = creature(&mut sim);
    let (mut steps, mut cries, mut walked) = (0, 0, 0.0);
    for _ in 0..TICK_RATE * 300 {
        for event in sim.step(&[]) {
            match event {
                SimEvent::FootFell { at, .. } | SimEvent::Struck(at) => {
                    steps += 1;
                    for solid in &bay.solids {
                        if matches!(
                            solid.kind,
                            SolidKind::Pier | SolidKind::Breakwater | SolidKind::LighthouseBase
                        ) {
                            assert!(
                                solid.push_out(flat(at), 12.0).is_none(),
                                "{at} on {solid:?}"
                            );
                        }
                    }
                }
                SimEvent::CriedOut(_) => cries += 1,
                _ => {}
            }
        }
        let now = creature(&mut sim);
        let tick = sim.tick();
        let down = now.feet.iter().filter(|foot| foot.is_down(tick)).count();
        assert!(down >= 3, "tick {tick}: {down} feet on the ground");
        for (index, (a, b)) in before.feet.iter().zip(&now.feet).enumerate() {
            let (a, b) = (a.at(tick as f64 - 1.0), b.at(tick as f64));
            // A blow falls faster than a step.
            assert!(a.distance(b) < 2.2, "foot {index} jumps at tick {tick}");
            let d = flat(b) - now.position;
            let (sin, cos) = now.yaw.sin_cos();
            let local = Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos);
            let stretch = local.distance(STANCE[index]);
            assert!(stretch < 32.0, "foot {index}: {stretch} m at tick {tick}");
        }
        walked += now.position.distance(before.position);
        before = now;
    }
    assert!(steps > 40, "{steps} steps");
    assert!(cries >= 3, "{cries} cries");
    assert!(walked > 400.0, "{walked} m");
    let end = creature(&mut sim);
    assert!(
        end.position.distance(Vec2::new(-18.0, -12.0)) < 12.0,
        "{}",
        end.position
    );
}

#[test]
fn its_hands_raise_waves_that_reach_the_pier() {
    let mut sim = awake();
    let mut highest = 0.0f32;
    let config = setup(1).config;
    for _ in 0..TICK_RATE * 80 {
        sim.step(&[]);
        let snapshot = sim.snapshot();
        assert!(snapshot.sea.shocks.len() <= sim::MAX_SHOCKS);
        let sea = snapshot.sea.frame(&config.sea, snapshot.tick as f64);
        highest = highest.max(sea.height(Vec2::new(-78.0, 48.0)));
    }
    assert!(highest > 0.5, "{highest}");
}

#[test]
fn it_waits_before_its_first_cry() {
    let mut sim = awake();
    assert_eq!(creature(&mut sim).mood, Mood::Waiting);
    for _ in 0..TICK_RATE * 4 {
        for event in sim.step(&[]) {
            assert!(!matches!(event, SimEvent::CriedOut(_)));
        }
    }
}
