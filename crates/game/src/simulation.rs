//! Runs the simulation at a fixed rate and hands its state to the presentation, read-only.

use std::time::Duration;

use bevy::prelude::*;
use sim::FishingConfig;
use sim::{
    BoatId, BoatState, PlayerState, Replay, ReplayRecorder, SeaConfig, SeaFrame, Sim, SimEvent,
    SimSetup, Snapshot, TICK_RATE,
};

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
    /// Waves of the running game, which a replay may have brought.
    waves: SeaConfig,
    pub fishing: FishingConfig,
}

impl View {
    /// Player state between the last two ticks, for smooth motion at any frame rate.
    pub fn player(&self, index: usize, fraction: f32) -> Option<PlayerState> {
        let (a, b) = (
            self.previous.players.get(index)?,
            self.current.players.get(index)?,
        );
        Some(PlayerState {
            position: a.position.lerp(b.position, fraction),
            velocity: a.velocity.lerp(b.velocity, fraction),
            yaw: Rot2::radians(a.yaw)
                .slerp(Rot2::radians(b.yaw), fraction)
                .as_radians(),
            rod: a.rod.lerp(b.rod, fraction),
            sip: a.sip + (b.sip - a.sip).min(0.0) * fraction,
            ..*b
        })
    }

    pub fn boat(&self, id: BoatId, fraction: f32) -> Option<BoatState> {
        let find = |snapshot: &Snapshot| snapshot.boats.iter().find(|boat| boat.id == id).copied();
        let (a, b) = (find(&self.previous)?, find(&self.current)?);
        Some(BoatState {
            position: a.position.lerp(b.position, fraction),
            rotation: a.rotation.slerp(b.rotation, fraction),
            velocity: a.velocity.lerp(b.velocity, fraction),
            spin: a.spin.lerp(b.spin, fraction),
            throttle: a.throttle.lerp(b.throttle, fraction),
            ..b
        })
    }

    /// Seconds since the beginning of the act.
    pub fn act_seconds(&self) -> f32 {
        let ticks = self.current.tick - self.current.act.since_tick;
        ticks as f32 / TICK_RATE as f32
    }

    /// Between the line that is taken and the creature that rises.
    pub fn is_hushed(&self) -> bool {
        let story = &self.current.story;
        story.hush_tick.is_some() && story.rise_tick.is_none()
    }

    /// The sea at the same instant as [`View::player`] and [`View::boat`].
    pub fn sea(&self, fraction: f32) -> SeaFrame {
        let tick = self.previous.tick as f64
            + (self.current.tick - self.previous.tick) as f64 * f64::from(fraction);
        self.current.sea.frame(&self.waves, tick)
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
    mut local: ResMut<LocalPlayer>,
    mut time: ResMut<Time<Virtual>>,
) {
    let setup = playback.as_ref().map_or_else(
        || SimSetup {
            seed: options.seed,
            act: options.act,
            players: PLAYERS,
            config: config.sim.clone(),
        },
        |playback| playback.0.setup.clone(),
    );
    let mut sim = Sim::new(&setup);
    if let Some(playback) = &playback {
        while sim.tick() < options.from.min(playback.0.ticks) {
            let commands = playback.0.commands_at(sim.tick() + 1);
            if let Some(command) = commands.iter().find(|c| c.player == local.id) {
                local.command = *command;
            }
            // Nobody saw it happen: the presentation starts from the state alone.
            sim.step(&commands);
        }
    }
    let snapshot = sim.snapshot();
    // First look: where the body faces.
    if let Some(player) = snapshot.players.get(usize::from(local.id.0))
        && snapshot.tick == 0
    {
        local.command.yaw = player.yaw;
    }
    commands.insert_resource(View {
        previous: snapshot.clone(),
        current: snapshot,
        waves: setup.config.sea.clone(),
        fishing: setup.config.fishing.clone(),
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
    mut player: ResMut<LocalPlayer>,
    playback: Option<Res<Playback>>,
    mut events: MessageWriter<Happened>,
) {
    let commands = match &playback {
        Some(playback) if runner.sim.tick() >= playback.0.ticks => return,
        Some(playback) => {
            let commands = playback.0.commands_at(runner.sim.tick() + 1);
            // The camera follows the recorded look.
            if let Some(command) = commands.iter().find(|c| c.player == player.id) {
                player.command = *command;
            }
            commands
        }
        None => vec![player.command],
    };
    if let Some(recorder) = &mut runner.recorder {
        recorder.record(&commands);
    }
    let happened = runner.sim.step(&commands);
    for event in &happened {
        // Back up, one looks where the way goes on.
        if let SimEvent::Recovered(id, yaw) = event
            && *id == player.id
            && playback.is_none()
        {
            player.command.yaw = *yaw;
            player.command.pitch = 0.0;
        }
    }
    events.write_batch(happened.into_iter().map(Happened));
    let next = runner.sim.snapshot();
    view.previous = std::mem::replace(&mut view.current, next);

    // Aboard, the look turns with the boat.
    let index = usize::from(player.id.0);
    let boat = |snapshot: &Snapshot| {
        let id = snapshot.players.get(index)?.aboard?.boat;
        snapshot.boats.iter().find(|boat| boat.id == id).copied()
    };
    if playback.is_none()
        && let (Some(a), Some(b)) = (boat(&view.previous), boat(&view.current))
        && a.id == b.id
    {
        let turn = heading(b.rotation) - heading(a.rotation);
        player.command.yaw += Rot2::radians(turn).as_radians();
    }
}

/// Where the bow points, around +Y.
pub fn heading(rotation: Quat) -> f32 {
    let bow = rotation * Vec3::NEG_Z;
    f32::atan2(-bow.x, -bow.z)
}

/// Applies edits of `sim.ron` to the running game, unless they would falsify a replay.
fn retune(
    config: Res<Config>,
    mut runner: ResMut<Runner>,
    mut view: ResMut<View>,
    playback: Option<Res<Playback>>,
) {
    if playback.is_none() && runner.recorder.is_none() {
        runner.sim.set_config(config.sim.clone());
        view.waves = config.sim.sea.clone();
        view.fishing = config.sim.fishing.clone();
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
