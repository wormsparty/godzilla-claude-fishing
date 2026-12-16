use bevy_math::Vec2;
use sim::{
    Act, Buttons, PlayerCommand, PlayerConfig, PlayerId, Replay, ReplayRecorder, Sim, SimConfig,
    SimEvent, SimRng, SimSetup, Snapshot,
};

fn setup(players: u8) -> SimSetup {
    SimSetup {
        seed: 42,
        act: Act::Calm,
        players,
        config: SimConfig {
            player: PlayerConfig {
                walk_speed: 1.6,
                run_speed: 4.5,
                acceleration: 10.0,
                turn_speed: 9.0,
                area_half_extent: 40.0,
            },
        },
    }
}

/// Plays erratic input for every player; returns the recording and the live final state.
fn play(players: u8, ticks: u32) -> (Replay, Snapshot) {
    let setup = setup(players);
    let mut sim = Sim::new(&setup);
    let mut recorder = ReplayRecorder::new(setup);
    let mut input = SimRng::new(7);
    let mut commands: Vec<_> = (0..players)
        .map(|id| PlayerCommand {
            player: PlayerId(id),
            ..Default::default()
        })
        .collect();
    for tick in 0..ticks {
        if tick % 13 == 0 {
            for command in &mut commands {
                command.movement = Vec2::new(input.range(-1.0, 1.0), input.range(-1.0, 1.0));
                command.yaw = input.range(-7.0, 7.0);
                command.buttons.set(Buttons::RUN, input.unit() > 0.5);
                command.buttons.set(Buttons::INTERACT, input.unit() > 0.5);
            }
        }
        sim.step(&commands);
        recorder.record(&commands);
    }
    (recorder.replay().clone(), sim.snapshot())
}

#[test]
fn replay_gives_the_same_state_with_two_players() {
    let (replay, live) = play(2, 2000);
    assert_eq!(live.players.len(), 2);
    assert_ne!(live.players[0].position, live.players[1].position);
    assert_eq!(replay.run(), live);
}

#[test]
fn replay_survives_serialization() {
    let (replay, live) = play(2, 500);
    let text = ron::to_string(&replay).unwrap();
    let loaded: Replay = ron::from_str(&text).unwrap();
    assert_eq!(loaded, replay);
    assert_eq!(loaded.run(), live);
}

#[test]
fn players_only_obey_their_own_commands() {
    let mut sim = Sim::new(&setup(2));
    let before = sim.snapshot();
    for _ in 0..60 {
        sim.step(&[PlayerCommand {
            player: PlayerId(1),
            movement: Vec2::Y,
            ..Default::default()
        }]);
    }
    let after = sim.snapshot();
    assert_eq!(after.players[0], before.players[0]);
    // Yaw zero walks along -Z.
    assert!(after.players[1].position.z < -1.0);
}

#[test]
fn invalid_commands_cannot_corrupt_the_state() {
    let mut sim = Sim::new(&setup(1));
    for _ in 0..60 {
        sim.step(&[PlayerCommand {
            movement: Vec2::new(f32::NAN, 1.0),
            yaw: f32::INFINITY,
            ..Default::default()
        }]);
    }
    assert!(sim.snapshot().players[0].position.is_finite());

    let mut fast = Sim::new(&setup(1));
    for _ in 0..60 {
        fast.step(&[PlayerCommand {
            movement: Vec2::new(0.0, 1e9),
            ..Default::default()
        }]);
    }
    assert!(fast.snapshot().players[0].velocity.length() <= 1.61);
}

#[test]
fn interaction_fires_once_per_press() {
    let mut sim = Sim::new(&setup(1));
    let mut command = PlayerCommand::default();
    assert_eq!(sim.step(&[command]), [SimEvent::ActStarted(Act::Calm)]);
    command.buttons.set(Buttons::INTERACT, true);
    assert_eq!(sim.step(&[command]), [SimEvent::Interacted(PlayerId(0))]);
    assert_eq!(sim.step(&[command]), []);
}
