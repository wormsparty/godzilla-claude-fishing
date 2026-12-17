//! One can go around the bay, on foot and by boat.

use bevy_math::{Vec2, Vec3};
use sim::{Bay, Buttons, PlayerCommand, PlayerId, Sim, SimEvent, TICK_SECONDS};

mod common;
use common::{flat, setup, towards};

/// Runs through the places; fails where it gets stuck.
fn run_through(sim: &mut Sim, places: &[(&str, Vec2)]) {
    for (name, place) in places {
        let mut reached = false;
        for _ in 0..60 * 90 {
            let player = sim.snapshot().players[0];
            if flat(player.position).distance(*place) < 1.5 {
                reached = true;
                break;
            }
            let mut command = towards(player.position, *place);
            command.buttons.set(Buttons::RUN, true);
            sim.step(&[command]);
        }
        let position = sim.snapshot().players[0].position;
        assert!(reached, "{name}: stuck at {position}");
    }
}

fn press_interact(sim: &mut Sim, yaw: f32) -> Vec<SimEvent> {
    let mut command = PlayerCommand {
        yaw,
        ..Default::default()
    };
    sim.step(&[command]);
    command.buttons.set(Buttons::INTERACT, true);
    sim.step(&[command])
}

#[test]
fn walk_around_the_bay() {
    let mut sim = Sim::new(&setup(1));
    run_through(
        &mut sim,
        &[
            ("shore end of the pier", Vec2::new(-112.0, 115.0)),
            ("western quay", Vec2::new(-68.0, 136.0)),
            ("eastern quay", Vec2::new(44.0, 122.0)),
            ("street between two rows", Vec2::new(35.5, 148.0)),
            ("inland street", Vec2::new(35.5, 253.0)),
            ("back to the quay", Vec2::new(35.5, 146.0)),
            ("east end of the town", Vec2::new(106.0, 144.0)),
            ("behind the depot", Vec2::new(147.0, 120.0)),
            ("eastern shore", Vec2::new(150.0, 40.0)),
            ("foot of the breakwater", Vec2::new(144.5, -67.5)),
            ("breakwater", Vec2::new(112.0, -128.0)),
            ("breakwater, middle", Vec2::new(86.0, -170.0)),
            ("breakwater, end", Vec2::new(56.0, -204.0)),
            ("lighthouse", Vec2::new(27.0, -222.0)),
        ],
    );
    assert!((sim.snapshot().players[0].position.y - 2.9).abs() < 0.01);
}

#[test]
fn nobody_walks_into_deep_water_or_walls() {
    let bay = Bay::new();
    let mut sim = Sim::new(&setup(1));
    let mut random = sim::SimRng::new(3);
    for _ in 0..400 {
        let mut command = PlayerCommand {
            movement: Vec2::Y,
            yaw: random.range(-3.2, 3.2),
            ..Default::default()
        };
        command.buttons.set(Buttons::RUN, true);
        for _ in 0..90 {
            sim.step(&[command]);
            let player = sim.snapshot().players[0];
            assert!(player.position.y > -0.65, "{}", player.position);
            assert!(
                !bay.is_solid(player.position + Vec3::Y),
                "{}",
                player.position
            );
        }
    }
}

#[test]
fn sail_around_the_bay_and_land() {
    let mut sim = Sim::new(&setup(1));
    let boat = sim.snapshot().boats[0].position;
    let dock = flat(boat);
    let mut boarded = false;
    for _ in 0..60 * 60 {
        let player = sim.snapshot().players[0];
        if flat(player.position).distance(dock) < 3.2 {
            boarded = true;
            break;
        }
        sim.step(&[towards(player.position, dock)]);
    }
    assert!(boarded);
    let events = press_interact(&mut sim, 0.0);
    assert!(
        matches!(events[..], [SimEvent::Boarded(PlayerId(0), _)]),
        "{events:?}"
    );

    let places = [
        Vec2::new(-20.0, 60.0),
        Vec2::new(20.0, 108.0),
        Vec2::new(90.0, 40.0),
        Vec2::new(40.0, -120.0),
        // Around the lighthouse, through the open sea.
        Vec2::new(-10.0, -200.0),
        Vec2::new(5.0, -260.0),
        Vec2::new(70.0, -250.0),
        Vec2::new(5.0, -262.0),
        Vec2::new(-30.0, -150.0),
        Vec2::new(-40.0, 0.0),
        Vec2::new(-72.0, 45.0),
    ];
    let mut fastest = 0.0f32;
    let mut lowest = 1.0f32;
    for place in places {
        let mut reached = false;
        for _ in 0..60 * 80 {
            let snapshot = sim.snapshot();
            let boat = snapshot.boats[0];
            let to = place - flat(boat.position);
            if to.length() < 7.0 {
                reached = true;
                break;
            }
            let bow = flat(boat.rotation * Vec3::NEG_Z);
            let starboard = Vec2::new(-bow.y, bow.x);
            let aim = to.normalize();
            let steer = if aim.dot(bow) < 0.0 {
                1f32.copysign(aim.dot(starboard))
            } else {
                (aim.dot(starboard) * 3.0).clamp(-1.0, 1.0)
            };
            let throttle = if aim.dot(bow) < 0.6 { 0.5 } else { 1.0 };
            sim.step(&[PlayerCommand {
                movement: Vec2::new(steer, throttle),
                ..Default::default()
            }]);
            fastest = fastest.max(boat.velocity.length());
            lowest = lowest.min((boat.rotation * Vec3::Y).y);
            assert_eq!(
                snapshot.players[0].aboard.unwrap().boat,
                snapshot.boats[0].id
            );
        }
        let boat = sim.snapshot().boats[0];
        assert!(reached, "{place}: stuck at {}", boat.position);
    }
    println!("fastest {fastest} m/s, most tilted {lowest}");
    assert!((6.0..12.0).contains(&fastest), "{fastest}");
    assert!(lowest > 0.85, "capsizing: {lowest}");

    // Stop, then climb back on the pier.
    for _ in 0..600 {
        sim.step(&[PlayerCommand::default()]);
    }
    let events = press_interact(&mut sim, 0.0);
    assert!(
        matches!(events[..], [SimEvent::Landed(PlayerId(0), _)]),
        "{events:?}"
    );
    let player = sim.snapshot().players[0];
    assert!(player.aboard.is_none() && player.position.y > 1.4);
}

