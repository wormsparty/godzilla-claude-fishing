use bevy_ecs::{prelude::*, schedule::SingleThreadedExecutor};
use bevy_math::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    Aboard, Act, ActState, Bay, BoatId, PlayerCommand, PlayerId, SeaState, SimConfig, SimEvent,
    SimRng,
    boat::{self, Boat},
    player::{self, Body, Commands, Player},
};

/// Everything needed to start a game: two sims with the same setup and commands stay identical.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimSetup {
    pub seed: u64,
    pub act: Act,
    pub players: u8,
    pub config: SimConfig,
}

#[derive(Resource, Default)]
pub(crate) struct Events(pub Vec<SimEvent>);

/// Number of the step being computed.
#[derive(Resource, Default)]
pub(crate) struct Tick(pub u64);

/// State of one player, as seen from outside.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    /// Feet, in metres.
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub aboard: Option<Aboard>,
}

/// State of one boat, as seen from outside. -Z is the bow; the origin is at the waterline.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoatState {
    pub id: BoatId,
    pub position: Vec3,
    pub rotation: Quat,
    pub velocity: Vec3,
    pub spin: Vec3,
    /// -1 to 1.
    pub throttle: f32,
}

/// Complete, ordered copy of the state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub tick: u64,
    pub act: ActState,
    pub rng: SimRng,
    pub sea: SeaState,
    pub players: Vec<PlayerState>,
    pub boats: Vec<BoatState>,
}

/// The simulation, in its own ECS world so that presentation code cannot write to it.
pub struct Sim {
    world: World,
    schedule: Schedule,
    tick: u64,
}

impl Sim {
    pub fn new(setup: &SimSetup) -> Self {
        let mut world = World::new();
        world.insert_resource(setup.config.clone());
        world.insert_resource(SimRng::new(setup.seed));
        world.insert_resource(ActState {
            act: setup.act,
            since_tick: 0,
        });
        world.insert_resource(Events(vec![SimEvent::ActStarted(setup.act)]));
        world.init_resource::<Commands>();
        world.init_resource::<Tick>();
        world.init_resource::<SeaState>();
        let bay = Bay::new();
        let (at, yaw) = bay.boat_start();
        world.spawn(Boat::new(BoatId(0), at, yaw));
        for index in 0..setup.players {
            let (position, yaw) = bay.player_start(index);
            world.spawn((
                Player {
                    id: PlayerId(index),
                    held: Default::default(),
                },
                Body {
                    position,
                    yaw,
                    ..Default::default()
                },
            ));
        }

        world.insert_resource(bay);

        let mut schedule = Schedule::default();
        schedule.set_executor(SingleThreadedExecutor::new());
        schedule.add_systems(
            (
                forget_shocks,
                player::interact,
                player::walk,
                boat::sail,
                player::ride,
            )
                .chain(),
        );
        Self {
            world,
            schedule,
            tick: 0,
        }
    }

    /// Advances by one tick and returns what happened.
    pub fn step(&mut self, commands: &[PlayerCommand]) -> Vec<SimEvent> {
        let mut latest = self.world.resource_mut::<Commands>();
        for command in commands {
            latest.0.insert(command.player, command.sanitized());
        }
        self.tick += 1;
        self.world.resource_mut::<Tick>().0 = self.tick;
        self.schedule.run(&mut self.world);
        std::mem::take(&mut self.world.resource_mut::<Events>().0)
    }

    /// Live tuning during development. A replay only stays valid with the setup it was recorded with.
    pub fn set_config(&mut self, config: SimConfig) {
        self.world.insert_resource(config);
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let mut players: Vec<_> = self
            .world
            .query::<(&Player, &Body, Option<&Aboard>)>()
            .iter(&self.world)
            .map(|(player, body, aboard)| PlayerState {
                id: player.id,
                position: body.position,
                velocity: body.velocity,
                yaw: body.yaw,
                aboard: aboard.copied(),
            })
            .collect();
        players.sort_by_key(|player| player.id);
        let mut boats: Vec<_> = self
            .world
            .query::<&Boat>()
            .iter(&self.world)
            .map(|boat| BoatState {
                id: boat.id,
                position: boat.position,
                rotation: boat.rotation,
                velocity: boat.velocity,
                spin: boat.spin,
                throttle: boat.throttle,
            })
            .collect();
        boats.sort_by_key(|boat| boat.id);
        Snapshot {
            tick: self.tick,
            act: *self.world.resource::<ActState>(),
            rng: self.world.resource::<SimRng>().clone(),
            sea: self.world.resource::<SeaState>().clone(),
            players,
            boats,
        }
    }
}

fn forget_shocks(tick: Res<Tick>, mut sea: ResMut<SeaState>) {
    if !sea.shocks.is_empty() {
        sea.forget(tick.0);
    }
}
