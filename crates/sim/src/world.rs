use bevy_ecs::{prelude::*, schedule::SingleThreadedExecutor};
use bevy_math::Vec3;
use serde::{Deserialize, Serialize};

use crate::{
    Act, ActState, PlayerCommand, PlayerId, SimConfig, SimEvent, SimRng,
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

/// State of one player, as seen from outside.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    /// Feet, in metres.
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
}

/// Complete, ordered copy of the state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub tick: u64,
    pub act: ActState,
    pub rng: SimRng,
    pub players: Vec<PlayerState>,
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
        for index in 0..setup.players {
            world.spawn((
                Player {
                    id: PlayerId(index),
                    held: Default::default(),
                },
                Body {
                    position: Vec3::new(f32::from(index) * 1.5, 0.0, 0.0),
                    ..Default::default()
                },
            ));
        }

        let mut schedule = Schedule::default();
        schedule.set_executor(SingleThreadedExecutor::new());
        schedule.add_systems((player::interact, player::walk).chain());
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
            .query::<(&Player, &Body)>()
            .iter(&self.world)
            .map(|(player, body)| PlayerState {
                id: player.id,
                position: body.position,
                velocity: body.velocity,
                yaw: body.yaw,
            })
            .collect();
        players.sort_by_key(|player| player.id);
        Snapshot {
            tick: self.tick,
            act: *self.world.resource::<ActState>(),
            rng: self.world.resource::<SimRng>().clone(),
            players,
        }
    }
}