#[test]
fn the_hull_follows_the_waves() {
    let setup = setup(1);
    let mut sim = Sim::new(&setup);
    let mut worst = 0.0f32;
    let mut moved = 0.0f32;
    for step in 0..60 * 60 {
        sim.step(&[]);
        let snapshot = sim.snapshot();
        let frame = snapshot.sea.frame(&setup.config.sea, snapshot.tick as f64);
        let boat = snapshot.boats[0];
        let surface = frame.height(flat(boat.position));
        if step > 120 {
            worst = worst.max((boat.position.y - surface).abs());
            moved = moved.max(surface.abs());
        }
    }
    println!("gap {worst} m, waves {moved} m");
    assert!(moved > 0.08);
    assert!(worst < 0.06, "{worst}");
}

#[test]
fn two_players_share_the_boat() {
    let mut setup = setup(2);
    // Everyone reaches the boat from the pier's shore end.
    setup.config.boat.reach = 60.0;
    let mut sim = Sim::new(&setup);
    let press = |id| {
        let mut command = PlayerCommand {
            player: PlayerId(id),
            ..Default::default()
        };
        command.buttons.set(Buttons::INTERACT, true);
        command
    };
    sim.step(&[press(1), press(0)]);
    let players = sim.snapshot().players;
    assert_eq!(players[0].aboard.unwrap().seat, 0);
    assert_eq!(players[1].aboard.unwrap().seat, 1);

    // Only the first one drives.
    let start = sim.snapshot().boats[0].position;
    let drive = |id, y| PlayerCommand {
        player: PlayerId(id),
        movement: Vec2::new(0.0, y),
        ..Default::default()
    };
    for _ in 0..(3.0 / TICK_SECONDS) as u32 {
        sim.step(&[drive(0, 0.0), drive(1, 1.0)]);
    }
    assert!(sim.snapshot().boats[0].position.distance(start) < 1.0);
    for _ in 0..(3.0 / TICK_SECONDS) as u32 {
        sim.step(&[drive(0, 1.0), drive(1, 0.0)]);
    }
    let after = sim.snapshot();
    assert!(after.boats[0].position.distance(start) > 4.0);
    assert!(after.players[1].position.distance(after.boats[0].position) < 2.5);
}

/// Looking around while running must not slow down, however quick the hand.
#[test]
fn turning_keeps_the_pace() {
    for (turn, seconds) in [(2.0f32, 1.5f32), (6.0, 0.5), (15.0, 0.2), (190.0, 0.0166)] {
        let mut sim = Sim::new(&setup(1));
        run_through(&mut sim, &[("western quay", Vec2::new(-68.0, 136.0))]);
        let mut command = towards(sim.snapshot().players[0].position, Vec2::new(44.0, 134.0));
        command.buttons.set(Buttons::RUN, true);
        let mut slowest = f32::MAX;
        for tick in 0..150 {
            if tick >= 60 && ((tick - 60) as f32) < seconds * 60.0 {
                command.yaw += turn * TICK_SECONDS;
            }
            sim.step(&[command]);
            let player = sim.snapshot().players[0];
            if tick >= 50 {
                slowest = slowest.min(flat(player.velocity).length());
            }
        }
        assert!(slowest > 4.2, "{turn} rad/s: down to {slowest} m/s");
    }
}
