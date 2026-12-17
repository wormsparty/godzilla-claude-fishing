use bevy_ecs::{prelude::*, schedule::SingleThreadedExecutor};
use bevy_math::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    Aboard, Act, ActState, Bay, BoatId, Catch, Cause, Creature, Havoc, Offer, PlayerCommand,
    PlayerId, Riposte, Rod, SeaState, Shoal, SimConfig, SimEvent, SimRng, Story,
    boat::{self, Boat},
    creature,
    fishing::{self, Angler, Notebook, Shoals},
    havoc,
    player::{self, Body, Commands, Player, Radio},
    riposte, story,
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
    /// Place on the bench of the pier.
    pub seat: Option<u8>,
    /// Harpoon winch one serves.
    pub post: Option<u8>,
    pub rod: Rod,
    /// What the interaction button would do.
    pub offer: Option<Offer>,
    /// Seconds before the cup is put down.
    pub sip: f32,
    /// Tranquillity, 0 to 1.
    pub calm: f32,
    /// Since when, and why, one is down.
    pub downed: Option<(u64, Cause)>,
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
    pub story: Story,
    pub rng: SimRng,
    pub sea: SeaState,
    pub players: Vec<PlayerState>,
    pub boats: Vec<BoatState>,
    pub shoals: Vec<Shoal>,
    pub notebook: Vec<Catch>,
    /// Station of the radio on the pier; 0 is silence.
    pub radio: u8,
    pub creature: Option<Creature>,
    pub havoc: Havoc,
    pub riposte: Riposte,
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
        let mut random = SimRng::new(setup.seed);
        world.insert_resource(if setup.act < Act::Emergence {
            Shoals::new(&mut random)
        } else {
            Shoals::default()
        });
        world.insert_resource(random);
        world.init_resource::<Notebook>();
        world.init_resource::<Radio>();
        let act = ActState {
            act: setup.act,
            since_tick: 0,
        };
        world.insert_resource(act);
        // Later acts begin in the middle of the music.
        let story = Story {
            drop_tick: (setup.act > Act::Emergence).then_some(0),
            ..Default::default()
        };
        world.insert_resource(story);
        world.insert_resource(Events(vec![SimEvent::ActStarted(setup.act)]));
        world.init_resource::<Commands>();
        world.init_resource::<Tick>();
        let level = story::level(&setup.config.story, act, &story, 0);
        world.insert_resource(SeaState {
            level,
            ..Default::default()
        });
        let mut bay = Bay::new();
        let (at, yaw) = bay.boat_start();
        let mut boat = Boat::new(BoatId(0), at, yaw);
        boat.position.y = level;
        world.spawn(boat);
        for index in 0..setup.players {
            let (position, yaw) = match setup.act {
                Act::Counterattack => bay.lighthouse_start(index),
                Act::Exit => bay.quay_start(index),
                _ => bay.player_start(index),
            };
            world.spawn((
                Player {
                    id: PlayerId(index),
                    ..Default::default()
                },
                Angler::default(),
                Body {
                    position,
                    yaw,
                    ..Default::default()
                },
            ));
        }

        if setup.act > Act::Emergence {
            world.insert_resource(match setup.act {
                Act::Exit => Creature::bound(&bay, 0),
                Act::Counterattack => Creature::arrived(&bay, 0),
                _ => Creature::new(&bay, 0),
            });
        }
        world.insert_resource(if setup.act > Act::Devastation {
            Havoc::ruined(&mut bay)
        } else {
            Havoc::new(&bay)
        });
        world.insert_resource(if setup.act == Act::Exit {
            Riposte::complete(&bay)
        } else {
            Riposte::new(&bay)
        });
        world.insert_resource(bay);

        let mut schedule = Schedule::default();
        schedule.set_executor(SingleThreadedExecutor::new());
        schedule.add_systems(
            (
                forget_shocks,
                story::direct,
                player::interact,
                player::walk,
                creature::live,
                riposte::serve,
                riposte::lead,
                boat::sail,
                player::ride,
                havoc::direct,
                havoc::crumble,
                havoc::harm,
                fishing::swim,
                fishing::fish,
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
            .query::<(&Player, &Body, &Angler, Option<&Aboard>)>()
            .iter(&self.world)
            .map(|(player, body, angler, aboard)| PlayerState {
                id: player.id,
                position: body.position,
                velocity: body.velocity,
                yaw: body.yaw,
                aboard: aboard.copied(),
                seat: player.seat,
                post: player.post,
                rod: angler.rod,
                offer: player.offer,
                sip: player.sip,
                calm: angler.calm,
                downed: player.downed,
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
            story: *self.world.resource::<Story>(),
            rng: self.world.resource::<SimRng>().clone(),
            sea: self.world.resource::<SeaState>().clone(),
            players,
            boats,
            shoals: self.world.resource::<Shoals>().0.clone(),
            notebook: self.world.resource::<Notebook>().0.clone(),
            radio: self.world.resource::<Radio>().0,
            creature: self.world.get_resource::<Creature>().cloned(),
            havoc: self.world.resource::<Havoc>().clone(),
            riposte: self.world.resource::<Riposte>().clone(),
        }
    }
}

fn forget_shocks(tick: Res<Tick>, mut sea: ResMut<SeaState>) {
    if !sea.shocks.is_empty() {
        sea.forget(tick.0);
    }
}
