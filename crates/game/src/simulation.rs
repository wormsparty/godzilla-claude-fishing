//! Runs the simulation at a fixed rate and hands its state to the presentation, read-only.

use std::time::Duration;

use bevy::prelude::*;
use sim::{PlayerState, Replay, ReplayRecorder, Sim, SimEvent, SimSetup, Snapshot, TICK_RATE};

use crate::{GameState, config::Config, input::LocalPlayer, options::Options};

/// Number of players of a solo game. Everything else handles any number.
const PLAYERS: u8 = 1;

/// A [`SimEvent`], for rendering, sound and camera systems.
#[derive(Message, Clone, Debug)]
pub struct Happened(pub SimEvent);

/// Last two states of the simulation.
#[derive(Resource)]
pub struct View {
    previous: Snapshot,
    pub current: Snapshot,
}

impl View {
    /// Player state between the last two ticks, for smooth motion at any frame rate.
    pub fn player(&self, index: usize, fraction: f32) -> Option<PlayerState> {
        let (a, b) = (
            self.previous.players.get(index)?,
            self.current.players.get(index)?,
        );
        Some(PlayerState {
            id: b.id,
            position: a.position.lerp(b.position, fraction),
            velocity: a.velocity.lerp(b.velocity, fraction),
            yaw: Rot2::radians(a.yaw)
                .slerp(Rot2::radians(b.yaw), fraction)
                .as_radians(),
        })
    }
}

/// Replay given on the command line.
#[derive(Resource)]
pub struct Playback(pub Replay);

#[derive(Resource)]
struct Runner {
    sim: Sim,
    recorder: Option<ReplayRecorder>,
}

/// On entering `Playing`: [`View`] exists after this set.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SimulationStart;

pub struct SimulationPlugin;

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Happened>()
            .insert_resource(Time::<Fixed>::from_duration(
                Duration::from_secs(1) / TICK_RATE,
            ))
            // Nothing moves, not even the drawing, until the game starts.
            .add_systems(Startup, |mut time: ResMut<Time<Virtual>>| time.pause())
            .add_systems(OnEnter(GameState::Playing), start.in_set(SimulationStart))
            .add_systems(FixedUpdate, step.run_if(in_state(GameState::Playing)))
            .add_systems(
                Update,
                retune.run_if(
                    resource_exists_and_changed::<Config>.and_then(resource_exists::<Runner>),
                ),
            )
            .add_systems(Last, save_recording);
    }
}

fn start(
    mut commands: Commands,
    config: Res<Config>,
    options: Res<Options>,
    playback: Option<Res<Playback>>,
    mut time: ResMut<Time<Virtual>>,
) {
    let setup = playback.map_or_else(
        || SimSetup {
            seed: options.seed,
            act: options.act,
            players: PLAYERS,
            config: config.sim.clone(),
        },
        |playback| playback.0.setup.clone(),
    );
    let mut sim = Sim::new(&setup);
    let snapshot = sim.snapshot();
    commands.insert_resource(View {
        previous: snapshot.clone(),
        current: snapshot,
    });
    commands.insert_resource(Runner {
        sim,
        recorder: options.record.is_some().then(|| ReplayRecorder::new(setup)),
    });
    time.unpause();
}

fn step(
    mut runner: ResMut<Runner>,
    mut view: ResMut<View>,
    player: Res<LocalPlayer>,
    playback: Option<Res<Playback>>,
    mut events: MessageWriter<Happened>,
) {
    let commands = match playback {
        Some(playback) if runner.sim.tick() >= playback.0.ticks => return,
        Some(playback) => playback.0.commands_at(runner.sim.tick() + 1),
        None => vec![player.command],
    };
    if let Some(recorder) = &mut runner.recorder {
        recorder.record(&commands);
    }
    events.write_batch(runner.sim.step(&commands).into_iter().map(Happened));
    let next = runner.sim.snapshot();
    view.previous = std::mem::replace(&mut view.current, next);
}

/// Applies edits of `sim.ron` to the running game, unless they would falsify a replay.
fn retune(config: Res<Config>, mut runner: ResMut<Runner>, playback: Option<Res<Playback>>) {
    if playback.is_none() && runner.recorder.is_none() {
        runner.sim.set_config(config.sim.clone());
    }
}

fn save_recording(
    mut exits: MessageReader<AppExit>,
    runner: Option<Res<Runner>>,
    options: Res<Options>,
) {
    if exits.read().next().is_none() {
        return;
    }
    let (Some(path), Some(recorder)) = (
        &options.record,
        runner.as_ref().and_then(|runner| runner.recorder.as_ref()),
    ) else {
        return;
    };
    let saved = ron::to_string(recorder.replay())
        .map_err(|error| error.to_string())
        .and_then(|text| std::fs::write(path, text).map_err(|error| error.to_string()));
    match saved {
        Ok(()) => info!("replay written to {}", path.display()),
        Err(error) => error!("replay not written to {}: {error}", path.display()),
    }
}
